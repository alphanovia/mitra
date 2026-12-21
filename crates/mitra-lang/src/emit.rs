//! The Rust emitter of `mitra generate` (review/generate-design.md, step
//! P3): the plan's library written as one Rust file, and each `main` a
//! program on it (written by the command). Each body to compile
//! is written from the read model, the program's intermediate form
//! (`Expression<Op>`); each function tied to code calls that code, the
//! file holding it included as a module (`#[path]`); each function to
//! generate is a `todo!` until the generating back end writes it (P5),
//! listed loud. Std's contracts and environments, `integer` and
//! `rational` are `mitra-std`'s.
//!
//! The code need not read as the model does (the user's rule: a body
//! means the same result, not the same writing); it is written plainly,
//! every value owned and cloned where it is read. A form the emitter does
//! not write yet is refused (G004), never written wrong.

use crate::catalogue::{Error, G004};
use crate::expression::{Arg, Expression};
use crate::model::{Function, Kind, Model, Part, Path};
use crate::plan::{Plan, Way};
use crate::simulation::{Machine, Op, Type};
use std::collections::{BTreeMap, BTreeSet};

/// The Rust library, the entries of its programs, and what refuses it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Emitted {
    /// The library: every part of the model (`src/lib.rs`).
    pub rust: String,
    /// Each `main`, by its path in the model, and the Rust path of the
    /// function in the library (`Wc::main`): a program each.
    pub mains: Vec<(String, String)>,
    pub refused: Vec<Error>,
    /// The functions left to generate: a task each, its code a file of
    /// its own that the library calls (`src/generated/ID.rs`).
    pub tasks: Vec<Task>,
    /// Each function linked to the user's code: its facts and claims as
    /// tests of that code (the module `mitra_links`), and those not
    /// written as tests, with why.
    pub links: Vec<Task>,
    /// Each test of an evals block, as Rust tests of the whole crate on
    /// the world its block plays (the module `mitra_evals`), and those
    /// not written, with why.
    pub evals: Vec<Task>,
}

/// A function to generate, as a task for whoever writes it (an agent of
/// the harness `mitra generate` runs in; the user's shape, 2026-12-19):
/// the file its code goes in, the signature that code keeps, and the
/// facts of the model that its code is tested on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    /// Its path in the model, `Wc::lines`.
    pub path: String,
    /// Its name as a file and a module, `wc__lines`.
    pub id: String,
    /// Why it is to generate when its part is tied: the part's code has
    /// no function of its name. Empty otherwise.
    pub why: String,
    /// The Rust signature its code keeps: a free function, its part's
    /// value first (`this: &Light`) when it takes `self`.
    pub signature: String,
    /// Its facts as Rust tests: each test's name, its body, and the fact
    /// as the model writes it.
    pub facts: Vec<(String, String, String)>,
    /// Its facts not written as tests, each with why. Of a type to
    /// write, the fields the model states it holds (`pub a: T`).
    pub untested: Vec<String>,
    /// A type to write, not a function: a record whose fields the model
    /// leaves open. Its signature is `pub struct Name`.
    pub record: bool,
}

struct Cx<'a> {
    model: &'a Model,
    names: BTreeMap<String, String>,
    /// Labelled tuples met, by their labels: each a struct.
    labelled: BTreeSet<Vec<String>>,
    /// The functions that take `self`, by path.
    methods: BTreeSet<String>,
    /// Each function tied to code: the module and the item path there.
    links: BTreeMap<String, (String, String)>,
    /// Which inputs each linked function's code takes by reference.
    borrows: &'a BTreeMap<String, Vec<String>>,
    refused: Vec<Error>,
    at: String,
    /// The functions linked to the user's code, their tests.
    checks: Vec<Task>,
    /// The tests of the evals blocks, as Rust tests on a played world.
    evals: Vec<Task>,
    /// The items tied to a file that is no Rust (`deploy/compose.yaml`),
    /// which a checker judges (ouivibe's 41): what they give is the
    /// file's, neither compiled nor generated.
    judged: BTreeSet<String>,
    /// Which inputs each function the library writes takes lent: a list,
    /// a text, a record (ouivibe's 31: a caller lends, never copies).
    lends: BTreeMap<String, Vec<bool>>,
}

impl Cx<'_> {
    fn no(&mut self, what: &str) -> String {
        let message = format!("`{}` holds {what}, which the Rust emitter does not write yet", self.at);
        if !self.refused.iter().any(|e| e.message == message) {
            self.refused.push(Error { code: G004, at: path_of(&self.at), message });
        }
        "unimplemented!()".to_string()
    }

    /// A model name as a Rust type name: its last segment when no other
    /// type or part ends with it, else the whole path with `_`.
    fn name(&self, n: &str) -> String {
        self.names.get(n).cloned().unwrap_or_else(|| n.replace("::", "_"))
    }

    /// The Rust path of the code a tie names for the item at `path`: its
    /// own tie, or that of a part around it tied whole.
    /// Whether `path`, or a part around it, is tied to a file a checker
    /// judges.
    fn is_judged(&self, path: &str) -> bool {
        self.judged.contains(path) || path.rsplit_once("::").is_some_and(|(part, _)| self.is_judged(part))
    }

    fn linked(&self, path: &str) -> Option<String> {
        if let Some((module, item)) = self.links.get(path) {
            return Some(join_path(&[module, item]));
        }
        let (part, own) = path.rsplit_once("::")?;
        let around = self.linked(part)?;
        Some(join_path(&[&around, own]))
    }
}

fn join_path(segs: &[&str]) -> String {
    segs.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("::")
}

fn path_of(p: &str) -> Path {
    Path::to(&p.split("::").collect::<Vec<_>>())
}

fn std_part(p: &Part) -> bool {
    p.file.as_deref().is_some_and(|f| f.starts_with("std/"))
}

/// The program of `plan`, from `model`; `ties` the code a tie names for
/// each path (`src/hand.rs/lines`), read from `root`.
/// `crates` names, for a file of a library crate the program depends on
/// (`src/harness/care.rs`), its module there (`assistant::harness::care`):
/// code tied there is called through the crate, and other code is taken
/// in where it is (`#[path]`). `borrows` names, for a linked function,
/// which of its inputs (`self` left out) the code takes by reference
/// (`&str`, `&[T]`): those are lent, the others given.
pub fn emit(
    model: &Model,
    plan: &Plan,
    ties: &BTreeMap<String, String>,
    crates: &BTreeMap<String, String>,
    borrows: &BTreeMap<String, Vec<String>>,
    root: &str,
) -> Emitted {
    // Names: last segment when unique.
    let mut all: Vec<String> = vec![];
    for p in &model.parts {
        all.push(p.name.clone());
        all.extend(p.records.iter().map(|r| r.name.clone()));
        all.extend(p.enums.iter().map(|e| e.name.clone()));
    }
    for c in &model.contracts {
        all.push(c.name.clone());
    }
    all.sort();
    all.dedup();
    let last = |n: &str| n.rsplit("::").next().unwrap_or(n).to_string();
    let mut names = BTreeMap::new();
    for n in &all {
        let l = last(n);
        let alike = all.iter().filter(|m| last(m) == l).count();
        names.insert(n.clone(), if alike == 1 { l } else { n.replace("::", "_") });
    }
    let mut methods = BTreeSet::new();
    for p in &model.parts {
        for f in &p.functions {
            if f.takes.first().is_some_and(|(n, _)| n == "self") {
                methods.insert(format!("{}::{}", p.name, strip_instance(&f.name)));
            }
        }
    }
    // Items tied to a file that is no Rust: a checker's.
    let judged: BTreeSet<String> = ties
        .iter()
        .filter(|(_, place)| {
            let segs: Vec<&str> = place.split('/').collect();
            !segs.iter().any(|s| s.ends_with(".rs")) && segs.iter().any(|s| s.contains('.') && !s.starts_with('.'))
        })
        .map(|(item, _)| item.clone())
        .collect();
    // Modules of the code ties name.
    let mut modules: BTreeMap<String, String> = BTreeMap::new();
    let mut links = BTreeMap::new();
    for (item, place) in ties {
        let segs: Vec<&str> = place.split('/').collect();
        let Some(k) = segs.iter().position(|s| s.ends_with(".rs")) else { continue };
        let file = segs[..=k].join("/");
        let module = match crates.get(&file) {
            Some(module) => module.clone(),
            None => {
                let module = format!("tied_{}", file.trim_end_matches(".rs").replace(['/', '-', '.'], "_"));
                modules.insert(file, module.clone());
                module
            }
        };
        links.insert(item.clone(), (module, segs[k + 1..].join("::")));
    }
    // A list, a text or a record is lent to a function the library writes
    // (not one a contract asks, whose signature is the contract's).
    let mut lends = BTreeMap::new();
    for p in &model.parts {
        let in_impl: BTreeSet<&str> = p.implements.iter().flat_map(|i| i.functions.iter().map(|f| f.as_str())).collect();
        for f in p.functions.iter().filter(|f| !in_impl.contains(f.name.as_str())) {
            let heavy = |t: &Type| matches!(t, Type::Seq(_) | Type::Encoded(_)) || matches!(t, Type::Record(r) if !r.name.is_empty());
            let lent: Vec<bool> = f.takes.iter().map(|(n, t)| n != "self" && heavy(t)).collect();
            if lent.iter().any(|l| *l) {
                lends.insert(format!("{}::{}", p.name, strip_instance(&f.name)), lent);
            }
        }
    }
    let mut cx = Cx { model, names, labelled: BTreeSet::new(), methods, links, borrows, refused: vec![], at: String::new(), checks: vec![], evals: vec![], lends, judged };
    let mut out = String::new();
    let mut todo: Vec<Task> = vec![];
    let mut body = String::new();

    // Contracts of the model: traits.
    for c in &model.contracts {
        if STD_CONTRACTS.contains(&c.name.as_str()) {
            continue;
        }
        cx.at = c.name.clone();
        // A contract tied to a trait of the user's code is that trait.
        if let Some(code) = cx.linked(&c.name) {
            body.push_str(&format!("pub use {code} as {};\n\n", cx.name(&c.name)));
            continue;
        }
        body.push_str(&format!("pub trait {} {{\n", cx.name(&c.name)));
        for s in &c.functions {
            let takes: Vec<String> =
                s.takes.iter().map(|(n, t)| if n == "self" { "&self".to_string() } else { format!("{}: {}", ident(n), ty(&mut cx, t)) }).collect();
            body.push_str(&format!("    fn {}({}) -> {};\n", ident(&s.name), takes.join(", "), ty(&mut cx, &s.gives.1)));
        }
        body.push_str("}\n\n");
    }

    let way: BTreeMap<&str, Way> = plan.steps.iter().map(|s| (s.path.as_str(), s.way)).collect();
    for part in &model.parts {
        if std_part(part) {
            // A std type tied to the user's own (the user's choice,
            // 2026-12-19): the user's, in place of mitra-std's.
            let names = part.records.iter().map(|r| &r.name).chain(part.enums.iter().map(|e| &e.name));
            for n in names.filter(|n| **n == part.name) {
                if let Some(code) = cx.linked(n) {
                    body.push_str(&format!("pub use {code} as {};\n\n", cx.name(n)));
                }
            }
            continue;
        }
        cx.at = part.name.clone();
        let rust = cx.name(&part.name);
        // Its data.
        let mut own = false;
        for r in &part.records {
            own |= r.name == part.name;
            // A record tied to code is that code's type.
            // The part's own record is the code its part is tied to.
            let tied = match r.name == part.name {
                true => part.name.clone(),
                false => Path::to(&[&part.name, crate::model::own(&r.name)]).to_string(),
            };
            if let Some(code) = cx.linked(&tied) {
                body.push_str(&format!("pub use {code} as {};\n\n", cx.name(&r.name)));
                continue;
            }
            // A record whose fields the model leaves open (an
            // environment's connection, a client) is a task: whoever
            // writes the code writes its type (the user's target,
            // 2026-12-19: generate writes all the program uses).
            // So is one with `..` (ouivibe's 42): the fields it states, the
            // type must hold, public; the rest is the code's.
            let open = r.fields.as_ref().is_none_or(|fs| fs.iter().any(|(n, _)| n == crate::model::REST));
            if open {
                cx.at = r.name.clone();
                if !r.params.is_empty() {
                    cx.no("a generic opaque record, or one with `..`");
                    continue;
                }
                let rust = cx.name(&r.name);
                let id = task_id(&r.name);
                let stated: Vec<String> =
                    r.fields.iter().flatten().filter(|(n, _)| n != crate::model::REST).map(|(n, t)| format!("pub {}: {}", ident(n), ty(&mut cx, t))).collect();
                body.push_str(&format!("pub use generated::{id}::{rust};\n\n"));
                todo.push(Task { path: r.name.clone(), id, record: true, signature: format!("pub struct {rust}"), untested: stated, ..Task::default() });
                continue;
            }
            let Some(fields) = &r.fields else { continue };
            let params = params(&r.params);
            let fields: Vec<String> = fields
                .iter()
                .map(|(n, t)| match n == crate::model::REST {
                    true => {
                        cx.at = r.name.clone();
                        cx.no("a record with `..`")
                    }
                    false => format!("    pub {}: {},\n", ident(n), ty(&mut cx, t)),
                })
                .collect();
            // A record that holds its values in order is a tuple struct;
            // it is made `Id { 0: x }`, which Rust reads as `Id(x)`.
            if crate::simulation::positional(r.fields.iter().flatten().map(|(n, _)| n.as_str())) {
                let holds: Vec<String> = r.fields.iter().flatten().map(|(_, t)| format!("pub {}", ty(&mut cx, t))).collect();
                body.push_str(&format!("#[derive(Clone, Debug, PartialEq)]\npub struct {}{params}({});\n\n", cx.name(&r.name), holds.join(", ")));
                continue;
            }
            body.push_str(&format!("#[derive(Clone, Debug, PartialEq)]\npub struct {}{params} {{\n{}}}\n\n", cx.name(&r.name), fields.concat()));
        }
        for e in &part.enums {
            own |= e.name == part.name;
            // An enum tied to code is that code's: taken, not written again.
            let tied = match e.name == part.name {
                true => part.name.clone(),
                false => Path::to(&[&part.name, crate::model::own(&e.name)]).to_string(),
            };
            if let Some(code) = cx.linked(&tied) {
                body.push_str(&format!("pub use {code} as {};\n\n", cx.name(&e.name)));
                continue;
            }
            let params = params(&e.params);
            let mut variants = String::new();
            for (k, (v, ts)) in e.variants.iter().enumerate() {
                if ts.iter().any(|t| holds(t, &e.name)) {
                    cx.at = e.name.clone();
                    cx.no("an enum that holds itself (a tree)");
                }
                let ts: Vec<String> = ts.iter().map(|t| ty(&mut cx, t)).collect();
                let named = e.fields.get(k).filter(|f| !f.is_empty());
                match (ts.is_empty(), named) {
                    (true, _) => variants.push_str(&format!("    {v},\n")),
                    (false, Some(fields)) => {
                        let fields: Vec<String> = fields.iter().zip(&ts).map(|(f, t)| format!("{}: {t}", ident(f))).collect();
                        variants.push_str(&format!("    {v} {{ {} }},\n", fields.join(", ")))
                    }
                    (false, None) => variants.push_str(&format!("    {v}({}),\n", ts.join(", "))),
                }
            }
            body.push_str(&format!("#[derive(Clone, Debug, PartialEq)]\npub enum {}{params} {{\n{variants}}}\n\n", cx.name(&e.name)));
        }
        // Its functions: those a contract asks in that contract's impl.
        let in_impl: BTreeMap<&str, &str> = part.implements.iter().flat_map(|i| i.functions.iter().map(move |f| (f.as_str(), i.contract.as_str()))).collect();
        let mut inherent: Vec<(String, String)> = vec![];
        let mut impls: BTreeMap<&str, String> = BTreeMap::new();
        let mut tests_impl: Vec<(String, String)> = vec![];
        for f in &part.functions {
            let path = format!("{}::{}", part.name, f.name);
            let Some(w) = way.get(path.as_str()).copied() else { continue };
            if w == Way::Test {
                let f = model.generics.written(&path).unwrap_or(f);
                cx.at = path.clone();
                evals_test(&mut cx, part, f, &path, &mut tests_impl, &mut todo);
                continue;
            }
            if cx.is_judged(&path) {
                continue;
            }
            let f = model.generics.written(&path).unwrap_or(f);
            cx.at = path.clone();
            let it = function(&mut cx, f, &path, w, &mut todo);
            match in_impl.get(f.name.as_str()) {
                Some(c) => impls.entry(c).or_default().push_str(&written("", &it)),
                None => inherent.push(it),
            }
        }
        if !own && (!inherent.is_empty() || !impls.is_empty()) {
            body.push_str(&format!("#[derive(Clone, Debug, Default, PartialEq)]\npub struct {rust} {{}}\n\n"));
        }
        // A type of another crate (the code its part is tied to) takes no
        // methods of this one: they are a trait's, `{rust}Model`, which
        // the library implements for it.
        let foreign = own && cx.linked(&part.name).is_some();
        if foreign && !inherent.is_empty() {
            let sigs: String = inherent.iter().map(|(sig, _)| format!("    {sig};\n")).collect();
            let text: String = inherent.iter().map(|it| written("", it)).collect();
            body.push_str(&format!("/// `{}` of the model, on the code it is tied to.\npub trait {rust}Model {{\n{sigs}}}\n\nimpl {rust}Model for {rust} {{\n{text}}}\n\n", part.name));
        } else if !inherent.is_empty() {
            let text: String = inherent.iter().map(|it| written("pub ", it)).collect();
            body.push_str(&format!("impl {rust} {{\n{text}}}\n\n"));
        }
        for (c, text) in impls {
            // The user's type and the user's trait: the user's code has
            // the impl, its methods are called there.
            if foreign && cx.linked(c).is_some() {
                continue;
            }
            body.push_str(&format!("impl {} for {rust} {{\n{text}}}\n\n", cx.name(c)));
        }
        // The tests of its evals blocks: functions of tests only.
        if !tests_impl.is_empty() {
            let text: String = tests_impl.iter().map(|it| written("pub(crate) ", it)).collect();
            body.push_str(&format!("#[cfg(test)]\nimpl {rust} {{\n{text}}}\n\n"));
        }
    }
    for labels in cx.labelled.clone() {
        let ps: Vec<String> = (0..labels.len()).map(|k| format!("T{k}")).collect();
        let fields: Vec<String> = labels.iter().zip(&ps).map(|(l, p)| format!("    pub {}: {p},\n", ident(l))).collect();
        body.push_str(&format!(
            "/// A labelled tuple of the model.\n#[derive(Clone, Debug, PartialEq)]\npub struct {}<{}> {{\n{}}}\n\n",
            labelled_name(&labels),
            ps.join(", "),
            fields.concat()
        ));
        // The same items, unlabelled (an `until` step may give them so).
        let items: Vec<String> = labels.iter().enumerate().map(|(k, l)| format!("{}: t.{k}", ident(l))).collect();
        body.push_str(&format!(
            "impl<{ps}> From<({ps},)> for {name}<{ps}> {{\n    fn from(t: ({ps},)) -> Self {{\n        {name} {{ {} }}\n    }}\n}}\n\n",
            items.join(", "),
            ps = ps.join(", "),
            name = labelled_name(&labels)
        ));
    }

    out.push_str("// Written by `mitra generate` from the model: change the model, not this file.\n");
    out.push_str(
        "#![allow(non_snake_case, non_camel_case_types, unused_parens, unused_variables, unused_braces, non_shorthand_field_patterns, unreachable_code, dead_code, clippy::all)]\n\n",
    );
    out.push_str("use mitra_std::*;\n\n");
    for (file, module) in &modules {
        out.push_str(&format!("#[path = \"{root}/{file}\"]\nmod {module};\n"));
    }
    if !modules.is_empty() {
        out.push('\n');
    }
    out.push_str(&body);
    if !todo.is_empty() {
        out.push_str("// The functions and types to generate: each its own file, `src/generated/ID.rs`.\nmod generated;\n");
        let facts: Vec<&(String, String, String)> = todo.iter().flat_map(|t| &t.facts).collect();
        if !facts.is_empty() {
            out.push_str("\n// The facts of the functions to generate, as tests.\n#[cfg(test)]\nmod mitra_facts {\n    use super::*;\n");
            for (name, code, _) in facts {
                out.push_str(&format!("\n    #[test]\n    fn {name}() {{\n        {code}\n    }}\n"));
            }
            out.push_str("}\n");
        }
    }
    let links: Vec<Task> = std::mem::take(&mut cx.checks);
    let tests: Vec<&(String, String, String)> = links.iter().flat_map(|t| &t.facts).collect();
    if !tests.is_empty() {
        out.push_str("\n// The facts and claims of the functions linked to your code, as tests of it.\n#[cfg(test)]\nmod mitra_links {\n    use super::*;\n");
        for (name, code, _) in tests {
            out.push_str(&format!("\n    #[test]\n    fn {name}() {{\n        {code}\n    }}\n"));
        }
        out.push_str("}\n");
    }
    let evals: Vec<Task> = std::mem::take(&mut cx.evals);
    let tests: Vec<&(String, String, String)> = evals.iter().flat_map(|t| &t.facts).collect();
    if !tests.is_empty() {
        out.push_str("\n// The tests of the evals blocks, each on the world its block plays.\n#[cfg(test)]\nmod mitra_evals {\n    use super::*;\n");
        for (name, code, _) in tests {
            out.push_str(&format!("\n    #[test]\n    fn {name}() {{\n        {code}\n    }}\n"));
        }
        out.push_str("}\n");
    }
    let mains = plan
        .entries
        .iter()
        .map(|entry| {
            let (part, f) = entry.rsplit_once("::").unwrap_or(("", entry));
            (entry.clone(), format!("{}::{}", cx.name(part), ident(f)))
        })
        .collect();
    Emitted { rust: out, mains, refused: cx.refused, tasks: todo, links, evals }
}

const STD_CONTRACTS: [&str; 3] = ["Stdio", "Fs", "Clock"];

fn holds(t: &Type, name: &str) -> bool {
    match t {
        Type::Enum(e) => e.name == name || e.variants.iter().any(|(_, ts)| ts.iter().any(|t| holds(t, name))),
        Type::Record(r) => r.fields.iter().any(|(_, t)| holds(t, name)),
        _ => false,
    }
}

fn params(ps: &[(String, crate::simulation::Bound)]) -> String {
    match ps.is_empty() {
        true => String::new(),
        false => format!("<{}>", ps.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>().join(", ")),
    }
}

pub fn strip_instance(name: &str) -> &str {
    name.split('<').next().unwrap_or(name)
}

/// A name as a Rust identifier: `x#input` is `x_input`; a keyword is raw.
fn ident(n: &str) -> String {
    let n = n.replace(['#', '.'], "_");
    match ["type", "match", "fn", "mod", "use", "ref", "move", "loop", "where", "impl", "trait", "struct", "enum", "in", "as", "box", "yield"]
        .contains(&n.as_str())
    {
        true => format!("r#{n}"),
        false => n,
    }
}

fn labelled_name(labels: &[String]) -> String {
    format!("L_{}", labels.join("_"))
}

fn machine(m: &Machine) -> String {
    format!("{}{}", if m.signed { "i" } else { "u" }, m.bits)
}

fn ty(cx: &mut Cx, t: &Type) -> String {
    match t {
        Type::Truth => "bool".to_string(),
        Type::Int => "BigInt".to_string(),
        Type::Real => "BigRational".to_string(),
        // Mitra's char is one grapheme, which Rust's `char` (one code
        // point) cannot hold: a small string (the user's, 2026-12-19).
        Type::Char => "String".to_string(),
        Type::Byte => "u8".to_string(),
        Type::Machine(m) => machine(m),
        Type::Seq(t) => format!("Vec<{}>", ty(cx, t)),
        Type::Encoded(t) => match **t {
            Type::Char => "String".to_string(),
            _ => format!("Vec<{}>", ty(cx, t)),
        },
        Type::Param { name, .. } => name.clone(),
        Type::Record(r) if r.name.is_empty() => {
            let labels: Vec<String> = r.fields.iter().map(|(n, _)| n.clone()).collect();
            let ts: Vec<String> = r.fields.iter().map(|(_, t)| ty(cx, t)).collect();
            if labels.iter().enumerate().all(|(k, l)| *l == k.to_string()) {
                return match ts.len() {
                    1 => format!("({},)", ts[0]),
                    _ => format!("({})", ts.join(", ")),
                };
            }
            cx.labelled.insert(labels.clone());
            format!("{}<{}>", labelled_name(&labels), ts.join(", "))
        }
        Type::Record(r) => {
            let args: Vec<String> = r.args.iter().map(|t| ty(cx, t)).collect();
            with_args(cx.name(&r.name), &args)
        }
        Type::Enum(e) => {
            let args: Vec<String> = e.args.iter().map(|t| ty(cx, t)).collect();
            with_args(cx.name(&e.name), &args)
        }
        Type::Fn(..) => cx.no("a function as a value"),
    }
}

fn with_args(name: String, args: &[String]) -> String {
    match args.is_empty() {
        true => name,
        false => format!("{name}<{}>", args.join(", ")),
    }
}

/// One function, in its part's `impl` (or a contract's, `in_impl`).
/// A function as Rust: its signature (`fn f(x: BigInt) -> bool`) and its
/// body.
fn function(cx: &mut Cx, f: &Function, path: &str, way: Way, todo: &mut Vec<Task>) -> (String, String) {
    let name = ident(strip_instance(&f.name));
    let mut generics: Vec<String> = f
        .params
        .iter()
        .map(|(p, _)| {
            let mut bounds = vec!["Clone".to_string(), "PartialEq".to_string(), "std::fmt::Debug".to_string()];
            bounds.extend(f.contracts.iter().filter(|(q, _)| q == p).map(|(_, c)| cx.name(c)));
            format!("{p}: {}", bounds.join(" + "))
        })
        .collect();
    generics.dedup();
    let generics = match generics.is_empty() {
        true => String::new(),
        false => format!("<{}>", generics.join(", ")),
    };
    let lent_here = cx.lends.get(strip_instance(path)).cloned().unwrap_or_default();
    let takes: Vec<String> = f
        .takes
        .iter()
        .enumerate()
        .map(|(k, (n, t))| match (n == "self", lent_here.get(k) == Some(&true)) {
            (true, _) => "&self".to_string(),
            (_, true) => format!("{}: &{}", ident(n), ty(cx, t)),
            _ => format!("{}: {}", ident(n), ty(cx, t)),
        })
        .collect();
    let gives = ty(cx, &f.gives.1);
    // To the user's code: as it takes each, from what this one was lent.
    let theirs = cx.borrows.get(path).cloned().unwrap_or_default();
    let given: Vec<String> = f
        .takes
        .iter()
        .enumerate()
        .map(|(k, (n, _))| match (n == "self", lent_here.get(k) == Some(&true), theirs.get(k).map(String::as_str)) {
            (true, _, _) => "self.clone()".to_string(),
            (_, true, Some("&")) => format!("__lent__{}", ident(n)),
            (_, true, _) => format!("{}.clone()", ident(n)),
            _ => ident(n),
        })
        .collect();
    let args: Vec<String> = lent(cx, path, given).into_iter().map(|a| a.replace("&__lent__", "").replace("__lent__", "")).collect();
    // Linked through its part, but the part's code has no function of its
    // name: it is to generate, not to call (the call would be itself).
    // Found: its code read where the tie points, a function to call.
    // A tie to a method where the model has none (`fn run(&self, …)` in
    // a trait's impl for a model's `run(tree)`), or to nothing that is
    // read, calls nothing: the function is to generate.
    let found = cx.borrows.contains_key(path);
    let code = match (way, &f.body) {
        (Way::Compile, Some(b)) => {
            // A body the model gives, and code of the user's tied to it:
            // the body is compiled, and the user's code must give what it
            // gives (ouivibe's 32: a choice the body makes that no claim
            // states, a tie-break, is the code's too).
            let found = cx.links.contains_key(path) || cx.borrows.contains_key(path);
            // A test of an evals block tied to a test of your code: that
            // test is the block's system side, run by your code's own
            // `cargo test` (its rows read by explain), never called from
            // the crate (ouivibe's 43): no function of the crate's.
            let a_test = path.rsplit_once("::").is_some_and(|(p, t)| cx.model.parts.iter().any(|q| q.name == p && q.tests.iter().any(|x| x == t)));
            if found && !a_test && cx.linked(path).is_some() && f.params.is_empty() {
                let part = path.rsplit_once("::").map(|(p, _)| p).unwrap_or("");
                let id = task_id(path);
                let (mut facts, mut untested) = fact_tests(cx, f, part, &name, &id);
                match body_test(cx, f, part, &name, &id) {
                    Ok(t) => facts.push(t),
                    Err(why) => untested.push(why),
                }
                cx.checks.push(Task { path: path.to_string(), id, facts, untested, ..Task::default() });
            }
            ex(cx, b)
        }
        _ if !found && cx.linked(path).is_some() => {
            let why = match cx.links.contains_key(path) {
                true => format!("its tie points to no function Mitra can call as the model's `{}` (a method where the model has none, or nothing read)", strip_instance(&f.name)),
                false => format!("its part's code has no `{}`", strip_instance(&f.name)),
            };
            task(cx, f, path, &name, &generics, &gives, why, todo)
        }
        _ => match cx.linked(path) {
            Some(code) => {
                let part = path.rsplit_once("::").map(|(p, _)| p).unwrap_or("");
                let id = task_id(path);
                let (facts, untested) = fact_tests(cx, f, part, &name, &id);
                cx.checks.push(Task { path: path.to_string(), id, facts, untested, ..Task::default() });
                labelled_from(cx, path, format!("{code}({})", args.join(", ")))
            }
            None => task(cx, f, path, &name, &generics, &gives, String::new(), todo),
        },
    };
    // A function of an environment asks the world a test plays first
    // (mitra_std::world): its stub answers there, its live code runs
    // when the test plays none.
    let part = path.rsplit_once("::").map(|(p, _)| p).unwrap_or("");
    let environment = cx.model.parts.iter().any(|p| p.name == part && p.kind == crate::model::Kind::Environment);
    let code = match environment && f.params.is_empty() && !f.name.contains(['.', '#', '<']) {
        true => {
            let items: Vec<String> = f.takes.iter().map(|(n, _)| if n == "self" { "self.clone()".to_string() } else { format!("{}.clone()", ident(n)) }).collect();
            let shown = format!("{part}::{}", strip_instance(&f.name));
            format!(
                "if mitra_std::world::plays({shown:?}) {{ mitra_std::world::answer({shown:?}, ({})) }} else {{ {code} }}",
                items.iter().map(|i| format!("{i},")).collect::<String>()
            )
        }
        false => code,
    };
    (format!("fn {name}{generics}({}) -> {gives}", takes.join(", ")), code)
}

/// A function to generate: its task, and the call of its code that the
/// library makes in its place.
#[allow(clippy::too_many_arguments)]
fn task(cx: &mut Cx, f: &Function, path: &str, name: &str, generics: &str, gives: &str, why: String, todo: &mut Vec<Task>) -> String {
    let id = task_id(path);
    let part = path.rsplit_once("::").map(|(p, _)| p).unwrap_or("");
    // The code written for the task takes what the library function
    // takes, lent where it is lent: the call copies nothing.
    let lent_here = cx.lends.get(strip_instance(path)).cloned().unwrap_or_default();
    let takes: Vec<String> = f
        .takes
        .iter()
        .enumerate()
        .map(|(k, (n, t))| match (n == "self", lent_here.get(k) == Some(&true)) {
            (true, _) => format!("this: &{}", cx.name(part)),
            (_, true) => format!("{}: &{}", ident(n), ty(cx, t)),
            _ => format!("{}: {}", ident(n), ty(cx, t)),
        })
        .collect();
    let signature = format!("pub fn {name}{generics}({}) -> {gives}", takes.join(", "));
    let args: Vec<String> = f.takes.iter().map(|(n, _)| if n == "self" { "self".to_string() } else { ident(n) }).collect();
    let (facts, untested) = fact_tests(cx, f, part, name, &id);
    todo.push(Task { path: path.to_string(), id: id.clone(), why, signature, facts, untested, record: false });
    format!("generated::{id}::{name}({})", args.join(", "))
}

/// The name of a function to generate as a file and a module: its path
/// in snake case, `Wc::lines` as `wc__lines`.
pub fn task_id(path: &str) -> String {
    let segs: Vec<String> = path
        .split("::")
        .map(|seg| {
            let mut out = String::new();
            for (k, c) in seg.chars().enumerate() {
                if c.is_ascii_uppercase() && k > 0 && !out.ends_with('_') {
                    out.push('_');
                }
                match c.is_ascii_alphanumeric() {
                    true => out.push(c.to_ascii_lowercase()),
                    false => out.push('_'),
                }
            }
            out
        })
        .collect();
    segs.join("__")
}

/// Each fact of a function to generate as a Rust test of its code: what
/// it gives at what it takes. A fact with givens or calls in `then`, with
/// `_` or a named value, or of a generic function waits for the tests of
/// GV2 (review/generate-design.md, section 18): said, not dropped.
fn fact_tests(cx: &mut Cx, f: &Function, part: &str, name: &str, id: &str) -> (Vec<(String, String, String)>, Vec<String>) {
    let mut facts = vec![];
    let mut untested = vec![];
    for (k, e) in f.examples.iter().enumerate() {
        let args: Vec<String> = e.takes.iter().map(crate::print::value).collect();
        let gives = e.gives.as_ref().map(crate::print::value).unwrap_or_else(|| "_".to_string());
        let shown = format!("({}) -> {gives}", args.join(", "));
        let world = !e.given.0.is_empty() || !e.effects.0.is_empty() || !e.effects.1.is_empty();
        if world && f.params.is_empty() {
            // Calls to the world: the environments its givens name are
            // played, answered as the givens say (mitra_std::world).
            match world_test(cx, e, &[], |cx, items| test_call(cx, f, part, name, items)) {
                Ok(code) => facts.push((format!("{id}__{k}"), code, shown)),
                Err(why) => untested.push(format!("{shown}: {why}")),
            }
            continue;
        }
        let why = if !f.params.is_empty() {
            Some("its function is generic")
        } else if e.gives.is_none() {
            Some("it states no value")
        } else {
            None
        };
        if let Some(why) = why {
            untested.push(format!("{shown}: {why}"));
            continue;
        }
        let mut items = vec![];
        for v in &e.takes {
            match value(cx, v) {
                Some(it) => items.push(it),
                None => break,
            }
        }
        let expected = e.gives.as_ref().and_then(|v| value(cx, v));
        let Some(expected) = expected.filter(|_| items.len() == e.takes.len()) else {
            untested.push(format!("{shown}: it holds a value not written in Rust yet (`_`, `#a`, a part of a record)"));
            continue;
        };
        let call = test_call(cx, f, part, name, items);
        let code = format!("assert_eq!({call}, {expected}, \"{{}}\", {:?});", format!("fact {shown}"));
        facts.push((format!("{id}__{k}"), code, shown));
    }
    // Its claims, each read at points of what it takes (the user's V4:
    // points as agree's, no new dependency): one test a claim.
    for c in &f.claims {
        let why = if !f.params.is_empty() {
            Some("its function is generic")
        } else if c.invariant.is_some() || c.induction.is_some() {
            Some("it is shown `by` a proof form")
        } else {
            None
        };
        if let Some(why) = why {
            untested.push(format!("claim `{}`: {why}", c.name));
            continue;
        }
        let inputs: Option<Vec<Vec<crate::simulation::Value>>> = f.takes.iter().map(|(_, t)| points(t, 2)).collect();
        let Some(inputs) = inputs.filter(|i| i.iter().all(|p| !p.is_empty())) else {
            untested.push(format!("claim `{}`: a type it takes has no points written yet", c.name));
            continue;
        };
        // The claim as Rust; a form the emitter does not write is said,
        // not refused (it refuses nothing of the code).
        let before = cx.refused.len();
        // A test is no method: the part's value is `this` there.
        let holds = renamed_self(&ex(cx, &c.holds));
        let mut rows = vec![];
        for row in product(&inputs, 64) {
            let items: Option<Vec<String>> = row.iter().map(|v| value(cx, v)).collect();
            if let Some(items) = items {
                rows.push(match items.len() {
                    1 => format!("({},)", items[0]),
                    _ => format!("({})", items.join(", ")),
                });
            }
        }
        if cx.refused.len() > before || rows.is_empty() {
            cx.refused.truncate(before);
            untested.push(format!("claim `{}`: a form the Rust emitter does not write yet", c.name));
            continue;
        }
        let names: Vec<String> = f.takes.iter().map(|(n, _)| if n == "self" { "this".to_string() } else { ident(n) }).collect();
        let pattern = match names.len() {
            1 => format!("({},)", names[0]),
            _ => format!("({})", names.join(", ")),
        };
        let shown: Vec<String> = f.takes.iter().map(|(n, _)| format!("{n} = {{:?}}")).collect();
        let call = test_call(cx, f, part, name, names.iter().map(|n| format!("{n}.clone()")).collect());
        let code = format!(
            "for {pattern} in vec![{}] {{\n            let {} = {call};\n            assert!({holds}, \"claim `{}` at {}\", {});\n        }}",
            rows.join(", "),
            ident(&f.gives.0),
            c.name,
            shown.join(", "),
            names.join(", ")
        );
        facts.push((format!("{id}__claim_{}", ident(&c.name)), code, format!("claim `{}`", c.name)));
    }
    (facts, untested)
}

/// A test of an evals block: its function, compiled for tests only, and
/// a Rust test for each of its rows, on the world its block plays
/// (mitra_std::world: stubs answer as the givens say). A row the Rust
/// tests do not write yet is said, with why.
fn evals_test(cx: &mut Cx, part: &Part, f: &Function, path: &str, tests_impl: &mut Vec<(String, String)>, todo: &mut Vec<Task>) {
    let id = task_id(path);
    let mut task = Task { path: path.to_string(), id: id.clone(), ..Task::default() };
    let before = cx.refused.len();
    if cx.linked(&part.name).is_some() {
        task.untested.push("its part is tied to your type, which takes no function of the tests".to_string());
        cx.evals.push(task);
        return;
    }
    let it = function(cx, f, path, Way::Compile, todo);
    if cx.refused.len() > before {
        let why: Vec<String> = cx.refused.drain(before..).map(|e| e.message).collect();
        task.untested.push(format!("its steps hold a form the Rust emitter does not write yet: {}", why.join("; ")));
        cx.evals.push(task);
        return;
    }
    tests_impl.push(it);
    let name = ident(&f.name);
    let worlds: Vec<(String, crate::model::World)> = part.worlds.iter().filter(|(t, _, _)| *t == f.name).map(|(_, e, w)| (e.clone(), w.clone())).collect();
    for (k, e) in f.examples.iter().enumerate() {
        let shown = format!("{} row {}", f.name, k + 1);
        match world_test(cx, e, &worlds, |cx, items| format!("{}::{name}({})", cx.name(&part.name), items.join(", "))) {
            Ok(code) => task.facts.push((format!("{id}__{k}"), code, shown)),
            Err(why) => task.untested.push(format!("{shown}: {why}")),
        }
    }
    cx.evals.push(task);
}

/// The Rust of a row run on a played world: the environments it plays,
/// each given as a stub's answer, the call, what it gives, and the
/// routes its `then` counts. `Err` says why it is not written yet.
fn world_test(cx: &mut Cx, e: &crate::model::Example, worlds: &[(String, crate::model::World)], call: impl Fn(&mut Cx, Vec<String>) -> String) -> Result<String, String> {
    use crate::model::World;
    let mut played: Vec<String> = vec![];
    for (env, w) in worlds {
        match w {
            World::Stub => played.push(env.clone()),
            World::Replay(_) => return Err(format!("it replays `{env}`, which the Rust tests do not yet")),
            _ => return Err(format!("it plays `{env}` live, which the Rust tests do not yet")),
        }
    }
    let mut lines = vec![];
    for (f, args, answer) in &e.given.0 {
        let (env, _) = f.rsplit_once("::").unwrap_or(("", f));
        if !played.iter().any(|p| p == env) {
            played.push(env.to_string());
        }
        let (types, gives) = callee_types(cx, f).ok_or_else(|| format!("its given `{f}` is no function of an environment the Rust tests play"))?;
        let fits = fits(cx, args)?;
        let answer = value(cx, answer).ok_or_else(|| format!("the answer of its given `{f}` is a value not written in Rust yet"))?;
        lines.push(format!("mitra_std::world::given::<({}), {gives}>({f:?}, |a| {fits}, vec![{answer}]);", types.iter().map(|t| format!("{t},")).collect::<String>()));
    }
    let mut items = vec![];
    for v in &e.takes {
        items.push(value(cx, v).ok_or("it takes a value not written in Rust yet (`_`, `#a`, a part of a record)")?);
    }
    let expected = match &e.gives {
        Some(v) => Some(value(cx, v).ok_or("it gives a value not written in Rust yet")?),
        None => None,
    };
    let run = call(cx, items);
    lines.push(match expected {
        Some(x) => format!("assert_eq!({run}, {x}, \"what the row gives\");"),
        None => format!("let _ = {run};"),
    });
    for (f, args) in &e.effects.0 {
        let (types, _) = callee_types(cx, f).ok_or_else(|| format!("its `then {f}` is no function of an environment the Rust tests play"))?;
        let fits = fits(cx, args)?;
        lines.push(format!(
            "assert!(mitra_std::world::calls::<({})>({f:?}, |a| {fits}) >= 1, \"then {f}: not called\");",
            types.iter().map(|t| format!("{t},")).collect::<String>()
        ));
    }
    for r in &e.effects.1 {
        let crate::simulation::RouteKind::Count(compare) = r.route.kind else {
            return Err("its `then` has a route the Rust tests do not count yet".to_string());
        };
        if r.route.after.is_some() || r.route.call.gives.is_some() {
            return Err("its `then` has a route the Rust tests do not count yet".to_string());
        }
        let f = &r.route.call.f;
        let (types, _) = callee_types(cx, f).ok_or_else(|| format!("its route on `{f}` is no function of an environment the Rust tests play"))?;
        let args: Vec<Option<crate::simulation::Value>> = r
            .route
            .call
            .args
            .iter()
            .map(|p| match p {
                crate::simulation::Pat::Any => Ok(None),
                crate::simulation::Pat::Is(k) => Ok(r.values.get(*k).cloned()),
                crate::simulation::Pat::Bind(_) => Err("its route binds a name, which the Rust tests do not count yet".to_string()),
            })
            .collect::<Result<_, _>>()?;
        let fits = fits(cx, &args)?;
        let n = r.values.first().map(crate::print::value).unwrap_or_default();
        let op = match compare {
            crate::simulation::Compare::Exactly => "==",
            crate::simulation::Compare::AtLeast => ">=",
            crate::simulation::Compare::AtMost => "<=",
        };
        let kind = match compare {
            crate::simulation::Compare::Exactly => "exactly",
            crate::simulation::Compare::AtLeast => "at least",
            crate::simulation::Compare::AtMost => "at most",
        };
        lines.push(format!(
            "assert!(mitra_std::world::calls::<({})>({f:?}, |a| {fits}) {op} {n}, \"then {kind} {n} {f}(…): the count is not so\");",
            types.iter().map(|t| format!("{t},")).collect::<String>(),
        ));
    }
    // An environment tied to your code runs your code, which does not
    // ask the world: not stood in for yet, said rather than failed.
    if let Some(env) = played.iter().find(|p| cx.linked(p).is_some()) {
        return Err(format!("it stubs `{env}`, tied to your code, which does not ask the played world: a stand-in for it is not written yet"));
    }
    let played: Vec<String> = played.iter().map(|p| format!("{p:?}")).collect();
    Ok(format!("let _world = mitra_std::world::play(&[{}]);\n        {}", played.join(", "), lines.join("\n        ")))
}

/// What a function of an environment takes and gives, as the world's
/// calls carry them (owned): `(["Terminal", "String"], "Result<(), IoError>")`.
fn callee_types(cx: &mut Cx, path: &str) -> Option<(Vec<String>, String)> {
    let (part, name) = path.rsplit_once("::")?;
    let p = cx.model.parts.iter().find(|p| p.name == part && p.kind == Kind::Environment)?;
    let f = p.functions.iter().find(|f| strip_instance(&f.name) == name)?.clone();
    let types = f.takes.iter().map(|(n, t)| if n == "self" { cx.name(part) } else { ty(cx, t) }).collect();
    Some((types, ty(cx, &f.gives.1)))
}

/// The Rust condition that a call's arguments `a` fit the patterns: `_`
/// fits all, a value fits itself.
fn fits(cx: &mut Cx, args: &[Option<crate::simulation::Value>]) -> Result<String, String> {
    let mut conds = vec![];
    for (k, a) in args.iter().enumerate() {
        if let Some(v) = a {
            let v = value(cx, v).ok_or("an argument it names is a value not written in Rust yet")?;
            conds.push(format!("a.{k} == {v}"));
        }
    }
    Ok(match conds.is_empty() {
        true => "{ let _ = a; true }".to_string(),
        false => conds.join(" && "),
    })
}

/// Rust written for a method, `self` in it read as `this`: the name of
/// the part's value in a test (outside text literals).
fn renamed_self(rust: &str) -> String {
    let cs: Vec<char> = rust.chars().collect();
    let word = |at: usize| cs.get(at).is_some_and(|c| c.is_alphanumeric() || *c == '_');
    let mut out = String::new();
    let (mut k, mut quoted) = (0, false);
    while k < cs.len() {
        let c = cs[k];
        if quoted {
            out.push(c);
            if c == '\\' && k + 1 < cs.len() {
                out.push(cs[k + 1]);
                k += 2;
                continue;
            }
            quoted = c != '"';
        } else if cs[k..].starts_with(&['s', 'e', 'l', 'f']) && !word(k + 4) && (k == 0 || !(word(k - 1) || cs[k - 1] == '#')) {
            out.push_str("this");
            k += 4;
            continue;
        } else {
            quoted = c == '"';
            out.push(c);
        }
        k += 1;
    }
    out
}

/// The test that the user's code tied to a function with a body gives
/// what the body gives, at points of what it takes: the body is the
/// model's answer, the code need not be written alike, but must agree.
fn body_test(cx: &mut Cx, f: &Function, part: &str, name: &str, id: &str) -> Result<(String, String, String), String> {
    let inputs: Option<Vec<Vec<crate::simulation::Value>>> = f.takes.iter().map(|(_, t)| points(t, 2)).collect();
    let Some(inputs) = inputs.filter(|i| i.iter().all(|p| !p.is_empty())) else {
        return Err("its body: a type it takes has no points written yet".to_string());
    };
    let before = cx.refused.len();
    let mut rows = vec![];
    for row in product(&inputs, 64) {
        let items: Option<Vec<String>> = row.iter().map(|v| value(cx, v)).collect();
        if let Some(items) = items {
            rows.push(match items.len() {
                1 => format!("({},)", items[0]),
                _ => format!("({})", items.join(", ")),
            });
        }
    }
    if cx.refused.len() > before || rows.is_empty() {
        cx.refused.truncate(before);
        return Err("its body: a value it takes the Rust emitter does not write yet".to_string());
    }
    let names: Vec<String> = f.takes.iter().map(|(n, _)| if n == "self" { "this".to_string() } else { ident(n) }).collect();
    let pattern = match names.len() {
        1 => format!("({},)", names[0]),
        _ => format!("({})", names.join(", ")),
    };
    let owned: Vec<String> = names.iter().map(|n| format!("{n}.clone()")).collect();
    let yours = test_call(cx, f, part, name, owned.clone());
    // The model's: the library's function; on a type of the user's, the
    // function of its `{Part}Model` trait, named through the trait, with
    // `self` or without: `Gate::earn` would be the user's own inherent
    // `earn`, which Rust picks before a trait's, and the test would hold
    // your code against itself (ouivibe's 38).
    let rust = cx.name(part);
    let lent: Vec<String> = f.takes.iter().zip(&owned).map(|((n, _), o)| if n == "self" { format!("&{o}") } else { o.clone() }).collect();
    let lent = lends_to(cx, &format!("{part}::{}", strip_instance(&f.name)), lent, &[]);
    let model = match cx.linked(part).is_some() {
        true => format!("<{rust} as {rust}Model>::{name}({})", lent.join(", ")),
        false => format!("{rust}::{name}({})", lent.join(", ")),
    };
    let shown: Vec<String> = f.takes.iter().map(|(n, _)| format!("{n} = {{:?}}")).collect();
    let code = format!(
        "for {pattern} in vec![{}] {{\n            assert_eq!({yours}, {model}, \"the body of the model at {} (left: your code; right: the model's body)\", {});\n        }}",
        rows.join(", "),
        shown.join(", "),
        names.join(", ")
    );
    Ok((format!("{id}__body"), code, "the body of the model".to_string()))
}

/// Points of a type to read a claim at, as agree tries them: the edges
/// and a few within; `depth` bounds what holds others.
fn points(t: &Type, depth: usize) -> Option<Vec<crate::simulation::Value>> {
    use crate::simulation::Value as V;
    use num_bigint::BigInt;
    Some(match t {
        Type::Truth => vec![V::Truth(false), V::Truth(true)],
        Type::Int => [-7i64, -1, 0, 1, 2, 3, 10, 1000].iter().map(|n| V::Int(BigInt::from(*n))).collect(),
        Type::Byte => [0u8, 1, 10, 255].iter().map(|b| V::Byte(*b)).collect(),
        Type::Machine(m) => {
            let (lo, hi): (i128, i128) = match m.signed {
                true => (-(1i128 << (m.bits - 1)), (1i128 << (m.bits - 1)) - 1),
                false => (0, (1i128 << m.bits) - 1),
            };
            let mut ns: Vec<i128> = vec![lo, lo + 1, -1, 0, 1, 2, 10, hi - 1, hi];
            ns.retain(|n| *n >= lo && *n <= hi);
            ns.dedup();
            ns.into_iter().map(|n| V::Fixed(m.clone(), BigInt::from(n))).collect()
        }
        Type::Encoded(c) if **c == Type::Char => ["", "a", "ab", "a\n", "a\nb", "a b\n\n", "é"].iter().map(|s| V::Text(s.to_string())).collect(),
        Type::Seq(inner) if depth > 0 => {
            let items = points(inner, depth - 1)?;
            let mut out = vec![V::Seq((**inner).clone(), vec![])];
            for k in 0..items.len().min(3) {
                out.push(V::Seq((**inner).clone(), vec![items[k].clone()]));
            }
            if items.len() >= 2 {
                out.push(V::Seq((**inner).clone(), vec![items[0].clone(), items[items.len() - 1].clone()]));
            }
            // Two records alike in their first field, else not: which one a
            // body keeps (the first, the last) shows.
            if let (Some(V::Record(r, first)), Type::Record(rt)) = (items.first(), &**inner) {
                let other = rt.fields.last().and_then(|(_, t)| points(t, depth.saturating_sub(2))).and_then(|vs| vs.into_iter().find(|v| Some(v) != first.last()));
                if let (Some(other), true) = (other, first.len() >= 2) {
                    let mut twin = first.clone();
                    let last = twin.len() - 1;
                    twin[last] = other;
                    out.push(V::Seq((**inner).clone(), vec![items[0].clone(), V::Record(r.clone(), twin)]));
                }
            }
            out
        }
        Type::Record(r) if depth > 0 && !r.fields.iter().any(|(n, _)| n == crate::model::REST) => {
            let fields: Option<Vec<Vec<V>>> = r.fields.iter().map(|(_, t)| points(t, depth - 1)).collect();
            product(&fields?, 8).into_iter().map(|vs| V::Record(r.clone(), vs)).collect()
        }
        Type::Enum(e) if depth > 0 => {
            let mut out = vec![];
            for (k, (_, held)) in e.variants.iter().enumerate() {
                let held: Option<Vec<Vec<V>>> = held.iter().map(|t| points(t, depth - 1)).collect();
                out.extend(product(&held?, 3).into_iter().map(|vs| V::Variant(e.clone(), k, vs)));
            }
            out
        }
        _ => return None,
    })
}

/// Rows of one point of each list, the first `most`, spread: each list
/// turns through its points.
fn product<T: Clone>(lists: &[Vec<T>], most: usize) -> Vec<Vec<T>> {
    if lists.is_empty() {
        return vec![vec![]];
    }
    if lists.iter().any(|l| l.is_empty()) {
        return vec![];
    }
    let mut out: Vec<Vec<T>> = vec![];
    let total: usize = lists.iter().map(|l| l.len()).fold(1usize, |a, n| a.saturating_mul(n));
    let mut k = 0usize;
    while out.len() < most.min(total) {
        let mut row = vec![];
        let mut rest = k;
        for l in lists {
            row.push(l[rest % l.len()].clone());
            rest /= l.len();
        }
        out.push(row);
        // A step that is coprime-ish with the sizes spreads the rows.
        k = k.wrapping_add(if total > most { total / most.max(1) + 1 } else { 1 });
        if k >= total && total > most {
            k %= total;
        }
    }
    out
}

/// The call a test makes of `f` at `items` (what it takes, in order, as
/// owned values): the user's code itself when it is linked, lent what
/// that code takes by reference; else the library's function.
fn test_call(cx: &mut Cx, f: &Function, part: &str, name: &str, items: Vec<String>) -> String {
    let path = format!("{part}::{}", strip_instance(&f.name));
    if cx.links.contains_key(&path) || cx.borrows.contains_key(&path) {
        if let Some(code) = cx.linked(&path) {
            let items = lent(cx, &path, items);
            return labelled_from(cx, &path, format!("{code}({})", items.join(", ")));
        }
    }
    let items: Vec<String> = f.takes.iter().zip(items).map(|((n, _), it)| if n == "self" { format!("&{it}") } else { it }).collect();
    let items = lends_to(cx, &path, items, &[]);
    format!("{}::{name}({})", cx.name(part), items.join(", "))
}

/// A value of a fact as Rust; `None` for what no Rust value writes (`_`,
/// `#a`, a record known in part, a value of a symbolic run).
fn value(cx: &mut Cx, v: &crate::simulation::Value) -> Option<String> {
    use crate::simulation::Value as V;
    Some(match v {
        V::Truth(b) => b.to_string(),
        V::Int(n) => match i64::try_from(n) {
            Ok(v) => format!("BigInt::from({v}i64)"),
            Err(_) => format!("\"{n}\".parse::<BigInt>().unwrap()"),
        },
        V::Real(r) => format!("BigRational::new(\"{}\".parse::<BigInt>().unwrap(), \"{}\".parse::<BigInt>().unwrap())", r.numer(), r.denom()),
        V::Text(s) => format!("String::from({s:?})"),
        V::Char(c) => char_literal(cx, c),
        V::Byte(b) => format!("{b}u8"),
        V::Fixed(m, n) => format!("({n} as {})", machine(m)),
        V::Seq(t, items) => {
            let items: Option<Vec<String>> = items.iter().map(|i| value(cx, i)).collect();
            let items = items?;
            match items.is_empty() {
                true => format!("Vec::<{}>::new()", ty(cx, t)),
                false => format!("vec![{}]", items.join(", ")),
            }
        }
        V::Record(r, fields) => {
            if r.fields.iter().any(|(n, _)| n == crate::model::REST) {
                return None;
            }
            let items: Option<Vec<String>> = fields.iter().map(|i| value(cx, i)).collect();
            let items = items?;
            let labels: Vec<String> = r.fields.iter().map(|(n, _)| n.clone()).collect();
            if r.name.is_empty() {
                if labels.iter().enumerate().all(|(k, l)| *l == k.to_string()) {
                    return Some(match items.len() {
                        0 => "()".to_string(),
                        1 => format!("({},)", items[0]),
                        _ => format!("({})", items.join(", ")),
                    });
                }
                cx.labelled.insert(labels.clone());
                let fields: Vec<String> = labels.iter().zip(&items).map(|(l, v)| format!("{}: {v}", ident(l))).collect();
                return Some(format!("{} {{ {} }}", labelled_name(&labels), fields.join(", ")));
            }
            let fields: Vec<String> = labels.iter().zip(&items).map(|(l, v)| format!("{}: {v}", ident(l))).collect();
            format!("{} {{ {} }}", cx.name(&r.name), fields.join(", "))
        }
        V::Variant(en, k, held) => {
            let (v, _) = &en.variants[*k];
            let items: Option<Vec<String>> = held.iter().map(|i| value(cx, i)).collect();
            let items = items?;
            let head = match en.name.as_str() {
                "Option" | "Result" => v.clone(),
                _ => format!("{}::{v}", cx.name(&en.name)),
            };
            match items.is_empty() {
                true => head,
                false => format!("{head}({})", items.join(", ")),
            }
        }
        _ => return None,
    })
}

fn written(public: &str, (sig, code): &(String, String)) -> String {
    format!("    {public}{sig} {{\n        {code}\n    }}\n")
}

fn arg(cx: &mut Cx, args: &[Arg<Op>], k: usize) -> String {
    match args.get(k) {
        Some(a) => ex(cx, &a.body),
        None => cx.no("an operation missing an argument"),
    }
}

/// A char as a Rust `String` of its one grapheme: `'\r\n'` and `'é'`
/// as e and an accent mark are chars too (Mitra's char is one grapheme,
/// the user's 2026-11-24; a string in Rust, the user's 2026-12-19).
fn char_literal(_cx: &mut Cx, c: &str) -> String {
    format!("String::from({c:?})")
}

/// An expression as Rust: every value owned.
fn ex(cx: &mut Cx, e: &Expression<Op>) -> String {
    let (op, args) = match e {
        Expression::Name(n) if n == "self" => return "self.clone()".to_string(),
        Expression::Name(n) => return format!("{}.clone()", ident(n)),
        Expression::Apply(op, args) => (op, args),
    };
    let a = |cx: &mut Cx, k: usize| arg(cx, args, k);
    match op {
        Op::Truth(b) => b.to_string(),
        Op::Int(n) => match i64::try_from(n) {
            Ok(v) => format!("BigInt::from({v}i64)"),
            Err(_) => format!("\"{n}\".parse::<BigInt>().unwrap()"),
        },
        Op::Real(r) => format!("BigRational::new(\"{}\".parse::<BigInt>().unwrap(), \"{}\".parse::<BigInt>().unwrap())", r.numer(), r.denom()),
        Op::Not => format!("!({})", a(cx, 0)),
        Op::And => format!("({} && {})", a(cx, 0), a(cx, 1)),
        Op::Or => format!("({} || {})", a(cx, 0), a(cx, 1)),
        Op::Add => format!("({} + {})", a(cx, 0), a(cx, 1)),
        Op::Sub => format!("({} - {})", a(cx, 0), a(cx, 1)),
        Op::Mul => format!("({} * {})", a(cx, 0), a(cx, 1)),
        Op::Div => format!("({} / {})", a(cx, 0), a(cx, 1)),
        Op::Rem => format!("({} % {})", a(cx, 0), a(cx, 1)),
        Op::Less => format!("({} < {})", a(cx, 0), a(cx, 1)),
        Op::AtMost => format!("({} <= {})", a(cx, 0), a(cx, 1)),
        Op::Equal => format!("({} == {})", a(cx, 0), a(cx, 1)),
        Op::If => format!("if {} {{ {} }} else {{ {} }}", a(cx, 0), a(cx, 1), a(cx, 2)),
        Op::Make(r) if r.name.is_empty() => {
            let labels: Vec<String> = r.fields.iter().map(|(n, _)| n.clone()).collect();
            let items: Vec<String> = (0..args.len()).map(|k| a(cx, k)).collect();
            if labels.iter().enumerate().all(|(k, l)| *l == k.to_string()) {
                return match items.len() {
                    0 => "()".to_string(),
                    1 => format!("({},)", items[0]),
                    _ => format!("({})", items.join(", ")),
                };
            }
            cx.labelled.insert(labels.clone());
            let fields: Vec<String> = labels.iter().zip(&items).map(|(l, v)| format!("{}: {v}", ident(l))).collect();
            format!("{} {{ {} }}", labelled_name(&labels), fields.join(", "))
        }
        Op::Make(r) => {
            if r.fields.iter().any(|(n, _)| n == crate::model::REST) {
                return cx.no("a record made in part (`..`)");
            }
            let fields: Vec<String> = r.fields.iter().enumerate().map(|(k, (n, _))| format!("{}: {}", ident(n), a(cx, k))).collect();
            format!("{} {{ {} }}", cx.name(&r.name), fields.join(", "))
        }
        // A field of a name read in place, only the field copied (ouivibe's
        // 31: not the whole record).
        Op::Field(n) => match args.first().and_then(|x| place(&x.body)) {
            Some(at) => format!("{at}.{}.clone()", ident(n)),
            None => format!("({}).{}", a(cx, 0), ident(n)),
        },
        Op::Let => {
            let value = a(cx, 0);
            let Some(b) = args.get(1) else { return cx.no("a `let` with no body") };
            let pattern = match b.binds.len() {
                1 => ident(&b.binds[0]),
                _ => format!("({})", b.binds.iter().map(|n| ident(n)).collect::<Vec<_>>().join(", ")),
            };
            format!("{{ let {pattern} = {value}; {} }}", ex(cx, &b.body))
        }
        Op::Call(path, _) => call(cx, path, args),
        Op::Variant(en, k) => {
            let (v, holds) = &en.variants[*k];
            let items: Vec<String> = (0..args.len()).map(|j| a(cx, j)).collect();
            let head = match en.name.as_str() {
                "Option" | "Result" => v.clone(),
                _ => format!("{}::{v}", cx.name(&en.name)),
            };
            match (holds.is_empty(), en.fields_of(*k)) {
                (true, _) => head,
                (false, Some(fields)) => {
                    let fields: Vec<String> = fields.iter().zip(&items).map(|(f, v)| format!("{}: {v}", ident(f))).collect();
                    format!("{head} {{ {} }}", fields.join(", "))
                }
                (false, None) => format!("{head}({})", items.join(", ")),
            }
        }
        Op::Match(en) => {
            let scrutinee = a(cx, 0);
            let mut arms = vec![];
            for (k, (v, _)) in en.variants.iter().enumerate() {
                let Some(arm) = args.get(k + 1) else { continue };
                let head = match en.name.as_str() {
                    "Option" | "Result" => v.clone(),
                    _ => format!("{}::{v}", cx.name(&en.name)),
                };
                let pattern = match (arm.binds.is_empty(), en.fields_of(k)) {
                    (true, _) => head,
                    (false, Some(fields)) => {
                        let fields: Vec<String> = fields.iter().zip(&arm.binds).map(|(f, b)| match f == b {
                            true => ident(f),
                            false => format!("{}: {}", ident(f), ident(b)),
                        }).collect();
                        format!("{head} {{ {} }}", fields.join(", "))
                    }
                    (false, None) => format!("{head}({})", arm.binds.iter().map(|n| ident(n)).collect::<Vec<_>>().join(", ")),
                };
                arms.push(format!("{pattern} => {{ {} }}", ex(cx, &arm.body)));
            }
            format!("match {scrutinee} {{ {} }}", arms.join(", "))
        }
        Op::Seq(t) => {
            let items: Vec<String> = (0..args.len()).map(|k| a(cx, k)).collect();
            match items.is_empty() {
                true => format!("Vec::<{}>::new()", ty(cx, t)),
                false => format!("vec![{}]", items.join(", ")),
            }
        }
        Op::Len => match args.first().and_then(|x| place(&x.body)) {
            Some(at) => format!("BigInt::from({at}.len())"),
            None => format!("BigInt::from(({}).len())", a(cx, 0)),
        },
        Op::Index => format!("at(&{}, &{})", a(cx, 0), a(cx, 1)),
        Op::Text(s) => format!("String::from({s:?})"),
        Op::Char(c) => char_literal(cx, c),
        Op::Join => format!("join({}, {})", a(cx, 0), a(cx, 1)),
        Op::StartsWith => match args.first().and_then(|x| place(&x.body)) {
            Some(at) => format!("{at}.starts_with(&{})", a(cx, 1)),
            None => format!("({}).starts_with(&{})", a(cx, 0), a(cx, 1)),
        },
        Op::EndsWith => format!("({}).ends_with(&{})", a(cx, 0), a(cx, 1)),
        // `String::contains` takes a pattern: a `&str`.
        Op::Contains => format!("({}).contains({}.as_str())", a(cx, 0), a(cx, 1)),
        Op::Fold => {
            // A list a name holds is walked where it is, each item lent
            // (every use of a name copies what it uses), not copied whole.
            let xs = match args.first().and_then(|x| place(&x.body)) {
                Some(at) => format!("walk(&{at})"),
                None => format!("items({})", a(cx, 0)),
            };
            let init = a(cx, 1);
            let Some(b) = args.get(2) else { return cx.no("a fold with no body") };
            let Some((x, carried)) = b.binds.split_first() else { return cx.no("a fold binding nothing") };
            // `found || p`, `ok && p` (`any`, `all`): once decided, no other
            // item changes it, and `p` is not run on them: the walk stops.
            if let ([c], Expression::Apply(op @ (Op::Or | Op::And), two)) = (carried, &b.body) {
                if let (Some(Expression::Name(held)), Some(p)) = (two.first().map(|a| &a.body), two.get(1)) {
                    if held == c && !mentions(&p.body, c) {
                        let (way, joined) = match op {
                            Op::Or => ("any", "||"),
                            _ => ("all", "&&"),
                        };
                        return format!("({init} {joined} {xs}.{way}(|{}| {}))", ident(x), ex(cx, &p.body));
                    }
                }
            }
            // `match found { Some(_) => found, None => … }` (a first match):
            // once found, kept; the walk stops.
            let stops = match (carried, &b.body) {
                ([c], Expression::Apply(Op::Match(en), arms)) if en.name == "Option" => {
                    let some = en.variants.iter().position(|(v, _)| v == "Some").map(|k| k + 1);
                    let kept = |arm: &Arg<Op>| match &arm.body {
                        Expression::Name(n) => n == c,
                        Expression::Apply(Op::Variant(e, _), inner) if e.name == "Option" => {
                            matches!((inner.first().map(|i| &i.body), arm.binds.first()), (Some(Expression::Name(n)), Some(b)) if n == b)
                        }
                        _ => false,
                    };
                    matches!(arms.first().map(|a| &a.body), Some(Expression::Name(n)) if n == c) && some.and_then(|k| arms.get(k)).is_some_and(kept)
                }
                _ => false,
            };
            let pattern = carried_pattern(cx, args.get(1), carried);
            let stop = if stops { "if carried.is_some() { break; } " } else { "" };
            format!("{{ let mut carried = {init}; for {} in {xs} {{ {stop}let {pattern} = carried; carried = From::from({}); }} carried }}", ident(x), ex(cx, &b.body))
        }
        Op::Until => {
            let init = a(cx, 0);
            let (Some(d), Some(b)) = (args.get(1), args.get(2)) else { return cx.no("an `until` missing a part") };
            let pattern = carried_pattern(cx, args.first(), &d.binds);
            let next = carried_pattern(cx, args.first(), &b.binds);
            format!(
                "{{ let mut carried = {init}; loop {{ let {pattern} = carried.clone(); if {} {{ break carried; }} carried = {{ let {next} = carried; From::from({}) }}; }} }}",
                ex(cx, &d.body),
                ex(cx, &b.body)
            )
        }
        Op::Fixed(m, n) => format!("({n}{})", machine(m)),
        Op::Widen(None) => format!("BigInt::from({})", a(cx, 0)),
        Op::Widen(Some(m)) => format!("{}::from({})", machine(m), a(cx, 0)),
        // `x as T`: checked, never Rust's wrapping `as`.
        Op::As(None) => format!("BigInt::from({})", a(cx, 0)),
        Op::As(Some(m)) => format!("{}::try_from({}).expect(\"a value past the range of {}\")", machine(m), a(cx, 0), machine(m)),
        Op::Narrow(m) => format!("{}::try_from({}).expect(\"a value past the range of {}\")", machine(m), a(cx, 0), machine(m)),
        Op::Within => cx.no("`within`"),
        // A text's graphemes, each a `String` of one grapheme.
        Op::Decoded => format!("mitra_std::Decoded::decoded({})", a(cx, 0)),
        Op::All => cx.no("`(lo..hi).all(…)`"),
        Op::Generic(..) | Op::FnRef(..) | Op::CallInput(..) => cx.no("a function as a value"),
        Op::Hole(_) => cx.no("a `_` not settled"),
        Op::Every(_) | Op::Calls(_) | Op::Route(_) | Op::Traced => cx.no("a form that only judges"),
    }
}

/// A name, or a field of one, as a Rust place: read where it is, not
/// copied (`self.items`, `b.tickets`).
fn place(e: &Expression<Op>) -> Option<String> {
    match e {
        Expression::Name(n) if n == "self" => Some("self".to_string()),
        Expression::Name(n) => Some(ident(n)),
        Expression::Apply(Op::Field(f), args) if args.len() == 1 => place(&args[0].body).map(|at| format!("{at}.{}", ident(f))),
        _ => None,
    }
}

/// Whether `e` reads the name `n`.
fn mentions(e: &Expression<Op>, n: &str) -> bool {
    match e {
        Expression::Name(m) => m == n,
        Expression::Apply(_, args) => args.iter().any(|a| !a.binds.iter().any(|b| b == n) && mentions(&a.body, n)),
    }
}

/// How a fold or `until` names what it carries: one name, a tuple, or a
/// labelled tuple's fields.
fn carried_pattern(cx: &mut Cx, init: Option<&Arg<Op>>, names: &[String]) -> String {
    if names.len() == 1 {
        return ident(&names[0]);
    }
    let labels = match init.map(|a| &a.body) {
        Some(Expression::Apply(Op::Make(r), _)) if r.name.is_empty() => r.fields.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(),
        _ => vec![],
    };
    let names: Vec<String> = names.iter().map(|n| ident(n)).collect();
    if !labels.is_empty() && !labels.iter().enumerate().all(|(k, l)| *l == k.to_string()) {
        cx.labelled.insert(labels.clone());
        let fields: Vec<String> = labels.iter().zip(&names).map(|(l, n)| format!("{}: {n}", ident(l))).collect();
        return format!("{} {{ {} }}", labelled_name(&labels), fields.join(", "));
    }
    format!("({})", names.join(", "))
}

/// A call: a method on its first argument when the function takes
/// `self` (or is a contract's method on a bounded value), else the
/// part's function.
fn call(cx: &mut Cx, path: &str, args: &[Arg<Op>]) -> String {
    if cx.is_judged(path) {
        return cx.no(&format!("a call of `{path}`, tied to a file that is no Rust, which a checker judges and no Rust code can call"));
    }
    let items: Vec<String> = (0..args.len()).map(|k| arg(cx, args, k)).collect();
    // What a name holds, lent where it is rather than copied to be lent
    // (ouivibe's 31): `&self.items`, not `&self.items.clone()`.
    let places: Vec<Option<String>> = args.iter().map(|a| place(&a.body)).collect();
    let in_place = |items: Vec<String>| -> Vec<String> {
        items
            .into_iter()
            .zip(&places)
            .map(|(i, p)| match p {
                Some(at) if i.starts_with('&') && !i.starts_with("&mut") => format!("&{at}"),
                _ => i,
            })
            .collect()
    };
    if let Some((_, c, m)) = crate::generic::method_of(path) {
        // A method of the user's trait: lent what the trait takes by
        // reference, as a function of the user's code is.
        let items = in_place(lent(cx, &format!("{c}::{m}"), items));
        return method(m, &receiver(items, &places));
    }
    let path = strip_instance(path);
    let Some((part, name)) = path.rsplit_once("::") else { return cx.no("a call of no part's function") };
    // The code a tie names, found: called where it is, lent what it
    // takes by reference.
    if cx.borrows.contains_key(path) {
        if let Some(code) = cx.linked(path) {
            let items = in_place(lent(cx, path, items));
            let called = format!("{code}({})", items.join(", "));
            return labelled_from(cx, path, called);
        }
    }
    // A list, a text, a record: lent to the library's own functions.
    let items = lends_to(cx, path, items, &places);
    if cx.methods.contains(path) {
        // A method the library writes takes `&self`: its receiver lent.
        let mut items = items;
        if let (Some(first), Some(Some(at))) = (items.first_mut(), places.first()) {
            *first = at.clone();
        }
        return method(name, &items);
    }
    let _ = cx.model;
    format!("{}::{}({})", cx.name(part), ident(name), items.join(", "))
}

/// `called`, a call of the code tied at `path`: a labelled tuple the
/// model gives is a plain one in the code, made labelled.
fn labelled_from(cx: &mut Cx, path: &str, called: String) -> String {
    let (part, name) = path.rsplit_once("::").unwrap_or(("", path));
    let gives = cx.model.parts.iter().find(|p| p.name == part).and_then(|p| p.functions.iter().find(|f| f.name == name)).map(|f| f.gives.1.clone());
    match gives {
        Some(t @ Type::Record(_)) if matches!(&t, Type::Record(r) if r.name.is_empty() && r.fields.iter().any(|(l, _)| l.parse::<usize>().is_err())) => {
            format!("<{}>::from({called})", ty(cx, &t))
        }
        _ => called,
    }
}

/// `items`, the inputs of a call of the code tied at `path`, as its
/// signature takes each: lent (`&str`, `&self`), lent to change (`&mut
/// T`: a copy, the model's values never change), or given.
fn lent(cx: &Cx, path: &str, items: Vec<String>) -> Vec<String> {
    let lent = cx.borrows.get(path).cloned().unwrap_or_default();
    items
        .into_iter()
        .enumerate()
        .map(|(k, i)| match lent.get(k).map(String::as_str) {
            Some("&") => format!("&{i}"),
            Some("&mut ") => format!("&mut ({i}).clone()"),
            _ => i,
        })
        .collect()
}

/// `items`, the inputs of a call of the library's own function at
/// `path`: each it takes lent (`Cx::lends`) lent, where it is when a name
/// holds it.
fn lends_to(cx: &Cx, path: &str, items: Vec<String>, places: &[Option<String>]) -> Vec<String> {
    let lent = cx.lends.get(path).cloned().unwrap_or_default();
    items
        .into_iter()
        .enumerate()
        .map(|(k, i)| match (lent.get(k) == Some(&true), places.get(k).cloned().flatten()) {
            (true, Some(at)) => format!("&{at}"),
            (true, None) => format!("&{i}"),
            _ => i,
        })
        .collect()
}

/// The receiver of a method of the user's trait: lent where it is.
fn receiver(mut items: Vec<String>, places: &[Option<String>]) -> Vec<String> {
    if let (Some(first), Some(Some(at))) = (items.first_mut(), places.first()) {
        if first.starts_with('&') && !first.starts_with("&mut") {
            *first = at.clone();
        }
    }
    items
}

fn method(m: &str, items: &[String]) -> String {
    match items.split_first() {
        Some((recv, rest)) => format!("({recv}).{}({})", ident(m), rest.join(", ")),
        None => format!("{}()", ident(m)),
    }
}
