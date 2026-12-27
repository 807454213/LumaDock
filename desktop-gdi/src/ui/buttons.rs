//! Shared controls for the native panels. Only the paint responds to motion;
//! pointer targets stay fixed, including the padding around each caption.
use super::*;

#[cfg(test)]
mod tests;

const ACCENT: u32 = 0xff125cca;
const DANGER: u32 = 0xffae3545;

#[derive(Clone, Copy)]
pub(super) enum Button {
    Accent,
    Neutral,
    Danger,
    Link,
    Segment(bool),
    // Tab selection has its own sliding surface shared by both sound pages.
    Tab(bool),
    Row(bool),
}

impl Button {
    fn target(self, slot: R, text: &str) -> R {
        if matches!(self, Self::Row(_) | Self::Segment(_) | Self::Tab(_)) {
            return slot;
        }
        // Keep a generous margin around the label, but don't let a small
        // action like "clear" capture the blank space across an entire row.
        let width = (text.chars().count() as f32 * 12. + 48.).min(slot.2);
        R(slot.cx() - width * 0.5, slot.1, width, slot.3)
    }
}

impl View {
    pub(super) fn compact_switch(&mut self, track: R, on: bool, hot: bool, position: f32) {
        let color = match (on, hot) {
            (true, true) => 0xff095bd5,
            (true, false) => BLUE,
            (false, true) => 0xff879cb6,
            (false, false) => 0xffbcc9d9,
        };
        let style = self.canvas.finish;
        let color = if style.lime() {
            if on {
                style.accent()
            } else if hot {
                0xff63748d
            } else {
                0xff526078
            }
        } else {
            color
        };
        self.canvas.fill(track, track.3 / 2., color);
        let size = track.3 - 4.;
        let stretch = 1.6 * (position * std::f32::consts::PI).sin();
        let x = track.0 + 2. + position * (track.2 - track.3);
        let thumb = R(x - stretch, track.1 + 2., size + 2. * stretch, size);
        self.canvas.fill(thumb.shift(0., 1.), size / 2., 0x35162b50);
        self.canvas.fill(
            thumb,
            size / 2.,
            if on { style.over_accent() } else { WHITE },
        );
    }

    fn button_face(&mut self, r: R, key: &str, text: &str, kind: Button) {
        let hot =
            self.hot(r) && (self.source.role != Role::Quick || self.point.1 >= panel::BODY_TOP);
        let hover = self.hover_amount(key, hot);
        let tap = self.tap_factor(key);
        let (ink, bg) = match kind {
            Button::Accent => (ACCENT, 0x1c1473ff),
            Button::Neutral => (0xff354d6a, 0x116282a8),
            Button::Danger => (DANGER, 0xc8ffe7ea),
            Button::Link => (ACCENT, 0),
            Button::Segment(true) => (INK, WHITE),
            Button::Row(true) => (ACCENT, 0xffe4efff),
            Button::Tab(true) => (ACCENT, 0),
            Button::Tab(false) | Button::Segment(false) => {
                (if hot { ACCENT } else { 0xff304563 }, 0)
            }
            Button::Row(false) => (if hot { ACCENT } else { INK }, 0x80ffffff),
        };
        let surface = match kind {
            Button::Segment(_) | Button::Tab(_) => r.pad(2.5),
            Button::Row(_) => r.pad(1.),
            _ => {
                let w = (text.chars().count() as f32 * 12. + 24.).min(r.2);
                let h = r.3.min(24.);
                R(r.cx() - w / 2., r.cy() - h / 2., w, h)
            }
        };
        let face = surface.pad((1. - tap) * 10.);
        let radius = if matches!(kind, Button::Segment(_)) {
            9.
        } else {
            (face.3 / 2.).min(12.)
        };
        if matches!(kind, Button::Segment(true)) {
            self.canvas.fill(face.shift(0., 1.), radius, 0x18103662);
        }
        if bg != 0 {
            let night = match kind {
                Button::Segment(true) | Button::Row(true) | Button::Accent
                    if self.canvas.finish.lime() =>
                {
                    0x38bffa8a
                }
                Button::Segment(true) | Button::Row(true) => 0xff315481,
                Button::Danger => 0x35ff6070,
                Button::Accent => 0x355089e1,
                _ => 0x2394add9,
            };
            self.canvas.fill(face, radius, self.canvas.tone(bg, night));
        }
        // The sound tab has a moving selection below it. Tinting the destination
        // before that selection lands would paint two overlapping capsules.
        if hover > 0. && !matches!(kind, Button::Tab(true)) {
            let shade = if matches!(kind, Button::Danger) {
                0x23d73149
            } else {
                0x201270f2
            };
            self.canvas.fill(face, radius, motion::tint(shade, hover));
        }
        match kind {
            Button::Row(selected) => {
                self.canvas.text(
                    R(r.0 + 12., r.1, r.2 - 44., r.3),
                    text,
                    12.5,
                    ink,
                    u8::from(selected),
                    0,
                );
                self.icon(
                    R(r.0 + r.2 - 32., r.1, 24., r.3),
                    if selected { "bt-check" } else { "right" },
                    if selected { 15. } else { 11. },
                    ink,
                );
            }
            _ if matches!(text, "‹" | "›") => {
                self.icon(
                    face,
                    if text == "‹" { "left" } else { "right" },
                    12. * tap,
                    ink,
                );
            }
            _ => {
                let bold = matches!(
                    kind,
                    Button::Accent | Button::Segment(true) | Button::Tab(true)
                );
                self.canvas.text(surface, text, 12., ink, u8::from(bold), 1);
            }
        }
    }

    pub(super) fn button(
        &mut self,
        r: R,
        key: &str,
        text: &str,
        cmd: &'static str,
        arg: V,
        kind: Button,
    ) {
        let r = kind.target(r, text);
        self.button_face(r, key, text, kind);
        self.hit(r, key, cmd, arg);
    }

    pub(super) fn segments(&self, r: R) {
        self.canvas.fill(r, 11., 0x146084ab);
    }

    pub(super) fn round_icon(&mut self, r: R, key: &str, icon: &str, size: f32) {
        let tap = self.tap_factor(key);
        let hot = self.hot(r);
        let diameter = r.3.min(25.);
        let b = R(
            r.cx() - diameter / 2.,
            r.cy() - diameter / 2.,
            diameter,
            diameter,
        )
        .zoom(tap);
        self.canvas.fill(
            b,
            diameter / 2.,
            self.canvas.tone(
                if hot { 0xffd6e8ff } else { 0xadffffff },
                if hot { 0x48a6c6ff } else { 0x249ab2e5 },
            ),
        );
        self.icon(b, icon, size * tap, if hot { ACCENT } else { 0xff385170 });
    }

    pub(super) fn shortcut(&mut self, r: R, key: &str, icon: &str, label: &str, danger: bool) {
        let tap = self.tap_factor(key);
        let hover = self.hover_amount(key, self.hot(r));
        let (ink, bg) = if danger {
            (DANGER, 0xd8ffe7ea)
        } else {
            (INK, self.canvas.tone(0xaaffffff, 0x289ab8ed))
        };
        let circle = R(r.cx() - 16., r.cy() - 26., 32., 32.).zoom(tap);
        self.canvas.fill(
            circle,
            if self.canvas.finish == Finish::Matte {
                10.
            } else {
                16.
            },
            bg,
        );
        self.canvas
            .edge(circle, 16., self.canvas.tone(0x65ffffff, 0x1affffff));
        if hover > 0. {
            self.canvas
                .fill(circle, 16., motion::tint(ink, 0.12 * hover));
        }
        self.icon(circle, icon, 17.5 * tap, ink);
        self.canvas.text(
            R(r.0, r.cy() + 7., r.2, 20.),
            label,
            12.,
            if danger || self.hot(r) { ink } else { INK },
            0,
            1,
        );
    }
}
