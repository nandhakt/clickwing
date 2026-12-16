//! What the person does with the real keyboard and pointer during a turn, as the app's event tap
//! reports it (spec: Kill switch). Only when and what kind: no key and no position is kept.

use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

/// Pointer movement up to this far does not stop typing: a hand resting on a mouse moves it.
const STILL: f64 = 25.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    Key,
    /// Command + Tab, or Control + an arrow: a key that changes the app in front.
    Switch,
    Click,
    /// The pointer, in screen points.
    Move {
        x: f64,
        y: f64,
    },
}

#[derive(Debug, Default)]
pub struct Hands(Mutex<Seen>);

#[derive(Debug, Default)]
struct Seen {
    any: Option<Instant>,
    switched: Option<Instant>,
    /// Set while ClickWing has an app in front to type: where the pointer was, and whether the
    /// person has done anything since.
    watch: Option<(Option<(f64, f64)>, bool)>,
}

impl Hands {
    /// Called from the tap's thread. Never waits for the turn.
    pub fn input(&self, input: Input) {
        let mut s = self.seen();
        let now = Some(Instant::now());
        match input {
            Input::Move { x, y } => {
                if let Some((from, touched)) = &mut s.watch {
                    let (x0, y0) = *from.get_or_insert((x, y));
                    *touched |= (x - x0).hypot(y - y0) > STILL;
                }
                return;
            }
            Input::Click | Input::Switch => (s.any, s.switched) = (now, now),
            Input::Key => s.any = now,
        }
        if let Some((_, touched)) = &mut s.watch {
            *touched = true;
        }
    }

    /// From now on, notice the first key, click or real movement. What came before is
    /// forgotten: the click that allowed bringing the app forward is not a switch of app.
    pub(crate) fn watch(&self) {
        *self.seen() = Seen {
            watch: Some((None, false)),
            ..Seen::default()
        };
    }

    pub(crate) fn unwatch(&self) {
        self.seen().watch = None;
    }

    /// Whether the person did anything since `watch`.
    pub(crate) fn touched(&self) -> bool {
        self.seen().watch.is_some_and(|(_, touched)| touched)
    }

    /// A key or a click since then.
    pub(crate) fn used_since(&self, then: Instant) -> bool {
        self.seen().any.is_some_and(|at| at >= then)
    }

    /// A click or an app-switching key since then.
    pub(crate) fn switched_since(&self, then: Instant) -> bool {
        self.seen().switched.is_some_and(|at| at >= then)
    }

    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_a_click_or_a_real_movement_counts_and_a_resting_hand_does_not() {
        let h = Hands::default();
        let start = Instant::now();
        h.input(Input::Move { x: 500.0, y: 0.0 });
        assert!(!h.used_since(start) && !h.touched(), "nothing is watched");
        h.watch();
        for (x, y) in [(100.0, 100.0), (120.0, 115.0), (100.0, 100.0)] {
            h.input(Input::Move { x, y });
        }
        assert!(!h.touched(), "exactly 25 points away, and back");
        h.input(Input::Move { x: 121.0, y: 115.0 });
        assert!(h.touched() && !h.used_since(start));
        for input in [Input::Key, Input::Click, Input::Switch] {
            h.watch();
            assert!(
                !h.touched() && !h.used_since(start),
                "each watch starts afresh"
            );
            h.input(input);
            assert!(h.touched() && h.used_since(start), "{input:?}");
        }
        assert!(h.switched_since(start) && !h.switched_since(Instant::now()));
        h.unwatch();
        assert!(!h.touched());
        let h = Hands::default();
        h.input(Input::Key);
        assert!(h.used_since(start) && !h.switched_since(start));
    }
}
