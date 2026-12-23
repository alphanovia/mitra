//! `mitra NAME …` for a NAME that is no command of Mitra runs the program
//! `mitra-NAME` with what follows, as Cargo runs `cargo-NAME` (the user's
//! D, 2026-12-23): beside this program first, then on `PATH`. The plugin
//! is given this program's path in `MITRA`, and calls it back. It depends
//! on Mitra, and nothing of Mitra depends on it.

use std::path::PathBuf;
use std::process::{Command, ExitCode};

/// Whether `name` could be a plugin's: no command, no option.
pub fn named(name: &str) -> bool {
    let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !name.starts_with('-');
    plain && name != "diff" && name != "help" && !crate::COMMANDS.contains(&name) && program(name).is_some()
}

/// The program `mitra-NAME`.
fn program(name: &str) -> Option<PathBuf> {
    let file = format!("mitra-{name}{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from));
    let path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    beside.into_iter().chain(path).map(|d| d.join(&file)).find(|p| p.is_file())
}

/// Runs the plugin; its exit code is this one's.
pub fn run(name: &str, args: &[String]) -> ExitCode {
    let Some(program) = program(name) else {
        eprintln!("`{name}` is no command, and there is no program `mitra-{name}`");
        return ExitCode::from(2);
    };
    let mut command = Command::new(&program);
    command.args(args);
    if let Ok(mitra) = std::env::current_exe() {
        command.env("MITRA", mitra);
    }
    match command.status() {
        // Stopped by a signal, it has no code.
        Ok(status) => ExitCode::from(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(101)),
        Err(e) => {
            eprintln!("cannot run {}: {e}", program.display());
            ExitCode::from(2)
        }
    }
}
