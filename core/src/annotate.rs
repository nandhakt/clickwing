//! What `annotate` draws, and its limits (spec: `annotate` and `ask_user`). Drawing is the
//! shell's; the core counts what is on screen and refuses a call that would go past a limit.

/// A rectangle, from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl From<[f64; 4]> for Area {
    fn from([x, y, width, height]: [f64; 4]) -> Self {
        Area {
            x,
            y,
            width,
            height,
        }
    }
}

/// Where a shape goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// On an element: screen points.
    Screen { area: Area },
    /// Part of the window, each number from 0 to 1.
    Window { area: Area },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    Outline,
    Arrow,
    Label,
    Checklist,
}

/// One shape from the model. Its words are the model's: drawn in purple, with an AgentTag.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub kind: ShapeKind,
    /// The window it belongs to, by the system's number. It is drawn inside that window only.
    pub window: u32,
    pub place: Place,
    pub text: String,
    pub items: Vec<String>,
}

pub const MAX_SHAPES_PER_CALL: usize = 20;
pub const MAX_ON_SCREEN: usize = 50;

/// How many shapes are on screen in this turn.
#[derive(Debug, Default)]
pub struct Overlay {
    on_screen: usize,
}

impl Overlay {
    /// Takes one call's shapes, by kind (`outline`, `arrow`, `label`, `checklist`, `clear`).
    /// False means `invalid`: nothing is drawn and the count is unchanged. A `clear` removes
    /// everything before it; the count when the call ends is the one checked.
    pub fn add(&mut self, shapes: &[&str]) -> bool {
        if shapes.is_empty() || shapes.len() > MAX_SHAPES_PER_CALL {
            return false;
        }
        let count = shapes.iter().fold(self.on_screen, |n, s| match *s {
            "clear" => 0,
            _ => n + 1,
        });
        if count > MAX_ON_SCREEN {
            return false;
        }
        self.on_screen = count;
        true
    }

    /// Drawings are cleared when the turn ends.
    pub fn end_turn(&mut self) {
        self.on_screen = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotate_limits() {
        let n = |k: usize| vec!["outline"; k];
        let with_clear = |before: usize, after: usize| {
            let mut v = n(before);
            v.push("clear");
            v.extend(n(after));
            v
        };
        // (on screen before, the call's shapes, valid, on screen after)
        let cases: Vec<(usize, Vec<&str>, bool, usize)> = vec![
            (0, n(1), true, 1),
            (0, n(20), true, 20),
            (0, n(21), false, 0),
            (0, vec![], false, 0),
            (30, n(20), true, 50),
            (45, n(5), true, 50),
            (50, n(1), false, 50),
            (45, n(6), false, 45),
            (50, vec!["clear"], true, 0),
            (50, with_clear(0, 19), true, 19),
            (40, with_clear(5, 3), true, 3),
            (49, vec!["checklist"], true, 50),
            (0, with_clear(0, 20), false, 0),
        ];
        for (before, shapes, valid, after) in cases {
            let mut o = Overlay { on_screen: before };
            assert_eq!(
                (o.add(&shapes), o.on_screen),
                (valid, after),
                "{before} on screen, then {shapes:?}"
            );
        }
        let mut o = Overlay { on_screen: 50 };
        o.end_turn();
        assert!(o.add(&n(20)), "a new turn starts empty");
    }
}
