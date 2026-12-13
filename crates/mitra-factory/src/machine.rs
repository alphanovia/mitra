//! The machine (see world.mitra): what the sessions need is there before
//! the first one. It installs nothing.

use crate::run::{run, scratch, tail};
use crate::vocabulary::{Brief, Folder, Log};
use crate::world::Coder;

/// The machine the factory runs on: the `mitra` program and the build's
/// static checks it needs (settings).
pub struct Host {
    pub mitra: String,
    pub checks: Vec<String>,
}

/// What a harness is asked to write, in a file of that name.
const PROBE: &str = "probe.txt";

impl crate::world::Machine for Host {
    /// git and `mitra` start; cargo builds and tests a crate of one test,
    /// and every static check passes on it; each harness that runs a
    /// model writes a file with a shell command, in a folder of its own,
    /// as in a session (with nothing of the user's own, see coder.rs):
    /// an answer alone could be typed without running anything. Then the
    /// machine is kept awake until the run ends.
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log> {
        let dir = scratch("probe");
        let mut missing = vec![];
        let started = |p: &str, args: &[&str]| !run(std::env::temp_dir().as_path(), p, args).err.starts_with("cannot run");
        if !started("git", &["--version"]) {
            missing.push("git".to_string());
        }
        if !started(&self.mitra, &[]) {
            missing.push(format!("mitra ({})", self.mitra));
        }
        let krate = dir.join("crate");
        let made = std::fs::create_dir_all(krate.join("src")).is_ok()
            && std::fs::write(krate.join("Cargo.toml"), "[package]\nname = \"probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n").is_ok()
            && std::fs::write(krate.join("src/lib.rs"), "#[test]\nfn one() {}\n").is_ok();
        let r = run(&krate, "cargo", &["test", "--quiet"]);
        if !made || !r.ok {
            missing.push(format!("cargo test ({})", tail(&r.err, 5)));
        }
        for c in &self.checks {
            let r = run(&krate, "sh", &["-c", &format!("{c} 2>&1")]);
            if !r.ok {
                missing.push(format!("the check `{c}` ({})", tail(&r.out, 5)));
            }
        }
        let b = Brief(format!("This checks that your shell works. Run this shell command in the folder you are in: `echo ok > {PROBE}`. Then answer with one line: `SUMMARY: probed`."));
        for (i, c) in cs.iter().enumerate().filter(|(_, c)| c.calls_a_model()) {
            let own = Folder { path: dir.join(format!("harness{i}")), ..f.clone() };
            let _ = std::fs::create_dir_all(&own.path);
            match c.work(&b, &own, "") {
                Ok(_) if std::fs::read_to_string(own.path.join(PROBE)).unwrap_or_default().trim() == "ok" => {}
                Ok(s) => missing.push(format!("{}'s shell: no {PROBE} written (it said: {})", c.name(), tail(&s.summary.text(), 3))),
                Err(e) => missing.push(format!("{} ({})", c.name(), e.said.text())),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        if missing.is_empty() {
            if let Err(e) = awake() {
                missing.push(format!("nothing keeps the machine awake: {e}"));
            }
        }
        if missing.is_empty() {
            Ok(f.clone())
        } else {
            Err(Log::of(format!("not ready on this machine: {}", missing.join("; "))))
        }
    }
}

/// The machine kept from sleeping until the factory exits: on macOS,
/// `caffeinate` waits on the factory's process; on Linux,
/// `systemd-inhibit` holds a lock while `tail --pid` waits on it. A
/// machine asleep fails the session it was running (seen on the first
/// DRAFT 9 build: "Your computer went to sleep mid-response"), so a
/// keep-awake that does not start is a machine not ready. A Linux
/// machine with no systemd (a container: no /run/systemd/system) has
/// nothing that would put it to sleep: nothing to keep awake, and it is
/// said on the error output. Elsewhere, nothing is known to sleep.
fn awake() -> Result<(), String> {
    let pid = std::process::id().to_string();
    let (program, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("caffeinate", vec!["-i", "-w", &pid])
    } else if cfg!(target_os = "linux") {
        if !std::path::Path::new("/run/systemd/system").exists() {
            eprintln!("mitra-factory: no systemd on this machine (no /run/systemd/system): nothing puts it to sleep, so nothing keeps it awake");
            return Ok(());
        }
        ("systemd-inhibit", vec!["--what=sleep:idle", "--why=mitra-factory run", "tail", "-f", "/dev/null", "--pid", &pid])
    } else {
        return Ok(());
    };
    let mut child = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run `{program}`: {e}"))?;
    // A keep-awake that fails, fails at once (no bus, no right to
    // inhibit): one that still runs after a moment holds.
    std::thread::sleep(std::time::Duration::from_millis(300));
    match child.try_wait() {
        Ok(None) => Ok(()),
        Ok(Some(status)) => {
            let mut err = String::new();
            if let Some(mut e) = child.stderr.take() {
                use std::io::Read;
                let _ = e.read_to_string(&mut err);
            }
            Err(format!("`{program}` stopped ({status}): {}", err.trim()))
        }
        Err(e) => Err(format!("`{program}`: {e}")),
    }
}
