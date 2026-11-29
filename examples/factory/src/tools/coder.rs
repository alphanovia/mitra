//! The coding harnesses (see coder.mitra): the fake that tests script,
//! and opencode.
//!
//! In the model a harness takes the model and the code and gives them
//! back changed; here it works in the work folder, and the factory reads
//! the model and the code from the folder after the turn: the same result.

use crate::registry::{Tool, Turn};
use crate::tools::run::{run_with, scratch, tail};
use crate::vocabulary::{Brief, CoderKind, Log, Reviews, Spent};
use mitra::Observe;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

// mitra: implements Coder
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub struct Coder {
    pub kind: CoderKind,
}

/// What a harness says of its turn; the files it changed are in the folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worked {
    pub reviews: Reviews,
    pub tokens: i64,
    pub reasoning: Log,
}

/// A harness the factory can call.
pub trait Harness {
    /// One turn in `folder`. An Err is a failure the harness cannot get
    /// past: the run stops.
    fn work(&self, folder: &Path, turn: Turn, b: &Brief, tools: &[Tool]) -> Result<Worked, Log>;
}

/// The harnesses of a factory, by kind.
#[derive(Clone, Default)]
pub struct Harnesses(pub HashMap<CoderKind, Rc<dyn Harness>>);

impl Coder {
    // mitra: implements Coder::work
    /// The turn, and what it cost: tokens as the harness counts them,
    /// seconds as the factory's clock does.
    pub fn work(&self, hs: &Harnesses, folder: &Path, turn: Turn, b: &Brief, tools: &[Tool]) -> Result<(Worked, Spent), Log> {
        let h = hs.0.get(&self.kind).ok_or_else(|| Log::of(format!("no harness for {:?} is set up", self.kind)))?;
        let start = Instant::now();
        let w = h.work(folder, turn, b, tools)?;
        let spent = Spent { tokens: w.tokens, seconds: start.elapsed().as_secs() as i64 };
        Ok((w, spent))
    }
}

/// One scripted turn of the fake: what it does in the folder, and what it
/// says. It also sees the brief and the tools, so tests can check them.
pub type Script = Box<dyn FnMut(&Path, Turn, &Brief, &[Tool]) -> Result<Worked, Log>>;

/// The fake harness: plays the turns a test scripted, in order; once the
/// script is played, a turn changes nothing. Every brief it got is kept.
#[derive(Clone, Default)]
pub struct Fake {
    script: Rc<RefCell<VecDeque<Script>>>,
    briefs: Rc<RefCell<Vec<(Turn, Brief, Vec<Tool>)>>>,
}

impl Fake {
    pub fn new() -> Fake {
        Fake::default()
    }
    pub fn then(&self, s: impl FnMut(&Path, Turn, &Brief, &[Tool]) -> Result<Worked, Log> + 'static) -> &Fake {
        self.script.borrow_mut().push_back(Box::new(s));
        self
    }
    /// Every turn it was asked to do, with its brief and its tools.
    pub fn briefs(&self) -> Vec<(Turn, Brief, Vec<Tool>)> {
        self.briefs.borrow().clone()
    }
}

impl Harness for Fake {
    fn work(&self, folder: &Path, turn: Turn, b: &Brief, tools: &[Tool]) -> Result<Worked, Log> {
        self.briefs.borrow_mut().push((turn, b.clone(), tools.to_vec()));
        let next = self.script.borrow_mut().pop_front();
        match next {
            Some(mut s) => s(folder, turn, b, tools),
            None => Ok(Worked::default()),
        }
    }
}

/// opencode, run once per turn: `opencode run <brief>` in the folder. The
/// agent's tools are written to a config of the turn's own (opencode reads
/// the file `OPENCODE_CONFIG` names); the model, keys and the rest are
/// opencode's own settings, not the factory's (answer 9).
///
/// NOT RUN YET: opencode is not installed where this was built. Tokens
/// are not read from its output yet: they count 0.
pub struct OpenCode {
    pub program: String,
}

impl OpenCode {
    /// The config of a turn: opencode's tool switches, from the agent's tools.
    pub fn config(tools: &[Tool]) -> String {
        let has = |t: Tool| tools.contains(&t);
        format!(
            "{{\"$schema\": \"https://opencode.ai/config.json\", \"tools\": {{\"write\": {e}, \"edit\": {e}, \"patch\": {e}, \"bash\": {s}, \"webfetch\": {w}}}}}",
            e = has(Tool::Edit),
            s = has(Tool::Shell) || has(Tool::Mitra),
            w = has(Tool::Web)
        )
    }
}

impl Harness for OpenCode {
    fn work(&self, folder: &Path, turn: Turn, b: &Brief, tools: &[Tool]) -> Result<Worked, Log> {
        let config = scratch("opencode.json");
        std::fs::write(&config, OpenCode::config(tools)).map_err(|e| Log::of(format!("cannot write opencode's config: {e}")))?;
        let ran = run_with(folder, &self.program, &["run", &b.0], &[("OPENCODE_CONFIG", config.to_str().unwrap_or_default())]);
        if !ran.ok {
            return Err(Log::of(format!("opencode failed: {}", tail(&ran.err, 20))));
        }
        let said = ran.out.trim().to_string();
        Ok(Worked {
            reviews: if turn == Turn::Review { Reviews(said.clone()) } else { Reviews::default() },
            tokens: 0,
            reasoning: Log::of(said),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // mitra: supports Coder::tools_given
    #[test]
    fn opencode_gets_only_the_agents_tools() {
        let c = OpenCode::config(&[Tool::Mitra]);
        assert!(c.contains("\"edit\": false") && c.contains("\"bash\": true") && c.contains("\"webfetch\": false"));
        let c = OpenCode::config(&[Tool::Edit, Tool::Web]);
        assert!(c.contains("\"edit\": true") && c.contains("\"bash\": false") && c.contains("\"webfetch\": true"));
    }
}
