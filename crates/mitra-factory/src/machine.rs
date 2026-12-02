//! The machine (see world.mitra): what the sessions need is there before
//! the first one. It installs nothing.

use crate::coder::{Coder, Harness};
use crate::run::{run, scratch, tail};
use crate::vocabulary::{Brief, Folder, Log};

// mitra: implements Machine
pub struct Machine;

/// What a harness is asked to run, and must answer with.
const ECHO: &str = "mitra-factory-probe-ok";

impl Machine {
    // mitra: implements Machine::probe
    /// git and `mitra` start, cargo builds and tests a crate of one test,
    /// and each harness runs a shell command in a folder of its own (a
    /// script calls no model: it has nothing to probe). Each harness runs
    /// as in a session, with nothing of the user's own (see `coder`).
    /// Then the machine is kept awake until the run ends.
    pub fn probe(f: &Folder, cs: &[Coder], mitra: &str) -> Result<Folder, Log> {
        let dir = scratch("probe");
        let mut missing = vec![];
        let started = |p: &str, args: &[&str]| !run(std::env::temp_dir().as_path(), p, args).err.starts_with("cannot run");
        if !started("git", &["--version"]) {
            missing.push("git".to_string());
        }
        if !started(mitra, &[]) {
            missing.push(format!("mitra ({mitra})"));
        }
        let krate = dir.join("crate");
        let made = std::fs::create_dir_all(krate.join("src")).is_ok()
            && std::fs::write(krate.join("Cargo.toml"), "[package]\nname = \"probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n").is_ok()
            && std::fs::write(krate.join("src/lib.rs"), "#[test]\nfn one() {}\n").is_ok();
        let r = run(&krate, "cargo", &["test", "--quiet"]);
        if !made || !r.ok {
            missing.push(format!("cargo test ({})", tail(&r.err, 5)));
        }
        for c in cs {
            if matches!(c.harness, Harness::Script(_)) {
                continue;
            }
            let b = Brief(format!("Run the shell command `echo {ECHO}` and answer with its output alone."));
            match c.say(&dir, &b) {
                Ok(s) if s.text.contains(ECHO) => {}
                Ok(s) => missing.push(format!("{}'s shell (it said: {})", c.name(), tail(&s.text, 3))),
                Err(l) => missing.push(format!("{} ({})", c.name(), l.text())),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        if missing.is_empty() {
            awake();
            Ok(f.clone())
        } else {
            Err(Log::of(format!("not ready on this machine: {}", missing.join("; "))))
        }
    }
}

/// The machine kept from sleeping until the factory exits: on macOS,
/// `caffeinate` waits on the factory's process and ends with it. A
/// machine asleep fails the session it was running (seen on the first
/// DRAFT 9 build: "Your computer went to sleep mid-response").
fn awake() {
    if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("caffeinate")
            .args(["-i", "-w", &std::process::id().to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}
