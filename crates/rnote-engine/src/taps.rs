//! Recognizing taps with several fingers.
//!
//! The reference application has a `MultiFingerTapGesture` with an action for taps with two, three and
//! four fingers (`twoFingerTapOption`, `threeFingerTapOption`, `fourFingerTapOption`). The thresholds here
//! are own choices.

/// Recognizes taps with two or more fingers from touch events.
///
/// A tap is: fingers are put down and all lifted again within [Self::MAX_DURATION_MS],
/// without any of them moving further than [Self::MAX_MOVEMENT].
#[derive(Debug, Clone, Default)]
pub struct MultiFingerTapDetector {
    /// The fingers that are down: their id, and where they were put down.
    down: Vec<(usize, [f64; 2])>,
    /// When the first finger was put down.
    start_ms: u32,
    /// The most fingers that were down at once.
    max_fingers: usize,
    /// Whether what happened so far can still be a tap.
    valid: bool,
}

impl MultiFingerTapDetector {
    /// The longest time between the first finger going down and the last one being lifted, in milliseconds.
    pub const MAX_DURATION_MS: u32 = 350;
    /// How far a finger may move, in surface coordinates.
    pub const MAX_MOVEMENT: f64 = 20.0;

    /// A finger was put down.
    pub fn begin(&mut self, id: usize, pos: [f64; 2], time_ms: u32) {
        if self.down.is_empty() {
            self.start_ms = time_ms;
            self.max_fingers = 0;
            self.valid = true;
        }
        if self.down.iter().any(|(other, _)| *other == id) {
            // Not a sequence of events that makes sense.
            self.valid = false;
            return;
        }
        self.down.push((id, pos));
        self.max_fingers = self.max_fingers.max(self.down.len());
        // A finger that comes late is not part of a tap.
        if time_ms.wrapping_sub(self.start_ms) > Self::MAX_DURATION_MS {
            self.valid = false;
        }
    }

    /// A finger moved.
    pub fn update(&mut self, id: usize, pos: [f64; 2]) {
        if let Some((_, start)) = self.down.iter().find(|(other, _)| *other == id) {
            let (dx, dy) = (pos[0] - start[0], pos[1] - start[1]);
            let moved = dx.hypot(dy);
            // Positions that are not numbers do not count as staying in place.
            if moved.is_nan() || moved > Self::MAX_MOVEMENT {
                self.valid = false;
            }
        }
    }

    /// A finger was lifted. Returns the number of fingers of the tap when this completes one.
    pub fn end(&mut self, id: usize, time_ms: u32) -> Option<usize> {
        let before = self.down.len();
        self.down.retain(|(other, _)| *other != id);
        if self.down.len() == before {
            return None;
        }
        if !self.down.is_empty() {
            return None;
        }
        let tapped = self.valid
            && self.max_fingers >= 2
            && time_ms.wrapping_sub(self.start_ms) <= Self::MAX_DURATION_MS;
        self.valid = false;
        tapped.then_some(self.max_fingers)
    }

    /// The touch was cancelled (for example taken over by the system).
    pub fn cancel(&mut self) {
        self.down.clear();
        self.valid = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_and_three_finger_taps_are_recognized() {
        let mut detector = MultiFingerTapDetector::default();
        detector.begin(1, [100.0, 100.0], 1000);
        detector.begin(2, [200.0, 100.0], 1020);
        detector.update(1, [103.0, 101.0]);
        assert_eq!(detector.end(1, 1100), None);
        assert_eq!(detector.end(2, 1120), Some(2));

        detector.begin(1, [100.0, 100.0], 5000);
        detector.begin(2, [200.0, 100.0], 5010);
        detector.begin(3, [300.0, 100.0], 5030);
        assert_eq!(detector.end(2, 5100), None);
        assert_eq!(detector.end(3, 5110), None);
        assert_eq!(detector.end(1, 5130), Some(3));
    }

    #[test]
    fn one_finger_is_not_a_multi_finger_tap() {
        let mut detector = MultiFingerTapDetector::default();
        detector.begin(1, [100.0, 100.0], 0);
        assert_eq!(detector.end(1, 50), None);
    }

    #[test]
    fn moving_or_slow_fingers_are_not_a_tap() {
        // A pinch: the fingers move.
        let mut detector = MultiFingerTapDetector::default();
        detector.begin(1, [100.0, 100.0], 0);
        detector.begin(2, [200.0, 100.0], 10);
        detector.update(2, [240.0, 100.0]);
        // Moving back does not make it a tap again.
        detector.update(2, [200.0, 100.0]);
        assert_eq!(detector.end(1, 100), None);
        assert_eq!(detector.end(2, 110), None);

        // Held too long.
        detector.begin(1, [100.0, 100.0], 1000);
        detector.begin(2, [200.0, 100.0], 1010);
        assert_eq!(detector.end(1, 1300), None);
        assert_eq!(detector.end(2, 1400), None);

        // The second finger comes too late.
        detector.begin(1, [100.0, 100.0], 2000);
        detector.begin(2, [200.0, 100.0], 2400);
        assert_eq!(detector.end(1, 2410), None);
        assert_eq!(detector.end(2, 2420), None);

        // After all of that, a proper tap still works.
        detector.begin(1, [100.0, 100.0], 3000);
        detector.begin(2, [200.0, 100.0], 3010);
        assert_eq!(detector.end(1, 3100), None);
        assert_eq!(detector.end(2, 3100), Some(2));
    }

    #[test]
    fn cancelled_and_odd_sequences_do_nothing() {
        let mut detector = MultiFingerTapDetector::default();
        detector.begin(1, [100.0, 100.0], 0);
        detector.begin(2, [200.0, 100.0], 10);
        detector.cancel();
        assert_eq!(detector.end(1, 50), None);
        assert_eq!(detector.end(2, 60), None);

        // A finger that was never put down is lifted.
        assert_eq!(detector.end(7, 100), None);
        // The same finger is put down twice.
        detector.begin(1, [100.0, 100.0], 200);
        detector.begin(1, [100.0, 100.0], 210);
        detector.begin(2, [200.0, 100.0], 220);
        assert_eq!(detector.end(1, 250), None);
        assert_eq!(detector.end(2, 260), None);
        // Positions that are not numbers.
        detector.begin(1, [100.0, 100.0], 300);
        detector.begin(2, [200.0, 100.0], 310);
        detector.update(1, [f64::NAN, 100.0]);
        assert_eq!(detector.end(1, 350), None);
        assert_eq!(detector.end(2, 360), None);
        // The clock wraps around during a tap.
        detector.begin(1, [100.0, 100.0], u32::MAX - 20);
        detector.begin(2, [200.0, 100.0], u32::MAX - 10);
        assert_eq!(detector.end(1, 30), None);
        assert_eq!(detector.end(2, 40), Some(2));
    }
}
