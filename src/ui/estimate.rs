//! Estimates the time left during a copy.

use std::time::{Duration, Instant};

/// The first seconds say little about the speed of a disk.
const WARM_UP: Duration = Duration::from_secs(5);
const MIN_SHARE: f32 = 0.01;
/// Changing the text too often would make it look unreliable.
const REFRESH: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct Estimate {
    start: Option<(Instant, f32)>,
    shown: Option<(Instant, Duration)>,
}

impl Estimate {
    /// `progress` goes from 0 to 1.
    pub fn update(&mut self, now: Instant, progress: f32) {
        let (start, base) = *self.start.get_or_insert((now, progress));
        let elapsed = now - start;
        let done = progress - base;
        let is_recent = self.shown.is_some_and(|(at, _)| now - at < REFRESH);
        if elapsed < WARM_UP || done < MIN_SHARE || is_recent {
            return;
        }
        let left = elapsed.mul_f32((1.0 - progress).max(0.0) / done);
        self.shown = Some((now, left));
    }

    pub fn left(&self) -> Option<Duration> {
        self.shown.map(|(_, left)| left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_said_before_the_speed_is_known() {
        let start = Instant::now();
        let mut estimate = Estimate::default();
        estimate.update(start, 0.0);
        estimate.update(start + Duration::from_secs(4), 0.4);
        assert_eq!(estimate.left(), None);
        let mut slow = Estimate::default();
        slow.update(start, 0.0);
        slow.update(start + Duration::from_secs(60), 0.005);
        assert_eq!(slow.left(), None);
    }

    #[test]
    fn time_left_follows_the_average_speed() {
        let start = Instant::now();
        let mut estimate = Estimate::default();
        let mut at = |seconds, progress| {
            estimate.update(start + Duration::from_secs(seconds), progress);
            estimate.left().map(|left| left.as_secs_f32().round())
        };
        assert_eq!(at(0, 0.0), None);
        assert_eq!(at(10, 0.25), Some(30.0));
        // Not updated at once.
        assert_eq!(at(11, 0.5), Some(30.0));
        assert_eq!(at(20, 0.5), Some(20.0));
        assert_eq!(at(40, 1.0), Some(0.0));
    }
}
