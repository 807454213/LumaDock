//! Event-driven System Media Transport Controls. Only subscribe to metadata
//! and playback state. Sampling timeline ticks is reserved for the detail view.
//! Uses the WinRT session and decoder APIs also used by ZhangStudyLife/LumaDock.
use super::live::{wait, Apartment, Publisher};
use crate::Result;
use serde_json::{json, Value};
use std::sync::mpsc::Receiver;
use windows::{
    Foundation::TypedEventHandler,
    Graphics::Imaging::*,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Track,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
};

struct Subscription {
    session: Session,
    properties: i64,
    playback: i64,
}
impl Drop for Subscription {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.properties);
        let _ = self.session.RemovePlaybackInfoChanged(self.playback);
    }
}
impl Subscription {
    fn new(session: &Session, notify: &Publisher) -> Result<Self> {
        let tx = notify.clone();
        let properties = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            tx(json!({"event":"media"}));
            Ok(())
        }))?;
        let tx = notify.clone();
        let playback = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            tx(json!({"event":"media"}));
            Ok(())
        }));
        if playback.is_err() {
            let _ = session.RemoveMediaPropertiesChanged(properties);
        }
        Ok(Self {
            session: session.clone(),
            properties,
            playback: playback?,
        })
    }
}

pub(super) fn serve(commands: &Receiver<String>, notify: Publisher, watch: bool) -> bool {
    let Ok(_apartment) = Apartment::start() else {
        return false;
    };
    let Ok(manager) = Manager::RequestAsync()
        .map_err(Into::into)
        .and_then(|op| wait(op, 3))
    else {
        return false;
    };
    let mut cloud = super::cloud::Cloud::default();
    if !watch {
        // CloudMusic accessibility queries must not duplicate SMTC event subscriptions.
        for line in commands {
            notify(
                manager
                    .GetCurrentSession()
                    .ok()
                    .and_then(|s| run(&s, &line, &mut cloud).ok())
                    .unwrap_or_else(|| json!({})),
            );
        }
        return true;
    }
    let tx = notify.clone();
    let watched = manager
        .CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            tx(json!({"event":"media"}));
            Ok(())
        }))
        .ok();
    let mut subscribed: Option<Subscription> = None;
    let mut last = None;
    for line in commands {
        let current = manager.GetCurrentSession().ok();
        if subscribed.as_ref().map(|v| &v.session) != current.as_ref() {
            subscribed = None;
            if let Some(session) = &current {
                subscribed = Subscription::new(session, &notify).ok();
            }
        }
        let ok = watched.is_some() && (current.is_none() || subscribed.is_some());
        if last != Some(ok) {
            last = Some(ok);
            notify(json!({"event":if ok{"watching"}else{"unavailable"}}));
        }
        notify(match current {
            Some(s) => run(&s, &line, &mut cloud).unwrap_or_else(|_| json!({"error":true})),
            None => json!({}),
        });
    }
    if let Some(id) = watched {
        let _ = manager.RemoveCurrentSessionChanged(id);
    }
    true
}

fn metadata(properties: &Track) -> [String; 3] {
    [
        properties.Title(),
        properties.Artist(),
        properties.AlbumTitle(),
    ]
    .map(|s| s.unwrap_or_default().to_string())
}
fn cover_size(w: u32, h: u32) -> Option<(u32, u32)> {
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 40_000_000 {
        return None;
    }
    let scale = (288. / f64::from(w.max(h))).min(1.);
    let fit = |x| ((f64::from(x) * scale).round() as u32).max(1);
    Some((fit(w), fit(h)))
}
fn cover(track: &Track) -> Result<Option<String>> {
    let stream = wait(track.Thumbnail()?.OpenReadAsync()?, 3)?;
    if !(1..=12 * 1024 * 1024).contains(&stream.Size()?) {
        return Ok(None);
    }
    let decoder = wait(BitmapDecoder::CreateAsync(&stream)?, 3)?;
    let Some((w, h)) = cover_size(decoder.PixelWidth()?, decoder.PixelHeight()?) else {
        return Ok(None);
    };
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(w)?;
    transform.SetScaledHeight(h)?;
    let data = wait(
        decoder.GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Straight,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?,
        3,
    )?;
    let pixels = data.DetachPixelData()?;
    if pixels.len() != (w * h * 4) as usize {
        return Ok(None);
    }
    Ok(super::icons::image_uri(w, h, &pixels))
}

#[derive(Default)]
struct Timeline {
    start: i64,
    end: i64,
    lo: i64,
    hi: i64,
    position: i64,
    updated: i64,
}
const TICKS: f64 = 10_000_000.;
impl Timeline {
    fn read(s: &Session) -> Result<Self> {
        let timeline = s.GetTimelineProperties()?;
        Ok(Self {
            start: timeline.StartTime()?.Duration,
            end: timeline.EndTime()?.Duration,
            lo: timeline.MinSeekTime()?.Duration,
            hi: timeline.MaxSeekTime()?.Duration,
            position: timeline.Position()?.Duration,
            updated: timeline.LastUpdatedTime()?.UniversalTime,
        })
    }
    fn seconds(&self, t: i64) -> f64 {
        t.saturating_sub(self.start) as f64 / TICKS
    }
    fn target(&self, seconds: f64) -> Option<i64> {
        if !seconds.is_finite()
            || seconds < 0.
            || self.end <= self.start
            || self.hi <= self.lo
            || seconds > self.seconds(self.end)
        {
            return None;
        }
        let t = self.start.checked_add((seconds * TICKS).round() as i64)?;
        ((self.lo..=self.hi).contains(&t) && (self.start..=self.end).contains(&t)).then_some(t)
    }
}
fn status(value: Status) -> &'static str {
    match value {
        Status::Playing => "Playing",
        Status::Paused => "Paused",
        Status::Changing => "Changing",
        Status::Opened => "Opened",
        Status::Stopped => "Stopped",
        _ => "Closed",
    }
}
fn run(session: &Session, line: &str, cloud: &mut super::cloud::Cloud) -> Result<Value> {
    let source = session.SourceAppUserModelId()?.to_string();
    let info = session.GetPlaybackInfo()?;
    let c = info.Controls()?;
    let state = info.PlaybackStatus()?;
    let playing = state == Status::Playing;
    let toggle = c.IsPlayPauseToggleEnabled()?;
    if matches!(line, "status" | "details") {
        let [title, artist, album] = session
            .TryGetMediaPropertiesAsync()
            .ok()
            .and_then(|op| wait(op, 3).ok())
            .map(|p| metadata(&p))
            .unwrap_or_default();
        let t = Timeline::read(session).unwrap_or_default();
        let duration = t.seconds(t.end).max(0.);
        let min = t.seconds(t.lo).max(0.);
        let max = t.seconds(t.hi).clamp(0., duration);
        let updated = if t.updated == 0 {
            0
        } else {
            t.updated.saturating_sub(116444736000000000) / 10000
        };
        let rate = info.PlaybackRate().and_then(|v| v.Value()).unwrap_or(1.);
        let mut data = json!({"title":title,"artist":artist,"album":album,"source":source,
            "status":status(state),"playing":playing,"duration":duration,"position":t.seconds(t.position),
            "updatedAt":updated,"rate":rate,"seekMin":min,"seekMax":max,"cloudProgress":false,"percent":false,
            "seek":c.IsPlaybackPositionEnabled()?&&max>min,"next":c.IsNextEnabled()?,"previous":c.IsPreviousEnabled()?,
            "play":toggle||c.IsPlayEnabled()?,"pause":toggle||c.IsPauseEnabled()?});
        if line == "details" && source.eq_ignore_ascii_case("cloudmusic.exe") {
            cloud.extend(&mut data);
        }
        return Ok(data);
    }
    let action: Value = serde_json::from_str(line)?;
    if action["source"] != source {
        return Ok(json!({"ok":false}));
    }
    let ok = match action["action"].as_str().unwrap_or_default() {
        "previous" if c.IsPreviousEnabled()? => wait(session.TrySkipPreviousAsync()?, 3)?,
        "next" if c.IsNextEnabled()? => wait(session.TrySkipNextAsync()?, 3)?,
        "play" if playing => true,
        "pause" if !playing => true,
        "play" if c.IsPlayEnabled()? => wait(session.TryPlayAsync()?, 3)?,
        "pause" if c.IsPauseEnabled()? => wait(session.TryPauseAsync()?, 3)?,
        "play" | "pause" if toggle => wait(session.TryTogglePlayPauseAsync()?, 3)?,
        kind @ ("cover" | "seek") => {
            let props = wait(session.TryGetMediaPropertiesAsync()?, 3)?;
            let [title, artist, album] = metadata(&props);
            if action["title"] != title || action["artist"] != artist || action["album"] != album {
                return Ok(json!({"ok":false}));
            }
            if kind == "cover" {
                return Ok(json!({"cover":cover(&props).unwrap_or_default()}));
            }
            if let Some(fraction) = action["fraction"].as_str() {
                let ok = source.eq_ignore_ascii_case("cloudmusic.exe")
                    && fraction.parse::<f64>().is_ok_and(|f| cloud.seek(&title, f));
                return Ok(json!({"ok":ok}));
            }
            let seconds = action["seconds"]
                .as_str()
                .ok_or("无效的媒体位置")?
                .parse()?;
            let target = Timeline::read(session)?.target(seconds);
            if let Some(t) = target.filter(|_| {
                action["fraction"].is_null() && c.IsPlaybackPositionEnabled().unwrap_or(false)
            }) {
                wait(session.TryChangePlaybackPositionAsync(t)?, 3)?
            } else {
                false
            }
        }
        _ => false,
    };
    Ok(json!({"ok":ok}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seek_is_relative_to_start_and_clipped_to_playable_segment() {
        let t = Timeline {
            start: 100_000_000,
            end: 300_000_000,
            lo: 120_000_000,
            hi: 250_000_000,
            ..Default::default()
        };
        for n in [f64::INFINITY, f64::NAN, -3., 0., 1.7, 15.2, 88.] {
            assert_eq!(t.target(n), None);
        }
        assert_eq!(t.target(2.), Some(t.lo));
        assert_eq!(t.target(15.), Some(t.hi));
        assert_eq!(t.target(8.5), Some(185_000_000));
    }
    #[test]
    fn album_image_size_is_bounded_and_proportional() {
        assert_eq!(cover_size(1920, 1080), Some((288, 162)));
        assert_eq!(cover_size(512, 2048), Some((72, 288)));
        assert_eq!(cover_size(21, 41), Some((21, 41)));
        assert_eq!(cover_size(1, 0), None);
        assert_eq!(cover_size(65536, 65536), None);
    }
}
