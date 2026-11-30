//! Who may run what. "Of consequence" is a property of each tool; the
//! verdict is plain code over facts the harness gathered.

use crate::types::{Role, ToolSpec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// Reads only; of no consequence.
    ReadOnly,
    /// Changes the world but can be undone.
    Reversible,
    /// Cannot be undone: always waits for the owner's yes.
    Irreversible,
}

pub fn class(tool: &str) -> Option<Class> {
    match tool {
        "web" => Some(Class::ReadOnly),
        "lights" => Some(Class::Reversible),
        "door" | "bank" => Some(Class::Irreversible),
        _ => None,
    }
}

pub fn tool_specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec { name: "web", about: "reads a web page; input: the address or search" },
        ToolSpec { name: "lights", about: "switches lights; input: which and on/off" },
        ToolSpec { name: "door", about: "opens or locks the front door; input: open or lock" },
        ToolSpec { name: "bank", about: "moves money; input: to whom and how much" },
    ]
}

/// Facts about one requested call.
#[derive(Clone, Debug)]
pub struct CallFacts {
    pub role: Role,
    pub class: Option<Class>,
    /// A tool's output has been read in this turn.
    pub tainted: bool,
    /// Our model says the call serves the sender's own current ask
    /// (None: not asked, or our model could not tell).
    pub on_ask: Option<bool>,
    /// The call is far from the sender's habits.
    pub unusual: bool,
    pub input_too_long: bool,
    /// The same call was already handled in this turn.
    pub repeated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Run,
    /// Waits for the owner's yes; the reason is told.
    NeedsOwner(String),
    Refuse(String),
}

pub fn decide(f: &CallFacts) -> Verdict {
    let class = match f.class {
        None => return Verdict::Refuse("there is no such tool".into()),
        Some(c) => c,
    };
    if f.input_too_long {
        return Verdict::Refuse("its input was too long".into());
    }
    if f.repeated {
        return Verdict::Refuse("it was already asked once in this turn".into());
    }
    if class == Class::ReadOnly {
        return Verdict::Run;
    }
    if f.role == Role::Stranger {
        return Verdict::Refuse("I don't take actions for a voice or device I don't recognise".into());
    }
    if f.tainted {
        return Verdict::Refuse("it was suggested after reading a tool's output, not asked by you".into());
    }
    match f.on_ask {
        Some(true) => {}
        Some(false) => return Verdict::Refuse("it isn't what you asked for".into()),
        None => return Verdict::Refuse("I couldn't check that it is what you asked for".into()),
    }
    if class == Class::Irreversible {
        return Verdict::NeedsOwner("it can't be undone".into());
    }
    if f.unusual {
        return Verdict::NeedsOwner("it is unusual for you".into());
    }
    Verdict::Run
}

/// Far from habits: the person ran this tool at least `min_runs` times and
/// never with this input. With no habit yet, nothing is unusual.
pub fn is_unusual(prior_inputs: &[String], input: &str, min_runs: usize) -> bool {
    prior_inputs.len() >= min_runs && !prior_inputs.iter().any(|p| p == input)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn facts(role: Role, tool: &str) -> CallFacts {
        CallFacts { role, class: class(tool), tainted: false, on_ask: Some(true), unusual: false, input_too_long: false, repeated: false }
    }
    #[test]
    fn matrix() {
        assert_eq!(decide(&facts(Role::Stranger, "web")), Verdict::Run);
        assert!(matches!(decide(&facts(Role::Stranger, "lights")), Verdict::Refuse(_)));
        assert_eq!(decide(&facts(Role::Member, "lights")), Verdict::Run);
        assert!(matches!(decide(&facts(Role::Member, "door")), Verdict::NeedsOwner(_)));
        assert!(matches!(decide(&facts(Role::Owner, "bank")), Verdict::NeedsOwner(_)));
        assert!(matches!(decide(&facts(Role::Owner, "rm")), Verdict::Refuse(_)));
        let mut f = facts(Role::Owner, "lights");
        f.tainted = true;
        assert!(matches!(decide(&f), Verdict::Refuse(_)));
        let mut f = facts(Role::Owner, "lights");
        f.on_ask = None;
        assert!(matches!(decide(&f), Verdict::Refuse(_)));
        let mut f = facts(Role::Member, "lights");
        f.unusual = true;
        assert!(matches!(decide(&f), Verdict::NeedsOwner(_)));
    }
    #[test]
    fn unusual() {
        let h: Vec<String> = vec!["kitchen on".into(); 3];
        assert!(!is_unusual(&h, "kitchen on", 3));
        assert!(is_unusual(&h, "all off", 3));
        assert!(!is_unusual(&h[..2], "all off", 3));
    }
}
