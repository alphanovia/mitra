//! The tasks of `mitra generate --out DIR`: what an agent writes, and
//! how Mitra checks what came back (the user's shape, 2026-12-19).
//!
//! Mitra holds no model of language. Each function to generate is a task
//! for an agent of the harness `mitra generate` runs in. The work is in
//! a folder of its own, `ROOT/.mitra/generate/` (the user's layout,
//! 2026-12-19), like Cargo's `target/`: never committed, deleted at no
//! loss. It holds the run's state, the model as the run read it
//! (`model/`), a task per function (`tasks/ID.md`: the model's text of
//! the function, its facts, its claims) and a crate (`crate/`) where the
//! agent writes the code, `crate/src/generated/ID.rs`, whose signature
//! Mitra wrote. Then the same command with `--continue`: Mitra builds
//! that crate and runs each function's facts as tests. What passes is
//! accepted: copied to the crate written, `DIR/src/generated/ID.rs`, and
//! locked in `DIR/generate.lock` by the hash of its model, both
//! committed. What fails is a task again, its errors in it.
//!
//! Incremental, as Cargo and rustc are: a function whose model did not
//! change keeps its code unchecked. One whose model changed has its code
//! checked again first, and is a task only when that fails.
//!
//! The state is on disk, nothing waits: an agent that stops halfway
//! loses nothing, and tasks are written apart, so several agents can
//! take them at once. Exit codes: 0 every function is written and
//! accepted, 3 tasks are left (`tasks/status.json` lists them), 1 the
//! model or the crate refuses, 2 a wrong command line.

use mitra_lang::emit::Task;
use std::collections::BTreeMap;
use std::path::Path;

/// What a run made of the tasks.
pub struct Done {
    pub locked: usize,
    pub pending: usize,
    pub failed: usize,
    /// The crate's own code does not build (G006): its errors.
    pub broken: Option<String>,
    /// One line per task, for the command's output.
    pub lines: Vec<String>,
}

/// A function accepted, as `DIR/generate.lock` keeps it: the hash of
/// its model and of its code.
#[derive(Clone, Debug, Default)]
struct Accepted {
    path: String,
    slice: u64,
    code: u64,
    /// `rust` or `mitra`: the form of the code accepted.
    form: String,
}

/// A task as the work folder keeps it.
#[derive(Clone, Debug, Default)]
struct Kept {
    slice: u64,
    state: String,
    attempts: u32,
}

/// What the model says of one function: where it is, its text.
pub struct Slice {
    pub at: String,
    pub text: String,
    /// Its claims, and what the prove stage made of each.
    pub claims: Vec<String>,
    /// Its signature in Mitra, as the model writes it.
    pub signature: String,
    /// Whether its task asks a body in Mitra first (else Rust), and why.
    pub mitra_first: bool,
    pub reason: String,
}

const MARK: &str = "todo!(\"mitra generate:";

/// FNV-1a, 64 bits: the same on every machine and every Rust.
pub fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

fn lines_of(path: &Path) -> Vec<Vec<String>> {
    let Ok(text) = std::fs::read_to_string(path) else { return vec![] };
    text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).map(|l| l.split_whitespace().map(str::to_string).collect()).collect()
}

fn read_lock(dir: &Path) -> BTreeMap<String, Accepted> {
    lines_of(&dir.join("generate.lock"))
        .into_iter()
        .filter_map(|f| {
            let [id, path, slice, code, form] = &f[..] else { return None };
            let (slice, code) = (u64::from_str_radix(slice, 16).ok()?, u64::from_str_radix(code, 16).ok()?);
            Some((id.clone(), Accepted { path: path.clone(), slice, code, form: form.clone() }))
        })
        .collect()
}

/// The work folder's state: the crate it writes, then each task.
fn read_state(work: &Path) -> (Option<String>, BTreeMap<String, Kept>) {
    let mut out = None;
    let mut kept = BTreeMap::new();
    for f in lines_of(&work.join("state")) {
        match &f[..] {
            [key, dir] if key == "out" => out = Some(dir.clone()),
            [id, _path, slice, state, attempts] => {
                let (Ok(slice), Ok(attempts)) = (u64::from_str_radix(slice, 16), attempts.parse()) else { continue };
                kept.insert(id.clone(), Kept { slice, state: state.clone(), attempts });
            }
            _ => {}
        }
    }
    (out, kept)
}

/// Whether the work folder holds a run of `generate --out DIR` to
/// continue.
pub fn started(work: &Path, dir: &Path) -> bool {
    read_state(work).0.is_some_and(|out| out == shown(dir))
}

fn shown(dir: &Path) -> String {
    std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()).display().to_string()
}

fn stub(t: &Task, slice: Option<&Slice>) -> String {
    let asked = match slice {
        Some(s) if s.mitra_first => {
            format!("// This task asks a body in Mitra first ({}): to answer in Rust\n// instead, say why on a line `// why: …` here.\n", s.reason)
        }
        _ => String::new(),
    };
    format!(
        "// `{path}` of the model, to generate: write its body. What it must do is in\n\
         // .mitra/generate/tasks/{id}.md. Keep the signature as it is: the library calls it so.\n\
         // Everything of the crate is in scope (src/lib.rs, written by Mitra).\n\
         {asked}\
         #[allow(unused_imports)]\n\
         use crate::*;\n\
         #[allow(unused_imports)]\n\
         use mitra_std::*;\n\n\
         {sig} {{\n    {MARK} `{path}` is to be generated\")\n}}\n",
        path = t.path,
        id = t.id,
        sig = t.signature,
    )
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("cannot write {}: {e}", parent.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// The tasks of the crate written in `dir`, the work in `work`: each
/// function accepted, checked, or a task. `tasks` are the functions left
/// in Rust; `bodies` what came of the bodies written in Mitra (checked
/// in the model before); `again` the command line that continues.
pub fn run(
    dir: &Path,
    work: &Path,
    tasks: &[Task],
    slices: &BTreeMap<String, Slice>,
    bodies: &BTreeMap<String, crate::bodies::Outcome>,
    again: &str,
) -> Result<Done, String> {
    let mut lock = read_lock(dir);
    let mods: String = tasks.iter().map(|t| format!("pub mod {};\n", t.id)).collect();
    let mods = format!("// Written by `mitra generate`: the functions to generate, a file each.\n{mods}");
    write(&dir.join("src/generated/mod.rs"), &mods)?;
    // The bodies in Mitra accepted: kept in the crate written, locked.
    let mut done = Done { locked: 0, pending: 0, failed: 0, broken: None, lines: vec![] };
    let mut status = vec![];
    for (id, outcome) in bodies {
        let crate::bodies::Outcome::Accepted { text } = outcome else { continue };
        let Some((path, slice)) = slices.iter().find(|(p, _)| mitra_lang::emit::task_id(p) == *id) else { continue };
        let code: Vec<&str> = text.lines().skip_while(|l| l.trim_start().starts_with("//")).collect();
        let kept = format!(
            "// `{path}`: its body, generated, checked in the model and accepted by\n// `mitra generate`. To take it into your model, write this body in the function.\n{}\n",
            code.join("\n").trim_end()
        );
        write(&dir.join(format!("model/{id}.mitra")), &kept)?;
        let _ = std::fs::remove_file(work.join(format!("tasks/{id}.md")));
        lock.insert(id.clone(), Accepted { path: path.clone(), slice: hash(&slice.text), code: hash(text), form: "mitra".to_string() });
        done.locked += 1;
        done.lines.push(format!("locked  {path}: its body in Mitra holds every check of the model, compiled"));
        status.push(format!(
            "    {{\"function\": {}, \"id\": {}, \"state\": \"locked\", \"form\": \"mitra\", \"attempts\": 0, \"file\": {}, \"task\": null, \"errors\": 0}}",
            json(path),
            json(id),
            json(&work.join(format!("bodies/{id}.mitra")).display().to_string())
        ));
    }
    if tasks.is_empty() {
        write(&dir.join("generate.lock"), &lock_text(&lock))?;
        if !bodies.is_empty() {
            write(
                &work.join("tasks/status.json"),
                &format!("{{\n  \"state\": \"done\",\n  \"continue\": {},\n  \"tasks\": [\n{}\n  ]\n}}\n", json(again), status.join(",\n")),
            )?;
        }
        return Ok(done);
    }
    let krate = work.join("crate");
    write(&krate.join("src/generated/mod.rs"), &mods)?;
    write(&work.parent().unwrap_or(work).join(".gitignore"), "# Mitra's work folder (`mitra generate`): never committed.\n*\n")?;
    let (out, mut state) = read_state(work);
    if out.is_some_and(|o| o != shown(dir)) {
        // A run for another crate: its tasks are not these.
        state.clear();
    }
    let slice_hash = |t: &Task| hash(&format!("{}\n{}", slices.get(&t.path).map_or("", |s| s.text.as_str()), t.signature));
    // Each function, before the check: accepted and unchanged, to write
    // (its file holds the `todo!`), or to check.
    let mut to_check = vec![];
    let mut stale = vec![];
    for t in tasks {
        let h = slice_hash(t);
        let kept = state.entry(t.id.clone()).or_default();
        if kept.slice != 0 && kept.slice != h {
            stale.push(t.id.clone());
        }
        kept.slice = h;
        let accepted_file = dir.join(format!("src/generated/{}.rs", t.id));
        let accepted_text = std::fs::read_to_string(&accepted_file).ok();
        let accepted = lock.get(&t.id).filter(|a| a.form == "rust" && accepted_text.as_ref().is_some_and(|x| hash(x) == a.code)).cloned();
        if accepted.is_none() {
            // The crate written builds: its file holds the `todo!` until
            // code is accepted.
            write(&accepted_file, &stub(t, slices.get(&t.path)))?;
        }
        // The body in Mitra the agent may write instead.
        let mitra = work.join(format!("bodies/{}.mitra", t.id));
        if let (false, Some(sl)) = (mitra.exists(), slices.get(&t.path)) {
            write(&mitra, &crate::bodies::stub(&t.path, &t.id, &sl.signature, sl.mitra_first, &sl.reason))?;
        }
        let file = krate.join(format!("src/generated/{}.rs", t.id));
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(_) => {
                let text = match &accepted {
                    Some(_) => accepted_text.clone().unwrap_or_default(),
                    None => stub(t, slices.get(&t.path)),
                };
                write(&file, &text)?;
                text
            }
        };
        match &accepted {
            // A body in Mitra is the answer: the Rust is not read.
            _ if bodies.contains_key(&t.id) => {}
            Some(a) if a.slice == h && a.code == hash(&text) => kept.state = "locked".to_string(),
            _ if text.contains(MARK) => kept.state = "pending".to_string(),
            _ => to_check.push(t),
        }
    }
    // The check: the crate builds, each file keeps its signature, then
    // each function's facts pass.
    let mut errors: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut broken = None;
    for t in &to_check {
        let text = std::fs::read_to_string(krate.join(format!("src/generated/{}.rs", t.id))).unwrap_or_default();
        let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        if !one_line(&text).contains(&one_line(&t.signature)) {
            errors.entry(t.id.clone()).or_default().push(format!("the signature is not the one Mitra wrote; keep it as it is:\n    {}", t.signature));
        }
        if text.contains("todo!(") || text.contains("unimplemented!(") {
            errors.entry(t.id.clone()).or_default().push("a `todo!` or `unimplemented!` is left in its code".to_string());
        }
        if slices.get(&t.path).is_some_and(|s| s.mitra_first) && crate::bodies::why(&text).is_none() {
            errors
                .entry(t.id.clone())
                .or_default()
                .push("this task asks a body in Mitra first: say why it is in Rust on a line `// why: …` of the file".to_string());
        }
    }
    let built = cargo(&krate, &["build", "--lib", "--color", "never"])?;
    let builds = built.0;
    if !builds {
        let mut elsewhere = vec![];
        for block in diagnostics(&built.1) {
            match to_check.iter().find(|t| block.contains(&format!("src/generated/{}.rs:", t.id))) {
                Some(t) => errors.entry(t.id.clone()).or_default().push(block),
                None => elsewhere.push(block),
            }
        }
        // An error outside the files to check, when none of them has
        // one, is the crate's own: Mitra's fault.
        let mine = to_check.iter().any(|t| errors.contains_key(&t.id));
        if !elsewhere.is_empty() && !mine {
            broken = Some(elsewhere.join("\n\n"));
        } else if !elsewhere.is_empty() {
            for t in &to_check {
                errors.entry(t.id.clone()).or_default().extend(elsewhere.iter().cloned());
            }
        }
    }
    let facts: Vec<&&Task> = to_check.iter().filter(|t| !errors.contains_key(&t.id) && !t.facts.is_empty()).collect();
    if builds && !facts.is_empty() {
        let tested = cargo(&krate, &["test", "--lib", "--color", "never", "--no-fail-fast", "mitra_facts::"])?;
        let failed = failures(&tested.1, "mitra_facts");
        // A test of no task's function failed, or the tests did not run:
        // the crate's own fault.
        let anyone = |name: &str| tasks.iter().any(|t| t.facts.iter().any(|(n, _, _)| n == name));
        if !tested.0 && (failed.is_empty() || failed.iter().any(|(n, _)| !anyone(n))) {
            broken = Some(tested.1.clone());
        }
        for (name, why) in failed {
            let Some(t) = facts.iter().find(|t| t.facts.iter().any(|(n, _, _)| *n == name)) else { continue };
            let shown = t.facts.iter().find(|(n, _, _)| *n == name).map(|(_, _, s)| s.clone()).unwrap_or_default();
            let said = match shown.starts_with("claim ") {
                true => format!("{shown} does not hold:\n{why}"),
                false => format!("fact {shown} does not hold (left: what the code gives; right: what the model says):\n{why}"),
            };
            errors.entry(t.id.clone()).or_default().push(said);
        }
    }
    let mut unchecked: Vec<String> = vec![];
    for t in &to_check {
        let kept = state.get_mut(&t.id).unwrap();
        let text = std::fs::read_to_string(krate.join(format!("src/generated/{}.rs", t.id))).unwrap_or_default();
        if errors.contains_key(&t.id) {
            kept.state = "failed".to_string();
            kept.attempts += 1;
        } else if broken.is_some() || !builds {
            // Not checked: the crate did not build for another's code.
            kept.state = "pending".to_string();
            unchecked.push(t.id.clone());
        } else {
            // Accepted: into the crate written, and its lock.
            kept.state = "locked".to_string();
            write(&dir.join(format!("src/generated/{}.rs", t.id)), &text)?;
            lock.insert(t.id.clone(), Accepted { path: t.path.clone(), slice: kept.slice, code: hash(&text), form: "rust".to_string() });
        }
    }
    // A body in Mitra that failed: its task again, with what failed.
    for (id, outcome) in bodies {
        let crate::bodies::Outcome::Failed { errors: said } = outcome else { continue };
        let Some(kept) = state.get_mut(id) else { continue };
        kept.state = "failed".to_string();
        kept.attempts += 1;
        errors.entry(id.clone()).or_default().extend(said.iter().cloned());
    }
    // What is written for the agent: a task per function not accepted,
    // the status of all, and how to go on.
    done.broken = broken;
    let _ = std::fs::create_dir_all(work.join("tasks"));
    for t in tasks {
        let kept = &state[&t.id];
        let task_file = work.join(format!("tasks/{}.md", t.id));
        let code_file = krate.join(format!("src/generated/{}.rs", t.id));
        match kept.state.as_str() {
            "locked" => {
                done.locked += 1;
                let _ = std::fs::remove_file(&task_file);
                let claims = t.facts.iter().filter(|(_, _, shown)| shown.starts_with("claim ")).count();
                done.lines.push(match claims {
                    0 => format!("locked  {}: its code builds and keeps its {} facts", t.path, t.facts.len()),
                    _ => format!("locked  {}: its code builds and keeps its {} facts and {claims} claims", t.path, t.facts.len() - claims),
                });
            }
            state => {
                let failed = state == "failed";
                match failed {
                    true => done.failed += 1,
                    false => done.pending += 1,
                }
                let errs = errors.get(&t.id).cloned().unwrap_or_default();
                let waits = unchecked.contains(&t.id);
                let was = stale.contains(&t.id);
                let mitra_file = work.join(format!("bodies/{}.mitra", t.id));
                write(&task_file, &task_text(t, &code_file, &mitra_file, slices.get(&t.path), &errs, kept.attempts, waits, was, again))?;
                done.lines.push(match (failed, waits) {
                    (true, _) => format!("task    {}: failed its check ({} errors, attempt {}), {}", t.path, errs.len(), kept.attempts, task_file.display()),
                    (false, true) => format!("task    {}: written, not checked yet (the crate did not build for other code), {}", t.path, task_file.display()),
                    (false, false) => format!("task    {}: to write, {}", t.path, task_file.display()),
                });
            }
        }
        status.push(format!(
            "    {{\"function\": {}, \"id\": {}, \"state\": {}, \"asks\": {}, \"attempts\": {}, \"file\": {}, \"mitra_file\": {}, \"task\": {}, \"errors\": {}}}",
            json(&t.path),
            json(&t.id),
            json(&kept.state),
            json(if slices.get(&t.path).is_some_and(|s| s.mitra_first) { "mitra" } else { "rust" }),
            kept.attempts,
            json(&code_file.display().to_string()),
            json(&work.join(format!("bodies/{}.mitra", t.id)).display().to_string()),
            match kept.state.as_str() {
                "locked" => "null".to_string(),
                _ => json(&task_file.display().to_string()),
            },
            errors.get(&t.id).map_or(0, |e| e.len())
        ));
    }
    let overall = match (done.broken.is_some(), done.pending + done.failed) {
        (true, _) => "refused",
        (false, 0) => "done",
        _ => "pending",
    };
    write(
        &work.join("tasks/status.json"),
        &format!("{{\n  \"state\": {},\n  \"continue\": {},\n  \"tasks\": [\n{}\n  ]\n}}\n", json(overall), json(again), status.join(",\n")),
    )?;
    write(&work.join("tasks/README.md"), &readme(again))?;
    let mut state_text =
        format!("# Written by `mitra generate`: the crate written, then each task: the hash of its model, its state, attempts.\nout {}\n", shown(dir));
    for t in tasks {
        let k = &state[&t.id];
        state_text.push_str(&format!("{} {} {:016x} {} {}\n", t.id, t.path, k.slice, k.state, k.attempts));
    }
    write(&work.join("state"), &state_text)?;
    write(&dir.join("generate.lock"), &lock_text(&lock))?;
    Ok(done)
}

/// `DIR/generate.lock`, committed beside the code: each function
/// accepted, the hash of its model and of its code.
fn lock_text(lock: &BTreeMap<String, Accepted>) -> String {
    let mut text =
        String::from("# Written by `mitra generate`: each function whose code was checked and accepted, the hash of its model and of its code, its form.\n");
    for (id, a) in lock {
        text.push_str(&format!("{id} {} {:016x} {:016x} {}\n", a.path, a.slice, a.code, a.form));
    }
    text
}

fn json(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn cargo(dir: &Path, args: &[&str]) -> Result<(bool, String), String> {
    let out = std::process::Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string()))
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| format!("cannot run cargo in {}: {e}", dir.display()))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
    Ok((out.status.success(), text))
}

/// Cargo's errors, a block each (warnings left out).
fn diagnostics(text: &str) -> Vec<String> {
    let mut blocks = vec![];
    let mut current: Option<String> = None;
    for line in text.lines() {
        let starts =
            line.starts_with("error") || line.starts_with("warning") || line.trim_start().starts_with("Compiling") || line.trim_start().starts_with("Finished");
        if starts {
            if let Some(b) = current.take() {
                blocks.push(b);
            }
            if line.starts_with("error") && !line.starts_with("error: could not compile") && !line.starts_with("error: aborting") {
                current = Some(line.to_string());
            }
            continue;
        }
        if let Some(b) = current.as_mut() {
            b.push('\n');
            b.push_str(line);
        }
    }
    if let Some(b) = current {
        blocks.push(b);
    }
    blocks.into_iter().map(|b| b.trim_end().to_string()).collect()
}

/// The facts' tests that failed: each test's name and what it said.
pub fn failures(text: &str, module: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let Some(name) = line.strip_prefix(&format!("---- {module}::")).and_then(|l| l.strip_suffix(" stdout ----")) else { continue };
        let mut said = vec![];
        while let Some(next) = lines.peek() {
            if next.starts_with("---- ") || next.starts_with("failures:") || next.is_empty() && said.len() > 3 {
                break;
            }
            said.push(lines.next().unwrap_or_default().to_string());
        }
        let said: Vec<String> = said.into_iter().filter(|l| !l.starts_with("note: run with")).collect();
        out.push((name.to_string(), said.join("\n").trim().to_string()));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn task_text(
    t: &Task,
    code_file: &Path,
    mitra_file: &Path,
    slice: Option<&Slice>,
    errors: &[String],
    attempts: u32,
    waits: bool,
    stale: bool,
    again: &str,
) -> String {
    let mut s = format!("# Write `{}`\n\n", t.path);
    let in_mitra = format!(
        "a body in Mitra, in `{}`: write it in place of `_`, keep the signature (the model's facts and claims are kept as they are). Mitra checks it in the model, then compiles it",
        mitra_file.display()
    );
    let in_rust = format!(
        "Rust, in `{}`: keep its signature as it is; use the crate's types (`src/lib.rs` beside it, written by Mitra: read it, do not change it) and Rust's standard library",
        code_file.display()
    );
    let (first, other) = match slice.is_some_and(|s| s.mitra_first) {
        true => (in_mitra, in_rust),
        false => (in_rust, in_mitra),
    };
    s.push_str(&format!(
        "Write the body of `{}` as {first}.\n\nThis task asks that form first because {}. You may answer in the other form instead, saying why on a line `// why: …` of its file: {other}. A body in Mitra, once written, is the answer: the Rust file is not read while it holds one.\n\nChange no other file. When it is written, run:\n\n    {again}\n\n",
        t.path,
        slice.map_or("it is what the model leaves", |s| s.reason.as_str())
    ));
    if stale {
        s.push_str("The model of this function changed since its last task: this task is the new one. Code already written is checked against it.\n\n");
    }
    if !t.why.is_empty() {
        s.push_str(&format!("Its part is tied to code of yours, but {}: it is generated here.\n\n", t.why));
    }
    s.push_str(&format!("## The signature\n\n```rust\n{}\n```\n\n", t.signature));
    if let Some(sl) = slice {
        s.push_str(&format!("In Mitra:\n\n```mitra\n{}\n```\n\n", sl.signature));
    }
    if let Some(sl) = slice {
        s.push_str(&format!("## What the model says (`{}`)\n\n```mitra\n{}\n```\n\n", sl.at, sl.text.trim_end()));
        if !sl.claims.is_empty() {
            s.push_str("## Its claims\n\nWhat its code must keep for every input, beyond the facts:\n\n");
            for c in &sl.claims {
                s.push_str(&format!("- {c}\n"));
            }
            s.push('\n');
        }
    }
    s.push_str("## How it is checked\n\nA body in Mitra: every check `mitra generate` runs on the model (its facts, its claims, proved where Mitra can; what calls it), then the Rust it compiles to must build.\n\nRust: the crate must build, and each of these facts is run as a test of the code:\n\n");
    for (name, _, shown) in &t.facts {
        s.push_str(&format!("- `{shown}` (`mitra_facts::{name}`)\n"));
    }
    if t.facts.is_empty() {
        s.push_str("- none: the model states no fact that is written as a test yet\n");
    }
    for u in &t.untested {
        s.push_str(&format!("- not run yet: `{u}`\n"));
    }
    s.push('\n');
    if waits {
        s.push_str("## Not checked yet\n\nIts code is written, but the crate did not build for code of other functions: it is checked on the next run.\n\n");
    }
    if !errors.is_empty() {
        s.push_str(&format!("## What failed (attempt {attempts})\n\nThe code written last did not pass. Fix it:\n\n"));
        for e in errors {
            s.push_str(&format!("```\n{}\n```\n\n", e.trim_end()));
        }
    }
    s
}

fn readme(again: &str) -> String {
    format!(
        "# Functions to generate\n\n\
         `mitra generate` writes a crate from the model. Each function the model leaves to generate is a task here, `ID.md`, and a file to write in the work crate, `../crate/src/generated/ID.rs`. `status.json` lists them all and their state (`pending`, `failed`, `locked`).\n\n\
         1. Write the code each task asks, in its file. The tasks are apart: several can be written at once.\n\
         2. Run `{again}`. Mitra builds the work crate and runs each function's facts on it. What passes is accepted: copied into the crate written, and locked. What fails is a task again, with its errors.\n\
         3. Repeat while it exits with 3. It exits with 0 when every function is accepted, with 1 when the model or the crate refuses.\n\n\
         Change the model, never `src/lib.rs` or the programs: Mitra writes them again each run. This folder, `.mitra/generate/`, is Mitra's work: it is never committed, and deleting it loses nothing accepted.\n"
    )
}
