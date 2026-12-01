//! The agents, one per kind of turn, and the schedule of steps (see
//! registry.mitra).

use crate::tools::coder::Coder;
use crate::tools::git::is_model_file;
use crate::vocabulary::{Focus, Model};
use mitra::Observe;
use std::collections::{BTreeMap, BTreeSet};

// mitra: implements Turn
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub enum Turn {
    Implement,
    Review,
    Fix,
    Refactor,
    Test,
    Prove,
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
    pub prove: Agent,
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
            Turn::Prove => self.prove.clone(),
        }
    }

    // mitra: implements Registry::tools
    pub fn tools(&self) -> Vec<Tool> {
        [&self.implement, &self.review, &self.fix, &self.refactor, &self.test, &self.prove]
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
    pub layered: bool,
}

impl Schedule {
    // mitra: implements Schedule::step
    /// The turns of the step after `done` steps, of a build in `layers`.
    pub fn step(&self, done: i64, layers: i64) -> Vec<Turn> {
        if done < layers {
            self.first.clone()
        } else {
            self.next.clone()
        }
    }
}

pub struct Plan;

/// A store of evidence (reviews and measurements), not a part of the
/// model: no layer builds it.
pub fn is_store(path: &str) -> bool {
    path.rsplit('/').next() == Some("evidence.mitra")
}

/// The files a .mitra file uses, by the `from` of its `use` lines: `use X
/// from "tools/git";` names the file ending in `tools/git.mitra`. `std`
/// and what names no file of the model are left out, and so is the file
/// itself.
fn uses(path: &str, text: &str, files: &[&String]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for l in text.lines().map(str::trim).filter(|l| l.starts_with("use ")) {
        let Some(from) = l.split(" from ").nth(1) else { continue };
        let name = from.trim().trim_end_matches(';').trim().trim_matches('"');
        let tail = format!("{name}.mitra");
        if let Some(f) = files.iter().find(|f| f.as_str() == tail || f.ends_with(&format!("/{tail}"))) {
            if f.as_str() != path {
                out.insert(f.to_string());
            }
        }
    }
    out
}

impl Plan {
    // mitra: implements Plan::layers
    /// The model's files in layers: each file in a layer uses only files
    /// of the layers before it, and of its own. Files that use each other
    /// (a cycle) are in one layer. Not layered: one layer, the whole model.
    pub fn layers(m: &Model, layered: bool) -> Vec<Focus> {
        if !layered {
            return vec![Plan::whole(m)];
        }
        let files: Vec<&String> = m.files.keys().filter(|p| p.ends_with(".mitra") && !is_store(p)).collect();
        let deps: BTreeMap<String, BTreeSet<String>> =
            files.iter().map(|p| (p.to_string(), uses(p, &String::from_utf8_lossy(&m.files[*p]), &files))).collect();
        // What each file reaches through its uses, itself included.
        let reach = |from: &String| -> BTreeSet<String> {
            let mut seen = BTreeSet::from([from.clone()]);
            let mut todo = vec![from.clone()];
            while let Some(p) = todo.pop() {
                for d in &deps[&p] {
                    if seen.insert(d.clone()) {
                        todo.push(d.clone());
                    }
                }
            }
            seen
        };
        let reaches: BTreeMap<String, BTreeSet<String>> = files.iter().map(|p| (p.to_string(), reach(p))).collect();
        let mut placed: BTreeSet<String> = BTreeSet::new();
        let mut layers = vec![];
        while placed.len() < files.len() {
            // A file is ready when all it reaches is placed, or reaches it
            // back (its cycle, placed with it).
            let ready: Vec<String> = files
                .iter()
                .filter(|p| !placed.contains(p.as_str()))
                .filter(|p| reaches[p.as_str()].iter().all(|d| placed.contains(d) || reaches[d].contains(p.as_str())))
                .map(|p| p.to_string())
                .collect();
            if ready.is_empty() {
                break;
            }
            placed.extend(ready.iter().cloned());
            layers.push(Focus(ready));
        }
        if layers.is_empty() {
            layers.push(Plan::whole(m));
        }
        layers
    }

    // mitra: implements Plan::focus
    pub fn focus(ls: &[Focus], done: i64, m: &Model) -> Focus {
        if (done as usize) < ls.len() {
            ls[done as usize].clone()
        } else {
            Plan::whole(m)
        }
    }

    // mitra: implements Plan::whole
    pub fn whole(m: &Model) -> Focus {
        Focus(m.files.keys().filter(|p| is_model_file(p) && p.ends_with(".mitra") && !is_store(p)).cloned().collect())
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
            prove: agent(vec![Tool::Mitra], all()),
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
        mitra::check_eq!(Registry::agent(&r, Turn::Prove), r.prove.clone());
    }

    #[test]
    fn every_tool_some_agent_uses() {
        let r = registry();
        mitra::check_eq!(Registry::tools(&r), vec![Tool::Edit, Tool::Shell, Tool::Mitra, Tool::Edit, Tool::Web, Tool::Mitra]);
    }

    // mitra: supports Schedule::stepped
    #[test]
    fn first_step_builds_later_ones_mend() {
        let s = Schedule { first: vec![Turn::Implement, Turn::Review, Turn::Fix], next: vec![Turn::Fix], layered: true };
        mitra::check_eq!(Schedule::step(&s, 0, 1), vec![Turn::Implement, Turn::Review, Turn::Fix]);
        mitra::check_eq!(Schedule::step(&s, 1, 1), vec![Turn::Fix]);
        mitra::check_eq!(Schedule::step(&s, 4, 1), vec![Turn::Fix]);
        mitra::check_eq!(Schedule::step(&s, 2, 3), vec![Turn::Implement, Turn::Review, Turn::Fix]);
        mitra::check_eq!(Schedule::step(&s, 3, 3), vec![Turn::Fix]);
    }

    fn model(files: &[(&str, &str)]) -> Model {
        Model { files: files.iter().map(|(p, t)| (p.to_string(), t.as_bytes().to_vec())).collect(), entry: files[0].0.into() }
    }

    // mitra: supports Plan::in_layers
    #[test]
    fn a_layered_build_builds_what_is_used_first() {
        let m = model(&[
            ("m/src/factory.mitra", "subject F {\n    use G from \"tools/git\";\n    use A from \"registry\";\n}"),
            ("m/src/registry.mitra", "subject R {\n    use C from \"tools/coder\";\n    use V from \"vocabulary\";\n}"),
            ("m/src/tools/coder.mitra", "environment C {\n    use Tool from \"registry\";\n    use Result from \"std\";\n}"),
            ("m/src/tools/git.mitra", "environment G {\n    use V from \"vocabulary\";\n}"),
            ("m/src/vocabulary.mitra", "subject record V { .. }"),
            ("m/src/evidence.mitra", "review F::x holds by \"human:a\";"),
            ("m/mitra.toml", ""),
        ]);
        let ls = Plan::layers(&m, true);
        let names: Vec<Vec<&str>> = ls.iter().map(|f| f.0.iter().map(|p| p.rsplit('/').next().unwrap()).collect()).collect();
        assert_eq!(names, vec![vec!["vocabulary.mitra"], vec!["registry.mitra", "coder.mitra", "git.mitra"], vec!["factory.mitra"]]);
        assert_eq!(Plan::layers(&m, false).len(), 1);
        assert_eq!(Plan::whole(&m).0.len(), 5, "the store and the mitra.toml are no part");
        assert_eq!(Plan::focus(&ls, 1, &m), ls[1]);
        assert_eq!(Plan::focus(&ls, 3, &m), Plan::whole(&m));
    }
}
