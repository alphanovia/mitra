//! The machine the factory runs on (see machine.mitra).
//!
//! It checks that what the capabilities, tools and harnesses need is there,
//! and says what is missing. It installs nothing: the container is made with
//! them (git, cargo, mitra, the harnesses).

use crate::registry::Tool;
use crate::tools::run::run;
use crate::vocabulary::{Capability, Folder, Log};

pub struct Machine;

impl Machine {
    // mitra: implements Machine::setup
    pub fn setup(f: &Folder, cs: &[Capability], ts: &[Tool], mitra: &str, harnesses: &[String]) -> Result<Folder, Log> {
        let mut need: Vec<(String, Vec<&str>)> = vec![("git".into(), vec!["--version"])];
        if cs.contains(&Capability::RustUnit) {
            need.push(("cargo".into(), vec!["--version"]));
        }
        // The factory's own explain needs `mitra` whatever the tools; an
        // agent's Mitra tool is the same program, its Shell the harness's,
        // its Edit and Web the harness's own: no tool needs more.
        let _: &[Tool] = ts;
        need.push((mitra.to_string(), vec!["--help"]));
        for h in harnesses {
            need.push((h.clone(), vec!["--version"]));
        }
        let missing: Vec<String> = need
            .iter()
            .filter(|(p, args)| {
                let r = run(&f.0, p, args);
                // `mitra --help` says it is no command but runs: started is enough.
                !r.ok && r.err.starts_with("cannot run")
            })
            .map(|(p, _)| p.clone())
            .collect();
        if missing.is_empty() {
            Ok(f.clone())
        } else {
            Err(Log::of(format!("missing on this machine: {}", missing.join(", "))))
        }
    }
}
