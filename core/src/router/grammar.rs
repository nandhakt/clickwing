//! The fast path's grammar: the whole of what it understands (spec: Router and fast path).
//! A request that does not parse fully is the engine's.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Stop,
    Scroll(&'static str),
    Press(&'static str),
    /// Bring this app forward, if it is one.
    Activate(String),
    /// Click the element with this label, if there is exactly one.
    Click(String),
}

/// Speech arrives as "Scroll down.", so case and the sentence's own punctuation do not count.
pub fn parse(text: &str) -> Option<Command> {
    let words: Vec<&str> = text
        .trim_end_matches(|c: char| c.is_whitespace() || ".!?,".contains(c))
        .split_whitespace()
        .collect();
    let said = words.join(" ").to_lowercase();
    Some(match said.as_str() {
        "stop" | "cancel" => Command::Stop,
        "scroll down" | "page down" => Command::Scroll("down"),
        "scroll up" | "page up" => Command::Scroll("up"),
        // Never Return: what it does depends on where it lands.
        "press escape" => Command::Press("escape"),
        "press tab" => Command::Press("tab"),
        "press up" | "press up arrow" => Command::Press("up"),
        "press down" | "press down arrow" => Command::Press("down"),
        "press left" | "press left arrow" => Command::Press("left"),
        "press right" | "press right arrow" => Command::Press("right"),
        _ => {
            let rest = |n: usize| words.get(n..).filter(|w| !w.is_empty());
            if said.starts_with("switch to ") {
                Command::Activate(rest(2)?.join(" "))
            } else if said.starts_with("click ") || said.starts_with("open ") {
                Command::Click(rest(1)?.join(" "))
            } else {
                return None;
            }
        }
    })
}
