//! Smooth transitions: a value per thing on screen (a tab, a divider) that glides toward where it
//! should be instead of jumping. Nothing runs while every value has arrived, so an idle window
//! stays idle.

use std::collections::HashMap;
use std::hash::Hash;
use std::time::Duration;

/// How fast values close the distance: the share left after one second is `e^-RATE`.
const RATE: f32 = 18.0;
/// Closer than this counts as arrived.
const EPSILON: f32 = 0.004;

/// Values between 0 and 1, each moving toward its target.
#[derive(Debug)]
pub struct Anims<K: Hash + Eq + Copy> {
    values: HashMap<K, (f32, f32)>,
}

impl<K: Hash + Eq + Copy> Default for Anims<K> {
    fn default() -> Self {
        Self {
            values: HashMap::new(),
        }
    }
}

impl<K: Hash + Eq + Copy> Anims<K> {
    /// Sets where `key` should end up (0 or 1 for on and off).
    pub fn aim(&mut self, key: K, target: f32) {
        let target = target.clamp(0.0, 1.0);
        // A thing seen for the first time glides in from 0.
        let entry = self.values.entry(key).or_insert((0.0, target));
        entry.1 = target;
    }

    /// The current value of `key`; 0 for one never aimed.
    pub fn get(&self, key: K) -> f32 {
        self.values.get(&key).map_or(0.0, |(v, _)| *v)
    }

    /// True while something is still moving.
    pub fn active(&self) -> bool {
        self.values.values().any(|(v, t)| (v - t).abs() > EPSILON)
    }

    /// Moves every value on by `dt`. Values at rest at zero are forgotten.
    pub fn step(&mut self, dt: Duration) {
        let k = 1.0 - (-RATE * dt.as_secs_f32().min(0.1)).exp();
        for (v, t) in self.values.values_mut() {
            *v += (*t - *v) * k;
            if (*v - *t).abs() <= EPSILON {
                *v = *t;
            }
        }
        self.values.retain(|_, (v, t)| *v != 0.0 || *t != 0.0);
    }
}

/// `a` to `b` by `t`.
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_glide_to_the_target_and_then_the_clock_stops() {
        let mut a: Anims<u8> = Anims::default();
        a.aim(1, 1.0);
        assert_eq!(a.get(1), 0.0, "a new value starts from nothing");
        assert!(a.active());
        for _ in 0..200 {
            a.step(Duration::from_millis(16));
        }
        assert_eq!(a.get(1), 1.0);
        a.aim(1, 0.0);
        assert!(a.active());
        let mut last = a.get(1);
        for _ in 0..200 {
            a.step(Duration::from_millis(16));
            assert!(a.get(1) <= last, "moves one way only");
            last = a.get(1);
        }
        assert_eq!(a.get(1), 0.0);
        assert!(!a.active());
    }

    #[test]
    fn a_long_pause_does_not_jump_past_the_target() {
        let mut a: Anims<u8> = Anims::default();
        a.aim(1, 0.0);
        a.aim(1, 1.0);
        a.step(Duration::from_secs(10));
        assert!(a.get(1) <= 1.0);
    }
}
