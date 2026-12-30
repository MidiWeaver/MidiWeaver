//! Turns the two contacts of an encoder into clicks.
//!
//! From one click to the next, the contacts close and open one after the
//! other, always in the same order for one direction. A contact that bounces
//! goes back and forth between two steps, which cancel out.

#[derive(Debug)]
pub struct Decoder {
    /// How many steps there are from one click to the next: 4, 2 or 1.
    steps_per_click: i8,
    /// 0 when both contacts are open, then 1 to 3 as it turns to the right.
    step: i8,
    /// Steps since the last click, positive to the right.
    moved: i8,
}

impl Decoder {
    /// `clicks_per_pulse` is 1, 2 or 4: the clicks while both contacts close
    /// and open once.
    #[must_use]
    pub const fn new(clicks_per_pulse: u8) -> Self {
        Self {
            steps_per_click: match clicks_per_pulse {
                4 => 1,
                2 => 2,
                _ => 4,
            },
            step: 0,
            moved: 0,
        }
    }

    /// Sets the state of the contacts at startup.
    pub const fn reset(&mut self, closed: [bool; 2]) {
        self.step = Self::step(closed);
        self.moved = 0;
    }

    /// The new state of the contacts, the first one being the one that closes
    /// first to the right. Returns 1 for a click to the right, -1 for a click
    /// to the left, or 0.
    pub const fn read(&mut self, closed: [bool; 2]) -> i16 {
        let step = Self::step(closed);
        match (step - self.step).rem_euclid(4) {
            1 => self.moved += 1,
            3 => self.moved -= 1,
            // Nothing, or two steps at once, in an unknown direction.
            _ => {}
        }
        self.step = step;
        // It rests between two clicks only if someone holds it there.
        if step % self.steps_per_click != 0 {
            return 0;
        }
        let moved = self.moved;
        self.moved = 0;
        // A step may have been missed.
        if moved.abs() * 2 >= self.steps_per_click {
            moved.signum() as i16
        } else {
            0
        }
    }

    const fn step(closed: [bool; 2]) -> i8 {
        match closed {
            [false, false] => 0,
            [true, false] => 1,
            [true, true] => 2,
            [false, true] => 3,
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const OPEN: [bool; 2] = [false, false];
    const FIRST: [bool; 2] = [true, false];
    const BOTH: [bool; 2] = [true, true];
    const SECOND: [bool; 2] = [false, true];

    fn turn(clicks_per_pulse: u8, states: &[[bool; 2]]) -> Vec<i16> {
        let mut decoder = Decoder::new(clicks_per_pulse);
        states.iter().map(|state| decoder.read(*state)).collect()
    }

    #[test]
    fn a_pulse_gives_its_clicks_in_both_directions() {
        let right = [FIRST, BOTH, SECOND, OPEN];
        let left = [SECOND, BOTH, FIRST, OPEN];
        assert_eq!(turn(1, &right), [0, 0, 0, 1]);
        assert_eq!(turn(1, &left), [0, 0, 0, -1]);
        assert_eq!(turn(2, &right), [0, 1, 0, 1]);
        assert_eq!(turn(2, &left), [0, -1, 0, -1]);
        assert_eq!(turn(4, &right), [1; 4]);
        assert_eq!(turn(4, &left), [-1; 4]);
    }

    #[test]
    fn bounces_and_half_clicks_cancel_out() {
        assert_eq!(turn(1, &[FIRST, OPEN, FIRST, OPEN]), [0; 4]);
        assert_eq!(turn(1, &[FIRST, BOTH, FIRST, OPEN]), [0; 4]);
        let bouncing = [
            FIRST, OPEN, FIRST, BOTH, FIRST, BOTH, SECOND, BOTH, SECOND, OPEN, SECOND, OPEN,
        ];
        assert_eq!(turn(1, &bouncing).iter().sum::<i16>(), 1);
    }

    #[test]
    fn one_missed_step_does_not_lose_the_click() {
        assert_eq!(turn(1, &[BOTH, SECOND, OPEN]), [0, 0, 1]);
        assert_eq!(turn(1, &[FIRST, SECOND, OPEN]), [0, 0, 1]);
        assert_eq!(turn(1, &[FIRST, BOTH, OPEN]), [0, 0, 1]);
        assert_eq!(turn(1, &[SECOND, BOTH, OPEN]), [0, 0, -1]);
    }

    #[test]
    fn it_starts_from_the_state_at_startup() {
        let mut decoder = Decoder::new(2);
        decoder.reset(BOTH);
        assert_eq!(decoder.read(BOTH), 0);
        assert_eq!(decoder.read(SECOND), 0);
        assert_eq!(decoder.read(OPEN), 1);
    }

    proptest! {
        /// Whatever the hand and the bounces do, back at a click, the clicks
        /// counted are those made.
        #[test]
        fn no_click_is_lost_or_added(
            clicks_per_pulse in prop::sample::select(vec![1_u8, 2, 4]),
            moves in prop::collection::vec(any::<bool>(), 0..200),
        ) {
            let mut decoder = Decoder::new(clicks_per_pulse);
            let per_click = i32::from(4 / clicks_per_pulse);
            let states = [OPEN, FIRST, BOTH, SECOND];
            let (mut place, mut counted) = (0_i32, 0_i32);
            for right in moves {
                place += if right { 1 } else { -1 };
                let state = states[place.rem_euclid(4) as usize];
                counted += i32::from(decoder.read(state));
                if place % per_click == 0 {
                    prop_assert_eq!(counted, place / per_click);
                }
                // Read again without a change.
                prop_assert_eq!(decoder.read(state), 0);
            }
        }
    }
}
