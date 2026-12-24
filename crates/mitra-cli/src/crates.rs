//! The crates of `[generate.crates]`, and which is built on which
//! (ouivibe's 68). A part of the model is written by one crate: the first
//! listed that has it, the crate of the project's own model last. A crate
//! that shares a part with one before it is built on that one: it uses its
//! types and its functions, and writes neither again. So the crates are
//! written in that order, and one waits while a function of a crate it is
//! built on is still to write. Whatever the order in mitra.toml, a crate
//! whose model includes the file another is written from comes after it.

use mitra_lang::model::Model;
use mitra_store::settings::{Crate, Settings};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::io::Write;
use std::process::ExitCode;

/// A listed crate, as its model reads.
pub struct Listed {
    pub krate: Crate,
    /// Its parts, each with the file it is read from.
    parts: BTreeSet<(String, String)>,
    /// The records and enums it has, and their fields: what
    /// `[generate.attributes]` may name.
    pub types: BTreeSet<String>,
    /// Its functions, the tests of its evals blocks among them.
    functions: BTreeSet<String>,
}

/// The crates `[generate.crates]` lists, as each reads. One whose model
/// does not read uses none: its own run says why.
pub fn listed(root: &Path, settings: &Settings) -> Vec<Listed> {
    let read = |c: &Crate| -> Option<Model> {
        let at = root.join(&c.model);
        let source = std::fs::read_to_string(&at).ok()?;
        let project = mitra_store::project::project(root, &at, &settings.project.exclude);
        mitra_lang::parse::load(&source, &project, &settings.parse).ok()
    };
    let listed: Vec<Listed> = settings
        .generate
        .crates
        .iter()
        .map(|c| {
            let model = read(c);
            Listed {
                krate: c.clone(),
                parts: model.as_ref().map(|m| parts(m, &c.model)).unwrap_or_default(),
                types: model.as_ref().map(types).unwrap_or_default(),
                functions: model.iter().flat_map(|m| &m.parts).flat_map(|p| p.functions.iter().map(|f| format!("{}::{}", p.name, f.name))).collect(),
            }
        })
        .collect();
    in_order(listed)
}

/// `listed`, each after those whose file its model includes, and else as
/// mitra.toml lists them. Two that include each other keep that order.
fn in_order(mut listed: Vec<Listed>) -> Vec<Listed> {
    let mut out: Vec<Listed> = vec![];
    while !listed.is_empty() {
        let waits = |c: &Listed| listed.iter().any(|o| c.includes(&o.krate.model) && !o.includes(&c.krate.model) && o.krate.key != c.krate.key);
        let next = listed.iter().position(|c| !waits(c)).unwrap_or(0);
        out.push(listed.remove(next));
    }
    out
}

impl Listed {
    /// Whether its model reads the file at `own`.
    fn includes(&self, own: &str) -> bool {
        self.parts.iter().any(|(_, file)| file == plain(own))
    }
}

/// The parts of a model read at `own`, each with its file; std's aside.
fn parts(model: &Model, own: &str) -> BTreeSet<(String, String)> {
    let file = |p: &mitra_lang::model::Part| p.file.clone().unwrap_or_else(|| plain(own).to_string());
    model.parts.iter().map(|p| (p.name.clone(), file(p))).filter(|(_, f)| !f.starts_with("std/")).collect()
}

/// What the crates a model is built on write of it, and what
/// the others name.
#[derive(Default)]
pub struct Built {
    /// Each item they write, by its path in the model: its place, as a tie
    /// says it (`gen/rules/src/lib.rs/Rules/judge`).
    pub places: BTreeMap<String, String>,
    /// The functions of their models, tests of evals blocks among them.
    pub functions: BTreeSet<String>,
    /// The labelled tuples they write, each with its crate's name in Rust.
    pub labelled: BTreeMap<String, String>,
    /// The crates themselves, as Cargo names them.
    pub packages: Vec<String>,
    /// The types of every crate listed (`[generate.attributes]`).
    pub types: BTreeSet<String>,
}

/// `Built`, of the crates `used`, `ties` what the code ties.
pub fn built(root: &Path, model: &Model, all: &[Listed], used: &[&Listed], ties: &[mitra_lang::model::Tie]) -> Built {
    let mut b = Built { types: all.iter().flat_map(|l| l.types.iter().cloned()).collect(), ..Built::default() };
    for u in used {
        let lib = format!("{}/src/lib.rs", plain(&u.krate.out).trim_end_matches('/'));
        let text = std::fs::read_to_string(root.join(&lib)).unwrap_or_default();
        let package = u.krate.name.as_ref().unwrap_or(&u.krate.key);
        let module = package.replace('-', "_");
        b.packages.push(package.clone());
        for t in ties {
            let place = t.at.path.join("/");
            if place.starts_with(&format!("{lib}/")) {
                b.places.insert(t.item.to_string(), place);
            }
        }
        // A type whose code is a task's is named there, with no tie.
        let records = model.parts.iter().flat_map(|p| &p.records);
        for r in records {
            let id = mitra_lang::emit::task_id(&r.name);
            if let Some((_, rest)) = text.split_once(&format!("pub use generated::{id}::")) {
                b.places.insert(r.name.clone(), format!("{lib}/{}", rest.split(';').next().unwrap_or("").trim()));
            }
        }
        for line in text.lines() {
            let name = line.strip_prefix("pub struct Labelled").and_then(|l| l.split('<').next());
            let taken = line.strip_prefix("pub use ").and_then(|l| l.trim_end_matches(';').split_once("::Labelled")).map(|(_, n)| n);
            if let Some(name) = name.or(taken) {
                b.labelled.entry(format!("Labelled{name}")).or_insert(module.clone());
            }
        }
        b.functions.extend(u.functions.iter().cloned());
    }
    b
}

/// Each record and enum of a model, by path, and each field.
pub fn types(model: &Model) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    for p in &model.parts {
        let records = p.records.iter().map(|r| (&r.name, r.fields.as_deref().unwrap_or_default()));
        for (name, fields) in records.chain(p.enums.iter().map(|e| (&e.name, &[][..]))) {
            let path = match *name == p.name {
                true => p.name.clone(),
                false => format!("{}::{}", p.name, mitra_lang::model::own(name)),
            };
            all.extend(fields.iter().map(|(f, _)| format!("{path}::{f}")));
            all.insert(path);
        }
    }
    all
}

/// `model`, a path as mitra.toml writes it, as the project names it.
fn plain(model: &str) -> &str {
    model.trim_start_matches("./")
}

/// The crates, before `all[at]` in order, that share a part with it: each
/// the first to have that part. The project's own model is after `all`.
fn used(all: &[Listed], at: usize, own: &BTreeSet<(String, String)>) -> Vec<usize> {
    let mut seen: BTreeSet<&(String, String)> = BTreeSet::new();
    let shares = |k: &usize| all[*k].parts.iter().filter(|p| own.contains(p)).filter(|p| seen.insert(p)).count() > 0;
    (0..at).filter(shares).collect()
}

/// The crates the model this run writes is built on: `model`, read at
/// `own`, is the crate `key`, or the project's own when none.
pub fn used_by<'a>(all: &'a [Listed], key: Option<&str>, own: &str, model: &Model) -> Vec<&'a Listed> {
    let at = all.iter().position(|c| Some(c.krate.key.as_str()) == key).unwrap_or(all.len());
    let own_parts = parts(model, own);
    // One that includes the project's own model is no crate below it.
    used(all, at, &own_parts).into_iter().map(|k| &all[k]).filter(|c| key.is_some() || !c.includes(own)).collect()
}

/// The Rust files of the crate written, and whether a function of it is
/// still to write; `None` when it is not written.
pub fn written(root: &Path, c: &Crate) -> Option<(Vec<PathBuf>, bool)> {
    let src = root.join(&c.out).join("src");
    if !src.join("lib.rs").is_file() {
        return None;
    }
    let mut files = vec![];
    mitra_rust_reader::run::rust_files(&src, &mut files).ok()?;
    // Only what the crate builds: a file whose function got a body in
    // Mitra since is in no `mod`.
    let generated = src.join("generated");
    let mods = std::fs::read_to_string(generated.join("mod.rs")).unwrap_or_default();
    files.retain(|f| {
        let name = f.file_stem().unwrap_or_default().to_string_lossy();
        !f.starts_with(&generated) || mods.contains(&format!("pub mod {name};"))
    });
    let left = files.iter().any(|f| std::fs::read_to_string(f).is_ok_and(|t| crate::tasks::to_write(&t)));
    Some((files, left))
}

/// What one command writes, crate by crate: how each ended.
pub struct Runs<'a> {
    pub all: &'a [Listed],
    pub root: &'a Path,
    /// The command's own arguments.
    pub args: &'a [String],
    pub ended: BTreeMap<usize, u8>,
}

impl Runs<'_> {
    /// The crates `on`, those the project's own model is built on, each
    /// after those it is built on; whether every one is written, and
    /// nothing left of them.
    pub fn first(&mut self, on: &[&Listed]) -> bool {
        let mut todo: Vec<usize> = (0..self.all.len()).filter(|k| on.iter().any(|u| u.krate.key == self.all[*k].krate.key)).collect();
        let mut of = BTreeSet::new();
        while let Some(k) = todo.pop() {
            if of.insert(k) {
                todo.extend(used(self.all, k, &self.all[k].parts));
            }
        }
        of.iter().for_each(|k| self.run(*k));
        of.iter().all(|k| self.ended[k] == 0)
    }

    /// Every other crate listed.
    pub fn rest(&mut self) {
        for k in 0..self.all.len() {
            if !self.ended.contains_key(&k) {
                self.run(k);
            }
        }
    }

    /// How the command ends: as the worst of its crates, `own` the one
    /// of its own model.
    pub fn code(&self, own: ExitCode) -> ExitCode {
        let all = self.ended.values().map(|c| ExitCode::from(*c));
        crate::worst(all.chain([own]).collect())
    }

    /// `mitra generate MODEL --out OUT --crate KEY`, with this run's
    /// `--continue`, `--clean`, `--code` and `--store` (gap 46).
    fn run(&mut self, k: usize) {
        let c = &self.all[k].krate;
        out!("generate: the crate `{}` of mitra.toml ({} into {})", c.key, c.model, c.out);
        let on = used(self.all, k, &self.all[k].parts);
        if let Some(u) = on.iter().find(|u| self.ended.get(u).is_some_and(|e| *e != 0)) {
            out!("{}\n", waits(&format!("`{}`", c.key), &self.all[*u].krate));
            self.ended.insert(k, 3);
            return;
        }
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("mitra"));
        let shown = |p: &str| self.root.join(p).display().to_string();
        let mut child: Vec<String> = ["generate", &shown(&c.model), "--out", &shown(&c.out), "--crate", &c.key].map(str::to_string).to_vec();
        let mut it = self.args.iter();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--continue" if crate::tasks::started(&self.root.join(format!(".mitra/generate-{}", c.key)), &self.root.join(&c.out)) => child.push(a.clone()),
                "--clean" => child.push(a.clone()),
                "--code" | "--store" => {
                    child.push(a.clone());
                    child.extend(it.next().cloned());
                }
                _ => {}
            }
        }
        let _ = std::io::stdout().flush();
        let code = std::process::Command::new(&exe).args(&child).status().ok().and_then(|s| s.code()).unwrap_or(1);
        out!("");
        self.ended.insert(k, u8::try_from(code).unwrap_or(1));
    }
}

/// Why nothing is written of `who`: a crate it uses comes first.
pub fn waits(who: &str, on: &Crate) -> String {
    format!("generate: {who} is not written yet: it is built on the crate `{}` ({}), which comes first", on.key, on.out)
}
