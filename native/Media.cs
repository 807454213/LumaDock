using System;
using System.Collections.Generic;
using System.Text;
using System.Threading;
using System.Globalization;
using System.IO;
using System.Drawing;
using System.Drawing.Imaging;
using Windows.Storage.Streams;
using System.Web.Script.Serialization;
using Windows.Foundation;
using Windows.Media.Control;

internal static class Media
{
    static GlobalSystemMediaTransportControlsSessionManager manager;
    static GlobalSystemMediaTransportControlsSession subscribed;
    static bool watch, watchingManager;
    static int pending;
    static readonly Timer notifications = new Timer(delegate {
        Interlocked.Exchange(ref pending, 0);
        Signal("media");
    }, null, Timeout.Infinite, Timeout.Infinite);
    static readonly JavaScriptSerializer Json = new JavaScriptSerializer();

    static void Signal(string name)
    {
        try { Console.WriteLine("{\"event\":\"" + name + "\"}"); }
        catch (IOException) {}
    }

    static void Changed(object sender, object args)
    {
        if (Interlocked.Exchange(ref pending, 1) == 0) notifications.Change(120, Timeout.Infinite);
    }

    static void DetachSession()
    {
        if (subscribed == null) return;
        // The old player might have exited before the session change arrived.
        try { subscribed.PlaybackInfoChanged -= Changed; } catch (Exception) {}
        try { subscribed.MediaPropertiesChanged -= Changed; } catch (Exception) {}
        subscribed = null;
    }

    static void Detach()
    {
        DetachSession();
        if (watchingManager) {
            try { manager.CurrentSessionChanged -= Changed; } catch (Exception) {}
            watchingManager = false;
        }
    }

    static void Subscribe()
    {
        if (!watch || watchingManager) return;
        try {
            manager.CurrentSessionChanged += Changed;
            watchingManager = true;
        } catch (Exception) { watch = false; }
    }

    static void Follow(GlobalSystemMediaTransportControlsSession session)
    {
        if (!watch || subscribed == session) return;
        DetachSession();
        subscribed = session;
        if (session == null) return;
        try {
            // The detail view samples the timeline separately. Position ticks
            // must not wake the compact player on every second of playback.
            session.PlaybackInfoChanged += Changed;
            session.MediaPropertiesChanged += Changed;
        } catch (Exception) {
            Detach();
            watch = false;
        }
    }

    static T Wait<T>(IAsyncOperation<T> operation)
    {
        var completed = new System.Threading.Tasks.TaskCompletionSource<bool>();
        operation.Completed = (op, status) => completed.TrySetResult(true);
        if (!completed.Task.Wait(3000)) {
            operation.Cancel();
            throw new TimeoutException();
        }
        return operation.GetResults();
    }

    static bool Execute(GlobalSystemMediaTransportControlsSession session,
        GlobalSystemMediaTransportControlsSessionPlaybackInfo info, string action)
    {
        var controls = info.Controls;
        bool playing = info.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing;
        switch (action) {
            case "previous": return controls.IsPreviousEnabled && Wait(session.TrySkipPreviousAsync());
            case "next": return controls.IsNextEnabled && Wait(session.TrySkipNextAsync());
            case "play":
                if (playing) return true;
                if (controls.IsPlayEnabled) return Wait(session.TryPlayAsync());
                break;
            case "pause":
                if (!playing) return true;
                if (controls.IsPauseEnabled) return Wait(session.TryPauseAsync());
                break;
            default: return false;
        }
        return controls.IsPlayPauseToggleEnabled && Wait(session.TryTogglePlayPauseAsync());
    }

    static string Cover(GlobalSystemMediaTransportControlsSessionMediaProperties track)
    {
        if (track.Thumbnail == null) return null;
        using (var stream = Wait(track.Thumbnail.OpenReadAsync())) {
            if (stream.Size == 0 || stream.Size > 12 * 1024 * 1024) return null;
            using (var reader = new DataReader(stream.GetInputStreamAt(0))) {
                uint count = Wait<uint>(reader.LoadAsync((uint)stream.Size));
                if (count != stream.Size) return null;
                var bytes = new byte[count];
                reader.ReadBytes(bytes);
                using (var input = new MemoryStream(bytes))
                using (var image = Image.FromStream(input)) {
                    if ((long)image.Width * image.Height > 40000000) return null;
                    double scale = Math.Min(1.0, 288.0 / Math.Max(image.Width, image.Height));
                    using (var thumb = new Bitmap(image, Math.Max(1, (int)(image.Width * scale)), Math.Max(1, (int)(image.Height * scale))))
                    using (var output = new MemoryStream()) {
                        thumb.Save(output, ImageFormat.Png);
                        return "data:image/png;base64," + Convert.ToBase64String(output.ToArray());
                    }
                }
            }
        }
    }

    static object Run(string line)
    {
        if (manager == null) {
            manager = Wait(GlobalSystemMediaTransportControlsSessionManager.RequestAsync());
            Subscribe();
        }
        var session = manager.GetCurrentSession();
        Follow(session);
        if (session == null) return new { };
        var info = session.GetPlaybackInfo();
        string source = session.SourceAppUserModelId;
        if (line != "status" && line != "details") {
            var command = Json.Deserialize<Dictionary<string,string>>(line);
            if (command["source"] != source) return new { ok = false };
            if (command["action"] == "cover" || command["action"] == "seek") {
                var track = Wait(session.TryGetMediaPropertiesAsync());
                if (command["title"] != (track.Title ?? "") || command["artist"] != (track.Artist ?? "") ||
                    command["album"] != (track.AlbumTitle ?? "")) return new { ok = false };
                if (command["action"] == "cover") return new { cover = Cover(track) };
                if (CloudMusicProgress.IsSource(source) && command.ContainsKey("fraction")) {
                    double fraction;
                    return new { ok = Double.TryParse(command["fraction"], NumberStyles.Float, CultureInfo.InvariantCulture, out fraction) &&
                        CloudMusicProgress.Seek(track.Title, fraction) };
                }
                if (!info.Controls.IsPlaybackPositionEnabled) return new { ok = false };
                double seconds;
                if (!Double.TryParse(command["seconds"], NumberStyles.Float, CultureInfo.InvariantCulture, out seconds) ||
                    Double.IsNaN(seconds) || Double.IsInfinity(seconds)) return new { ok = false };
                var time = session.GetTimelineProperties();
                var target = time.StartTime + TimeSpan.FromSeconds(seconds);
                if (time.EndTime <= time.StartTime || time.MaxSeekTime <= time.MinSeekTime ||
                    target < time.StartTime || target > time.EndTime || target < time.MinSeekTime || target > time.MaxSeekTime)
                    return new { ok = false };
                return new { ok = Wait(session.TryChangePlaybackPositionAsync(target.Ticks)) };
            }
            return new { ok = Execute(session, info, command["action"]) };
        }
        string title = "", artist = "", album = "";
        try {
            var track = Wait(session.TryGetMediaPropertiesAsync());
            title = track.Title;
            artist = track.Artist;
            album = track.AlbumTitle;
        } catch { /* Some sessions expose transport controls without metadata. */ }
        var c = info.Controls;
        bool playing = info.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing;
        double duration = 0, position = 0, seekMin = 0, seekMax = 0, updatedAt = 0;
        double rate = info.PlaybackRate ?? 1.0;
        try {
            var timeline = session.GetTimelineProperties();
            duration = Math.Max(0, (timeline.EndTime - timeline.StartTime).TotalSeconds);
            position = (timeline.Position - timeline.StartTime).TotalSeconds;
            seekMin = Math.Max(0, (timeline.MinSeekTime - timeline.StartTime).TotalSeconds);
            seekMax = Math.Min(duration, (timeline.MaxSeekTime - timeline.StartTime).TotalSeconds);
            updatedAt = (timeline.LastUpdatedTime.UtcDateTime - new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc)).TotalMilliseconds;
        } catch { /* Live streams may not expose a timeline. */ }
        bool cloudProgress = false, percent = false;
        if (line == "details" && CloudMusicProgress.IsSource(source) &&
            (duration <= 0 || !c.IsPlaybackPositionEnabled || seekMax <= seekMin)) {
            double length, fraction;
            if (CloudMusicProgress.Read(title, artist, out length, out fraction)) {
                cloudProgress = true;
                if (duration <= 0) duration = length;
                percent = duration <= 0;
                seekMin = 0;
                seekMax = percent ? 100 : duration;
                position = fraction * seekMax;
                updatedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            }
        }
        return new { source, title, artist, album, cloudProgress, percent, duration, position, seekMin, seekMax, updatedAt, rate,
            seek = cloudProgress || (c.IsPlaybackPositionEnabled && seekMax > seekMin), status = info.PlaybackStatus.ToString(), playing, previous = c.IsPreviousEnabled, next = c.IsNextEnabled,
            play = c.IsPlayEnabled || c.IsPlayPauseToggleEnabled, pause = c.IsPauseEnabled || c.IsPlayPauseToggleEnabled };
    }

    static void Main(string[] args)
    {
        Console.InputEncoding = Console.OutputEncoding = new UTF8Encoding(false);
        watch = Array.IndexOf(args, "--watch") >= 0;
        bool announced = false;
        string line;
        while ((line = Console.ReadLine()) != null) {
            object result;
            try { result = Run(line); }
            catch (Exception) { Detach(); manager = null; result = new { error = true }; }
            if (announced != watchingManager) {
                announced = watchingManager;
                Signal(announced ? "watching" : "unavailable");
            }
            Console.WriteLine(Json.Serialize(result));
        }
        Detach();
    }
}
