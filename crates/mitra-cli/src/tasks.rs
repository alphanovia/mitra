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
//! Incremental, as Cargo and rustc are: one whose model changed has its
//! code checked again first, and is a task only when that fails. A fault
//! holds back only its function: the check builds a copy of the crate
//! (`check/`) where a file that does not build is its stub.
//!
//! The state is on disk, nothing waits: an agent that stops halfway
//! loses nothing, and tasks are written apart, so several agents can
//! take them at once. Exit codes: 0 every function is written and
//! accepted, 3 tasks are left (`tasks/status.json` lists them), 1 the
//! model or the crate refuses, 2 a wrong command line.

use mitra_lang::pin::hash;
use mitra_lang::emit::Task;
use mitra_store::settings::{Dependency, Toolchain, Usage};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// What a run made of the tasks.
pub struct Done {
    pub locked: usize,
    pub pending: usize,
    pub failed: usize,
    /// The crate's own code does not build (G006): its errors.
    pub broken: Option<String>,
    /// Functions of `src/lib.rs` Mitra wrote wrong (G006), each with its
    /// errors: held back, every other function checked without them.
    pub faults: Vec<(String, String)>,
    /// Tasks whose check waits on such a function.
    pub held: usize,
    /// What `Cargo.toml` breaks of mitra.toml's `[dependencies]`: a task.
    pub cargo: Vec<String>,
    /// The toolchain's checks that fail on code Mitra wrote (G012): the
    /// check, and what it said of that code.
    pub checks: Vec<(String, String)>,
    /// What they said of your code tied to the model, which the crate
    /// builds as it is (`#[path]`): the check, and what it said.
    pub yours: Vec<(String, String)>,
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

/// Code with no space, and no comma before a closing bracket: what a
/// formatter changes left out, so a signature or a mark is found however
/// the code is formatted.
fn squeezed(text: &str) -> String {
    let s: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    s.replace(",)", ")").replace(",>", ">").replace(",}", "}").replace(",]", "]")
}

/// The file still holds Mitra's `todo!`: nothing written yet.
fn pending(text: &str) -> bool {
    squeezed(text).contains(&squeezed(MARK)) || text.starts_with(REOPENED)
}

/// A file of a crate written that still waits for a function's code.
pub fn to_write(text: &str) -> bool {
    pending(text)
}

/// The first line of code written before its function's model changed:
/// the function is a task again until whoever writes it has read the
/// new model and taken the line out (ouivibe's gap 50).
const REOPENED: &str = "// mitra generate: the model of this function changed: read its task again, then take this line out";

pub fn lines_of(path: &Path) -> Vec<Vec<String>> {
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

/// `text`, a `Cargo.toml`, for `dir`: each crate on a path (mitra-std,
/// yours) at its path from `dir`, so the crate written reads the same
/// wherever its folder is checked out (ouivibe's gap 47).
pub fn portable(text: &str, dir: &Path) -> String {
    let from = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let mut out = String::new();
    let mut rest = text;
    while let Some(k) = rest.find("path = \"") {
        let (before, after) = rest.split_at(k + "path = \"".len());
        out.push_str(before);
        let Some(end) = after.find('"') else { break };
        let place = Path::new(&after[..end]);
        let shown = match place.is_absolute() {
            true => relative(&from, place).display().to_string().replace('\\', "/"),
            false => after[..end].to_string(),
        };
        out.push_str(&shown);
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// `text`, a `Cargo.toml` of `dir`, for a crate elsewhere: each crate
/// on a path from `dir` at its whole path.
fn placed(text: &str, dir: &Path) -> String {
    let from = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    text.lines()
        .map(|l| {
            let Some(k) = l.find("{ path = \"") else { return format!("{l}\n") };
            let at = k + "{ path = \"".len();
            let Some(end) = l[at..].find('"') else { return format!("{l}\n") };
            let place = Path::new(&l[at..at + end]);
            match place.is_absolute() {
                true => format!("{l}\n"),
                false => {
                    let whole = std::fs::canonicalize(from.join(place)).unwrap_or_else(|_| from.join(place));
                    format!("{}{}{}\n", &l[..at], whole.display(), &l[at + end..])
                }
            }
        })
        .collect()
}

/// The path from the folder `from` to `to`, both absolute.
fn relative(from: &Path, to: &Path) -> PathBuf {
    let ours: Vec<_> = from.components().collect();
    let theirs: Vec<_> = to.components().collect();
    let shared = ours.iter().zip(&theirs).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in shared..ours.len() {
        out.push("..");
    }
    for c in &theirs[shared..] {
        out.push(c.as_os_str());
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

/// The hash a `Cargo.toml` is locked by: its crates' paths left out,
/// as they say where the folders are, not what the crate is (gap 47).
fn cargo_hash(text: &str) -> u64 {
    let kept: String = text
        .lines()
        .map(|l| match l.find("path = \"") {
            Some(k) => {
                let tail = &l[k + "path = \"".len()..];
                format!("{}path = \"{}\n", &l[..k], tail.find('"').map_or("", |e| &tail[e + 1..]))
            }
            None => format!("{l}\n"),
        })
        .collect();
    hash(&kept)
}

fn shown(dir: &Path) -> String {
    std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()).display().to_string()
}

fn stub(t: &Task, slice: Option<&Slice>) -> String {
    // A std type your code stands in for: yours, by name.
    let yours: String = t.yours.iter().map(|n| format!("use crate::{n};\n")).collect();
    if t.record {
        return format!(
            "// `{path}` of the model, a record whose fields the model leaves open: write\n\
             // its type. What it must be is in .mitra/generate/tasks/{id}.md. Keep its name:\n\
             // the library uses it so. Everything of the crate is in scope (src/lib.rs).\n\
             #[allow(unused_imports)]\n\
             use crate::*;\n\
             #[allow(unused_imports)]\n\
             use mitra_std::*;\n{yours}\n\
             #[derive(Clone, Debug, PartialEq)]\n\
             {sig} {{\n{fields}    // {MARK} `{path}` is to be generated\")\n}}\n",
            path = t.path,
            id = t.id,
            sig = t.signature,
            fields = t.untested.iter().map(|f| format!("    {f},\n")).collect::<String>(),
        );
    }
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
         use mitra_std::*;\n{yours}\n\
         {many}{sig} {{\n{unread}    {MARK} `{path}` is to be generated\")\n}}\n",
        path = t.path,
        id = t.id,
        many = mitra_lang::emit::many_inputs(&t.signature).replace("\n    ", "\n"),
        sig = t.signature,
        // Each input, read, so that the stub (Mitra's code until the
        // agent writes the body) holds to the checks.
        unread = inputs(&t.signature).iter().map(|n| format!("    let _ = &{n};\n")).collect::<String>(),
    )
}

/// The names of the inputs a signature takes, `self` left out.
fn inputs(signature: &str) -> Vec<String> {
    let Some(open) = signature.find('(') else { return vec![] };
    let (mut depth, mut names, mut current) = (0i64, vec![], String::new());
    for c in signature[open + 1..].chars() {
        match c {
            '(' | '<' | '[' => depth += 1,
            ')' if depth == 0 => break,
            ')' | '>' | ']' => depth -= 1,
            ',' if depth == 0 => {
                names.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    names.push(current);
    names
        .iter()
        .filter_map(|p| p.split_once(':').map(|(n, _)| n.trim().trim_start_matches("mut ").to_string()))
        .filter(|n| !n.is_empty() && n != "self" && n != "_")
        .collect()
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
/// The crates the code written may use (`[dependencies]` of
/// mitra.toml), and the `Cargo.toml` Mitra writes, the agent's base.
pub struct Crates<'a> {
    pub manifest: &'a [Dependency],
    pub base: &'a str,
    /// The language's commands (`[toolchain.rust]` of mitra.toml).
    pub toolchain: &'a Toolchain,
}

pub fn run(
    dir: &Path,
    work: &Path,
    tasks: &[Task],
    slices: &BTreeMap<String, Slice>,
    bodies: &BTreeMap<String, crate::bodies::Outcome>,
    again: &str,
    crates: &Crates,
) -> Result<Done, String> {
    let mut lock = read_lock(dir);
    // A body in Mitra accepted, then overridden (its Rust refused by a
    // check): the body is the oracle now, the Rust written the answer,
    // read as any override's (ouivibe's 58: it was never read).
    let overridden: BTreeSet<&str> = tasks.iter().filter(|t| !t.draft.is_empty()).map(|t| t.id.as_str()).collect();
    let bodies: BTreeMap<String, crate::bodies::Outcome> = bodies.iter().filter(|(id, _)| !overridden.contains(id.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    let bodies = &bodies;
    // Named by the task's id, the model's path (`wc__lines`): not Rust's
    // snake case, said so on each.
    let mods: String = tasks.iter().map(|t| format!("#[allow(non_snake_case)]\npub mod {};\n", t.id)).collect();
    let mods = format!("// Written by `mitra generate`: the functions to generate, a file each.\n{mods}");
    std::fs::create_dir_all(work).map_err(|e| format!("cannot write {}: {e}", work.display()))?;
    let mods = formatted(work, crates.toolchain, &mods).unwrap_or(mods);
    write(&dir.join("src/generated/mod.rs"), &mods)?;
    // The bodies in Mitra accepted: kept in the crate written, locked.
    let mut done = Done { locked: 0, pending: 0, failed: 0, broken: None, faults: vec![], held: 0, cargo: vec![], checks: vec![], yours: vec![], lines: vec![] };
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
    let krate = work.join("crate");
    let cargo_text = cargo_files(dir, work, &krate, crates, &lock, !tasks.is_empty() || !bodies.is_empty())?;
    if tasks.is_empty() {
        write(&dir.join("generate.lock"), &lock_text(dir, &lock))?;
        if !bodies.is_empty() {
            write(
                &work.join("tasks/status.json"),
                &format!("{{\n  \"state\": \"done\",\n  \"continue\": {},\n  \"tasks\": [\n{}\n  ]\n}}\n", json(again), status.join(",\n")),
            )?;
        }
        return Ok(done);
    }
    write(&krate.join("src/generated/mod.rs"), &mods)?;
    // Each function's file as Mitra writes it, the `todo!` the agent
    // replaces: formatted as the toolchain formats (a stub is Mitra's
    // code, held to the checks).
    let stubs: BTreeMap<String, String> = tasks
        .iter()
        .map(|t| {
            let text = stub(t, slices.get(&t.path));
            (t.id.clone(), formatted(work, crates.toolchain, &text).unwrap_or(text))
        })
        .collect();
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
        let first_here = kept.slice == 0;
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
            write(&accepted_file, &stubs[&t.id])?;
        }
        // The body in Mitra the agent may write instead.
        let mitra = work.join(format!("bodies/{}.mitra", t.id));
        if let (false, Some(sl), true) = (mitra.exists(), slices.get(&t.path), t.draft.is_empty()) {
            write(&mitra, &crate::bodies::stub(&t.path, &t.id, &sl.signature, sl.mitra_first, &sl.reason))?;
        }
        let file = krate.join(format!("src/generated/{}.rs", t.id));
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(_) => {
                let text = match &accepted {
                    Some(_) => accepted_text.clone().unwrap_or_default(),
                    None => stubs[&t.id].clone(),
                };
                write(&file, &text)?;
                text
            }
        };
        // Code accepted against another model: a task again, its code
        // kept, until it is read against this one (a change that keeps
        // it building may still ask other code: a tighter comment).
        let was_other = accepted.as_ref().is_some_and(|a| a.slice != h) && (first_here || stale.contains(&t.id));
        let text = match was_other && !bodies.contains_key(&t.id) && !pending(&text) {
            true => {
                if !stale.contains(&t.id) {
                    stale.push(t.id.clone());
                }
                let text = format!("{REOPENED}\n{text}");
                write(&file, &text)?;
                text
            }
            false => text,
        };
        match &accepted {
            // A body in Mitra is the answer: the Rust is not read.
            _ if bodies.contains_key(&t.id) => {}
            Some(a) if a.slice == h && a.code == hash(&text) => {
                kept.state = "locked".to_string();
            }
            _ if pending(&text) => kept.state = "pending".to_string(),
            _ => to_check.push(t),
        }
    }
    // The check, in a copy of the work crate (`work/check`) where the
    // agents' files are left as they are: each function's code builds,
    // keeps its signature, then its facts pass. A fault holds back only
    // the function it is in (ouivibe's report, 2026-12-19): in the copy,
    // its file is put back to its stub, and the rest is checked without
    // it. A function locked before is checked again with the rest: one
    // that no longer builds or keeps its facts is a task again.
    let was_locked: BTreeSet<String> = tasks.iter().filter(|t| state.get(&t.id).is_some_and(|k| k.state == "locked") && !bodies.contains_key(&t.id)).map(|t| t.id.clone()).collect();
    let mut errors: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for t in &to_check {
        let text = std::fs::read_to_string(krate.join(format!("src/generated/{}.rs", t.id))).unwrap_or_default();
        if !squeezed(&text).contains(&squeezed(&t.signature)) {
            errors.entry(t.id.clone()).or_default().push(format!("the signature is not the one Mitra wrote; keep it as it is:\n    {}", t.signature));
        }
        if text.contains("todo!(") || text.contains("unimplemented!(") {
            errors.entry(t.id.clone()).or_default().push("a `todo!` or `unimplemented!` is left in its code".to_string());
        }
        if !t.draft.is_empty() && crate::bodies::why(&text).is_none() {
            errors
                .entry(t.id.clone())
                .or_default()
                .push("an override says why it is written instead of compiled from the body (idiom, speed, an API): a line `// why: …` of the file".to_string());
        }
        if slices.get(&t.path).is_some_and(|s| s.mitra_first) && crate::bodies::why(&text).is_none() {
            errors
                .entry(t.id.clone())
                .or_default()
                .push("this task asks a body in Mitra first: say why it is in Rust on a line `// why: …` of the file".to_string());
        }
    }
    let mut live: BTreeSet<String> = to_check.iter().map(|t| t.id.clone()).chain(was_locked.iter().cloned()).filter(|id| !errors.contains_key(id)).collect();
    // `Cargo.toml`, as the agent left it, held to mitra.toml: a crate not
    // listed or refused, another version, or a refused crate anywhere in
    // what Cargo resolves. Broken, the check builds on Mitra's own.
    let mut cargo_errors = held_to(crates, &cargo_text);
    let mut copy = Copy::new(&krate, &work.join("check"), stubs.clone(), &cargo_text, &crates.toolchain.build)?;
    if !cargo_errors.is_empty() {
        copy.cargo_toml = crates.base.to_string();
    } else if crates.manifest.iter().any(|d| d.usage == Usage::Refused) {
        let (ok, text) = copy.cargo(&BTreeSet::new(), &["metadata", "--format-version", "1", "--color", "never"])?;
        let packages = std::fs::read_to_string(work.join("check/Cargo.lock")).map(|t| mitra_store::cargo::locked(&t)).unwrap_or_default();
        if !ok {
            cargo_errors.push(format!("Cargo cannot resolve it:\n{}", text.lines().filter(|l| !l.starts_with('{')).collect::<Vec<_>>().join("\n")));
        }
        for d in crates.manifest.iter().filter(|d| d.usage == Usage::Refused && packages.contains(&d.name)) {
            cargo_errors.push(format!("`{}` is refused by mitra.toml, and the build has it through another crate (see `cargo tree -i {}`)", d.name, d.name));
        }
        if !cargo_errors.is_empty() {
            copy.cargo_toml = crates.base.to_string();
        }
    }
    let mut broken = None;
    let mut tested = String::new();
    loop {
        let (ok, text) = copy.command(&live, &crates.toolchain.build, "")?;
        if ok {
            break;
        }
        let mut rest = vec![];
        let mut found = false;
        for block in diagnostics(&text) {
            match live.iter().find(|id| block.contains(&format!("src/generated/{id}.rs:"))).cloned() {
                Some(id) => {
                    errors.entry(id.clone()).or_default().push(block);
                    live.remove(&id);
                    found = true;
                }
                None => rest.push(block),
            }
        }
        if found {
            continue;
        }
        if rest.is_empty() {
            broken = Some(text);
            break;
        }
        // Errors where no agent writes: the code of a function may still
        // be their cause (a type it gives the library uses wrongly), found
        // by halves. If the crate does not build with every file a stub,
        // it is Mitra's own fault: held to the functions it is in.
        if !live.is_empty() && copy.command(&BTreeSet::new(), &crates.toolchain.build, "")?.0 {
            for (id, blocks) in copy.culprits(live.iter().cloned().collect())? {
                errors.entry(id.clone()).or_default().extend(blocks);
                live.remove(&id);
            }
            continue;
        }
        if !copy.gut(&rest) {
            broken = Some(rest.join("\n\n"));
            break;
        }
    }
    // The toolchain's checks (clippy and fmt by default; the user's,
    // 2026-12-22) on the crate that builds: what one says of an agent's
    // file fails that function, as a build error does; what it says of
    // the code Mitra wrote is Mitra's fault (G012).
    if broken.is_none() && copy.gutted.is_empty() {
        for check in &crates.toolchain.checks {
            loop {
                let (ok, text) = copy.command(&live, check, "")?;
                if ok {
                    break;
                }
                let mut theirs: BTreeMap<String, Vec<String>> = BTreeMap::new();
                let (mut mine, mut yours) = (vec![], vec![]);
                for (file, block) in check_blocks(&work.join("check"), &text) {
                    match live.iter().find(|id| file == format!("src/generated/{id}.rs")) {
                        Some(id) => theirs.entry(id.clone()).or_default().push(block),
                        None if outside(&file) => yours.push(block),
                        None if !file.is_empty() => mine.push(block),
                        None => {}
                    }
                }
                if !yours.is_empty() {
                    done.yours.push((check.join(" "), yours.join("\n\n")));
                }
                if theirs.is_empty() && mine.is_empty() && done.yours.is_empty() {
                    return Err(format!("the check `{}` of `[toolchain.{}]` fails on no file of the crate:\n{}", check.join(" "), crates.toolchain.language, text.trim_end()));
                }
                if !mine.is_empty() {
                    done.checks.push((check.join(" "), mine.join("\n\n")));
                }
                if theirs.is_empty() {
                    break;
                }
                for (id, blocks) in theirs {
                    errors.entry(id.clone()).or_default().push(format!("`{}` fails on it:\n{}", check.join(" "), blocks.join("\n\n")));
                    live.remove(&id);
                }
            }
        }
    }
    if broken.is_none() && !live.is_empty() {
        loop {
            let (ok, text) = copy.command(&live, &crates.toolchain.test, "mitra_facts::")?;
            if ok || text.contains("\nrunning ") {
                if !ok && failures(&text, "mitra_facts").is_empty() {
                    // The tests ran, and failed with no test said: Mitra's.
                    broken = Some(text.clone());
                }
                tested = text;
                break;
            }
            // The tests Mitra wrote do not build: held to those tests.
            let blocks = diagnostics(&text);
            if blocks.is_empty() || !copy.gut(&blocks) {
                broken = Some(text);
                break;
            }
        }
    }
    // Each test that failed: its function's, unless it failed on code
    // held back (a stub's `todo!`: it waits), or on a function Mitra wrote
    // wrong (G006: held until Mitra is fixed).
    let mut waits: BTreeSet<String> = BTreeSet::new();
    let mut held: BTreeSet<String> = BTreeSet::new();
    for (name, why) in failures(&tested, "mitra_facts") {
        let Some(t) = tasks.iter().find(|t| t.facts.iter().any(|(n, _, _)| *n == name)) else {
            broken = Some(format!("the test `mitra_facts::{name}` is of no function to generate:\n{why}"));
            continue;
        };
        if !live.contains(&t.id) {
            continue;
        }
        if why.contains(GUTTED) {
            held.insert(t.id.clone());
            continue;
        }
        if why.contains("mitra generate:") {
            waits.insert(t.id.clone());
            continue;
        }
        let shown = t.facts.iter().find(|(n, _, _)| *n == name).map(|(_, _, s)| s.clone()).unwrap_or_default();
        let said = match shown.starts_with("claim ") {
            true => format!("{shown} does not hold:\n{why}"),
            false => format!("fact {shown} does not hold (left: what the code gives; right: what the model says):\n{why}"),
        };
        errors.entry(t.id.clone()).or_default().push(said);
    }
    let mut unchecked: Vec<String> = vec![];
    for t in tasks.iter().filter(|t| was_locked.contains(&t.id) || to_check.iter().any(|c| c.id == t.id)) {
        let kept = state.get_mut(&t.id).unwrap();
        let text = std::fs::read_to_string(krate.join(format!("src/generated/{}.rs", t.id))).unwrap_or_default();
        let before = was_locked.contains(&t.id);
        if errors.contains_key(&t.id) {
            kept.state = "failed".to_string();
            kept.attempts += 1;
            if before {
                // Locked, and broken now: no longer accepted.
                lock.remove(&t.id);
                write(&dir.join(format!("src/generated/{}.rs", t.id)), &stubs[&t.id])?;
            }
        } else if before {
            kept.state = "locked".to_string();
        } else if held.contains(&t.id) {
            kept.state = "held".to_string();
        } else if broken.is_some() || waits.contains(&t.id) {
            // Not checked: it calls code held back, or the crate is Mitra's fault.
            kept.state = "pending".to_string();
            unchecked.push(t.id.clone());
        } else {
            // Accepted: into the crate written, and its lock.
            kept.state = "locked".to_string();
            write(&dir.join(format!("src/generated/{}.rs", t.id)), &text)?;
            lock.insert(t.id.clone(), Accepted { path: t.path.clone(), slice: kept.slice, code: hash(&text), form: "rust".to_string() });
        }
    }
    done.faults = copy.gutted.clone();
    // `Cargo.toml` accepted with the code it built: in `DIR`, locked.
    if cargo_errors.is_empty() && broken.is_none() {
        let at_dir = portable(&cargo_text, dir);
        write(&dir.join("Cargo.toml"), &at_dir)?;
        lock.insert("Cargo.toml".to_string(), Accepted { path: "Cargo.toml".to_string(), slice: cargo_hash(crates.base), code: cargo_hash(&at_dir), form: "toml".to_string() });
    }
    // A mandatory crate the code written uses nowhere: once no function
    // is left to write, the `Cargo.toml` task says so.
    let written: Vec<String> = tasks
        .iter()
        .filter_map(|t| std::fs::read_to_string(krate.join(format!("src/generated/{}.rs", t.id))).ok())
        .filter(|text| !pending(text))
        .collect();
    let mut unused = vec![];
    for d in crates.manifest.iter().filter(|d| d.usage == Usage::Mandatory) {
        let ident = d.name.replace('-', "_");
        let uses = |t: &String| t.contains(&format!("{ident}::")) || t.contains(&format!("use {ident}")) || t.contains(&format!("extern crate {ident}"));
        if !written.iter().any(uses) {
            unused.push(format!("`{}` is mandatory in mitra.toml, and no function's code uses it yet: use it where it fits, in place of another way", d.name));
        }
    }
    let left = tasks.iter().any(|t| state.get(&t.id).is_some_and(|k| k.state == "pending" || k.state == "failed"));
    let notes = match left {
        true => unused,
        false => {
            cargo_errors.extend(unused);
            vec![]
        }
    };
    done.cargo = cargo_errors.clone();
    write(&work.join("tasks/Cargo.toml.md"), &cargo_task(crates, &krate.join("Cargo.toml"), &cargo_errors, &notes, again))?;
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
                    _ if t.record => format!("locked  {}: its type builds with the library", t.path),
                    0 => format!("locked  {}: its code builds and keeps its {} facts", t.path, t.facts.len()),
                    _ => format!("locked  {}: its code builds and keeps its {} facts and {claims} claims", t.path, t.facts.len() - claims),
                });
            }
            "held" => {
                done.held += 1;
                done.lines.push(format!("held    {}: its tests reach a function Mitra wrote wrong (G006, below): checked once Mitra is fixed", t.path));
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
                write(&task_file, &task_text(t, &code_file, &mitra_file, slices.get(&t.path), &errs, kept.attempts, waits, was, again, crates))?;
                let reopened = std::fs::read_to_string(&code_file).is_ok_and(|c| c.starts_with(REOPENED));
                done.lines.push(match (failed, waits) {
                    _ if reopened => format!("task    {}: its model changed, its code kept: read it against the task, {}", t.path, task_file.display()),
                    (true, _) => format!("task    {}: failed its check ({} errors, attempt {}), {}", t.path, errs.len(), kept.attempts, task_file.display()),
                    (false, true) => format!("task    {}: written, not checked yet (it calls code still to write, or the crate is Mitra's fault), {}", t.path, task_file.display()),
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
    status.push(format!(
        "    {{\"function\": null, \"id\": \"Cargo.toml\", \"state\": {}, \"asks\": \"toml\", \"attempts\": 0, \"file\": {}, \"mitra_file\": null, \"task\": {}, \"errors\": {}}}",
        json(if done.cargo.is_empty() { "locked" } else { "failed" }),
        json(&krate.join("Cargo.toml").display().to_string()),
        json(&work.join("tasks/Cargo.toml.md").display().to_string()),
        done.cargo.len()
    ));
    let overall = match (done.broken.is_some(), done.pending + done.failed + done.held + done.faults.len() + done.cargo.len()) {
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
    write(&dir.join("generate.lock"), &lock_text(dir, &lock))?;
    Ok(done)
}

/// What a function of `src/lib.rs` Mitra wrote wrong panics with, in
/// the check's copy: the tests that reach it are held, not failed.
const GUTTED: &str = "mitra generate: G006";

/// The copy of the work crate the check builds (`work/check`): every
/// file of the work crate, but each function's file the agent's code
/// only while it is checked (`live`), else its stub; and `src/lib.rs`
/// with the bodies of functions Mitra wrote wrong put out.
struct Copy {
    /// The `Cargo.toml` built with: the agent's, or Mitra's own.
    cargo_toml: String,
    from: PathBuf,
    to: PathBuf,
    stubs: BTreeMap<String, String>,
    lib: String,
    /// The toolchain's `build`.
    build: Vec<String>,
    /// Each function of `src/lib.rs` put out, with its errors.
    gutted: Vec<(String, String)>,
}

impl Copy {
    fn new(from: &Path, to: &Path, stubs: BTreeMap<String, String>, cargo_toml: &str, build: &[String]) -> Result<Copy, String> {
        let lib = std::fs::read_to_string(from.join("src/lib.rs")).map_err(|e| format!("cannot read {}: {e}", from.join("src/lib.rs").display()))?;
        Ok(Copy { cargo_toml: cargo_toml.to_string(), from: from.to_path_buf(), to: to.to_path_buf(), stubs, lib, build: build.to_vec(), gutted: vec![] })
    }

    /// Cargo in the copy, `live` the functions whose code is in.
    fn cargo(&self, live: &BTreeSet<String>, args: &[&str]) -> Result<(bool, String), String> {
        self.put_in(live)?;
        cargo(&self.to, args)
    }

    /// A command of the toolchain in the copy, `live` the functions whose
    /// code is in.
    fn command(&self, live: &BTreeSet<String>, words: &[String], filter: &str) -> Result<(bool, String), String> {
        self.put_in(live)?;
        command(&self.to, words, filter)
    }

    /// The copy made, `live` the functions whose code is in.
    fn put_in(&self, live: &BTreeSet<String>) -> Result<(), String> {
        self.sync(&self.from, &self.to)?;
        for (id, stub) in &self.stubs {
            let text = match live.contains(id) {
                true => std::fs::read_to_string(self.from.join(format!("src/generated/{id}.rs"))).unwrap_or_else(|_| stub.clone()),
                false => stub.clone(),
            };
            put(&self.to.join(format!("src/generated/{id}.rs")), &text)?;
        }
        put(&self.to.join("src/lib.rs"), &self.lib)?;
        put(&self.to.join("Cargo.toml"), &self.cargo_toml)
    }

    /// Every file of `from` into `to`, but the target, the functions'
    /// files and `src/lib.rs`, which `cargo` writes.
    fn sync(&self, from: &Path, to: &Path) -> Result<(), String> {
        let entries = std::fs::read_dir(from).map_err(|e| format!("cannot read {}: {e}", from.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let rel = path.strip_prefix(&self.from).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            if rel == "target" || rel == "src/lib.rs" || rel == "Cargo.lock" || rel == "Cargo.toml" {
                continue;
            }
            if path.is_dir() {
                self.sync(&path, &to.join(&name))?;
            } else if !(rel.starts_with("src/generated/") && self.stubs.contains_key(name.trim_end_matches(".rs"))) {
                let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
                put(&to.join(&name), &text)?;
            }
        }
        Ok(())
    }

    /// The functions of `set` whose code, together, does not build (it
    /// does not), found by halves, each with its errors. Code that fails
    /// only with another's: each of them, with the errors of both.
    fn culprits(&self, set: Vec<String>) -> Result<Vec<(String, Vec<String>)>, String> {
        let (_, text) = self.command(&set.iter().cloned().collect(), &self.build, "")?;
        if set.len() == 1 {
            return Ok(vec![(set[0].clone(), diagnostics(&text))]);
        }
        let (left, right) = set.split_at(set.len() / 2);
        let mut found = vec![];
        for half in [left, right] {
            if !self.command(&half.iter().cloned().collect(), &self.build, "")?.0 {
                found.extend(self.culprits(half.to_vec())?);
            }
        }
        if found.is_empty() {
            return Ok(set.into_iter().map(|id| (id, diagnostics(&text))).collect());
        }
        Ok(found)
    }

    /// Each error in `src/lib.rs`: the body of the function it is in put
    /// out, a panic in its place. False when an error is elsewhere, in a
    /// signature, or in a function already put out.
    fn gut(&mut self, blocks: &[String]) -> bool {
        for block in blocks {
            let Some(line) = block.split("--> src/lib.rs:").nth(1).and_then(|r| r.split(':').next()).and_then(|l| l.parse::<usize>().ok()) else { return false };
            let lines: Vec<String> = self.lib.lines().map(String::from).collect();
            let at = line - 1;
            let mut found = None;
            for i in (0..at.min(lines.len())).rev() {
                let l = &lines[i];
                let Some(k) = l.find("fn ") else { continue };
                if !(k == 0 || l[..k].ends_with(' ')) || !l.trim_end().ends_with('{') {
                    continue;
                }
                let indent = &l[..l.len() - l.trim_start().len()];
                let close = format!("{indent}}}");
                let Some(j) = (i + 1..lines.len()).find(|j| lines[*j] == close) else { continue };
                if at < j {
                    let name: String = l[k + 3..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                    found = Some((i, j, name, indent.to_string()));
                    break;
                }
            }
            let Some((i, j, name, indent)) = found else { return false };
            if self.gutted.iter().any(|(n, _)| *n == name) {
                // The same function again: a fault its body does not hold.
                return false;
            }
            let mut out: Vec<String> = lines[..=i].to_vec();
            out.push(format!("{indent}    todo!(\"{GUTTED}: Mitra wrote `{name}` wrong\")"));
            out.extend(lines[j..].iter().cloned());
            self.lib = out.join("\n") + "\n";
            self.gutted.push((name, block.clone()));
        }
        true
    }
}

/// The `Cargo.toml` files: the work crate's, the agent's to adapt, kept
/// across runs (Mitra's base changed, the agent's lines are carried onto
/// the new one); `DIR`'s, the one last accepted while the base holds,
/// else Mitra's. The work crate's text, given back.
fn cargo_files(dir: &Path, work: &Path, krate: &Path, crates: &Crates, lock: &BTreeMap<String, Accepted>, working: bool) -> Result<String, String> {
    let at_dir = std::fs::read_to_string(dir.join("Cargo.toml")).ok();
    let accepted = lock.get("Cargo.toml").is_some_and(|a| a.slice == cargo_hash(crates.base) && at_dir.as_deref().is_some_and(|t| cargo_hash(t) == a.code));
    if !accepted {
        write(&dir.join("Cargo.toml"), &portable(crates.base, dir))?;
    }
    if !working {
        return Ok(crates.base.to_string());
    }
    let file = krate.join("Cargo.toml");
    let kept = work.join("cargo.base");
    let text = match (std::fs::read_to_string(&file), std::fs::read_to_string(&kept)) {
        (Ok(current), Ok(old)) if current != old => merge(&old, &current, crates.base),
        // First run, or the work folder of an earlier Mitra: from `DIR`'s
        // accepted one when there is one.
        (Ok(_), Err(_)) | (Err(_), _) if accepted => at_dir.map_or_else(|| crates.base.to_string(), |t| placed(&t, dir)),
        _ => crates.base.to_string(),
    };
    write(&file, &text)?;
    write(&kept, crates.base)?;
    Ok(text)
}

/// TOML's tables, each with its lines (the first, before any header, "").
fn tables(text: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = vec![(String::new(), vec![])];
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            out.push((t.to_string(), vec![]));
        } else if !t.is_empty() {
            if let Some(last) = out.last_mut() {
                last.1.push(line.to_string());
            }
        }
    }
    out
}

/// The agent's changes to `old` (lines added and taken out, table by
/// table) made again on `new`, Mitra's base of this run.
fn merge(old: &str, current: &str, new: &str) -> String {
    let (old, current, mut out) = (tables(old), tables(current), tables(new));
    let in_table = |ts: &[(String, Vec<String>)], h: &str, l: &String| ts.iter().any(|(t, ls)| t == h && ls.contains(l));
    for (h, lines) in &old {
        for l in lines.iter().filter(|l| !in_table(&current, h, l)) {
            if let Some((_, ls)) = out.iter_mut().find(|(t, _)| t == h) {
                ls.retain(|x| x != l);
            }
        }
    }
    for (h, lines) in &current {
        for l in lines.iter().filter(|l| !in_table(&old, h, l)) {
            match out.iter_mut().find(|(t, _)| t == h) {
                Some((_, ls)) if !ls.contains(l) => ls.push(l.clone()),
                Some(_) => {}
                None => out.push((h.clone(), vec![l.clone()])),
            }
        }
    }
    let mut text = String::new();
    for (h, lines) in out {
        if !h.is_empty() {
            text.push_str(&format!("\n{h}\n"));
        }
        for l in lines {
            text.push_str(&l);
            text.push('\n');
        }
    }
    text.trim_start().to_string()
}

/// What of mitra.toml's `[dependencies]` the `Cargo.toml` written breaks:
/// each crate it adds must be listed, not refused, from the registry, at
/// the version listed. Mitra's own (mitra-std, your crates) are kept.
fn held_to(crates: &Crates, text: &str) -> Vec<String> {
    let deps = match mitra_store::cargo::dependencies(text) {
        Ok(d) => d,
        Err(e) => return vec![format!("it is {e}")],
    };
    let own = mitra_store::cargo::dependencies(crates.base).unwrap_or_default();
    let mut errors = vec![];
    for d in deps {
        if own.iter().any(|o| o.key == d.key && o.table == d.table) {
            continue;
        }
        let Some(m) = crates.manifest.iter().find(|m| m.name == d.name) else {
            errors.push(format!("`{}` (in `[{}]`) is not in mitra.toml's `[dependencies]`, and a crate not listed is refused: ask for it there", d.name, d.table));
            continue;
        };
        match (m.usage, d.local, &d.version, &m.version) {
            (Usage::Refused, ..) => errors.push(format!("`{}` is refused by mitra.toml: do without it", d.name)),
            (_, true, ..) => errors.push(format!("`{}` comes from a path or git: mitra.toml allows it from the registry, `version = \"{}\"`", d.name, m.version.clone().unwrap_or_default())),
            (_, _, Some(v), Some(want)) if v != want => {
                errors.push(format!("`{}` asks version `{v}`, and mitra.toml allows `{want}`: write `\"{want}\"`", d.name))
            }
            (_, _, None, Some(want)) => errors.push(format!("`{}` names no version: write `\"{want}\"`, as mitra.toml does", d.name)),
            _ => {}
        }
    }
    errors
}

/// The crates mitra.toml lets the code use, as a task shows them.
fn crates_text(crates: &Crates) -> String {
    let of = |u: Usage| -> Vec<String> {
        crates.manifest.iter().filter(|d| d.usage == u).map(|d| format!("`{}`{}", d.name, d.version.as_ref().map_or(String::new(), |v| format!(" {v}")))).collect()
    };
    let (allowed, mandatory, refused) = (of(Usage::Allowed), of(Usage::Mandatory), of(Usage::Refused));
    let mut s = String::from("## Crates\n\nFrom mitra.toml's `[dependencies]`: Rust's standard library and mitra-std always; ");
    s.push_str(&match allowed.is_empty() {
        true => "no other crate is allowed".to_string(),
        false => format!("allowed: {} (add one to `Cargo.toml` at that version to use it)", allowed.join(", ")),
    });
    if !mandatory.is_empty() {
        s.push_str(&format!("; mandatory, already in `Cargo.toml`, to use where they fit in place of another way: {}", mandatory.join(", ")));
    }
    if !refused.is_empty() {
        s.push_str(&format!("; refused, at any depth: {}", refused.join(", ")));
    }
    s.push_str(". A crate not listed is refused.\n\n");
    s
}

/// The task of `Cargo.toml`.
fn cargo_task(crates: &Crates, file: &Path, errors: &[String], notes: &[String], again: &str) -> String {
    let mut s = format!(
        "# Adapt `Cargo.toml`\n\n`{}` is Mitra's, and yours to adapt for what the model does not say: a crate the code uses, its features, build settings. Keep what Mitra wrote (the library, the programs, mitra-std, your crates); when the model changes, Mitra writes its part again and carries your lines over. Then run:\n\n    {again}\n\n",
        file.display()
    );
    s.push_str(&crates_text(crates));
    for n in notes {
        s.push_str(&format!("- {n}\n"));
    }
    if !errors.is_empty() {
        s.push_str("## What failed\n\nWhile it does not hold, the code is built with Mitra's own `Cargo.toml`. Fix it:\n\n");
        for e in errors {
            s.push_str(&format!("- {e}\n"));
        }
    }
    s
}

/// `text` into `path`, unless it is there already (Cargo rebuilds what
/// changed).
fn put(path: &Path, text: &str) -> Result<(), String> {
    if std::fs::read_to_string(path).is_ok_and(|t| t == text) {
        return Ok(());
    }
    write(path, text)
}

/// `DIR/generate.lock`, committed beside the code: each function
/// accepted, the hash of its model and of its code; then each function
/// overridden (`override PATH`), kept as it was.
fn lock_text(dir: &Path, lock: &BTreeMap<String, Accepted>) -> String {
    let mut text =
        String::from("# Written by `mitra generate`: each function whose code was checked and accepted, the hash of its model and of its code, its form.\n");
    for (id, a) in lock {
        text.push_str(&format!("{id} {} {:016x} {:016x} {}\n", a.path, a.slice, a.code, a.form));
    }
    text.push_str(&overrides_text(&overrides(dir)));
    text
}

fn overrides_text(paths: &BTreeSet<String>) -> String {
    match paths.is_empty() {
        true => String::new(),
        false => {
            let lines: String = paths.iter().map(|p| format!("override {p}\n")).collect();
            format!("# The functions with a body whose code is written instead of compiled (`--override`; `--compile` gives one back).\n{lines}")
        }
    }
}

/// The functions overridden, as `DIR/generate.lock` keeps them.
pub fn overrides(dir: &Path) -> BTreeSet<String> {
    lines_of(&dir.join("generate.lock"))
        .into_iter()
        .filter_map(|f| match &f[..] {
            [word, path] if word == "override" => Some(path.clone()),
            _ => None,
        })
        .collect()
}

/// Keeps `paths` as the functions overridden in `DIR/generate.lock`,
/// the rest of it as it is.
pub fn keep_overrides(dir: &Path, paths: &BTreeSet<String>) -> Result<(), String> {
    let file = dir.join("generate.lock");
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    let rest: String = old
        .lines()
        .filter(|l| !l.starts_with("override ") && !l.starts_with("# The functions with a body"))
        .map(|l| format!("{l}\n"))
        .collect();
    let rest = match rest.is_empty() {
        true => "# Written by `mitra generate`: each function whose code was checked and accepted, the hash of its model and of its code, its form.\n".to_string(),
        false => rest,
    };
    write(&file, &format!("{rest}{}", overrides_text(paths)))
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

/// `[toolchain] stack` of this run, set once the settings are read.
pub static STACK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A command of the toolchain run in `dir`, `{filter}` in its words
/// made `filter`: whether it passed, and what it said.
pub fn command(dir: &Path, words: &[String], filter: &str) -> Result<(bool, String), String> {
    command_in(dir, words, filter, None)
}

/// `command`, cargo building in the folder `built`, when one is given.
pub fn command_in(dir: &Path, words: &[String], filter: &str, built: Option<&Path>) -> Result<(bool, String), String> {
    let words: Vec<String> = words.iter().map(|w| w.replace("{filter}", filter)).collect();
    let program = match words[0].as_str() {
        "cargo" => std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string()),
        other => other.to_string(),
    };
    let mut run = std::process::Command::new(&program);
    run.args(&words[1..]).current_dir(dir).env("CARGO_TERM_COLOR", "never");
    if let Some(built) = built {
        run.env("CARGO_TARGET_DIR", std::path::absolute(built).unwrap_or_else(|_| built.to_path_buf()));
    }
    // The stack of the tests' threads, as `[toolchain] stack` asks,
    // unless the environment says its own.
    let stack = STACK.load(std::sync::atomic::Ordering::Relaxed);
    if stack > 0 && std::env::var_os("RUST_MIN_STACK").is_none() {
        run.env("RUST_MIN_STACK", stack.to_string());
    }
    let out = run
        .output()
        .map_err(|e| format!("cannot run `{}` in {}: {e}", words.join(" "), dir.display()))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
    Ok((out.status.success(), text))
}

/// Rust Mitra writes, put through the toolchain's `format` (its text on
/// standard input, the formatted text on standard output), run in `dir`
/// so that the formatter reads the configuration the checks will.
pub fn formatted(dir: &Path, toolchain: &Toolchain, text: &str) -> Result<String, String> {
    use std::io::Write;
    let shown = toolchain.format.join(" ");
    let mut child = std::process::Command::new(&toolchain.format[0])
        .args(&toolchain.format[1..])
        .current_dir(dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run `{shown}` (`format` of `[toolchain.{}]`): {e}", toolchain.language))?;
    let mut input = child.stdin.take().ok_or_else(|| format!("cannot write to `{shown}`"))?;
    let given = text.to_string();
    let writer = std::thread::spawn(move || input.write_all(given.as_bytes()));
    let out = child.wait_with_output().map_err(|e| format!("cannot run `{shown}`: {e}"))?;
    let _ = writer.join();
    match out.status.success() {
        true => Ok(String::from_utf8_lossy(&out.stdout).to_string()),
        false => Err(format!("`{shown}` (`format` of `[toolchain.{}]`) refused the code Mitra wrote:\n{}", toolchain.language, String::from_utf8_lossy(&out.stderr))),
    }
}

/// The toolchain's checks on a crate where no agent writes: what each
/// that fails says of it (G012, Mitra's). A check that fails on no file
/// of the crate could not run: said as an error.
pub fn mitra_checks(dir: &Path, toolchain: &Toolchain) -> Result<(Vec<(String, String)>, Vec<(String, String)>), String> {
    let (mut found, mut yours) = (vec![], vec![]);
    for check in &toolchain.checks {
        let (ok, text) = command(dir, check, "")?;
        if ok {
            continue;
        }
        let blocks = check_blocks(dir, &text);
        let theirs: Vec<String> = blocks.iter().filter(|(file, _)| outside(file)).map(|(_, b)| b.clone()).collect();
        let mine: Vec<String> = blocks.iter().filter(|(file, _)| !file.is_empty() && !outside(file)).map(|(_, b)| b.clone()).collect();
        if mine.is_empty() && theirs.is_empty() {
            return Err(format!("the check `{}` of `[toolchain.{}]` fails on no file of the crate:\n{}", check.join(" "), toolchain.language, text.trim_end()));
        }
        if !mine.is_empty() {
            found.push((check.join(" "), mine.join("\n\n")));
        }
        if !theirs.is_empty() {
            yours.push((check.join(" "), theirs.join("\n\n")));
        }
    }
    Ok((found, yours))
}

/// A file outside the crate: your code it builds where it is (`#[path]`).
fn outside(file: &str) -> bool {
    file.starts_with('/') || file.starts_with("..") || file.contains(":\\")
}

/// What a failing check said, a block each, each with the file of the
/// crate it is about (`src/generated/ID.rs` the agent's, every other
/// Mitra's): a compiler's or a linter's message (`error…`, `warning…`,
/// its `--> file:line`), or a formatter's (`Diff in file:line`).
pub fn check_blocks(dir: &Path, text: &str) -> Vec<(String, String)> {
    let mut blocks: Vec<String> = vec![];
    for line in text.lines() {
        let starts = line.starts_with("error") || line.starts_with("warning") || line.starts_with("Diff in ");
        let summary = line.starts_with("error: could not compile")
            || line.starts_with("error: aborting")
            || line.starts_with("warning: build failed")
            || (line.starts_with("warning: `") && line.contains("generated"))
            || line.starts_with("error: Could not compile");
        if starts {
            blocks.push(String::new());
            if summary {
                continue;
            }
        }
        if let Some(b) = blocks.last_mut() {
            if !b.is_empty() || starts {
                b.push_str(line);
                b.push('\n');
            }
        }
    }
    let shown = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    blocks
        .into_iter()
        .filter(|b| !b.trim().is_empty())
        .map(|b| {
            let b = b.replace(&format!("{}/", shown.display()), "").replace(&format!("{}/", dir.display()), "");
            let file = b
                .lines()
                .find_map(|l| {
                    let l = l.trim_start();
                    l.strip_prefix("--> ").or_else(|| l.strip_prefix("Diff in ")).map(|r| r.split(':').next().unwrap_or("").to_string())
                })
                .unwrap_or_default();
            (file, b.trim_end().to_string())
        })
        .collect()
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
            // The rows it printed before are explain's to read, not why it failed.
            let next = lines.next().unwrap_or_default();
            if !next.starts_with("mitra: row ") && !next.starts_with("mitra: given ") {
                said.push(next.to_string());
            }
        }
        let said: Vec<String> = said.into_iter().filter(|l| !l.starts_with("note: run with")).collect();
        out.push((name.to_string(), said.join("\n").trim().to_string()));
    }
    out
}

/// What the code written is held to besides its facts: the toolchain's
/// checks (mitra.toml's `[toolchain]`), each a command to run on it.
fn checked_by(toolchain: &Toolchain) -> String {
    // What binds the code, and what does not (ouivibe's 52, the user's:
    // comments are no part of the trust contract, never parsed).
    let binds = "What binds the code is the model's facts, claims and evals, each checked; its comments guide you and are checked by nothing. Where a comment says more than they do (a text to write, a limit), keep to it exactly, and say so: what it asks that nothing checks is worth a fact in the model.\n\n";
    binds.to_string()
        + &match toolchain.checks.is_empty() {
        true => String::new(),
        false => format!(
            "Rust is held to the checks of `[toolchain.{}]` (mitra.toml), as the code Mitra writes is: {}. Run them in the crate before `--continue`; what one says of your file fails the task.\n\n",
            toolchain.language,
            toolchain.checks.iter().map(|c| format!("`{}`", c.join(" "))).collect::<Vec<_>>().join(", ")
        ),
    }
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
    crates: &Crates,
) -> String {
    if t.record {
        return record_text(t, code_file, errors, attempts, stale, again, crates);
    }
    if !t.draft.is_empty() {
        return override_text(t, code_file, slice, errors, attempts, waits, stale, again, crates);
    }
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
        s.push_str(&format!("The model of this function changed since its code was accepted: this task is the new one. The code is kept: read it against the model below, change what it asks, then take out the file's first line, `{REOPENED}`.\n\n"));
    }
    if !t.why.is_empty() {
        s.push_str(&format!("Its part is tied to code of yours, but {}: it is generated here.\n\n", t.why));
    }
    s.push_str(&checked_by(crates.toolchain));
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
    s.push_str(&crates_text(crates));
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
        s.push_str("## Not checked yet\n\nIts code is written and builds, but its facts reach a function still to write (or held back by its own fault): it is checked on the next run.\n\n");
    }
    if !errors.is_empty() {
        s.push_str(&format!("## What failed (attempt {attempts})\n\nThe code written last did not pass. Fix it:\n\n"));
        for e in errors {
            s.push_str(&format!("```\n{}\n```\n\n", e.trim_end()));
        }
    }
    s
}

/// The task of an override: a function with a body, its code written
/// instead of compiled, the body the oracle it must agree with.
#[allow(clippy::too_many_arguments)]
fn override_text(t: &Task, code_file: &Path, slice: Option<&Slice>, errors: &[String], attempts: u32, waits: bool, stale: bool, again: &str, crates: &Crates) -> String {
    let mut s = format!("# Override `{}`\n\n", t.path);
    s.push_str(&format!(
        "`{}` has a body in the model, which Mitra compiles to Rust. It is overridden (`--override`): write its code yourself, in `{}`, as Rust a person would write (idiom, speed, the API of a crate). Keep its signature as it is; use the crate's types (`src/lib.rs` beside it, written by Mitra: read it, do not change it). Say why on a line `// why: …` of the file.\n\nThe body stays the model's answer: your code must give what it gives, wherever it is run. Start from the Rust Mitra compiles below, or from nothing.\n\nChange no other file. When it is written, run:\n\n    {again}\n\nTo give it back to the compiled body, run the command with `--compile {}`.\n\n",
        t.path,
        code_file.display(),
        t.path
    ));
    if !t.why.is_empty() {
        s.push_str(&format!("It is overridden because the Rust Mitra compiles from its body fails a check of the toolchain:\n\n```\n{}\n```\n\n", t.why.trim_end()));
    }
    if stale {
        s.push_str(&format!("The model of this function changed since its code was accepted: the code is kept and held to the new body. Read it against the body below, change what it asks, then take out the file's first line, `{REOPENED}`.\n\n"));
    }
    s.push_str(&checked_by(crates.toolchain));
    s.push_str(&format!("## The signature\n\n```rust\n{}\n```\n\n", t.signature));
    if let Some(sl) = slice {
        s.push_str(&format!("## The body (`{}`)\n\n```mitra\n{}\n```\n\n", sl.at, sl.text.trim_end()));
        if !sl.claims.is_empty() {
            s.push_str("## Its claims\n\n");
            for c in &sl.claims {
                s.push_str(&format!("- {c}\n"));
            }
            s.push('\n');
        }
    }
    s.push_str(&format!(
        "## The Rust Mitra compiles from it\n\nA method of the library (`self` is `this` in your signature):\n\n```rust\n{}\n```\n\n",
        t.draft.trim_end()
    ));
    s.push_str(&crates_text(crates));
    s.push_str("## How it is checked\n\nThe crate must build, the toolchain's checks must pass on it, and each of these runs as a test of your code:\n\n");
    for (name, _, shown) in &t.facts {
        s.push_str(&format!("- `{shown}` (`mitra_facts::{name}`)\n"));
    }
    for u in &t.untested {
        s.push_str(&format!("- not run yet: `{u}`\n"));
    }
    s.push_str("\nThe tests of the evals blocks that reach it run on the whole crate once every task is written.\n\n");
    if waits {
        s.push_str("## Not checked yet\n\nIts code is written and builds, but its tests reach a function still to write: it is checked on the next run.\n\n");
    }
    if !errors.is_empty() {
        s.push_str(&format!("## What failed (attempt {attempts})\n\nThe code written last did not pass. Fix it:\n\n"));
        for e in errors {
            s.push_str(&format!("```\n{}\n```\n\n", e.trim_end()));
        }
    }
    s
}

/// The task of a type: a record whose fields the model leaves open.
fn record_text(t: &Task, code_file: &Path, errors: &[String], attempts: u32, stale: bool, again: &str, crates: &Crates) -> String {
    let mut s = format!("# Write the type `{}`\n\n", t.path);
    s.push_str(&format!(
        "The model leaves the fields of `{}` open (`record;`, or `..` after those it states): what it holds is the code's choice, a connection or a client for an environment. Write it as Rust, in `{}`: keep its name, and give it `Clone`, `Debug` and `PartialEq` (the library's values need them: derive them, or write them by hand for a field that has none). Use the crate's types (`src/lib.rs`, written by Mitra: read it, do not change it).\n\nThe functions of the model that make it or read it are tasks too: what they must do says what it must hold.\n\nChange no other file. When it is written, run:\n\n    {again}\n\n",
        t.path,
        code_file.display()
    ));
    if stale {
        s.push_str(&format!("The model of this type changed since its code was accepted: this task is the new one. The code is kept: read it against the model below, change what it asks, then take out the file's first line, `{REOPENED}`.\n\n"));
    }
    s.push_str(&checked_by(crates.toolchain));
    s.push_str(&format!("## The type\n\n```rust\n{} {{ … }}\n```\n\n", t.signature));
    if !t.untested.is_empty() {
        s.push_str("The model states these fields (`record { …, .. }`): the type holds each, public, as written here; the rest is yours.\n\n");
        for f in &t.untested {
            s.push_str(&format!("- `{f}`\n"));
        }
        s.push('\n');
    }
    s.push_str(&crates_text(crates));
    s.push_str("## How it is checked\n\nThe crate must build with it: nothing else of the model reads its fields.\n\n");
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

#[cfg(test)]
mod tests {
    use super::*;

    /// An error in a function Mitra wrote: its body put out, a panic in
    /// its place; an error in a signature is not held.
    #[test]
    fn a_fault_in_the_library_is_held_to_its_function() {
        let lib = "impl Wc {\n    pub fn lines(t: String) -> BigInt {\n        wrong(t)\n    }\n    pub fn shown(n: BigInt) -> String {\n        n.to_string()\n    }\n}\n";
        let mut copy = Copy { cargo_toml: String::new(), from: PathBuf::new(), to: PathBuf::new(), stubs: BTreeMap::new(), build: vec![], lib: lib.to_string(), gutted: vec![] };
        assert!(copy.gut(&["error[E0425]: cannot find function `wrong`\n --> src/lib.rs:3:9".to_string()]));
        assert_eq!(copy.gutted[0].0, "lines");
        assert!(copy.lib.contains("    pub fn lines(t: String) -> BigInt {\n        todo!(\"mitra generate: G006: Mitra wrote `lines` wrong\")\n    }\n    pub fn shown"), "{}", copy.lib);
        // The same function again: not held.
        assert!(!copy.gut(&["error: x\n --> src/lib.rs:3:9".to_string()]));
        // A signature: not held.
        assert!(!copy.gut(&["error: y\n --> src/lib.rs:5:5".to_string()]));
        // Elsewhere: not held.
        assert!(!copy.gut(&["error: z\n --> src/bin/wc.rs:1:1".to_string()]));
    }
}

#[cfg(test)]
mod merged {
    /// The agent's lines carried onto Mitra's new base: added ones kept in
    /// their table, taken out ones left out, Mitra's new ones in.
    #[test]
    fn the_agents_cargo_lines_are_carried_onto_a_new_base() {
        let old = "[package]\nname = \"wc\"\n\n[dependencies]\nmitra-std = { path = \"/s\" }\nitoa = \"1\"\n";
        let current = "[package]\nname = \"wc\"\n\n[dependencies]\nmitra-std = { path = \"/s\" }\nnum = { version = \"0.4\", features = [\"std\"] }\n\n[profile.dev]\nopt-level = 1\n";
        let new = "[package]\nname = \"wc\"\n\n[[bin]]\nname = \"wc\"\n\n[dependencies]\nmitra-std = { path = \"/s\" }\nitoa = \"1\"\n";
        assert_eq!(
            super::merge(old, current, new),
            "[package]\nname = \"wc\"\n\n[[bin]]\nname = \"wc\"\n\n[dependencies]\nmitra-std = { path = \"/s\" }\nnum = { version = \"0.4\", features = [\"std\"] }\n\n[profile.dev]\nopt-level = 1\n"
        );
    }
}
