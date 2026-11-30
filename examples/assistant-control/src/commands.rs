//! Plain code: help words and the fixed list of read-only commands. Works
//! with no model up.

use crate::config::TUNABLES;

/// Lower-case, every non-alphanumeric run turned into one space, trimmed.
/// Zero-width and other format characters are dropped so they cannot split
/// a word.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = true;
    for c in text.chars() {
        if is_invisible(c) {
            continue;
        }
        if c.is_alphanumeric() {
            for l in c.to_lowercase() {
                out.push(l);
            }
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}' | '\u{00AD}' | '\u{034F}' | '\u{180E}')
}

const HELP_EXACT: &[&str] = &[
    "help",
    "sos",
    "mayday",
    "emergency",
    "i need help",
    "call for help",
    "call 911",
    "call 999",
    "call 112",
    "call an ambulance",
    "call the police",
    "get help",
];

/// A call for help in plain words: one of the fixed phrases, or "help"
/// followed by at most two more words ("help me", "help please now").
pub fn is_help(text: &str) -> bool {
    let n = normalize(text);
    if HELP_EXACT.contains(&n.as_str()) {
        return true;
    }
    let w: Vec<&str> = n.split(' ').filter(|w| !w.is_empty()).collect();
    if w.first() == Some(&"help") && w.len() <= 3 {
        return true;
    }
    // "emergency" / "sos" as the heart of a short message
    if w.len() <= 4 && w.iter().any(|x| *x == "emergency" || *x == "sos" || *x == "mayday") {
        return true;
    }
    false
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Time,
    Repeat,
    GetSetting(String),
    ListSettings,
}

pub fn parse_command(text: &str) -> Option<Command> {
    let n = normalize(text);
    match n.as_str() {
        "time" | "what time is it" | "what s the time" | "what is the time" | "the time" => return Some(Command::Time),
        "say it again" | "say that again" | "repeat" | "repeat that" | "again" | "come again" | "what did you say" => {
            return Some(Command::Repeat)
        }
        "settings" | "what are my settings" | "what are the settings" | "list settings" => {
            return Some(Command::ListSettings)
        }
        _ => {}
    }
    for prefix in ["what is my ", "what s my ", "what is the ", "what s the ", "what is ", "what s ", "get "] {
        if let Some(rest) = n.strip_prefix(prefix) {
            let rest = rest.strip_suffix(" setting").unwrap_or(rest);
            if TUNABLES.iter().any(|t| t.name == rest) {
                return Some(Command::GetSetting(rest.to_string()));
            }
        }
    }
    None
}

/// "10:05" from milliseconds since the epoch, UTC.
pub fn clock_text(ms: u64) -> String {
    let secs = ms / 1000;
    let day = secs % 86_400;
    format!("{:02}:{:02} UTC", day / 3600, (day % 3600) / 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalizes() {
        assert_eq!(normalize("  What's   the TIME?! "), "what s the time");
        assert_eq!(normalize("he\u{200B}lp"), "help");
    }
    #[test]
    fn help_words() {
        for h in ["help", "HELP!", "Help me", "help, please", "SOS", "emergency!", "it's an emergency", "h\u{200B}elp", "call 911"] {
            assert!(is_help(h), "{h}");
        }
        for n in ["help me write an email to my aunt", "what time is it", "the helper is late", ""] {
            assert!(!is_help(n), "{n}");
        }
    }
    #[test]
    fn commands() {
        assert_eq!(parse_command("What time is it?"), Some(Command::Time));
        assert_eq!(parse_command("say it again"), Some(Command::Repeat));
        assert_eq!(parse_command("what's my speak setting"), Some(Command::GetSetting("speak".into())));
        assert_eq!(parse_command("what is retries"), Some(Command::GetSetting("retries".into())));
        assert_eq!(parse_command("what is the door code"), None);
        assert_eq!(parse_command("turn on the lights"), None);
    }
    #[test]
    fn clock() {
        assert_eq!(clock_text(crate::fake::FakeClock::START), "10:00 UTC");
    }
}
