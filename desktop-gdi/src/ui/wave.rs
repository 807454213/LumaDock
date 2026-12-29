//! Project the pointer path into each fixed slot. The lens affects drawing,
//! never the click or drag destination. Values are logical pixels.
#[derive(Default, Clone, Copy)]
pub(super) struct Slot {
    pub base: f32,
    pub grow: f32,
    pub glow: f32,
    response: f32,
}
fn bell(delta: f32) -> f32 {
    let t = delta / 2.32;
    (1. - t * t).max(0.).powi(3)
}
pub(super) struct Sweep {
    pub from: f32,
    pub to: f32,
    pub pitch: f32,
    pub peak: f32,
    pub dt: f32,
    pub animated: bool,
}
impl Sweep {
    /// Integrate rapid sweeps in short time slices, presenting only the
    /// final geometry. Do not replay a jump across monitors or a new entry.
    pub fn layout(&self, slots: &mut [Slot], room: f32) -> (f32, bool) {
        let travel = (self.to - self.from) / self.pitch;
        let slices = if self.animated && travel.abs() < 6. {
            (travel.abs() * 3.).ceil().clamp(1., 12.) as usize
        } else {
            1
        };
        let mix = 1. - (-self.dt.clamp(0.001, 0.04) * 72. / slices as f32).exp();
        let mut sum = 0.;
        let mut moving = false;
        for slot in slots.iter_mut() {
            let d = (slot.base - self.to) / self.pitch;
            let target = self.peak * bell(d);
            if self.animated && self.peak > 0. {
                for i in (0..slices).rev() {
                    let sample = d + travel * i as f32 / slices as f32;
                    slot.response += (self.peak * bell(sample) - slot.response) * mix;
                }
            } else {
                slot.response = target;
            }
            if (slot.response - target).abs() < 0.055 {
                slot.response = target;
            } else {
                moving = true;
            }
            slot.grow = slot.response;
            sum += slot.grow;
        }
        // A short display must never squeeze the final two icons together.
        let available = room.max(0.);
        if sum > available {
            for slot in slots {
                slot.grow *= available / sum;
            }
            sum = available;
        }
        (sum, moving)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn row() -> [Slot; 9] {
        std::array::from_fn(|i| Slot {
            base: i as f32 * 60.,
            ..Default::default()
        })
    }
    fn sweep(from: f32, to: f32, dt: f32) -> Sweep {
        Sweep {
            from,
            to,
            dt,
            pitch: 60.,
            peak: 36.,
            animated: true,
        }
    }
    #[test]
    fn bounded_reversible_and_stops() {
        let mut slots = row();
        let (total, _) = sweep(0., 240., 0.016).layout(&mut slots, 30.);
        assert!((slots.iter().map(|s| s.grow).sum::<f32>() - total).abs() < 0.001);
        assert!(total <= 30. && slots[2].grow > 0.);
        sweep(240., 120., 0.016).layout(&mut slots, 100.);
        for _ in 0..16 {
            sweep(120., 120., 0.016).layout(&mut slots, 100.);
        }
        assert!(!sweep(120., 120., 0.016).layout(&mut slots, 100.).1);
        assert_eq!(slots[2].grow, 36.);
        assert_eq!(slots[1].grow, slots[3].grow);
        assert_eq!(slots[5].grow, 0.);
        let mut off = sweep(120., 300., 0.01);
        off.animated = false;
        assert!(!off.layout(&mut slots, 100.).1);
        assert_eq!(slots[5].grow, 36.);
    }
    #[test]
    fn frame_rates_track_the_same_pointer() {
        let run = |hz: usize| {
            let mut slots = row();
            for i in 0..hz {
                let f = 480. / hz as f32;
                sweep(i as f32 * f, (i + 1) as f32 * f, 1. / hz as f32).layout(&mut slots, 100.);
            }
            slots[8].grow
        };
        assert!((run(60) - run(144)).abs() < 1.);
    }
}
