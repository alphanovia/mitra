//! The agents, one per kind of turn, and the schedule of steps (see
//! registry.mitra).

use crate::tools::coder::Coder;
use mitra::Observe;

// mitra: implements Turn
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub enum Turn {
    Implement,
    Review,
    Fix,
    Refactor,
    Test,
}

// mitra: implements Freedom
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub struct Freedom {
    pub model: bool,
    pub code: bool,
    pub tests: bool,
    pub git: bool,
}

// mitra: implements Tool
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub enum Tool {
    Edit,
    Shell,
    Web,
    Mitra,
}

// Not tied: a tuple struct, which Mitra has no form for yet (R013).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt(pub String);

impl Observe for Prompt {
    fn observe(&self) -> String {
        "Prompt { .. }".to_string()
    }
}

// mitra: implements Agent
#[derive(Clone, Debug, PartialEq, Eq, Observe)]
pub struct Agent {
    pub coder: Coder,
    pub prompt: Prompt,
    pub tools: Vec<Tool>,
    pub may: Freedom,
}

// mitra: implements Registry
#[derive(Clone, Debug, PartialEq, Eq, Observe)]
pub struct Registry {
    pub implement: Agent,
    pub review: Agent,
    pub fix: Agent,
    pub refactor: Agent,
    pub test: Agent,
}

impl Registry {
    // mitra: implements Registry::agent
    pub fn agent(&self, t: Turn) -> Agent {
        match t {
            Turn::Implement => self.implement.clone(),
            Turn::Review => self.review.clone(),
            Turn::Fix => self.fix.clone(),
            Turn::Refactor => self.refactor.clone(),
            Turn::Test => self.test.clone(),
        }
    }

    // mitra: implements Registry::tools
    pub fn tools(&self) -> Vec<Tool> {
        [&self.implement, &self.review, &self.fix, &self.refactor, &self.test]
            .iter()
            .flat_map(|a| a.tools.iter().copied())
            .collect()
    }
}

// mitra: implements Schedule
#[derive(Clone, Debug, PartialEq, Eq, Observe)]
pub struct Schedule {
    pub first: Vec<Turn>,
    pub next: Vec<Turn>,
}

impl Schedule {
    // mitra: implements Schedule::step
    pub fn step(&self, done: i64) -> Vec<Turn> {
        if done == 0 {
            self.first.clone()
        } else {
            self.next.clone()
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::vocabulary::CoderKind;

    pub fn agent(tools: Vec<Tool>, may: Freedom) -> Agent {
        Agent {
            coder: Coder { kind: CoderKind::Fake },
            prompt: Prompt("p".into()),
            tools,
            may,
        }
    }

    fn all() -> Freedom {
        Freedom { model: true, code: true, tests: true, git: false }
    }

    fn registry() -> Registry {
        Registry {
            implement: agent(vec![Tool::Edit, Tool::Shell], all()),
            review: agent(vec![Tool::Mitra], Freedom { model: false, code: false, tests: false, git: false }),
            fix: agent(vec![Tool::Edit], all()),
            refactor: agent(vec![], all()),
            test: agent(vec![Tool::Web], all()),
        }
    }

    // mitra: supports Registry::one_per_turn
    #[test]
    fn each_turn_has_its_agent() {
        let r = registry();
        mitra::check_eq!(Registry::agent(&r, Turn::Review), r.review.clone());
        mitra::check_eq!(Registry::agent(&r, Turn::Implement), r.implement.clone());
        mitra::check_eq!(Registry::agent(&r, Turn::Fix), r.fix.clone());
        mitra::check_eq!(Registry::agent(&r, Turn::Refactor), r.refactor.clone());
        mitra::check_eq!(Registry::agent(&r, Turn::Test), r.test.clone());
    }

    #[test]
    fn every_tool_some_agent_uses() {
        let r = registry();
        mitra::check_eq!(Registry::tools(&r), vec![Tool::Edit, Tool::Shell, Tool::Mitra, Tool::Edit, Tool::Web]);
    }

    // mitra: supports Schedule::stepped
    #[test]
    fn first_step_builds_later_ones_mend() {
        let s = Schedule { first: vec![Turn::Implement, Turn::Review, Turn::Fix], next: vec![Turn::Fix] };
        mitra::check_eq!(Schedule::step(&s, 0), vec![Turn::Implement, Turn::Review, Turn::Fix]);
        mitra::check_eq!(Schedule::step(&s, 1), vec![Turn::Fix]);
        mitra::check_eq!(Schedule::step(&s, 4), vec![Turn::Fix]);
    }
}
