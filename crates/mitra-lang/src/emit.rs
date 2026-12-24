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

mod prove;

/// What mitra.toml asks of the types written (`[generate]`): derives on
/// every one, attributes on one type or field by its path.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    pub derives: Vec<String>,
    pub attributes: Vec<(String, Vec<String>)>,
    /// `mitra::Observe` on every type written, behind the crate's
    /// `observe` feature: for the tests of the crates built on it.
    pub observe: bool,
    /// Each claim Verus can read as an `ensures` on the Rust compiled.
    pub prove: bool,
    /// The functions, and tests of evals blocks, of the crates this one is
    /// built on (ouivibe's 68): each tied there is called there, and
    /// neither written nor tested again here.
    pub theirs: BTreeSet<String>,
    /// The labelled tuples such a crate writes, by their Rust name, each
    /// with its module there.
    pub labelled: BTreeMap<String, String>,
}

/// A function written with what Verus is to prove of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proof {
    pub path: String,
    /// Its name in Rust, `Judgement::and`, as Verus says it.
    pub rust: String,
    /// Its claims, each an `ensures`; none when it is there only for
    /// those that call it.
    pub claims: Vec<String>,
    /// The functions its body calls: Verus takes what they say as given,
    /// so its proof stands on theirs.
    pub calls: Vec<String>,
}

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
    /// Each function compiled from its body: its path, the Rust type its
    /// method is in, and the method's name (a check's fault in
    /// `src/lib.rs` is held to the function it is in).
    pub compiled: Vec<(String, String, String)>,
    /// The facts and claims of each function compiled from its body, as
    /// tests of the Rust written (the module `mitra_compiled`): what they
    /// print is measured on the system (ouivibe's 66).
    pub bodies: Vec<Task>,
    /// The functions Verus is asked to prove (`[generate] prove`), and
    /// each claim it is not asked: its function, its name, why.
    pub proofs: Vec<Proof>,
    pub unproved: Vec<(String, String, String)>,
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
    /// An override (`--override`): the function has a body, and this is
    /// the Rust Mitra compiles from it, the draft its code starts from.
    /// The body stays the oracle: a test (`ID__body`) holds the code
    /// written to give what it gives. Empty for any other task.
    pub draft: String,
    /// The std types its code names that your code stands in for
    /// (`Exit`): its file imports yours by name, as both crates it takes
    /// whole have one (ouivibe's 62).
    pub yours: Vec<String>,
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
    /// The names in scope where Rust is being written: each with its
    /// type when known, and whether it is lent (a reference).
    scope: Vec<(String, Option<Type>, bool)>,
    /// The records and enums of the model tied to a type of your code
    /// that derives `Copy`.
    copies: BTreeSet<String>,
    /// The functions overridden: written by an agent, their body the
    /// oracle (compiled for tests only, `NAME__model`).
    overrides: BTreeSet<String>,
    /// The Rust compiled from the body of the function overridden being
    /// written: its task's draft.
    draft: Option<String>,
    /// The functions compiled from their body, as `Emitted::compiled`.
    compiled: Vec<(String, String, String)>,
    /// Names owned where they are bound and read once: moved, not
    /// cloned (a fold's carried value, ouivibe's compile report 1). By
    /// their place in `scope`.
    moved: BTreeSet<usize>,
    /// How a test writes a value of each named type as the model writes
    /// it, by the type in Rust: the function's name and text, of the
    /// module `mitra_seen`; `None` for a type it cannot (left open).
    seen: BTreeMap<String, Option<(String, String)>>,
    /// The tests of the functions compiled, as `Emitted::bodies`.
    bodies: Vec<Task>,
    /// The model's bodies, run at the points of a claim's test; and the
    /// functions whose run reaches the world.
    points: Option<crate::agree::Points<'a>>,
    worldly: BTreeSet<String>,
    /// `Asked::theirs`.
    theirs: &'a BTreeSet<String>,
}

impl Cx<'_> {
    /// Whether a value of `t` is `Copy` in the Rust written: read, not
    /// cloned. A type of your code is when it derives `Copy`.
    fn copied(&self, t: &Type) -> bool {
        match t {
            Type::Truth | Type::Machine(_) | Type::Byte => true,
            Type::Record(r) if r.name.is_empty() => r.fields.iter().all(|(_, t)| self.copied(t)),
            Type::Record(r) => self.copies.contains(&r.name),
            Type::Enum(e) if e.name == "Option" || e.name == "Result" => e.args.iter().all(|t| self.copied(t)),
            Type::Enum(e) => self.copies.contains(&e.name),
            _ => false,
        }
    }

    /// The type of a name in scope, when known, and whether it is lent.
    fn bound(&self, n: &str) -> Option<(Option<Type>, bool)> {
        self.scope.iter().rev().find(|(m, _, _)| m == n).map(|(_, t, lent)| (t.clone(), *lent))
    }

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
    copies: &BTreeSet<String>,
    root: &str,
    asked: &Asked,
) -> Emitted {
    // What mitra.toml has every type written derive besides (gap 56).
    let more: String = asked.derives.iter().map(|d| format!(", {d}")).collect();
    // And the attributes it gives one type or field (gap 63).
    let attrs = |path: &str| -> String { asked.attributes.iter().filter(|(p, _)| p == path).flat_map(|(_, a)| a.iter().map(|a| format!("#[{a}]\n"))).collect() };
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
    let mut cx = Cx { model, names, labelled: BTreeSet::new(), methods, links, borrows, refused: vec![], at: String::new(), checks: vec![], evals: vec![], lends, judged, scope: vec![], copies: BTreeSet::new(), overrides: BTreeSet::new(), draft: None, compiled: vec![], moved: BTreeSet::new(), seen: BTreeMap::new(), bodies: vec![], points: crate::agree::Points::of(model), worldly: crate::plan::reaches_world(model), theirs: &asked.theirs };
    cx.overrides = plan.steps.iter().filter(|s| s.overridden.is_some()).map(|s| s.path.clone()).collect();
    // The model's types tied to a type of your code that is `Copy`.
    for part in &model.parts {
        let names = part.records.iter().map(|r| &r.name).chain(part.enums.iter().map(|e| &e.name));
        for n in names {
            let tied = match *n == part.name {
                true => part.name.clone(),
                false => Path::to(&[&part.name, crate::model::own(n)]).to_string(),
            };
            if copies.contains(&tied) && cx.linked(&tied).is_some() {
                cx.copies.insert(n.clone());
            }
        }
    }
    // The model's own records and enums that can be `Copy` (every value
    // they hold is) and `Eq` (every value they hold is, and none is your
    // type): derived so, read where they are, never cloned (ouivibe's
    // compile report 3).
    let mut eqs: BTreeSet<String> = BTreeSet::new();
    loop {
        let before = (cx.copies.len(), eqs.len());
        for part in model.parts.iter().filter(|p| !std_part(p)) {
            let tied = |n: &str| match n == part.name {
                true => cx.linked(&part.name).is_some(),
                false => cx.linked(&Path::to(&[&part.name, crate::model::own(n)]).to_string()).is_some(),
            };
            let mut found: Vec<(String, bool, bool)> = vec![];
            for r in part.records.iter().filter(|r| r.params.is_empty() && !tied(&r.name)) {
                let Some(fields) = r.fields.as_ref().filter(|fs| !fs.iter().any(|(n, _)| n == crate::model::REST)) else { continue };
                found.push((r.name.clone(), fields.iter().all(|(_, t)| cx.copied(t)), fields.iter().all(|(_, t)| is_eq(t, &eqs))));
            }
            for e in part.enums.iter().filter(|e| e.params.is_empty() && !tied(&e.name)) {
                let held: Vec<&Type> = e.variants.iter().flat_map(|(_, ts)| ts.iter()).collect();
                found.push((e.name.clone(), held.iter().all(|t| cx.copied(t)), held.iter().all(|t| is_eq(t, &eqs))));
            }
            for (n, copy, eq) in found {
                if copy {
                    cx.copies.insert(n.clone());
                }
                if eq {
                    eqs.insert(n);
                }
            }
        }
        if (cx.copies.len(), eqs.len()) == before {
            break;
        }
    }
    let proved = if asked.prove { prove::written(&mut cx, plan) } else { prove::Written::default() };
    let derives = |cx: &Cx, n: &str| {
        let copy = if cx.copies.contains(n) { "Copy, " } else { "" };
        let eq = if eqs.contains(n) { ", Eq" } else { "" };
        let (verus, fields) = match proved.types.get(n) {
            Some(true) => ("#[verus_verify]\n", ", Structural"),
            Some(false) => ("#[verus_verify]\n", ""),
            None => ("", ""),
        };
        format!("{verus}#[derive(Clone, {copy}Debug, PartialEq{eq}{fields}{more})]")
    };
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
        body.push_str(&format!("{}pub trait {} {{\n", tie(&c.name), cx.name(&c.name)));
        for s in &c.functions {
            let takes: Vec<String> =
                s.takes.iter().map(|(n, t)| if n == "self" { "&self".to_string() } else { format!("{}: {}", ident(n), ty(&mut cx, t)) }).collect();
            let sig = format!("fn {}({}) -> {}", ident(&s.name), takes.join(", "), ty(&mut cx, &s.gives.1));
            body.push_str(&format!("    {}{sig};\n", many_inputs(&sig)));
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
        // Met by the tests of your crate alone: not of the program.
        if plan.left_out.contains(&part.name) {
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
                    false => {
                        let field = attrs(&format!("{tied}::{n}")).lines().map(|l| format!("    {l}\n")).collect::<String>();
                        format!("{field}    pub {}: {},\n", ident(n), ty(&mut cx, t))
                    }
                })
                .collect();
            // A record that holds its values in order is a tuple struct;
            // it is made `Id { 0: x }`, which Rust reads as `Id(x)`.
            if crate::simulation::positional(r.fields.iter().flatten().map(|(n, _)| n.as_str())) {
                let holds: Vec<String> = r.fields.iter().flatten().map(|(_, t)| format!("pub {}", ty(&mut cx, t))).collect();
                body.push_str(&format!("{}{}\n{}pub struct {}{params}({});\n\n", tie(&tied), derives(&cx, &r.name), attrs(&tied), cx.name(&r.name), holds.join(", ")));
                continue;
            }
            body.push_str(&format!("{}{}\n{}pub struct {}{params} {{\n{}}}\n\n", tie(&tied), derives(&cx, &r.name), attrs(&tied), cx.name(&r.name), fields.concat()));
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
            body.push_str(&format!("{}{}\n{}pub enum {}{params} {{\n{variants}}}\n\n", tie(&tied), derives(&cx, &e.name), attrs(&tied), cx.name(&e.name)));
        }
        // Its functions: those a contract asks in that contract's impl.
        let in_impl: BTreeMap<&str, &str> = part.implements.iter().flat_map(|i| i.functions.iter().map(move |f| (f.as_str(), i.contract.as_str()))).collect();
        let mut inherent: Vec<(String, String)> = vec![];
        let mut under_verus: Vec<(String, String)> = vec![];
        let mut impls: BTreeMap<&str, String> = BTreeMap::new();
        let mut tests_impl: Vec<(String, String)> = vec![];
        let mut oracles: Vec<(String, String)> = vec![];
        // The code of its functions that a crate this one is built on
        // writes: `app_rules::Rules`, the type they are of.
        let mut theirs: Option<String> = None;
        for f in &part.functions {
            let path = format!("{}::{}", part.name, f.name);
            let Some(w) = way.get(path.as_str()).copied() else { continue };
            if asked.theirs.contains(&path) && (w == Way::Test || cx.links.contains_key(&path)) {
                if w != Way::Test {
                    theirs = theirs.or(cx.linked(&path).and_then(|c| c.rsplit_once("::").map(|(of, _)| of.to_string())));
                }
                continue;
            }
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
            // Overridden: its body compiled for tests only, as the oracle
            // the code written must agree with, and as the task's draft.
            if cx.overrides.contains(&path) {
                cx.overrides.remove(&path);
                let (sig, code) = function(&mut cx, f, &path, Way::Compile, &mut todo);
                cx.overrides.insert(path.clone());
                let name = ident(strip_instance(&f.name));
                cx.draft = Some(written("pub ", &(sig.clone(), code.clone())));
                oracles.push((sig.replacen(&format!("fn {name}"), &format!("fn {name}__model"), 1), code));
            }
            if w == Way::Compile && f.body.is_some() && !cx.overrides.contains(&path) {
                cx.compiled.push((path.clone(), rust.clone(), ident(strip_instance(&f.name))));
            }
            let (sig, code) = function(&mut cx, f, &path, w, &mut todo);
            if w == Way::Compile && f.body.is_some() && !cx.overrides.contains(&path) {
                let (name, id) = (ident(strip_instance(&f.name)), task_id(&path));
                let (facts, untested) = fact_tests(&mut cx, f, &part.name, &name, &id);
                cx.bodies.push(Task { path: path.clone(), id, facts, untested, ..Task::default() });
            }
            // What Mitra writes for the function says so, as code tied to
            // the model does: the generated crate is the system explain
            // judges (gap 48). Your code linked has its own tie.
            let it = match w {
                Way::Link => (sig, code),
                _ => (format!("{}    {sig}", tie(&path)), code),
            };
            if let Some((above, first)) = proved.functions.get(&path) {
                let (sig, code) = it;
                under_verus.push((sig.replacen(&tie(&path), &format!("{}{above}", tie(&path)), 1), format!("{first}{code}")));
                continue;
            }
            match in_impl.get(f.name.as_str()) {
                Some(c) => impls.entry(c).or_default().push_str(&written("", &it)),
                None => inherent.push(it),
            }
        }
        // A part with no value of its own, written there: that type.
        let built_on = !own && theirs.is_some();
        if let (true, Some(code)) = (built_on, &theirs) {
            body.push_str(&format!("pub use {code} as {rust};\n\n"));
        } else if !own && (!inherent.is_empty() || !impls.is_empty() || !under_verus.is_empty()) {
            let verus = if under_verus.is_empty() { "" } else { "#[verus_verify]\n" };
            body.push_str(&format!("{verus}#[derive(Clone, Debug, Default, PartialEq{more})]\npub struct {rust} {{}}\n\n"));
        }
        // Verus reads every function of an `impl` it is told of: those it
        // proves have their own.
        if !under_verus.is_empty() {
            let text: String = under_verus.iter().map(|it| written("pub ", it)).collect();
            body.push_str(&format!("#[verus_verify]\nimpl {rust} {{\n{text}}}\n\n"));
        }
        // A type of another crate (the code its part is tied to) takes no
        // methods of this one: they are a trait's, `{rust}Model`, which
        // the library implements for it.
        let foreign = built_on || (own && cx.linked(&part.name).is_some());
        if foreign && !inherent.is_empty() {
            let sigs: String = inherent.iter().map(|(sig, _)| format!("    {}{};\n", many_inputs(sig), sig.rsplit("\n    ").next().unwrap_or(sig))).collect();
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
        // The bodies of the functions overridden, compiled for tests only:
        // the oracles their code must agree with. Mitra's compiled code,
        // which may be what a check refused (the reason to override it):
        // the checks do not hold it, as it is no code of the product.
        if !oracles.is_empty() && foreign {
            // On a type of your code: a trait of tests only (ouivibe's 61).
            let sigs: String = oracles.iter().map(|(sig, _)| format!("    {sig};\n")).collect();
            let text: String = oracles.iter().map(|it| written("", it)).collect();
            body.push_str(&format!("/// The bodies of the model's functions overridden: what their code must give.\n#[cfg(test)]\n#[allow(non_snake_case, clippy::all, clippy::pedantic)]\npub trait {rust}Oracle {{\n{sigs}}}\n\n#[cfg(test)]\n#[allow(non_snake_case, clippy::all, clippy::pedantic)]\nimpl {rust}Oracle for {rust} {{\n{text}}}\n\n"));
        } else if !oracles.is_empty() {
            let text: String = oracles.iter().map(|it| written("pub ", it)).collect();
            body.push_str(&format!("/// The bodies of the model's functions overridden: what their code must give.\n#[cfg(test)]\n#[allow(non_snake_case, clippy::all, clippy::pedantic)]\nimpl {rust} {{\n{text}}}\n\n"));
        }
        // The tests of its evals blocks: functions of tests only.
        if !tests_impl.is_empty() {
            let text: String = tests_impl.iter().map(|it| written("pub ", it)).collect();
            body.push_str(&format!("#[cfg(test)]\nimpl {rust} {{\n{text}}}\n\n"));
        }
    }
    for labels in cx.labelled.clone() {
        let name = labelled_name(&labels);
        if let Some(module) = asked.labelled.get(&name) {
            body.push_str(&format!("pub use {module}::{name};\n\n"));
            continue;
        }
        let ps: Vec<String> = (0..labels.len()).map(|k| format!("T{k}")).collect();
        let fields: Vec<String> = labels.iter().zip(&ps).map(|(l, p)| format!("    pub {}: {p},\n", ident(l))).collect();
        body.push_str(&format!(
            "/// A labelled tuple of the model.\n#[derive(Clone, Debug, PartialEq{more})]\npub struct {}<{}> {{\n{}}}\n\n",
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

    if !proved.block.is_empty() {
        body.push_str(&format!("{}\n", proved.block));
    }

    out.push_str("// Written by `mitra generate` from the model: change the model, not this file.\n");
    // A nested part whose last name another has too is written with its
    // whole path, `Local::Webapp` as `Local_Webapp`.
    if cx.names.values().any(|n| n.contains('_') && defines(&body, n)) {
        out.push_str("#![allow(non_camel_case_types)] // `Local_Webapp` is the model's `Local::Webapp`\n");
    }
    out.push('\n');
    // What the crate stands on: mitra-std's items its code names, and no
    // other (the whole of it, `*`, would be an import some crates leave
    // unused). Placed when the rest is written.
    let imports_at = out.len();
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
            out.push_str("\n// The facts of the functions to generate, as tests.\n#[cfg(test)]\n#[allow(non_snake_case)] // each test named by its task, `ID__N`: `Wc::lines` is `wc__lines`\nmod mitra_facts {\n    use super::*;\n");
            for (name, code, _) in facts {
                out.push_str(&format!("\n    #[test]\n    fn {name}() {{\n        {code}\n    }}\n"));
            }
            out.push_str("}\n");
        }
    }
    let mut links: Vec<Task> = std::mem::take(&mut cx.checks);
    let tests: Vec<&(String, String, String)> = links.iter().flat_map(|t| &t.facts).collect();
    if !tests.is_empty() {
        out.push_str("\n// The facts and claims of the functions linked to your code, as tests of it.\n#[cfg(test)]\n#[allow(non_snake_case)] // each test named by its task, `ID__N`: `Wc::lines` is `wc__lines`\nmod mitra_links {\n    use super::*;\n");
        for (name, code, _) in tests {
            out.push_str(&format!("\n    #[test]\n    fn {name}() {{\n        {code}\n    }}\n"));
        }
        out.push_str("}\n");
    }
    let mut bodies: Vec<Task> = std::mem::take(&mut cx.bodies);
    let tests: Vec<&(String, String, String)> = bodies.iter().flat_map(|t| &t.facts).collect();
    if !tests.is_empty() {
        out.push_str("\n// The facts and claims of the functions compiled from their body, as tests of\n// the Rust written.\n#[cfg(test)]\n#[allow(non_snake_case)] // each test named by its function, `ID__N`: `Wc::lines` is `wc__lines`\nmod mitra_compiled {\n    use super::*;\n");
        for (name, code, _) in tests {
            out.push_str(&format!("\n    #[test]\n    fn {name}() {{\n        {code}\n    }}\n"));
        }
        out.push_str("}\n");
    }
    let mut evals: Vec<Task> = std::mem::take(&mut cx.evals);
    let tests: Vec<&(String, String, String)> = evals.iter().flat_map(|t| &t.facts).collect();
    if !tests.is_empty() {
        out.push_str("\n// The tests of the evals blocks, each on the world its block plays.\n#[cfg(test)]\n#[allow(non_snake_case)] // each test named by its task, `ID__N`: `Wc::lines` is `wc__lines`\nmod mitra_evals {\n    use super::*;\n");
        for (name, code, _) in tests {
            out.push_str(&format!("\n    #[test]\n    fn {name}() {{\n        {code}\n    }}\n"));
        }
        out.push_str("}\n");
    }
    // How the tests write what they saw; with `observe`, every type
    // written too, for the tests of the crates built on this one.
    let mut observed: Vec<(String, String)> = vec![];
    if asked.observe {
        for t in written_types(&cx, plan) {
            if let Some(name) = seen_type(&mut cx, &t) {
                observed.push((ty(&mut cx, &t), name));
            }
        }
    }
    // Those the tests call, and those these call: one written for a row
    // that holds a value no row writes is called by none.
    let mut called: BTreeSet<&str> = observed.iter().map(|(_, name)| name.as_str()).collect();
    let calls = |text: &str, name: &str| text.contains(&format!("mitra_seen::{name}(")) || text.contains(&format!("mitra_seen::{name})"));
    loop {
        let more: Vec<&str> = cx.seen.values().flatten().filter(|(name, _)| !called.contains(name.as_str())).filter(|(name, _)| calls(&out, name) || cx.seen.values().flatten().any(|(by, text)| called.contains(by.as_str()) && calls(text, name))).map(|(name, _)| name.as_str()).collect();
        if more.is_empty() {
            break;
        }
        called.extend(more);
    }
    let shown: String = cx.seen.values().flatten().filter(|(name, _)| called.contains(name.as_str())).map(|(_, text)| format!("{text}\n")).collect();
    if !shown.is_empty() {
        // With `observe`, more is written than these tests use.
        let when = match asked.observe {
            true => "any(test, feature = \"observe\"))]\n#[cfg_attr(not(feature = \"observe\"), allow(dead_code)",
            false => "test",
        };
        out.push_str(&format!("\n// How a test writes the values it saw, as the model writes them, in the rows\n// it prints (`mitra: row …`): `mitra explain` reads each as a measurement.\n#[cfg({when})]\nmod mitra_seen {{\n    use super::*;\n\n{}}}\n", shown.trim_end().to_string() + "\n"));
    }
    for (t, name) in observed {
        out.push_str(&format!("\n#[cfg(feature = \"observe\")]\nimpl mitra::Observe for {t} {{\n    fn observe(&self) -> String {{\n        mitra_seen::{name}(self)\n    }}\n}}\n"));
    }
    let mains = plan
        .entries
        .iter()
        .map(|entry| {
            let (part, f) = entry.rsplit_once("::").unwrap_or(("", entry));
            // On your type, `main` is a function of the `{Part}Model`
            // trait: named through it (`$` the library's name).
            let rust = cx.name(part);
            match cx.linked(part).is_some() && cx.model.parts.iter().any(|p| p.name == part && p.records.iter().any(|r| r.name == part)) {
                true => (entry.clone(), format!("<$::{rust} as $::{rust}Model>::{}", ident(f))),
                false => (entry.clone(), format!("$::{rust}::{}", ident(f))),
            }
        })
        .collect();
    // What the code built names, and what only its tests name: imported
    // for tests only (`use super::*` takes them into each test module).
    let (built, tests) = split_tests(&out[imports_at..]);
    let imports = std_imports(&built, &out);
    let only_tests: Vec<&str> = std_imports(&tests, &out).into_iter().filter(|i| !imports.contains(i)).collect();
    for t in &mut todo {
        // (The type a task writes is itself, of the same name or not.)
        t.yours = STD_TYPES.iter().filter(|n| !t.record || t.signature != format!("pub struct {n}")).filter(|n| reads(&t.signature, n) && defines(&code_only(&out), n)).map(|n| n.to_string()).collect();
    }
    let mut head = String::new();
    if !imports.is_empty() {
        head.push_str(&format!("use mitra_std::{{{}}};\n", imports.join(", ")));
    }
    if !only_tests.is_empty() {
        head.push_str(&format!("#[cfg(test)]\nuse mitra_std::{{{}}};\n", only_tests.join(", ")));
    }
    if !proved.functions.is_empty() {
        head.push_str("use vstd::prelude::*;\n");
    }
    if !head.is_empty() {
        out.insert_str(imports_at, &format!("{head}\n"));
    }
    // The marks of std's methods (`std_method`) have said what to import.
    let out = unmarked(&out);
    for t in todo.iter_mut().chain(&mut links).chain(&mut evals).chain(&mut bodies) {
        t.draft = unmarked(&t.draft);
        for (_, code, _) in &mut t.facts {
            *code = unmarked(code);
        }
    }
    Emitted { rust: out, mains, refused: cx.refused, tasks: todo, links, evals, compiled: cx.compiled, bodies, proofs: proved.proofs, unproved: proved.left }
}

/// The records and enums the crate declares itself, their fields known,
/// that take no type: not std's, not your code's.
fn written_types(cx: &Cx, plan: &Plan) -> Vec<Type> {
    let mut out = vec![];
    for part in cx.model.parts.iter().filter(|p| !std_part(p) && !plan.left_out.contains(&p.name)) {
        let own = |n: &str| match n == part.name {
            true => part.name.clone(),
            false => Path::to(&[&part.name, crate::model::own(n)]).to_string(),
        };
        for r in part.records.iter().filter(|r| r.params.is_empty() && cx.linked(&own(&r.name)).is_none()) {
            out.extend(r.fields.as_ref().map(|_| r.type_()));
        }
        for e in part.enums.iter().filter(|e| e.params.is_empty() && cx.linked(&own(&e.name)).is_none()) {
            out.push(e.type_());
        }
    }
    out
}

const STD_CONTRACTS: [&str; 3] = ["Stdio", "Fs", "Clock"];

/// The code of `text` outside its `#[cfg(test)]` items, and inside them.
fn split_tests(text: &str) -> (String, String) {
    let (mut built, mut tests) = (String::new(), String::new());
    let mut rest = text;
    while let Some(k) = rest.find("#[cfg(test)]") {
        built.push_str(&rest[..k]);
        let item = &rest[k..];
        // The item ends at the brace that closes its first one, strings
        // read as strings.
        let (mut depth, mut quoted, mut escaped, mut end) = (0i64, false, false, item.len());
        for (i, c) in item.char_indices() {
            match (quoted, escaped, c) {
                (true, true, _) => escaped = false,
                (true, false, '\\') => escaped = true,
                (true, false, '"') => quoted = false,
                (true, ..) => {}
                (false, _, '"') => quoted = true,
                (false, _, '{') => depth += 1,
                (false, _, '}') => {
                    depth -= 1;
                    if depth == 0 {
                        end = i + 1;
                        break;
                    }
                }
                (false, _, ';') if depth == 0 => {
                    end = i + 1;
                    break;
                }
                _ => {}
            }
        }
        tests.push_str(&item[..end]);
        rest = &item[end..];
    }
    built.push_str(rest);
    (built, tests)
}

/// The types, contracts and environments of mitra-std.
const STD_TYPES: [&str; 10] = ["BigInt", "BigRational", "Exit", "IoError", "Stdio", "Fs", "Clock", "Terminal", "Disk", "SystemClock"];

/// What a call of a std environment's method (`Disk::read`) is written
/// with, after the method's name: the contract its trait is, which such
/// a call needs in scope. Taken out once the imports are known.
const MARK: char = '\u{E000}';

/// The contract of the std environment `part`.
fn std_contract(part: &str) -> Option<&'static str> {
    match part {
        "Terminal" => Some("Stdio"),
        "Disk" => Some("Fs"),
        "SystemClock" => Some("Clock"),
        _ => None,
    }
}

/// `text` without its marks.
fn unmarked(text: &str) -> String {
    text.split(MARK).step_by(2).collect()
}

/// The code of `text`: its comments left out, its text literals empty. A
/// name in either (`/// … on Disk`, `plays("Disk::read")`) is no use of
/// it (ouivibe's 54: `Disk` and `Fs` imported, unused).
fn code_only(text: &str) -> String {
    let mut out = String::new();
    let mut cs = text.chars().peekable();
    let mut quoted = false;
    while let Some(c) = cs.next() {
        match (quoted, c) {
            (true, '\\') => {
                cs.next();
            }
            (true, '"') => {
                quoted = false;
                out.push(c);
            }
            (true, _) => {}
            (false, '/') if cs.peek() == Some(&'/') => {
                while cs.peek().is_some_and(|c| *c != '\n') {
                    cs.next();
                }
            }
            (false, _) => {
                quoted = c == '"';
                out.push(c);
            }
        }
    }
    out
}

/// Whether `code` holds the word `name` right after `before`.
fn word_after(code: &str, before: &str, name: &str) -> bool {
    let whole = format!("{before}{name}");
    code.match_indices(&whole).any(|(k, _)| !code[k + whole.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_'))
}

/// Whether `code` declares `name`, or takes it from your code by a `use`
/// (`pub use ouivibe::Exit;`, `{Exit, Level}`, `x as Exit`): yours, not
/// std's (ouivibe's 62: both imported was E0252).
fn defines(code: &str, name: &str) -> bool {
    let used = code.lines().map(str::trim).filter(|l| l.starts_with("use ") || l.starts_with("pub use ")).any(|l| {
        let l = l.trim_end_matches(';');
        let last = |item: &str| item.rsplit(" as ").next().unwrap_or(item).rsplit("::").next().unwrap_or(item).trim() == name;
        match l.split_once('{') {
            Some((_, inside)) => inside.trim_end_matches('}').split(',').any(last),
            None => last(l),
        }
    });
    used || ["pub struct ", "pub enum ", "pub trait ", "pub fn "].iter().any(|d| word_after(code, d, name))
}

/// The items of mitra-std that `text` names, to import by name: a type
/// or a function where the text names it (not after `.` or `::`, a
/// function before `(`), a trait where its method is called; none that
/// `whole`, the file `text` is of, defines (a test names your `Exit`,
/// taken by a `use` outside the tests).
fn std_imports(text: &str, whole: &str) -> Vec<&'static str> {
    let (code, whole) = (code_only(text), code_only(whole));
    let text = code.as_str();
    const FNS: [&str; 7] = ["exit_code", "place", "at", "join", "items", "walk", "world"];
    const TRAITS: [(&str, &str); 5] = [("Decoded", "decoded"), ("At", "at_place"), ("Joined", "joined"), ("Items", "items"), ("Walk", "walk")];
    let named = |name: &str, call: bool| {
        text.match_indices(name).any(|(k, _)| {
            let before = text[..k].chars().next_back();
            let after = text[k + name.len()..].chars().next();
            let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == MARK);
            let qualified = text[..k].ends_with('.') || text[..k].ends_with("::");
            !word(before) && !word(after) && !qualified && (!call || after == Some('(') || (name == "world" && text[k..].starts_with("world::")))
        })
    };
    let defined = |name: &str| defines(&whole, name);
    let mut out: Vec<&str> = vec![];
    out.extend(STD_TYPES.iter().filter(|t| named(t, false) && !defined(t)));
    out.extend(FNS.iter().filter(|f| named(f, true) && !defined(f)));
    out.extend(TRAITS.iter().filter(|(_, m)| text.contains(&format!(".{m}("))).map(|(t, _)| *t).filter(|t| !defined(t)));
    // A contract of std's whose method is called on its real environment
    // (`io.write(…)` on a `Terminal`): marked where the call is written.
    for contract in STD_CONTRACTS {
        if text.contains(&format!("{MARK}{contract}{MARK}")) && !out.contains(&contract) && !defined(contract) {
            out.push(contract);
        }
    }
    out.sort_by_key(|n| (n.chars().next().is_some_and(char::is_uppercase), n.to_string()));
    out.dedup();
    out
}

/// Whether a value of `t` is `Eq` in the Rust written: no rational (a
/// `BigRational` is, but its `Eq` is the model's), no function, and of
/// the model's records and enums, those `eqs` holds.
fn is_eq(t: &Type, eqs: &BTreeSet<String>) -> bool {
    match t {
        Type::Truth | Type::Int | Type::Machine(_) | Type::Byte | Type::Char => true,
        Type::Seq(i) | Type::Encoded(i) => is_eq(i, eqs),
        Type::Record(r) if r.name.is_empty() => r.fields.iter().all(|(_, t)| is_eq(t, eqs)),
        Type::Record(r) => eqs.contains(&r.name),
        Type::Enum(e) if e.name == "Option" || e.name == "Result" => e.args.iter().all(|t| is_eq(t, eqs)),
        Type::Enum(e) => eqs.contains(&e.name),
        _ => false,
    }
}

/// Whether `t` names the record or enum `name`, in a list too.
pub fn names_type(t: &Type, name: &str) -> bool {
    match t {
        Type::Enum(e) => e.name == name || e.args.iter().any(|t| names_type(t, name)) || e.variants.iter().any(|(_, ts)| ts.iter().any(|t| names_type(t, name))),
        Type::Record(r) => r.name == name || r.fields.iter().any(|(_, t)| names_type(t, name)),
        Type::Seq(t) | Type::Encoded(t) => names_type(t, name),
        _ => false,
    }
}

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
    let camel: String = labels
        .iter()
        .flat_map(|l| l.split('_'))
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect();
    format!("Labelled{camel}")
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

/// Whether Rust `code` reads the name `n`: the word, outside text
/// literals.
fn reads(code: &str, n: &str) -> bool {
    let cs: Vec<char> = code.chars().collect();
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric() || *c == '_');
    let ns: Vec<char> = n.chars().collect();
    let (mut k, mut quoted) = (0, false);
    while k < cs.len() {
        match (quoted, cs[k]) {
            (true, '\\') => k += 1,
            (_, '"') => quoted = !quoted,
            (false, _) if cs[k..].starts_with(&ns) && !word(k.checked_sub(1).and_then(|j| cs.get(j))) && !word(cs.get(k + ns.len())) && (k == 0 || cs[k - 1] != '.') => return true,
            _ => {}
        }
        k += 1;
    }
    false
}

/// A type lent: a text as `&str`, a list as `&[T]` (what clippy asks
/// of an input lent), any other `&T`.
fn lent_ty(cx: &mut Cx, t: &Type) -> String {
    match t {
        Type::Encoded(c) if **c == Type::Char => "&str".to_string(),
        Type::Seq(t) | Type::Encoded(t) => format!("&[{}]", ty(cx, t)),
        _ => format!("&{}", ty(cx, t)),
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
            (_, true) => format!("{}: {}", ident(n), lent_ty(cx, t)),
            _ => format!("{}: {}", ident(n), ty(cx, t)),
        })
        .collect();
    let gives = ty(cx, &f.gives.1);
    // The names it takes, in scope while its Rust is written: each with
    // its type, lent or given.
    let outer = std::mem::replace(
        &mut cx.scope,
        f.takes.iter().enumerate().map(|(k, (n, t))| (n.clone(), (n != "self").then(|| t.clone()), n == "self" || lent_here.get(k) == Some(&true))).collect(),
    );
    // To the user's code: as it takes each, from what this one was lent.
    let theirs = cx.borrows.get(path).cloned().unwrap_or_default();
    let given: Vec<String> = f
        .takes
        .iter()
        .enumerate()
        .map(|(k, (n, _))| match (n == "self", lent_here.get(k) == Some(&true), theirs.get(k).is_some_and(|t| t.starts_with('&'))) {
            (true, _, _) => named(cx, "self").text,
            (_, false, true) => ident(n),
            _ => named(cx, n).text,
        })
        .collect();
    let args: Vec<String> = lent(cx, path, given);
    // Linked through its part, but the part's code has no function of its
    // name: it is to generate, not to call (the call would be itself).
    // Found: its code read where the tie points, a function to call.
    // A tie to a method where the model has none (`fn run(&self, …)` in
    // a trait's impl for a model's `run(tree)`), or to nothing that is
    // read, calls nothing: the function is to generate.
    let found = cx.borrows.contains_key(path);
    let code = match (way, &f.body) {
        // Overridden: a task, its body the oracle (`NAME__model`).
        (Way::Compile, Some(_)) if cx.overrides.contains(path) => {
            let part = path.rsplit_once("::").map(|(p, _)| p).unwrap_or("");
            let call = task(cx, f, path, &name, &generics, &gives, String::new(), todo);
            let id = task_id(path);
            let test = body_test(cx, f, part, &name, &id, Some(&format!("{name}__model")));
            let draft = cx.draft.take().unwrap_or_default();
            if let Some(t) = todo.last_mut() {
                t.draft = draft;
                match test {
                    Ok(test) => t.facts.push(test),
                    Err(why) => t.untested.push(why),
                }
            }
            call
        }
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
                match body_test(cx, f, part, &name, &id, None) {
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
            let items: Vec<String> = f.takes.iter().map(|(n, _)| named(cx, n).text).collect();
            let shown = format!("{part}::{}", strip_instance(&f.name));
            format!(
                "if mitra_std::world::plays({shown:?}) {{ mitra_std::world::answer({shown:?}, ({})) }} else {}",
                items.iter().map(|i| format!("{i},")).collect::<String>(),
                braced(&code)
            )
        }
        false => code,
    };
    cx.scope = outer;
    // An input the code written never reads is named `_x`.
    let takes: Vec<String> = takes
        .into_iter()
        .zip(&f.takes)
        .map(|(t, (n, _))| match n == "self" || n.starts_with('_') || reads(&code, &ident(n)) {
            true => t,
            false => format!("_{t}"),
        })
        .collect();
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
            (_, true) => format!("{}: {}", ident(n), lent_ty(cx, t)),
            _ => format!("{}: {}", ident(n), ty(cx, t)),
        })
        .collect();
    let signature = format!("pub fn {name}{generics}({}) -> {gives}", takes.join(", "));
    let args: Vec<String> = f.takes.iter().map(|(n, _)| if n == "self" { "self".to_string() } else { ident(n) }).collect();
    let (facts, untested) = fact_tests(cx, f, part, name, &id);
    todo.push(Task { path: path.to_string(), id: id.clone(), why, signature, facts, untested, record: false, draft: String::new(), yours: vec![] });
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
    for (k, e) in f.facts.iter().enumerate() {
        let args: Vec<String> = e.takes.iter().map(crate::print::value).collect();
        let gives = e.gives.as_ref().map(crate::print::value).unwrap_or_else(|| "_".to_string());
        let shown = format!("({}) -> {gives}", args.join(", "));
        let world = !e.given.0.is_empty() || !e.effects.0.is_empty() || !e.effects.1.is_empty();
        if world && f.params.is_empty() {
            // Calls to the world: the environments its givens name are
            // played, answered as the givens say (mitra_std::world).
            match world_test(cx, f, &row_name(cx, f, part, name), e, &[], |cx, items| test_call(cx, f, part, name, items)) {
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
        let said = format!("fact {shown}");
        let called = row_name(cx, f, part, name);
        let args = row_values(&e.takes);
        let row = row(cx, f, &called, args, "got");
        let holds = match expected.as_str() {
            "true" => format!("assert!(got, \"{{}}\", {said:?});"),
            "false" => format!("assert!(!got, \"{{}}\", {said:?});"),
            _ => format!("assert_eq!(got, {expected}, \"{{}}\", {said:?});"),
        };
        let code = format!("let got = {call};\n        {row}{holds}");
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
        // Its names in scope as the test binds them: each owned.
        let outer = std::mem::replace(&mut cx.scope, f.takes.iter().map(|(n, t)| (n.clone(), (n != "self").then(|| t.clone()), false)).collect());
        cx.scope.push((f.gives.0.clone(), Some(f.gives.1.clone()), false));
        let holds = renamed_self(&ex(cx, &c.holds));
        cx.scope = outer;
        let mut rows = vec![];
        // Only where the model has the claim hold, or leaves it to the
        // code: not at a record its own claims refuse, nor where the body
        // gives no value, nor where a run would act on the world.
        let worldly = cx.worldly.contains(&format!("{part}::{}", f.name));
        for row in product(&inputs, 64) {
            match cx.points.as_ref().map(|p| p.stands(f, &c.holds, &row)) {
                Some(crate::agree::Stands::Out) => continue,
                Some(crate::agree::Stands::Open) if worldly && f.body.is_some() => continue,
                _ => {}
            }
            let items: Option<Vec<String>> = row.iter().map(|v| value(cx, v)).collect();
            if let Some(items) = items {
                rows.push(match items.len() {
                    1 => format!("({},)", items[0]),
                    _ => format!("({})", items.join(", ")),
                });
            }
        }
        if cx.refused.len() == before && rows.is_empty() {
            untested.push(format!("claim `{}`: no point it is tested at has a value in the model without the world", c.name));
            continue;
        }
        if cx.refused.len() > before {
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
        let owned: Vec<String> = f.takes.iter().zip(&names).map(|((_, t), n)| if cx.copied(t) { n.clone() } else { format!("{n}.clone()") }).collect();
        let call = test_call(cx, f, part, name, owned);
        let called = row_name(cx, f, part, name);
        let read = mentions(&c.holds, &f.gives.0);
        let got = if read { ident(&f.gives.0) } else { got_name(f) };
        let args = row_names(cx, f, &names);
        let row = row(cx, f, &called, args, &got);
        let given = if read || !row.is_empty() { got } else { "_".to_string() };
        let said = match names.is_empty() {
            true => format!("\"claim `{}`\"", c.name),
            false => format!("\"claim `{}` at {}\", {}", c.name, shown.join(", "), names.join(", ")),
        };
        let code = at_rows(&pattern, &rows, &format!("let {given} = {call};\n            {row}assert!({holds}, {said});"));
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
    // Every row plays a world the crate's own tests cannot: no function
    // of the test either.
    if let Some((_, e, w)) = part.worlds.iter().find(|(t, _, w)| *t == f.name && !matches!(w, crate::model::World::Stub)) {
        task.untested.push(match w {
            crate::model::World::Replay(_) => format!("it replays `{e}`, which the Rust tests do not yet"),
            _ => format!("it plays `{e}` live: the tests of your code run it"),
        });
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
    // Tied to the test it is, so that explain reads the rows it prints as
    // the test's runs.
    tests_impl.push((format!("{}    {}", tie(path), it.0), it.1));
    let name = ident(&f.name);
    let called = format!("{}::{name}", cx.name(&part.name));
    let worlds: Vec<(String, crate::model::World)> = part.worlds.iter().filter(|(t, _, _)| *t == f.name).map(|(_, e, w)| (e.clone(), w.clone())).collect();
    for (k, e) in f.facts.iter().enumerate() {
        let shown = format!("{} row {}", f.name, k + 1);
        match world_test(cx, f, &called, e, &worlds, |cx, items| test_call(cx, f, &part.name, &name, items)) {
            Ok(code) => task.facts.push((format!("{id}__{k}"), code, shown)),
            Err(why) => task.untested.push(format!("{shown}: {why}")),
        }
    }
    cx.evals.push(task);
}

/// The Rust of a row run on a played world: the environments it plays,
/// each given as a stub's answer, the call, what it gives, and the
/// routes its `then` counts. `Err` says why it is not written yet.
fn world_test(cx: &mut Cx, f: &Function, called: &str, e: &crate::model::Fact, worlds: &[(String, crate::model::World)], call: impl Fn(&mut Cx, Vec<String>) -> String) -> Result<String, String> {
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
        // What it answers is printed as the world of the row the test
        // prints (`mitra: given …`).
        let told: Option<Vec<Shown>> = given_takes(cx, f).iter().enumerate().map(|(k, t)| seen(cx, t, &lent_name(t, &format!("a.{k}")))).collect();
        if let (Some(told), Some(gave)) = (told, given_gives(cx, f).and_then(|t| seen(cx, &t, "r"))) {
            let a = if told.is_empty() { "_" } else { "a" };
            let said = Shown::list("(", told.into_iter().map(|t| (None, t)).collect(), ")").then(Shown::plain(" -> ")).then(gave);
            let tell = format!(
                "mitra_std::world::tell::<({}), {gives}>({f:?}, |{a}, r| {});",
                types.iter().map(|t| format!("{t},")).collect::<String>(),
                said.string()
            );
            if !lines.contains(&tell) {
                lines.push(tell);
            }
        }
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
    let args = row_values(&e.takes);
    let row = row(cx, f, called, args, "got");
    lines.push(format!("let {} = {run};", if expected.is_none() && row.is_empty() { "_" } else { "got" }));
    if !row.is_empty() {
        lines.push(row.trim_end().to_string());
    }
    match expected.as_deref() {
        Some("true") => lines.push("assert!(got, \"what the row gives\");".to_string()),
        Some("false") => lines.push("assert!(!got, \"what the row gives\");".to_string()),
        Some(x) => lines.push(format!("assert_eq!(got, {x}, \"what the row gives\");")),
        None => {}
    }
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
                crate::simulation::Pat::Bind(_) | crate::simulation::Pat::Variant(..) | crate::simulation::Pat::Fields(..) => {
                    Err("its route has a pattern the Rust tests do not count yet".to_string())
                }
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

/// The types the environment's function `path` takes, `self` its part.
fn given_takes(cx: &Cx, path: &str) -> Vec<Type> {
    environment_function(cx, path).map(|f| f.takes.iter().map(|(_, t)| t.clone()).collect()).unwrap_or_default()
}

/// The type the environment's function `path` gives.
fn given_gives(cx: &Cx, path: &str) -> Option<Type> {
    environment_function(cx, path).map(|f| f.gives.1.clone())
}

fn environment_function<'m>(cx: &Cx<'m>, path: &str) -> Option<&'m Function> {
    let (part, name) = path.rsplit_once("::")?;
    let p = cx.model.parts.iter().find(|p| p.name == part && p.kind == Kind::Environment)?;
    p.functions.iter().find(|f| strip_instance(&f.name) == name)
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
        match a {
            Some(crate::simulation::Value::Truth(true)) => conds.push(format!("a.{k}")),
            Some(crate::simulation::Value::Truth(false)) => conds.push(format!("!a.{k}")),
            Some(crate::simulation::Value::Text(s)) | Some(crate::simulation::Value::Char(s)) => conds.push(format!("a.{k} == {s:?}")),
            Some(v) => {
                let v = value(cx, v).ok_or("an argument it names is a value not written in Rust yet")?;
                conds.push(format!("a.{k} == {v}"));
            }
            None => {}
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
        } else if c == '*' && cs[k + 1..].starts_with(&['s', 'e', 'l', 'f']) && !word(k + 5) && cs.get(k + 5) != Some(&'.') && (k == 0 || !word(k - 1)) {
            // `*self`, a `Copy` part copied out of `&self`: in a test, the
            // part's value is owned, `this` (ouivibe's 61).
            k += 1;
            continue;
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
/// With `oracle`, the code is an agent's override, and the body is the
/// function of that name, compiled for tests only.
fn body_test(cx: &mut Cx, f: &Function, part: &str, name: &str, id: &str, oracle: Option<&str>) -> Result<(String, String, String), String> {
    let inputs: Option<Vec<Vec<crate::simulation::Value>>> = f.takes.iter().map(|(_, t)| points(t, 4)).collect();
    let Some(inputs) = inputs.filter(|i| i.iter().all(|p| !p.is_empty())) else {
        return Err("its body: a type it takes has no points written yet".to_string());
    };
    let before = cx.refused.len();
    let mut rows = vec![];
    for row in spread(&inputs, 64) {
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
    let owned: Vec<String> = f.takes.iter().zip(&names).map(|((_, t), n)| if cx.copied(t) { n.clone() } else { format!("{n}.clone()") }).collect();
    let yours = test_call(cx, f, part, name, owned.clone());
    // The model's: the library's function; on a type of the user's, the
    // function of its `{Part}Model` trait, named through the trait, with
    // `self` or without: `Gate::earn` would be the user's own inherent
    // `earn`, which Rust picks before a trait's, and the test would hold
    // your code against itself (ouivibe's 38).
    let rust = cx.name(part);
    let lent: Vec<String> = f.takes.iter().zip(&owned).map(|((n, _), o)| if n == "self" { lend(o) } else { o.clone() }).collect();
    let lent = lends_to(cx, &format!("{part}::{}", strip_instance(&f.name)), lent, &[]);
    let model = match (oracle, cx.linked(part).is_some()) {
        (Some(oracle), true) => format!("<{rust} as {rust}Oracle>::{oracle}({})", lent.join(", ")),
        (Some(oracle), false) => format!("{rust}::{oracle}({})", lent.join(", ")),
        (None, true) => format!("<{rust} as {rust}Model>::{name}({})", lent.join(", ")),
        (None, false) => format!("{rust}::{name}({})", lent.join(", ")),
    };
    let whose = match oracle {
        Some(_) => "the code written",
        None => "your code",
    };
    let shown: Vec<String> = f.takes.iter().map(|(n, _)| format!("{n} = {{:?}}")).collect();
    let called = row_name(cx, f, part, name);
    let got = got_name(f);
    let args = row_names(cx, f, &names);
    let row = row(cx, f, &called, args, &got);
    let said = match names.is_empty() {
        true => format!("\"the body of the model (left: {whose}; right: the model's body)\""),
        false => format!("\"the body of the model at {} (left: {whose}; right: the model's body)\", {}", shown.join(", "), names.join(", ")),
    };
    let code = at_rows(&pattern, &rows, &format!("let {got} = {yours};\n            {row}assert_eq!({got}, {model}, {said});"));
    Ok((format!("{id}__body"), code, "the body of the model".to_string()))
}

/// The name `n`, of a value of `t` a test owns, as `seen` reads it.
fn lent_name(t: &Type, n: &str) -> String {
    match lone(t) {
        true => n.to_string(),
        false => format!("&{n}"),
    }
}

/// The steps of a test, `each`, run at every row: a loop, or, at one row
/// (a function that takes nothing has no other), the steps alone (clippy
/// refuses a loop over one element: ouivibe's 54).
fn at_rows(pattern: &str, rows: &[String], each: &str) -> String {
    match rows {
        [row] if pattern == "()" && row == "()" => each.to_string(),
        [row] => format!("let {pattern} = {row};\n        {each}"),
        _ => format!("for {pattern} in [{}] {{\n            {each}\n        }}", rows.join(", ")),
    }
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
            // Too deep for its items: the empty list alone.
            let Some(items) = points(inner, depth - 1) else { return Some(vec![V::Seq((**inner).clone(), vec![])]) };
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
                    // Early, so that a product of few rows has it: two
                    // entries sharing a key is where a tie-break shows
                    // (ouivibe's gap 32).
                    out.insert(1, V::Seq((**inner).clone(), vec![items[0].clone(), V::Record(r.clone(), twin)]));
                }
            }
            out
        }
        Type::Record(r) if depth > 0 && !r.fields.iter().any(|(n, _)| n == crate::model::REST) => {
            let fields: Option<Vec<Vec<V>>> = r.fields.iter().map(|(_, t)| points(t, depth - 1)).collect();
            spread(&fields?, 8).into_iter().map(|vs| V::Record(r.clone(), vs)).collect()
        }
        Type::Enum(e) if depth > 0 => {
            let mut out = vec![];
            for (k, (_, held)) in e.variants.iter().enumerate() {
                let held: Option<Vec<Vec<V>>> = held.iter().map(|t| points(t, depth - 1)).collect();
                out.extend(product(&held?, 3).into_iter().map(|vs| V::Variant(e.clone(), k, vs)));
            }
            out
        }
        // Too deep for its own points: its least value alone, so that a
        // record holding records (a list of them, an enum) still has
        // points (ouivibe's 49: claims "not run yet" on every function
        // taking one).
        Type::Record(_) | Type::Enum(_) => vec![least(t, 8)?],
        _ => return None,
    })
}

/// The least value of `t`: false, 0, the empty text or list, each field's
/// least, the first variant that holds least values; `None` past `depth`
/// (a type that holds itself) or for a type with no points.
fn least(t: &Type, depth: usize) -> Option<crate::simulation::Value> {
    use crate::simulation::Value as V;
    if depth == 0 {
        return None;
    }
    match t {
        Type::Record(r) if !r.fields.iter().any(|(n, _)| n == crate::model::REST) => {
            let vs: Option<Vec<V>> = r.fields.iter().map(|(_, t)| least(t, depth - 1)).collect();
            Some(V::Record(r.clone(), vs?))
        }
        Type::Enum(e) => e.variants.iter().enumerate().find_map(|(k, (_, held))| {
            let vs: Option<Vec<V>> = held.iter().map(|t| least(t, depth - 1)).collect();
            vs.map(|vs| V::Variant(e.clone(), k, vs))
        }),
        Type::Seq(inner) => Some(V::Seq((**inner).clone(), vec![])),
        Type::Record(_) => None,
        _ => points(t, 0)?.into_iter().find(|v| !matches!(v, V::Int(n) if *n < num_bigint::BigInt::from(0)) && !matches!(v, V::Fixed(_, n) if *n < num_bigint::BigInt::from(0))),
    }
}

/// Rows that hold every point of each list at least once (the others
/// at their first point), then the rows of `product`: no point of one
/// input is left out by how the others turn (two entries sharing a key,
/// where a tie-break shows: ouivibe's gap 32).
fn spread<T: Clone + PartialEq>(lists: &[Vec<T>], most: usize) -> Vec<Vec<T>> {
    let mut out: Vec<Vec<T>> = vec![];
    if lists.iter().all(|l| !l.is_empty()) {
        let firsts: Vec<T> = lists.iter().map(|l| l[0].clone()).collect();
        for (k, l) in lists.iter().enumerate() {
            for p in l {
                let mut row = firsts.clone();
                row[k] = p.clone();
                if !out.contains(&row) {
                    out.push(row);
                }
            }
        }
    }
    for row in product(lists, most) {
        if !out.contains(&row) {
            out.push(row);
        }
    }
    out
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
    let items: Vec<String> = f.takes.iter().zip(items).map(|((n, _), it)| if n == "self" { lend(&it) } else { it }).collect();
    let items = lends_to(cx, &path, items, &[]);
    match through(cx, part, strip_instance(&f.name)) {
        Some(whole) => format!("{whole}({})", items.join(", ")),
        None => format!("{}::{name}({})", cx.name(part), items.join(", ")),
    }
}

/// A function of the model on a type of your code, named through its
/// trait (`<Gate as GateModel>::open`): your inherent function of that
/// name is what Rust picks first (ouivibe's 51, 61). `None` on a part of
/// the model's own.
fn through(cx: &Cx, part: &str, name: &str) -> Option<String> {
    let p = cx.model.parts.iter().find(|p| p.name == part)?;
    if cx.linked(part).is_none() || !p.records.iter().any(|r| r.name == p.name) {
        return None;
    }
    let rust = cx.name(part);
    let whose = match p.implements.iter().find(|i| i.functions.iter().any(|f| strip_instance(f) == name)) {
        Some(i) => cx.name(&i.contract),
        None => format!("{rust}Model"),
    };
    Some(format!("<{rust} as {whose}>::{}", ident(name)))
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
        V::Fixed(m, n) => fixed(m, n).text,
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
            match r.positional() {
                true => format!("{}({})", cx.name(&r.name), items.join(", ")),
                false => format!("{} {{ {} }}", cx.name(&r.name), fields.join(", ")),
            }
        }
        V::Variant(en, k, held) => {
            let (v, _) = &en.variants[*k];
            let items: Option<Vec<String>> = held.iter().map(|i| value(cx, i)).collect();
            let items = items?;
            let head = match en.name.as_str() {
                "Option" | "Result" => v.clone(),
                _ => format!("{}::{v}", cx.name(&en.name)),
            };
            match (items.is_empty(), en.fields_of(*k)) {
                (true, _) => head,
                (false, Some(fields)) => format!("{head} {{ {} }}", fields.iter().zip(&items).map(|(f, v)| format!("{}: {v}", ident(f))).collect::<Vec<_>>().join(", ")),
                (false, None) => format!("{head}({})", items.join(", ")),
            }
        }
        _ => return None,
    })
}

/// A piece of a format string and what fills it: `Gate {{ max: {} }}`
/// with `v.max`.
#[derive(Clone, Debug, Default)]
struct Shown {
    template: String,
    fills: Vec<String>,
    /// Its one fill is a `String` already.
    text: bool,
}

impl Shown {
    fn plain(text: &str) -> Shown {
        Shown { template: text.replace('{', "{{").replace('}', "}}"), ..Shown::default() }
    }

    fn fill(template: &str, fill: String, text: bool) -> Shown {
        Shown { template: template.to_string(), fills: vec![fill], text }
    }

    fn then(mut self, more: Shown) -> Shown {
        self.template.push_str(&more.template);
        self.fills.extend(more.fills);
        self.text = false;
        self
    }

    /// `items` between `open` and `close`, each after its label.
    fn list(open: &str, items: Vec<(Option<String>, Shown)>, close: &str) -> Shown {
        let mut out = Shown::plain(open);
        for (k, (label, item)) in items.into_iter().enumerate() {
            let before = format!("{}{}", if k > 0 { ", " } else { "" }, label.map_or(String::new(), |l| format!("{l}: ")));
            out = out.then(Shown::plain(&before)).then(item);
        }
        out.then(Shown::plain(close))
    }

    /// As what a macro takes: its format string, then its fills.
    fn args(&self) -> String {
        let fills: String = self.fills.iter().map(|f| format!(", {f}")).collect();
        format!("{:?}{fills}", self.template)
    }

    /// As Rust that gives a `String`.
    fn string(&self) -> String {
        match (&self.fills[..], self.template.as_str()) {
            ([], t) => format!("{:?}.to_string()", t.replace("{{", "{").replace("}}", "}")),
            ([one], "{}") if self.text => one.clone(),
            ([one], "{}") => format!("{one}.to_string()"),
            _ => format!("format!({})", self.args()),
        }
    }
}

/// `|x| each` as what `map` takes: the function alone where `each` is
/// one called on `x` (clippy's redundant_closure).
fn mapped(each: &str) -> String {
    match each.strip_suffix("(x)") {
        Some(f) if f.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':') => f.to_string(),
        _ => format!("|x| {each}"),
    }
}

/// Rust that writes the value `e` as the model writes it, for the rows a
/// test prints (`mitra: row …`): read by `mitra explain` at the type the
/// model gives, so written from that type, not from what your types
/// derive. `None` where the model leaves the type open.
fn seen(cx: &mut Cx, t: &Type, e: &str) -> Option<Shown> {
    Some(match t {
        Type::Truth | Type::Int | Type::Machine(_) | Type::Byte => Shown::fill("{}", e.to_string(), false),
        Type::Real => Shown { template: "{}/{}".to_string(), fills: vec![format!("{e}.numer()"), format!("{e}.denom()")], text: false },
        Type::Char => Shown::fill("'{}'", format!("{e}.escape_debug()"), false),
        Type::Encoded(c) if **c == Type::Char => Shown::fill("{:?}", e.to_string(), false),
        Type::Seq(i) | Type::Encoded(i) => {
            let each = seen(cx, i, "x")?.string();
            Shown::plain("[").then(Shown::fill("{}", format!("{e}.iter().map({}).collect::<Vec<_>>().join(\", \")", mapped(&each)), true)).then(Shown::plain("]"))
        }
        Type::Record(r) if r.name.is_empty() => {
            let mut items = vec![];
            for (n, t) in r.fields.iter() {
                items.push((r.labelled().then(|| n.clone()), seen(cx, t, &lent_name(t, &format!("{e}.{}", ident(n))))?));
            }
            Shown::list("(", items, ")")
        }
        Type::Enum(en) if en.name == "Option" => {
            let held = Shown::list("Some(", vec![(None, seen(cx, en.args.first()?, "x")?)], ")").string();
            Shown::fill("{}", format!("match {e} {{ Some(x) => {held}, None => \"None\".to_string() }}"), true)
        }
        Type::Enum(en) if en.name == "Result" => {
            let ok = seen(cx, en.args.first()?, "x")?;
            let err = seen(cx, en.args.get(1)?, "x")?;
            let arm = |v: &str, held: Shown, t: &Type| match t {
                // `Ok(())`: nothing in it to name.
                Type::Record(r) if r.name.is_empty() && r.fields.is_empty() => format!("{v}(()) => \"{v}(())\".to_string()"),
                _ => format!("{v}(x) => {}", Shown::list(&format!("{v}("), vec![(None, held)], ")").string()),
            };
            Shown::fill("{}", format!("match {e} {{ {}, {} }}", arm("Ok", ok, en.args.first()?), arm("Err", err, en.args.get(1)?)), true)
        }
        Type::Record(_) | Type::Enum(_) => Shown::fill("{}", format!("mitra_seen::{}({e})", seen_type(cx, t)?), true),
        Type::Param { .. } | Type::Fn(..) => return None,
    })
}

/// The function of `mitra_seen` that writes a value of the named type
/// `t`, written once.
fn seen_type(cx: &mut Cx, t: &Type) -> Option<String> {
    let rust = ty(cx, t);
    if let Some(known) = cx.seen.get(&rust) {
        return known.as_ref().map(|(n, _)| n.clone());
    }
    let snake: String = task_id(&rust.replace(['<', '>', ',', ' ', '(', ')'], "_"));
    let name = ident(snake.trim_matches('_'));
    // Known before its fields are written: a type may hold itself in a list.
    cx.seen.insert(rust.clone(), Some((name.clone(), String::new())));
    let body = match t {
        Type::Record(r) if !r.fields.iter().any(|(n, _)| n == crate::model::REST) && !left_open(cx.model, &r.name) => {
            let positional = r.positional();
            let mut items = Some(vec![]);
            for (n, t) in r.fields.iter() {
                let code = seen(cx, t, &lent_name(t, &format!("v.{}", ident(n))));
                items = items.zip(code).map(|(mut items, code)| {
                    items.push(((!positional).then(|| n.clone()), code));
                    items
                });
            }
            let (open, close) = match positional {
                _ if r.fields.is_empty() => (format!("{} {{", r.name), " }"),
                true => (format!("{}(", r.name), ")"),
                false => (format!("{} {{ ", r.name), " }"),
            };
            items.map(|items| Shown::list(&open, items, close).string())
        }
        Type::Enum(en) => {
            let mut arms = Some(String::new());
            for (k, (v, held)) in en.variants.iter().enumerate() {
                let names: Vec<String> = match en.fields_of(k) {
                    Some(fields) if !held.is_empty() => fields.to_vec(),
                    _ => (0..held.len()).map(|k| format!("x{k}")).collect(),
                };
                let mut items = Some(vec![]);
                for (n, t) in names.iter().zip(held) {
                    let code = seen(cx, t, &ident(n));
                    items = items.zip(code).map(|(mut items, code)| {
                        items.push((en.fields_of(k).map(|_| n.clone()), code));
                        items
                    });
                }
                let bound: Vec<String> = names.iter().map(|n| ident(n)).collect();
                let whole = format!("{}::{v}", en.name);
                let (pattern, open, close) = match (held.is_empty(), en.fields_of(k).is_some()) {
                    (true, _) => (String::new(), whole.clone(), ""),
                    (_, true) => (format!(" {{ {} }}", bound.join(", ")), format!("{whole} {{ "), " }"),
                    (_, false) => (format!("({})", bound.join(", ")), format!("{whole}("), ")"),
                };
                arms = arms.zip(items).map(|(arms, items)| format!("{arms}{}::{v}{pattern} => {},\n", cx.name(&en.name), Shown::list(&open, items, close).string()));
            }
            arms.map(|arms| format!("match v {{\n{arms}}}"))
        }
        _ => None,
    };
    let Some(body) = body else {
        cx.seen.insert(rust, None);
        return None;
    };
    let v = if reads(&body, "v") { "v" } else { "_v" };
    let text = format!("    pub fn {name}({v}: &{rust}) -> String {{\n{body}\n}}\n");
    cx.seen.insert(rust, Some((name.clone(), text)));
    Some(name)
}

/// Whether `seen` reads a value of `t` where it is (`v.n`, formatted, or a
/// method called on it), or takes it lent (`&v.gate`).
fn lone(t: &Type) -> bool {
    match t {
        Type::Record(r) => r.name.is_empty(),
        Type::Enum(_) => false,
        _ => true,
    }
}

/// Whether the model leaves the fields of the record `name` open.
fn left_open(model: &Model, name: &str) -> bool {
    model.parts.iter().flat_map(|p| &p.records).any(|r| r.name == name && r.fields.is_none())
}

/// The value `v` as a row writes it, whole: a variant by its enum's
/// path, as `seen` writes it when the test runs. `None` for a value no
/// run takes (`_`, `#a`).
fn row_value(v: &crate::simulation::Value) -> Option<String> {
    use crate::simulation::Value as V;
    let all = |vs: &[V]| vs.iter().map(row_value).collect::<Option<Vec<String>>>();
    let fields = |r: &[(String, Type)], vs: &[V]| Some(r.iter().zip(all(vs)?).map(|((n, _), v)| format!("{n}: {v}")).collect::<Vec<_>>().join(", "));
    Some(match v {
        V::Truth(_) | V::Int(_) | V::Real(_) | V::Text(_) | V::Char(_) | V::Fixed(..) => crate::print::value(v),
        V::Byte(b) => b.to_string(),
        V::Seq(_, vs) => format!("[{}]", all(vs)?.join(", ")),
        V::Record(r, vs) if r.labelled() => format!("({})", fields(&r.fields, vs)?),
        V::Record(r, vs) if r.name.is_empty() || r.positional() => format!("{}({})", r.name, all(vs)?.join(", ")),
        V::Record(r, vs) if vs.is_empty() => format!("{} {{ }}", r.name),
        V::Record(r, vs) => format!("{} {{ {} }}", r.name, fields(&r.fields, vs)?),
        V::Variant(e, k, vs) => {
            let (v, _) = e.variants.get(*k)?;
            let name = match e.name.as_str() {
                "Option" | "Result" => v.clone(),
                _ => format!("{}::{v}", e.name),
            };
            match (vs.is_empty(), e.fields_of(*k)) {
                (true, _) => name,
                (_, Some(fs)) => format!("{name} {{ {} }}", fs.iter().zip(all(vs)?).map(|(f, v)| format!("{f}: {v}")).collect::<Vec<_>>().join(", ")),
                (_, None) => format!("{name}({})", all(vs)?.join(", ")),
            }
        }
        _ => return None,
    })
}

/// The name a row gives the function `test_call` calls: your code's
/// where it is linked, else the library's (its tie says which function
/// of the model it is).
fn row_name(cx: &Cx, f: &Function, part: &str, name: &str) -> String {
    let path = format!("{part}::{}", strip_instance(&f.name));
    match (cx.links.contains_key(&path) || cx.borrows.contains_key(&path)).then(|| cx.linked(&path)).flatten() {
        Some(code) => code,
        None => format!("{}::{name}", cx.name(part)),
    }
}

/// The statement that prints the row a test saw: `mitra: row f (a, b) ->
/// got`, which `mitra explain` reads as a measurement. `args` is each
/// input, as written, `got` the name of what the call gave. Empty for a
/// value no row can write.
fn row(cx: &mut Cx, f: &Function, called: &str, args: Option<Vec<Shown>>, got: &str) -> String {
    let (Some(args), Some(gave)) = (args, seen(cx, &f.gives.1, &lent_name(&f.gives.1, got))) else { return String::new() };
    let args = Shown::list("(", args.into_iter().map(|a| (None, a)).collect(), ")");
    format!("println!({});\n            ", Shown::plain(&format!("mitra: row {called} ")).then(args).then(Shown::plain(" -> ")).then(gave).args())
}

/// The inputs of a fact, as `row` takes them.
fn row_values(vs: &[crate::simulation::Value]) -> Option<Vec<Shown>> {
    vs.iter().map(|v| row_value(v).map(|v| Shown::plain(&v))).collect()
}

/// The inputs a test holds by name, as `row` takes them.
fn row_names(cx: &mut Cx, f: &Function, names: &[String]) -> Option<Vec<Shown>> {
    f.takes.iter().zip(names).map(|((_, t), n)| seen(cx, t, &lent_name(t, n))).collect()
}

/// A name for what a call gave that no input of `f` has.
fn got_name(f: &Function) -> String {
    let mut got = "got".to_string();
    while f.takes.iter().any(|(n, _)| *n == got) {
        got.push('_');
    }
    got
}

fn written(public: &str, (sig, code): &(String, String)) -> String {
    // A tie line written above the signature stays above the rest.
    let (above, sig) = match sig.rsplit_once("\n    ") {
        Some((tie, sig)) => (format!("    {tie}\n"), sig),
        None => (String::new(), sig.as_str()),
    };
    format!("{above}    {}{public}{sig} {}\n", many_inputs(sig), braced(code))
}

/// The tie of what Mitra writes for `path`, the line above it.
fn tie(path: &str) -> String {
    format!("// mitra: implements {path}\n")
}

/// For a signature of more than 7 inputs, the allow of clippy's
/// `too_many_arguments`: the model's signature is the contract, not the
/// code's to change (ouivibe's regression 2).
pub fn many_inputs(sig: &str) -> &'static str {
    let Some(open) = sig.find('(') else { return "" };
    let (mut depth, mut count, mut any) = (0i64, 1usize, false);
    for c in sig[open + 1..].chars() {
        match c {
            '(' | '<' | '[' => depth += 1,
            ')' | '>' | ']' if depth == 0 => break,
            ')' | '>' | ']' => depth -= 1,
            ',' if depth == 0 => count += 1,
            c if !c.is_whitespace() => any = true,
            _ => {}
        }
    }
    match any && count > 7 {
        true => "#[allow(clippy::too_many_arguments)] // the model's signature\n    ",
        false => "",
    }
}

/// How tightly a Rust expression binds, weakest first: an operand that
/// binds less than its place asks is put in parentheses, and only then
/// (Rust and clippy hold parentheses that change nothing as noise). A
/// block, an `if`, a `match` are put in parentheses wherever an operand
/// goes.
const BLOCK: u8 = 0;
const OR: u8 = 1;
const AND: u8 = 2;
const CMP: u8 = 3;
const ADD: u8 = 4;
const MUL: u8 = 5;
const UNARY: u8 = 6;
const POST: u8 = 7;

/// Rust written for an expression: its text, how tightly it binds, and
/// whether a struct literal stands in it outside any bracket (Rust reads
/// `if x == S { .. } {` wrong: there it is put in parentheses).
struct R {
    text: String,
    prec: u8,
    bare: bool,
}

fn r(text: String, prec: u8) -> R {
    R { text, prec, bare: false }
}

impl R {
    /// As an operand where `need` is asked: in parentheses if it binds
    /// less.
    fn at(self, need: u8) -> R {
        match self.prec < need {
            true => r(format!("({})", self.text), POST),
            false => self,
        }
    }
}

/// A place a name holds, read where it is: its Rust, and whether it is
/// lent (a reference already: `&self`, an input taken `&str`).
struct Place {
    at: String,
    lent: bool,
}

impl Place {
    /// Lent to a call: `&x`, or `x` when it is lent already.
    fn borrowed(&self) -> String {
        match self.lent {
            true => self.at.clone(),
            false => format!("&{}", self.at),
        }
    }
}



fn arg(cx: &mut Cx, args: &[Arg<Op>], k: usize) -> String {
    argr(cx, args, k).text
}

fn argr(cx: &mut Cx, args: &[Arg<Op>], k: usize) -> R {
    match args.get(k) {
        Some(a) => rx(cx, &a.body),
        None => r(cx.no("an operation missing an argument"), POST),
    }
}

/// A char as a Rust `String` of its one grapheme: `'\r\n'` and `'é'`
/// as e and an accent mark are chars too (Mitra's char is one grapheme,
/// the user's 2026-11-24; a string in Rust, the user's 2026-12-19).
fn char_literal(_cx: &mut Cx, c: &str) -> String {
    format!("String::from({c:?})")
}

/// A literal of `m`: `5i64`; the lowest of a signed type by its name
/// (`-9223372036854775808i64` reads as the negation of a literal past
/// the range).
fn fixed(m: &Machine, n: &num_bigint::BigInt) -> R {
    if m.signed && *n == m.lowest() {
        return r(format!("{}::MIN", machine(m)), POST);
    }
    let prec = match n.sign() == num_bigint::Sign::Minus {
        true => UNARY,
        false => POST,
    };
    r(format!("{n}{}", machine(m)), prec)
}

/// An expression as Rust: every value owned.
fn ex(cx: &mut Cx, e: &Expression<Op>) -> String {
    rx(cx, e).text
}

/// An expression as the condition of an `if` or the value a `match`
/// reads: a struct literal outside brackets put in parentheses.
fn cond(cx: &mut Cx, e: &Expression<Op>) -> String {
    let it = rx(cx, e);
    match it.bare {
        true => format!("({})", it.text),
        false => it.text,
    }
}

/// `code` as the body of a block: a block already is one.
fn braced(code: &str) -> String {
    match is_block(code) {
        true => code.to_string(),
        false => format!("{{ {code} }}"),
    }
}

/// Whether `code` is one block, `{ … }`, its first brace closed by its
/// last (outside text literals).
fn is_block(code: &str) -> bool {
    let code = code.trim();
    if !code.starts_with('{') || !code.ends_with('}') {
        return false;
    }
    let (mut depth, mut quoted, mut escaped) = (0i64, false, false);
    for (k, c) in code.char_indices() {
        if quoted {
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => quoted = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 && k + 1 < code.len() {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

/// A name read: a `Copy` value as it is, a value lent copied out of its
/// reference (`to_owned`: `&str` to `String`), any other cloned.
fn named(cx: &Cx, n: &str) -> R {
    if n == "self" {
        // A part whose value is `Copy`: copied out of `&self`, not cloned
        // (ouivibe's 61 and 58: clippy's clone_on_copy).
        return match self_copied(cx) {
            true => r("*self".to_string(), UNARY),
            false => r("self.clone()".to_string(), POST),
        };
    }
    let id = ident(n);
    if cx.scope.iter().rposition(|(m, _, _)| m == n).is_some_and(|k| cx.moved.contains(&k)) {
        return r(id, POST);
    }
    match cx.bound(n) {
        Some((Some(t), true)) if cx.copied(&t) => r(format!("*{id}"), UNARY),
        Some((Some(t), false)) if cx.copied(&t) => r(id, POST),
        Some((_, true)) => r(format!("{id}.to_owned()"), POST),
        _ => r(format!("{id}.clone()"), POST),
    }
}

/// Whether `self`, in the function being written, is a value of a part
/// whose type is `Copy`.
fn self_copied(cx: &Cx) -> bool {
    cx.at.rsplit_once("::").is_some_and(|(part, _)| cx.copies.contains(part))
}

/// An operand compared where it is: a place read in place (lent: what
/// it refers to), else the value.
fn compared(cx: &mut Cx, e: &Expression<Op>, need: u8) -> R {
    match place(cx, e) {
        Some(p) if p.lent => r(format!("*{}", p.at), UNARY),
        Some(p) => r(p.at, POST),
        None => rx(cx, e).at(need),
    }
}

/// What a text method takes, a pattern: a literal as `"…"`, a place
/// lent, any other value lent.
fn pattern(cx: &mut Cx, e: &Expression<Op>) -> String {
    match e {
        Expression::Apply(Op::Text(s), _) | Expression::Apply(Op::Char(s), _) => format!("{s:?}"),
        _ => match place(cx, e) {
            Some(p) => p.borrowed(),
            None => format!("&{}", rx(cx, e).at(UNARY).text),
        },
    }
}

/// `a == b` as clippy asks it written: with a literal `true`, the other
/// side alone; with `None`, `is_none()`; with a text literal, the text
/// compared to it as `&str`, not made a `String`.
fn equal(cx: &mut Cx, a: &Expression<Op>, b: &Expression<Op>, negated: bool) -> R {
    let not = |it: R| match negated {
        true => r(format!("!{}", it.at(UNARY).text), UNARY),
        false => it,
    };
    if let Some(it) = lengths_compared(cx, a, if negated { "!=" } else { "==" }, b) {
        return it;
    }
    for (x, y) in [(a, b), (b, a)] {
        match x {
            Expression::Apply(Op::Truth(t), _) => {
                let it = rx(cx, y);
                return match *t != negated {
                    true => it,
                    false => r(format!("!{}", it.at(UNARY).text), UNARY),
                };
            }
            Expression::Apply(Op::Variant(en, k), held) if en.name == "Option" && held.is_empty() && en.variants[*k].0 == "None" => {
                let it = match place(cx, y) {
                    Some(p) => r(p.at, POST),
                    None => rx(cx, y).at(POST),
                };
                let way = if negated { "is_some" } else { "is_none" };
                return r(format!("{}.{way}()", it.text), POST);
            }
            // `t == ""`, `xs == []`: `is_empty()` (clippy's
            // `comparison_to_empty`).
            Expression::Apply(Op::Text(s), _) if s.is_empty() => return empty(cx, y, negated),
            Expression::Apply(Op::Seq(_), items) if items.is_empty() => return empty(cx, y, negated),
            Expression::Apply(Op::Text(s), _) | Expression::Apply(Op::Char(s), _) => {
                let it = match place(cx, y) {
                    Some(p) => r(p.at, POST),
                    None => rx(cx, y).at(CMP + 1),
                };
                let op = if negated { "!=" } else { "==" };
                return R { text: format!("{} {op} {s:?}", it.text), prec: CMP, bare: it.bare };
            }
            _ => {}
        }
    }
    let (l, rr) = (compared(cx, a, CMP + 1), compared(cx, b, CMP + 1));
    let op = if negated { "!=" } else { "==" };
    let _ = not;
    R { text: format!("{} {op} {}", l.text, rr.text), prec: CMP, bare: l.bare || rr.bare }
}

/// `e == ""` or `e == []` as Rust says it: `e.is_empty()`, `!` before
/// it when negated.
fn empty(cx: &mut Cx, e: &Expression<Op>, negated: bool) -> R {
    let at = match place(cx, e) {
        Some(p) => p.at,
        None => rx(cx, e).at(POST).text,
    };
    match negated {
        true => r(format!("!{at}.is_empty()"), UNARY),
        false => r(format!("{at}.is_empty()"), POST),
    }
}

/// Whether `e` is made of lengths and small whole numbers added, so that
/// Rust's own `usize` holds it whatever the lengths: how many lengths,
/// and what is added to them. A list or a text is `isize::MAX` long at
/// most; counted for a machine of 32 bits, so for one of 64 too.
fn sized(e: &Expression<Op>) -> Option<(u64, u64)> {
    let (lengths, more) = match e {
        Expression::Apply(Op::Len, _) => (1, 0),
        Expression::Apply(Op::Int(n), _) => (0, u64::from(u32::try_from(n).ok()?)),
        Expression::Apply(Op::Add, args) => {
            let [a, b] = &args[..] else { return None };
            let ((la, ma), (lb, mb)) = (sized(&a.body)?, sized(&b.body)?);
            (la + lb, ma + mb)
        }
        _ => return None,
    };
    let most = lengths * u64::from(i32::MAX.unsigned_abs()) + more;
    (most <= u64::from(u32::MAX)).then_some((lengths, more))
}

/// `e`, which `sized` holds, as a `usize`.
fn size(cx: &mut Cx, e: &Expression<Op>) -> R {
    match e {
        Expression::Apply(Op::Len, args) => r(format!("{}.len()", measured(cx, args)), POST),
        Expression::Apply(Op::Int(n), _) => r(n.to_string(), POST),
        Expression::Apply(Op::Add, args) if args.len() == 2 => {
            let (a, b) = (size(cx, &args[0].body).at(ADD), size(cx, &args[1].body).at(ADD + 1));
            r(format!("{} + {}", a.text, b.text), ADD)
        }
        _ => r(cx.no("a length that is none"), POST),
    }
}

/// The list or the text whose length is read, where it is.
fn measured(cx: &mut Cx, args: &[Arg<Op>]) -> String {
    match args.first().and_then(|x| place(cx, &x.body)) {
        Some(p) => p.at,
        None => argr(cx, args, 0).at(POST).text,
    }
}

/// `a op b` when a length is in it and `usize` holds both sides: compared
/// as Rust's own numbers, not as `BigInt`s; with nothing, `is_empty()`
/// (clippy's `len_zero`). `None` for any other, and for what is always
/// true or always false (`0 <= xs.len()`), which clippy refuses of a
/// `usize`.
fn lengths_compared(cx: &mut Cx, a: &Expression<Op>, op: &str, b: &Expression<Op>) -> Option<R> {
    let ((la, ma), (lb, mb)) = (sized(a)?, sized(b)?);
    if la + lb == 0 {
        return None;
    }
    let none = |lengths: u64, more: u64| lengths == 0 && more == 0;
    if (op == "<=" && none(la, ma)) || (op == "<" && none(lb, mb)) {
        return None;
    }
    let one = |lengths: u64, more: u64| lengths == 0 && more == 1;
    let list = |e: &Expression<Op>| matches!(e, Expression::Apply(Op::Len, _));
    let of = |e: &Expression<Op>| match e {
        Expression::Apply(_, args) => args.first().map(|x| x.body.clone()),
        Expression::Name(_) => None,
    };
    // The list compared with nothing, and whether it is to hold something.
    let nothing = match op {
        "==" | "!=" if list(a) && none(lb, mb) => Some((of(a)?, op == "!=")),
        "==" | "!=" if list(b) && none(la, ma) => Some((of(b)?, op == "!=")),
        "<" if list(a) && one(lb, mb) => Some((of(a)?, false)),
        "<=" if list(a) && none(lb, mb) => Some((of(a)?, false)),
        "<" if list(b) && none(la, ma) => Some((of(b)?, true)),
        "<=" if list(b) && one(la, ma) => Some((of(b)?, true)),
        _ => None,
    };
    if let Some((xs, holds)) = nothing {
        return Some(empty(cx, &xs, holds));
    }
    // `x + 1 <= y` is `x < y` (clippy's `int_plus_one`).
    let (a, op) = match (op, a) {
        ("<=", Expression::Apply(Op::Add, two)) if sized(&two[1].body) == Some((0, 1)) => (&two[0].body, "<"),
        ("<=", Expression::Apply(Op::Add, two)) if sized(&two[0].body) == Some((0, 1)) => (&two[1].body, "<"),
        _ => (a, op),
    };
    let (x, y) = (size(cx, a), size(cx, b));
    Some(r(format!("{} {op} {}", x.text, y.text), CMP))
}

/// `xs[i]` as Rust writes it, when `i` is a small whole number or a
/// length less one: a place past the end, or before the start, panics as
/// `at` does (what `usize` wraps to is past the end of any list). `None`
/// for any other place, a `BigInt`.
fn indexed(cx: &mut Cx, xs: &Expression<Op>, i: &Expression<Op>) -> Option<R> {
    let at = place(cx, xs)?.at;
    let (read, copied) = match type_of(cx, xs)? {
        Type::Seq(t) => (at, cx.copied(&t)),
        Type::Encoded(_) => (format!("{at}.as_bytes()"), true),
        _ => return None,
    };
    let i = match i {
        Expression::Apply(Op::Sub, two) if two.len() == 2 => {
            let (from, less) = (sized(&two[0].body)?, sized(&two[1].body)?);
            if from.0 == 0 || !matches!(less, (0, _) | (1, 0)) {
                return None;
            }
            let (from, less) = (size(cx, &two[0].body).at(ADD), size(cx, &two[1].body).at(ADD + 1));
            format!("{} - {}", from.text, less.text)
        }
        _ => {
            sized(i)?;
            size(cx, i).text
        }
    };
    Some(r(format!("{read}[{i}]{}", if copied { "" } else { ".clone()" }), POST))
}

/// `lo <= x && x <= hi`, or `x < lo || x > hi` (`and` false), of machine
/// numbers between two literals: `(lo..=hi).contains(&x)`, as clippy
/// holds it (manual_range_contains); after other terms of the same chain
/// too. `None` for any other pair.
fn ranged(cx: &mut Cx, args: &[Arg<Op>], and: bool) -> Option<R> {
    let [a, b] = args else { return None };
    let same = |op: &Op| matches!((op, and), (Op::And, true) | (Op::Or, false));
    // The term before `b`: `a`, or the last one of its chain.
    let (rest, near) = match &a.body {
        Expression::Apply(op, two) if same(op) && two.len() == 2 => (Some(&two[0]), &two[1].body),
        near => (None, near),
    };
    // A bound: what it bounds, the literal, whether from below, and
    // whether the literal is in the range.
    fn bound(e: &Expression<Op>, and: bool) -> Option<(&Expression<Op>, (&Machine, &num_bigint::BigInt), bool, bool)> {
        let Expression::Apply(op @ (Op::Less | Op::AtMost), two) = e else { return None };
        let [x, y] = &two[..] else { return None };
        let held = matches!(op, Op::AtMost) == and;
        match (&x.body, &y.body) {
            (Expression::Apply(Op::Fixed(..), _), Expression::Apply(Op::Fixed(..), _)) => None,
            (Expression::Apply(Op::Fixed(m, n), _), x) => Some((x, (m, n), and, held)),
            (x, Expression::Apply(Op::Fixed(m, n), _)) => Some((x, (m, n), !and, held)),
            _ => None,
        }
    }
    let (one, two) = (bound(near, and)?, bound(&b.body, and)?);
    let (lo, hi) = match (one.2, two.2) {
        (true, false) => (one, two),
        (false, true) => (two, one),
        _ => return None,
    };
    if lo.0 != hi.0 || !lo.3 || lo.1 .1 >= hi.1 .1 {
        return None;
    }
    let x = rx(cx, lo.0).at(UNARY);
    let dots = if hi.3 { "..=" } else { ".." };
    let not = if and { "" } else { "!" };
    let it = r(format!("{not}({}{dots}{}).contains(&{})", fixed(lo.1 .0, lo.1 .1).text, fixed(hi.1 .0, hi.1 .1).text, x.text), if and { POST } else { UNARY });
    Some(match rest {
        None => it,
        Some(rest) => {
            let prec = if and { AND } else { OR };
            let first = rx(cx, &rest.body).at(prec);
            r(format!("{} {} {}", first.text, if and { "&&" } else { "||" }, it.text), prec)
        }
    })
}

/// `a op b`: each side in parentheses only where it binds less than
/// `op` (the right side, and both of a comparison, where it binds as
/// much).
fn binary(cx: &mut Cx, args: &[Arg<Op>], op: &str, prec: u8) -> R {
    if let (CMP, [a, b]) = (prec, args) {
        if let Some(it) = lengths_compared(cx, &a.body, op, &b.body) {
            return it;
        }
    }
    let left = if prec == CMP { prec + 1 } else { prec };
    let (l, rr) = match prec == CMP {
        true => (
            args.first().map(|a| compared(cx, &a.body, left)).unwrap_or_else(|| r(cx.no("an operation missing an argument"), POST)),
            args.get(1).map(|a| compared(cx, &a.body, prec + 1)).unwrap_or_else(|| r(cx.no("an operation missing an argument"), POST)),
        ),
        false => (argr(cx, args, 0).at(left), argr(cx, args, 1).at(prec + 1)),
    };
    R { text: format!("{} {op} {}", l.text, rr.text), prec, bare: l.bare || rr.bare }
}

/// A pattern of a Rust arm: a name, with its type, or a variant or a
/// record with a pattern for each thing it holds.
#[derive(Clone)]
enum Held {
    Name(String, Type),
    Variant(crate::simulation::Enum, usize, Vec<Held>),
    Fields(crate::simulation::Record, Vec<Held>),
}

impl Held {
    /// The names it binds, with their types.
    fn names(&self) -> Vec<(String, Type)> {
        match self {
            Held::Name(n, t) => vec![(n.clone(), t.clone())],
            Held::Variant(_, _, hs) | Held::Fields(_, hs) => hs.iter().flat_map(Held::names).collect(),
        }
    }
    fn binds(&self, n: &str) -> bool {
        n != "_" && self.names().iter().any(|(m, _)| m == n)
    }
    /// It, `to` in place of the name `n`.
    fn with(&self, n: &str, to: &Held) -> Held {
        let all = |hs: &[Held]| hs.iter().map(|h| h.with(n, to)).collect();
        match self {
            Held::Name(m, _) if m == n => to.clone(),
            Held::Name(..) => self.clone(),
            Held::Variant(en, k, hs) => Held::Variant(en.clone(), *k, all(hs)),
            Held::Fields(rec, hs) => Held::Fields(rec.clone(), all(hs)),
        }
    }
    /// It in Rust, a name `body` does not read written `_`.
    fn rust(&self, cx: &Cx, body: &Expression<Op>) -> String {
        // `{ x, y: b }`; `..` for the fields not read, in a record's.
        let by_name = |fields: Vec<&String>, held: Vec<String>, skips: bool| {
            let read = fields.iter().zip(&held).filter(|(_, b)| !skips || *b != "_").map(|(f, b)| match ident(f) == *b {
                true => b.clone(),
                false => format!("{}: {b}", ident(f)),
            });
            let rest = skips && held.iter().any(|b| b == "_");
            format!("{{ {} }}", read.chain(rest.then(|| "..".to_string())).collect::<Vec<_>>().join(", "))
        };
        match self {
            Held::Name(n, _) => binding(std::slice::from_ref(n), body).remove(0),
            Held::Variant(en, k, hs) => {
                let v = &en.variants[*k].0;
                let head = match en.name.as_str() {
                    "Option" | "Result" => v.clone(),
                    _ => format!("{}::{v}", cx.name(&en.name)),
                };
                let held: Vec<String> = hs.iter().map(|h| h.rust(cx, body)).collect();
                match (held.is_empty(), en.fields_of(*k)) {
                    (true, _) => head,
                    (false, Some(fields)) => format!("{head} {}", by_name(fields.iter().collect(), held, false)),
                    (false, None) => format!("{head}({})", held.join(", ")),
                }
            }
            Held::Fields(rec, hs) => {
                let held: Vec<String> = hs.iter().map(|h| h.rust(cx, body)).collect();
                match (rec.name.is_empty(), rec.positional()) {
                    (true, _) => format!("({})", held.join(", ")),
                    (false, true) => format!("{}({})", cx.name(&rec.name), held.join(", ")),
                    (false, false) => format!("{} {}", cx.name(&rec.name), by_name(rec.fields.iter().map(|(f, _)| f).collect(), held, true)),
                }
            }
        }
    }
}

/// An arm of a Rust `match`, its body the model's.
struct RustArm<'e> {
    held: Held,
    body: &'e Expression<Op>,
}

/// The arms of a `match` on `en` in Rust: one for each variant, but
/// patterns in the pattern, `Err(Failure::Refused(code))`, where an arm
/// only takes apart a value it bound.
fn rust_arms<'e>(en: &crate::simulation::Enum, args: &'e [Arg<Op>]) -> Vec<RustArm<'e>> {
    variant_arms(en, args).into_iter().flat_map(nested).collect()
}

/// An arm for each variant of `en`, as the model's `match` has them.
fn variant_arms<'e>(en: &crate::simulation::Enum, args: &'e [Arg<Op>]) -> Vec<RustArm<'e>> {
    let arms = en.variants.iter().enumerate().zip(args.iter().skip(1));
    arms.map(|((k, (_, held)), arm)| {
        let held = arm.binds.iter().zip(held.iter()).map(|(n, t)| Held::Name(n.clone(), t.clone())).collect();
        RustArm { held: Held::Variant(en.clone(), k, held), body: &arm.body }
    })
    .collect()
}

/// `arm`, or the arms it is when its body only matches a value it bound,
/// or names the fields of one, read nowhere else. Not a `match` whose arms
/// are `true` and `false`, written `x.is_ok()`.
fn nested(arm: RustArm<'_>) -> Vec<RustArm<'_>> {
    match &arm.body {
        Expression::Apply(Op::Match(en), args) if args.len() == en.variants.len() + 1 => {
            let Expression::Name(read) = &args[0].body else { return vec![arm] };
            let says = args[1..].iter().all(|a| matches!(a.body, Expression::Apply(Op::Truth(_), _)));
            let inner = variant_arms(en, args);
            let apart = inner.iter().all(|i| !mentions(i.body, read) && i.held.names().iter().all(|(n, _)| !arm.held.binds(n)));
            if says || !apart || !arm.held.binds(read) {
                return vec![arm];
            }
            inner.into_iter().flat_map(|i| nested(RustArm { held: arm.held.with(read, &i.held), body: i.body })).collect()
        }
        Expression::Apply(Op::Let, _) => match fields_named(&arm) {
            Some(apart) => nested(apart),
            None => vec![arm],
        },
        _ => vec![arm],
    }
}

/// An arm whose body begins `let x = r.x; let y = r.y; …`, `r` a record
/// it bound and read nowhere after, with the fields named in its pattern.
fn fields_named<'e>(arm: &RustArm<'e>) -> Option<RustArm<'e>> {
    let mut body = arm.body;
    let mut of: Option<(&String, crate::simulation::Record, Vec<Held>)> = None;
    while let Expression::Apply(Op::Let, args) = body {
        let [value, then] = args.as_slice() else { break };
        let (Expression::Apply(Op::Field(f), read), [x]) = (&value.body, then.binds.as_slice()) else { break };
        let Some(Expression::Name(r)) = read.first().map(|a| &a.body) else { break };
        if of.is_none() {
            let (_, t) = arm.held.names().into_iter().find(|(n, _)| n == r && n != "_")?;
            let Type::Record(rec) = t else { return None };
            let held = rec.fields.iter().map(|(_, t)| Held::Name("_".to_string(), t.clone())).collect();
            of = Some((r, rec, held));
        }
        let (whole, rec, held) = of.as_mut()?;
        let at = rec.fields.iter().position(|(g, _)| g == f)?;
        let taken = arm.held.binds(x) || held.iter().any(|h| h.binds(x)) || !matches!(&held[at], Held::Name(n, _) if n == "_");
        if *whole != r || taken {
            break;
        }
        held[at] = Held::Name(x.clone(), rec.fields[at].1.clone());
        body = &then.body;
    }
    let (whole, rec, held) = of?;
    (!mentions(body, whole)).then(|| RustArm { held: arm.held.with(whole, &Held::Fields(rec, held)), body })
}

/// A pattern that binds `names`, each not read in `body` bound to `_`.
fn binding(names: &[String], body: &Expression<Op>) -> Vec<String> {
    names.iter().map(|n| if mentions(body, n) { ident(n) } else { "_".to_string() }).collect()
}

/// The type an expression gives, when the names it reads say it (an
/// unknown one is cloned when read: never wrong, only a clone too many).
fn type_of(cx: &mut Cx, e: &Expression<Op>) -> Option<Type> {
    let (op, args) = match e {
        Expression::Name(n) => return cx.bound(n).and_then(|(t, _)| t),
        Expression::Apply(op, args) => (op, args),
    };
    let first = |cx: &mut Cx, k: usize| args.get(k).and_then(|a| type_of(cx, &a.body));
    match op {
        Op::Truth(_) | Op::Not | Op::And | Op::Or | Op::Less | Op::AtMost | Op::Equal | Op::StartsWith | Op::EndsWith | Op::Contains => Some(Type::Truth),
        Op::Int(_) | Op::Len | Op::Widen(None) | Op::As(None) => Some(Type::Int),
        Op::Real(_) => Some(Type::Real),
        Op::Fixed(m, _) | Op::Widen(Some(m)) | Op::As(Some(m)) | Op::Narrow(m) => Some(Type::Machine(*m)),
        Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem | Op::Join => first(cx, 0).or_else(|| first(cx, 1)),
        Op::If => first(cx, 1).or_else(|| first(cx, 2)),
        Op::Make(rec) => Some(Type::Record(rec.clone())),
        Op::Field(n) => match first(cx, 0) {
            Some(Type::Record(rec)) => rec.fields.iter().find(|(f, _)| f == n).map(|(_, t)| t.clone()),
            _ => None,
        },
        Op::Let => {
            let value = first(cx, 0);
            let b = args.get(1)?;
            let mark = cx.scope.len();
            match (b.binds.len(), value) {
                (1, value) => cx.scope.push((b.binds[0].clone(), value, false)),
                (_, Some(Type::Record(rec))) if rec.fields.len() == b.binds.len() => {
                    for (n, (_, t)) in b.binds.iter().zip(rec.fields.iter()) {
                        cx.scope.push((n.clone(), Some(t.clone()), false));
                    }
                }
                _ => cx.scope.extend(b.binds.iter().map(|n| (n.clone(), None, false))),
            }
            let t = type_of(cx, &b.body);
            cx.scope.truncate(mark);
            t
        }
        Op::Call(path, _) => {
            let path = strip_instance(path);
            let (part, name) = path.rsplit_once("::")?;
            let f = cx.model.parts.iter().find(|p| p.name == part)?.functions.iter().find(|f| strip_instance(&f.name) == name)?;
            Some(f.gives.1.clone()).filter(|t| !matches!(t, Type::Param { .. }))
        }
        Op::Variant(en, _) => Some(Type::Enum(en.clone())),
        Op::Match(en) => {
            for (k, (_, held)) in en.variants.iter().enumerate() {
                let Some(arm) = args.get(k + 1) else { continue };
                let mark = cx.scope.len();
                cx.scope.extend(arm.binds.iter().zip(held.iter()).map(|(n, t)| (n.clone(), Some(t.clone()), false)));
                let t = type_of(cx, &arm.body);
                cx.scope.truncate(mark);
                if t.is_some() {
                    return t;
                }
            }
            None
        }
        Op::Seq(t) => Some(Type::Seq(Box::new(t.clone()))),
        Op::Index => match first(cx, 0) {
            Some(Type::Seq(t)) => Some(*t),
            Some(Type::Encoded(_)) => Some(Type::Byte),
            _ => None,
        },
        Op::Text(_) => Some(Type::Encoded(Box::new(Type::Char))),
        Op::Char(_) => Some(Type::Char),
        Op::Decoded => match first(cx, 0) {
            Some(Type::Encoded(t)) => Some(Type::Seq(t)),
            t => t,
        },
        Op::Fold => first(cx, 1),
        Op::Until => first(cx, 0),
        _ => None,
    }
}

/// The type of a field of `self`, the value of the part whose function
/// is being written.
fn self_field(cx: &Cx, n: &str) -> Option<Type> {
    let (part, _) = cx.at.rsplit_once("::")?;
    let p = cx.model.parts.iter().find(|p| p.name == part)?;
    let r = p.records.iter().find(|r| r.name == p.name)?;
    r.fields.as_ref()?.iter().find(|(f, _)| f == n).map(|(_, t)| t.clone())
}

/// The type of what a list or a text holds, each item of a walk.
fn item_of(t: Option<Type>) -> Option<Type> {
    match t {
        Some(Type::Seq(t)) => Some(*t),
        Some(Type::Encoded(_)) => Some(Type::Byte),
        _ => None,
    }
}

fn rx(cx: &mut Cx, e: &Expression<Op>) -> R {
    let (op, args) = match e {
        Expression::Name(n) => return named(cx, n),
        Expression::Apply(op, args) => (op, args),
    };
    let a = |cx: &mut Cx, k: usize| arg(cx, args, k);
    match op {
        Op::Truth(b) => r(b.to_string(), POST),
        Op::Int(n) => match i64::try_from(n) {
            Ok(v) => r(format!("BigInt::from({v}i64)"), POST),
            Err(_) => r(format!("\"{n}\".parse::<BigInt>().unwrap()"), POST),
        },
        Op::Real(q) => r(format!("BigRational::new(\"{}\".parse::<BigInt>().unwrap(), \"{}\".parse::<BigInt>().unwrap())", q.numer(), q.denom()), POST),
        Op::Not => {
            // `!(a == b)` is `a != b`, `!(a < b)` is `b <= a`, `!!a` is `a`.
            match args.first().map(|x| &x.body) {
                Some(Expression::Apply(Op::Equal, two)) if two.len() == 2 => equal(cx, &two[0].body, &two[1].body, true),
                Some(Expression::Apply(Op::Less, two)) if two.len() == 2 => binary(cx, &[two[1].clone(), two[0].clone()], "<=", CMP),
                Some(Expression::Apply(Op::AtMost, two)) if two.len() == 2 => binary(cx, &[two[1].clone(), two[0].clone()], "<", CMP),
                Some(Expression::Apply(Op::Not, one)) if one.len() == 1 => rx(cx, &one[0].body),
                _ => {
                    let it = argr(cx, args, 0).at(UNARY);
                    match it.text.strip_prefix('!').filter(|_| it.prec == UNARY) {
                        // What is written with a `!` already (`!(0..3).contains(&n)`).
                        Some(plain) => R { text: plain.to_string(), prec: POST, bare: it.bare },
                        None => R { text: format!("!{}", it.text), prec: UNARY, bare: it.bare },
                    }
                }
            }
        }
        Op::And => ranged(cx, args, true).unwrap_or_else(|| binary(cx, args, "&&", AND)),
        Op::Or => ranged(cx, args, false).unwrap_or_else(|| binary(cx, args, "||", OR)),
        Op::Add => binary(cx, args, "+", ADD),
        Op::Sub => binary(cx, args, "-", ADD),
        Op::Mul => binary(cx, args, "*", MUL),
        Op::Div => binary(cx, args, "/", MUL),
        Op::Rem => binary(cx, args, "%", MUL),
        Op::Less => binary(cx, args, "<", CMP),
        Op::AtMost => binary(cx, args, "<=", CMP),
        Op::Equal => match (args.first(), args.get(1)) {
            (Some(x), Some(y)) => equal(cx, &x.body, &y.body, false),
            _ => r(cx.no("an operation missing an argument"), POST),
        },
        Op::If => {
            let c = args.first().map(|x| &x.body);
            let (yes, no) = (args.get(1).map(|x| &x.body), args.get(2).map(|x| &x.body));
            // `if c { true } else { false }` is `c`.
            match (yes, no) {
                (Some(Expression::Apply(Op::Truth(true), _)), Some(Expression::Apply(Op::Truth(false), _))) => return argr(cx, args, 0),
                (Some(Expression::Apply(Op::Truth(false), _)), Some(Expression::Apply(Op::Truth(true), _))) => {
                    let it = argr(cx, args, 0).at(UNARY);
                    return r(format!("!{}", it.text), UNARY);
                }
                _ => {}
            }
            let c = match c {
                Some(c) => cond(cx, c),
                None => cx.no("an `if` with no condition"),
            };
            let yes = braced(&a(cx, 1));
            // `else if`, not `else { if … }`.
            let no = match no {
                Some(Expression::Apply(Op::If, _)) => a(cx, 2),
                _ => braced(&a(cx, 2)),
            };
            r(format!("if {c} {yes} else {no}"), BLOCK)
        }
        Op::Make(rec) if rec.name.is_empty() => {
            let labels: Vec<String> = rec.fields.iter().map(|(n, _)| n.clone()).collect();
            let items: Vec<String> = (0..args.len()).map(|k| a(cx, k)).collect();
            if labels.iter().enumerate().all(|(k, l)| *l == k.to_string()) {
                return r(
                    match items.len() {
                        0 => "()".to_string(),
                        1 => format!("({},)", items[0]),
                        _ => format!("({})", items.join(", ")),
                    },
                    POST,
                );
            }
            cx.labelled.insert(labels.clone());
            R { text: format!("{} {{ {} }}", labelled_name(&labels), fields_made(&labels, &items)), prec: POST, bare: true }
        }
        Op::Make(rec) => {
            if rec.fields.iter().any(|(n, _)| n == crate::model::REST) {
                return r(cx.no("a record made in part (`..`)"), POST);
            }
            let labels: Vec<String> = rec.fields.iter().map(|(n, _)| n.clone()).collect();
            // `R { a: x, ..f(y) }`: the fields read from one value that is
            // not a place are Rust's update form, the value made once, not
            // once per field (ouivibe's 59).
            let from = |k: usize| match args.get(k).map(|x| &x.body) {
                Some(Expression::Apply(Op::Field(f), b)) if b.len() == 1 && labels.get(k) == Some(f) && place(cx, &b[0].body).is_none() => Some(b[0].body.clone()),
                _ => None,
            };
            let base = (0..args.len()).find_map(from);
            if let Some(base) = base.filter(|b| (0..args.len()).filter(|k| from(*k).as_ref() == Some(b)).count() > 1) {
                let stated: Vec<usize> = (0..args.len()).filter(|k| from(*k).as_ref() != Some(&base)).collect();
                let made = rx(cx, &base).text;
                if stated.is_empty() {
                    return r(made, POST);
                }
                let labels: Vec<String> = stated.iter().map(|k| labels[*k].clone()).collect();
                let items: Vec<String> = stated.iter().map(|k| a(cx, *k)).collect();
                return R { text: format!("{} {{ {}, ..{made} }}", cx.name(&rec.name), fields_made(&labels, &items)), prec: POST, bare: true };
            }
            let items: Vec<String> = (0..args.len()).map(|k| a(cx, k)).collect();
            // A tuple struct is made as one: `Id(1)`.
            if rec.positional() {
                return r(format!("{}({})", cx.name(&rec.name), items.join(", ")), POST);
            }
            R { text: format!("{} {{ {} }}", cx.name(&rec.name), fields_made(&labels, &items)), prec: POST, bare: true }
        }
        // A field of a name read in place, only the field copied (ouivibe's
        // 31: not the whole record).
        Op::Field(n) => {
            let held = args.first().and_then(|x| type_of(cx, &x.body));
            let field = match (&held, args.first().map(|x| &x.body)) {
                (Some(Type::Record(rec)), _) => rec.fields.iter().find(|(f, _)| f == n).map(|(_, t)| t.clone()),
                (None, Some(Expression::Name(s))) if s == "self" => self_field(cx, n),
                _ => None,
            };
            let copy = field.as_ref().is_some_and(|t| cx.copied(t));
            match args.first().and_then(|x| place(cx, &x.body)) {
                Some(p) if copy => r(format!("{}.{}", p.at, ident(n)), POST),
                Some(p) => r(format!("{}.{}.clone()", p.at, ident(n)), POST),
                None => {
                    let it = argr(cx, args, 0).at(POST);
                    R { text: format!("{}.{}", it.text, ident(n)), prec: POST, bare: it.bare }
                }
            }
        }
        Op::Let => {
            let value = a(cx, 0);
            let Some(b) = args.get(1) else { return r(cx.no("a `let` with no body"), POST) };
            let held = args.first().and_then(|x| type_of(cx, &x.body));
            // `let x = v; x` is `v`.
            if let ([n], Expression::Name(m)) = (b.binds.as_slice(), &b.body) {
                if n == m {
                    return argr(cx, args, 0);
                }
            }
            let mark = cx.scope.len();
            match (b.binds.len(), held) {
                (1, held) => cx.scope.push((b.binds[0].clone(), held, false)),
                (_, Some(Type::Record(rec))) if rec.fields.len() == b.binds.len() => {
                    for (n, (_, t)) in b.binds.iter().zip(rec.fields.iter()) {
                        cx.scope.push((n.clone(), Some(t.clone()), false));
                    }
                }
                _ => cx.scope.extend(b.binds.iter().map(|n| (n.clone(), None, false))),
            }
            let names = binding(&b.binds, &b.body);
            let pattern = match names.len() {
                1 => names[0].clone(),
                _ => format!("({})", names.join(", ")),
            };
            let body = ex(cx, &b.body);
            cx.scope.truncate(mark);
            let body = match is_block(&body) {
                true => body.trim()[1..body.trim().len() - 1].trim().to_string(),
                false => body,
            };
            r(format!("{{ let {pattern} = {value}; {body} }}"), BLOCK)
        }
        Op::Call(path, _) => r(call(cx, path, args), POST),
        Op::Variant(en, k) => {
            let (v, holds) = &en.variants[*k];
            let items: Vec<String> = (0..args.len()).map(|j| a(cx, j)).collect();
            let head = match en.name.as_str() {
                "Option" | "Result" => v.clone(),
                _ => format!("{}::{v}", cx.name(&en.name)),
            };
            match (holds.is_empty(), en.fields_of(*k)) {
                (true, _) => r(head, POST),
                (false, Some(fields)) => R { text: format!("{head} {{ {} }}", fields_made(fields, &items)), prec: POST, bare: true },
                (false, None) => r(format!("{head}({})", items.join(", ")), POST),
            }
        }
        // `match x { Ok(_) => true, Err(_) => false }` is `x.is_ok()`.
        Op::Match(en) if (en.name == "Option" || en.name == "Result") && args.len() == 3 && args[1..].iter().all(|a| matches!(a.body, Expression::Apply(Op::Truth(_), _)) && a.binds.iter().all(|b| !mentions(&a.body, b))) && !matches!((&args[1].body, &args[2].body), (Expression::Apply(Op::Truth(x), _), Expression::Apply(Op::Truth(y), _)) if x == y) => {
            let first = matches!(args[1].body, Expression::Apply(Op::Truth(true), _));
            let second = matches!(args[2].body, Expression::Apply(Op::Truth(true), _));
            let at = match args.first().and_then(|x| place(cx, &x.body)) {
                Some(p) => p.at,
                None => argr(cx, args, 0).at(POST).text,
            };
            let (v0, v1) = (en.variants[0].0.as_str(), en.variants[1].0.as_str());
            let way = |v: &str| match v {
                "Ok" => "is_ok",
                "Err" => "is_err",
                "Some" => "is_some",
                _ => "is_none",
            };
            let _ = second;
            match first {
                true => r(format!("{at}.{}()", way(v0)), POST),
                false => r(format!("{at}.{}()", way(v1)), POST),
            }
        }
        Op::Match(en) => {
            // A place is matched where it is, not copied: as it is when no
            // arm binds a value of it, else lent, each value bound lent.
            let binds = args.iter().skip(1).any(|arm| arm.binds.iter().any(|b| mentions(&arm.body, b)));
            let (scrutinee, lent) = match (args.first().and_then(|x| place(cx, &x.body)), binds) {
                (Some(p), false) if p.lent => (format!("*{}", p.at), false),
                (Some(p), false) => (p.at, false),
                (Some(p), true) => (p.borrowed(), true),
                (None, _) => match args.first() {
                    Some(x) => (cond(cx, &x.body), false),
                    None => (cx.no("a `match` of nothing"), false),
                },
            };
            // `match o { Some(x) => Some(e), None => None }` is
            // `o.map(|x| e)` (clippy's `manual_map`): on a place, lent.
            if en.name == "Option" {
                let at = |v: &str| en.variants.iter().position(|(w, _)| w == v).and_then(|k| args.get(k + 1));
                let variant = |e: &Expression<Op>, v: &str| match e {
                    Expression::Apply(Op::Variant(o, k), inner) if o.name == "Option" && o.variants.get(*k).is_some_and(|(w, _)| w == v) => Some(inner.clone()),
                    _ => None,
                };
                if let (Some(none), Some(some)) = (at("None"), at("Some")) {
                    let inner = variant(&some.body, "Some").filter(|i| i.len() == 1);
                    if let (Some(_), Some(inner), [b]) = (variant(&none.body, "None"), inner, &some.binds[..]) {
                        let held = en.variants.iter().find(|(w, _)| w == "Some").and_then(|(_, h)| h.first().cloned());
                        let on = match lent {
                            true => format!("{}.as_ref()", scrutinee.trim_start_matches('&')),
                            false => scrutinee.clone(),
                        };
                        let mark = cx.scope.len();
                        cx.scope.push((b.clone(), held, lent));
                        let body = ex(cx, &inner[0].body);
                        cx.scope.truncate(mark);
                        let b = binding(&some.binds, &inner[0].body).remove(0);
                        let on = if on.contains(char::is_whitespace) { format!("({on})") } else { on };
                        return r(format!("{on}.map(|{b}| {body})"), POST);
                    }
                }
            }
            let mut arms = vec![];
            for arm in rust_arms(en, args) {
                let pattern = arm.held.rust(cx, arm.body);
                let mark = cx.scope.len();
                cx.scope.extend(arm.held.names().into_iter().map(|(n, t)| (n, Some(t), lent)));
                let body = ex(cx, arm.body);
                cx.scope.truncate(mark);
                arms.push(format!("{pattern} => {}", braced(&body)));
            }
            r(format!("match {scrutinee} {{ {} }}", arms.join(", ")), BLOCK)
        }
        Op::Seq(t) => {
            let items: Vec<String> = (0..args.len()).map(|k| a(cx, k)).collect();
            match items.is_empty() {
                true => r(format!("Vec::<{}>::new()", ty(cx, t)), POST),
                false => r(format!("vec![{}]", items.join(", ")), POST),
            }
        }
        Op::Len => r(format!("BigInt::from({}.len())", measured(cx, args)), POST),
        Op::Index => {
            if let [xs, i] = &args[..] {
                if let Some(it) = indexed(cx, &xs.body, &i.body) {
                    return it;
                }
            }
            let xs = match args.first().and_then(|x| place(cx, &x.body)) {
                Some(p) => p.borrowed(),
                None => format!("&{}", argr(cx, args, 0).at(UNARY).text),
            };
            r(format!("at({xs}, &{})", argr(cx, args, 1).at(UNARY).text), POST)
        }
        Op::Text(s) => r(format!("String::from({s:?})"), POST),
        Op::Char(c) => r(char_literal(cx, c), POST),
        Op::Join => r(format!("join({}, {})", a(cx, 0), a(cx, 1)), POST),
        Op::StartsWith | Op::EndsWith | Op::Contains => {
            let way = match op {
                Op::StartsWith => "starts_with",
                Op::EndsWith => "ends_with",
                _ => "contains",
            };
            let on = match args.first().and_then(|x| place(cx, &x.body)) {
                Some(p) => p.at,
                None => argr(cx, args, 0).at(POST).text,
            };
            let what = match args.get(1) {
                Some(x) => pattern(cx, &x.body),
                None => cx.no("an operation missing an argument"),
            };
            r(format!("{on}.{way}({what})"), POST)
        }
        Op::Fold => {
            // A list a name holds is walked where it is, each item lent
            // (every use of a name copies what it uses), not copied whole.
            let list = args.first().and_then(|x| type_of(cx, &x.body));
            let (xs, lent) = match args.first().and_then(|x| place(cx, &x.body)) {
                Some(p) => (format!("walk({})", p.borrowed()), !matches!(list, Some(Type::Encoded(_)))),
                None => (format!("items({})", a(cx, 0)), false),
            };
            let item = item_of(list);
            let init_type = args.get(1).and_then(|x| type_of(cx, &x.body));
            let init = a(cx, 1);
            let Some(b) = args.get(2) else { return r(cx.no("a fold with no body"), POST) };
            let Some((x, carried)) = b.binds.split_first() else { return r(cx.no("a fold binding nothing"), POST) };
            let mark = cx.scope.len();
            cx.scope.push((x.clone(), item.clone(), lent));
            // `found || p`, `ok && p` (`any`, `all`): once decided, no other
            // item changes it, and `p` is not run on them: the walk stops.
            if let ([c], Expression::Apply(op @ (Op::Or | Op::And), two)) = (carried, &b.body) {
                if let (Some(Expression::Name(held)), Some(p)) = (two.first().map(|a| &a.body), two.get(1)) {
                    if held == c && !mentions(&p.body, c) {
                        let (way, joined, prec) = match op {
                            Op::Or => ("any", "||", OR),
                            _ => ("all", "&&", AND),
                        };
                        let test = ex(cx, &p.body);
                        cx.scope.truncate(mark);
                        let start = args.get(1).map(|x| rx(cx, &x.body)).unwrap_or_else(|| r(init.clone(), POST)).at(prec);
                        let x = if mentions(&p.body, x) { ident(x) } else { "_".to_string() };
                        // A literal start decides nothing: `false || p` is `p`.
                        return match (start.text.as_str(), *op == Op::Or) {
                            ("false", true) | ("true", false) => r(format!("{xs}.{way}(|{x}| {test})"), POST),
                            _ => r(format!("{} {joined} {xs}.{way}(|{x}| {test})", start.text), prec),
                        };
                    }
                }
            }
            // `fold(f: None) { x -> if p { Some(x) } else { f } }`: the
            // last item such that `p`, found from the end (ouivibe's
            // compile report 1): `p` is run on the items after it only.
            if let ([c], Expression::Apply(Op::If, three), Some(Expression::Apply(Op::Variant(none, _), _)), true) =
                (carried, &b.body, args.get(1).map(|a| &a.body), lent)
            {
                let some = |e: &Expression<Op>| matches!(e, Expression::Apply(Op::Variant(o, k), inner) if o.name == "Option" && o.variants.get(*k).is_some_and(|(v, _)| v == "Some") && matches!(inner.first().map(|i| &i.body), Some(Expression::Name(n)) if n == x));
                let none_start = none.name == "Option" && init.ends_with("None");
                if let (true, [p, then, other]) = (none_start, &three[..]) {
                    if some(&then.body) && matches!(&other.body, Expression::Name(n) if n == c) && !mentions(&p.body, c) {
                        let test = ex(cx, &p.body);
                        cx.scope.truncate(mark);
                        let at = args.first().and_then(|a| place(cx, &a.body)).map(|p| p.at).unwrap_or_default();
                        return r(format!("{at}.iter().rev().find(|{}| {test}).cloned()", ident(x)), POST);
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
            let from = cx.scope.len();
            bind_carried(cx, carried, init_type.clone());
            // Each carried value is taken out of `carried` at each step:
            // read once, it is moved into the next, not cloned.
            for (k, c) in carried.iter().enumerate() {
                if uses(&b.body, c) <= 1 {
                    cx.moved.insert(from + k);
                }
            }
            let pattern = carried_pattern(cx, args.get(1), carried, &b.body);
            let body_type = type_of(cx, &b.body);
            let body = ex(cx, &b.body);
            cx.moved.retain(|k| *k < from);
            cx.scope.truncate(mark);
            let x = if mentions(&b.body, x) { ident(x) } else { "_".to_string() };
            let stop = if stops { "if carried.is_some() { break; } " } else { "" };
            // A step that gives the carried values unlabelled is made
            // labelled; one that gives them as they are is kept.
            let next = match init_type.is_some() && body_type == init_type {
                true => body,
                false => format!("From::from({body})"),
            };
            r(format!("{{ let mut carried = {init}; for {x} in {xs} {{ {stop}let {pattern} = carried; carried = {next}; }} carried }}"), BLOCK)
        }
        Op::Until => {
            let init_type = args.first().and_then(|x| type_of(cx, &x.body));
            let init = a(cx, 0);
            let (Some(d), Some(b)) = (args.get(1), args.get(2)) else { return r(cx.no("an `until` missing a part"), POST) };
            let mark = cx.scope.len();
            bind_carried(cx, &d.binds, init_type.clone());
            let pattern = carried_pattern(cx, args.first(), &d.binds, &d.body);
            let done = cond(cx, &d.body);
            cx.scope.truncate(mark);
            bind_carried(cx, &b.binds, init_type.clone());
            let next_pattern = carried_pattern(cx, args.first(), &b.binds, &b.body);
            let body_type = type_of(cx, &b.body);
            let body = ex(cx, &b.body);
            cx.scope.truncate(mark);
            let next = match init_type.is_some() && body_type == init_type {
                true => body,
                false => format!("From::from({body})"),
            };
            let next = match is_block(&next) {
                true => {
                    let t = next.trim();
                    t[1..t.len() - 1].trim().to_string()
                }
                false => next,
            };
            r(format!("{{ let mut carried = {init}; loop {{ let {pattern} = carried.clone(); if {done} {{ break carried; }} carried = {{ let {next_pattern} = carried; {next} }}; }} }}"), BLOCK)
        }
        Op::Fixed(m, n) => fixed(m, n),
        Op::Widen(None) => r(format!("BigInt::from({})", a(cx, 0)), POST),
        Op::Widen(Some(m)) => r(format!("{}::from({})", machine(m), a(cx, 0)), POST),
        // `x as T`: checked, never Rust's wrapping `as`.
        Op::As(None) => r(format!("BigInt::from({})", a(cx, 0)), POST),
        Op::As(Some(m)) | Op::Narrow(m) => {
            // A length goes from Rust's own number, not through a `BigInt`.
            let it = match args.first().map(|x| &x.body) {
                Some(n) if sized(n).is_some_and(|(lengths, _)| lengths > 0) => size(cx, n).text,
                _ => a(cx, 0),
            };
            r(format!("{}::try_from({it}).expect(\"a value past the range of {}\")", machine(m), machine(m)), POST)
        }
        Op::Within => r(cx.no("`within`"), POST),
        // A text's graphemes, each a `String` of one grapheme.
        Op::Decoded => r(format!("mitra_std::Decoded::decoded({})", a(cx, 0)), POST),
        Op::All => r(cx.no("`(lo..hi).all(…)`"), POST),
        Op::Generic(..) | Op::FnRef(..) | Op::CallInput(..) => r(cx.no("a function as a value"), POST),
        Op::Hole(_) => r(cx.no("a `_` not settled"), POST),
        Op::Every(_) | Op::Calls(_) | Op::Route(_) | Op::Traced => r(cx.no("a form that only judges"), POST),
    }
}

/// The fields of a struct literal: `label: value`, or the label alone
/// when the value is a name of its own (`S { a }`).
fn fields_made(labels: &[String], items: &[String]) -> String {
    let fields: Vec<String> = labels
        .iter()
        .zip(items)
        .map(|(l, v)| match ident(l) == *v {
            true => v.clone(),
            false => format!("{}: {v}", ident(l)),
        })
        .collect();
    fields.join(", ")
}

/// The names a fold or an `until` carries, bound: each its field's type
/// when it carries several, the type of the start when one.
fn bind_carried(cx: &mut Cx, names: &[String], start: Option<Type>) {
    match (names, start) {
        ([n], t) => cx.scope.push((n.clone(), t, false)),
        (_, Some(Type::Record(rec))) if rec.fields.len() == names.len() => {
            for (n, (_, t)) in names.iter().zip(rec.fields.iter()) {
                cx.scope.push((n.clone(), Some(t.clone()), false));
            }
        }
        _ => cx.scope.extend(names.iter().map(|n| (n.clone(), None, false))),
    }
}

/// A name, or a field of one, as a Rust place: read where it is, not
/// copied (`self.items`, `b.tickets`).
fn place(cx: &Cx, e: &Expression<Op>) -> Option<Place> {
    match e {
        Expression::Name(n) if n == "self" => Some(Place { at: "self".to_string(), lent: cx.bound(n).is_none_or(|(_, lent)| lent) }),
        Expression::Name(n) => Some(Place { at: ident(n), lent: cx.bound(n).is_some_and(|(_, lent)| lent) }),
        Expression::Apply(Op::Field(f), args) if args.len() == 1 => place(cx, &args[0].body).map(|p| Place { at: format!("{}.{}", p.at, ident(f)), lent: false }),
        _ => None,
    }
}

/// How many times `e` takes the name `n` by value on one path: a read
/// inside a function made there (a closure, an arm) counted as many; a
/// condition's reads that only look (a field, a length, a comparison)
/// not at all, as the condition is done before its branch moves it; of
/// two branches, the one that takes more.
fn uses(e: &Expression<Op>, n: &str) -> usize {
    match e {
        Expression::Apply(Op::If, three) if three.len() == 3 && three.iter().all(|a| a.binds.is_empty()) => {
            consumed(&three[0].body, n) + uses(&three[1].body, n).max(uses(&three[2].body, n))
        }
        Expression::Name(m) => usize::from(m == n),
        Expression::Apply(_, args) => args
            .iter()
            .map(|a| match (a.binds.iter().any(|b| b == n), a.binds.is_empty()) {
                (true, _) => 0,
                (false, true) => uses(&a.body, n),
                (false, false) => 2 * usize::from(mentions(&a.body, n)),
            })
            .sum(),
    }
}

/// How many times a condition takes `n` by value: reads that only look
/// at it (a field, a length, a comparison of it) take nothing.
fn consumed(e: &Expression<Op>, n: &str) -> usize {
    match e {
        Expression::Apply(Op::Field(_) | Op::Len, args) if matches!(args.first().map(|a| &a.body), Some(Expression::Name(m)) if m == n) => 0,
        Expression::Apply(Op::Equal | Op::Less | Op::AtMost, args) if args.iter().all(|a| a.binds.is_empty()) => {
            args.iter().map(|a| if matches!(&a.body, Expression::Name(m) if m == n) { 0 } else { consumed(&a.body, n) }).sum()
        }
        Expression::Apply(Op::Not | Op::And | Op::Or, args) if args.iter().all(|a| a.binds.is_empty()) => args.iter().map(|a| consumed(&a.body, n)).sum(),
        _ => uses(e, n),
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
fn carried_pattern(cx: &mut Cx, init: Option<&Arg<Op>>, names: &[String], body: &Expression<Op>) -> String {
    let bound = binding(names, body);
    if names.len() == 1 {
        return bound[0].clone();
    }
    let labels = match init.map(|a| &a.body) {
        Some(Expression::Apply(Op::Make(r), _)) if r.name.is_empty() => r.fields.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(),
        _ => vec![],
    };
    if !labels.is_empty() && !labels.iter().enumerate().all(|(k, l)| *l == k.to_string()) {
        cx.labelled.insert(labels.clone());
        let fields: Vec<String> = labels
            .iter()
            .zip(&bound)
            .map(|(l, n)| match ident(l) == *n {
                true => n.clone(),
                false => format!("{}: {n}", ident(l)),
            })
            .collect();
        return format!("{} {{ {} }}", labelled_name(&labels), fields.join(", "));
    }
    format!("({})", bound.join(", "))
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
    let places: Vec<Option<Place>> = args.iter().map(|a| place(cx, &a.body)).collect();
    let in_place = |items: Vec<String>| -> Vec<String> {
        items
            .into_iter()
            .zip(&places)
            .map(|(i, p)| match p {
                // `self` lent is `self` in a method, `&this` in a test,
                // where the part's value is owned (ouivibe's regression 1).
                Some(p) if (i.starts_with('&') && !i.starts_with("&mut")) || i == "self" => p.borrowed(),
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
        // On a type of your code, the model's method is its trait's,
        // named through it: an inherent method of yours of that name is
        // what Rust picks first (ouivibe's 51).
        if let Some(whole) = through(cx, part, name) {
            let mut items = items;
            if let Some(first) = items.first_mut() {
                *first = match places.first() {
                    Some(Some(p)) => p.borrowed(),
                    _ if first.starts_with('&') => first.clone(),
                    _ => format!("&{first}"),
                };
            }
            return format!("{whole}({})", items.join(", "));
        }
        // A method the library writes takes `&self`: its receiver lent.
        let mut items = items;
        if let (Some(first), Some(Some(p))) = (items.first_mut(), places.first()) {
            *first = p.at.clone();
        }
        let called = method(name, &items);
        // On a std environment, the method is its contract's: its trait
        // is to import.
        return match std_contract(part).filter(|_| cx.linked(part).is_none()) {
            Some(c) => called.replacen(&format!(".{}(", ident(name)), &format!(".{}{MARK}{c}{MARK}(", ident(name)), 1),
            None => called,
        };
    }
    format!("{}::{}({})", cx.name(part), ident(name), items.join(", "))
}

/// `called`, a call of the code tied at `path`: a labelled tuple the
/// model gives is a plain one in the code, made labelled; what the code
/// gives lent (`&T`, `Option<&T>`) is made owned, as the model gives it.
fn labelled_from(cx: &mut Cx, path: &str, called: String) -> String {
    let called = match cx.borrows.get(&format!("->{path}")).and_then(|g| g.first()).map(String::as_str) {
        Some(g) if g.starts_with("Option<&str>") || g.starts_with("Option<&'") && g.ends_with("str>") => format!("{called}.map(str::to_owned)"),
        Some(g) if g.starts_with("Option<&") => format!("{called}.cloned()"),
        Some(_) => format!("{called}.to_owned()"),
        None => called,
    };
    let (part, name) = path.rsplit_once("::").unwrap_or(("", path));
    let gives = cx.model.parts.iter().find(|p| p.name == part).and_then(|p| p.functions.iter().find(|f| f.name == name)).map(|f| f.gives.1.clone());
    match gives {
        // (A crate of the model's own gives the labelled tuple itself.)
        Some(t @ Type::Record(_)) if !cx.theirs.contains(path) && matches!(&t, Type::Record(r) if r.name.is_empty() && r.fields.iter().any(|(l, _)| l.parse::<usize>().is_err())) => {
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
            Some("&mut ") => format!("&mut {}", owned(&i)),
            Some(kind) if kind.starts_with('&') => lend_to(kind, &i),
            _ => i,
        })
        .collect()
}

/// A value lent to the user's code, which takes `kind` (`&str`,
/// `&String`, `&Board`): as `lend` does, but a `String` or a `Vec` it
/// takes lent is made one.
fn lend_to(kind: &str, i: &str) -> String {
    let owned_kind = kind.starts_with("&String") || kind.starts_with("&Vec<") || kind.starts_with("&std::string::String");
    if !owned_kind {
        return lend(i);
    }
    if let Some(name) = i.strip_suffix(".clone()").filter(|n| simple(n)) {
        return format!("&{name}");
    }
    match atom(i) {
        true => format!("&{i}"),
        false => format!("&({i})"),
    }
}

/// A value lent: `&x` for `x.clone()` (the copy is not needed), `x`
/// for `x.to_owned()` (lent already), `"…"` for a literal text, `&[…]`
/// for a literal list, else `&` and the value.
fn lend(i: &str) -> String {
    if i == "self.clone()" || i == "*self" {
        return "self".to_string();
    }
    if let Some(name) = i.strip_prefix('*').filter(|n| simple(n)) {
        return name.to_string();
    }
    if let Some(name) = i.strip_suffix(".clone()").filter(|n| simple(n)) {
        return format!("&{name}");
    }
    if let Some(name) = i.strip_suffix(".to_owned()").filter(|n| simple(n)) {
        return name.to_string();
    }
    if let Some(text) = i.strip_prefix("String::from(").and_then(|t| t.strip_suffix(')')).filter(|t| t.starts_with('"') && t.ends_with('"')) {
        return text.to_string();
    }
    if let Some(items) = i.strip_prefix("vec![").and_then(|t| t.strip_suffix(']')) {
        return format!("&[{items}]");
    }
    match atom(i) {
        true => format!("&{i}"),
        false => format!("&({i})"),
    }
}

/// A value copied to be changed: `x.clone()`, as it is, or cloned.
fn owned(i: &str) -> String {
    match i.ends_with(".clone()") || i.ends_with(".to_owned()") {
        true => i.to_string(),
        false if atom(i) => format!("{i}.clone()"),
        false => format!("({i}).clone()"),
    }
}

/// A record made in place, perhaps lent: `R { a: 1 }`, `&m::R { .. }`.
/// Called on, it is put in brackets: Rust refuses a struct literal
/// bare in the condition of an `if` (ouivibe's 59).
fn made(i: &str) -> bool {
    let rest = i.trim_start_matches('&').trim_start_matches(|c: char| c.is_alphanumeric() || c == '_' || c == ':');
    rest.len() < i.trim_start_matches('&').len() && rest.starts_with(" {") && rest.ends_with('}')
}

/// A name or a field of one: `x`, `self.items`.
fn simple(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == '#')
}

/// Rust that binds as tightly as a method call: no operator or prefix
/// outside its brackets and text literals (a struct literal is one).
fn atom(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() || s.starts_with(['&', '*', '!', '-']) || s.starts_with("if ") || s.starts_with("match ") || s.starts_with('{') {
        return false;
    }
    let (mut depth, mut quoted, mut escaped) = (0i64, false, false);
    for c in s.chars() {
        if quoted {
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => quoted = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            c if depth == 0 && "+-*/%<>=&|!".contains(c) => return false,
            _ => {}
        }
    }
    true
}

/// `items`, the inputs of a call of the library's own function at
/// `path`: each it takes lent (`Cx::lends`) lent, where it is when a name
/// holds it.
fn lends_to(cx: &Cx, path: &str, items: Vec<String>, places: &[Option<Place>]) -> Vec<String> {
    let lent = cx.lends.get(path).cloned().unwrap_or_default();
    items
        .into_iter()
        .enumerate()
        .map(|(k, i)| match (lent.get(k) == Some(&true), places.get(k).and_then(|p| p.as_ref())) {
            (true, Some(p)) => p.borrowed(),
            (true, None) => lend(&i),
            _ => i,
        })
        .collect()
}

/// The receiver of a method of the user's trait: lent where it is.
fn receiver(mut items: Vec<String>, places: &[Option<Place>]) -> Vec<String> {
    if let (Some(first), Some(Some(p))) = (items.first_mut(), places.first()) {
        if first.starts_with('&') && !first.starts_with("&mut") {
            *first = p.at.clone();
        }
    }
    items
}

fn method(m: &str, items: &[String]) -> String {
    match items.split_first() {
        Some((recv, rest)) if atom(recv) && !made(recv) => format!("{recv}.{}({})", ident(m), rest.join(", ")),
        Some((recv, rest)) => format!("({recv}).{}({})", ident(m), rest.join(", ")),
        None => format!("{}()", ident(m)),
    }
}

#[cfg(test)]
mod std_imports_tests {
    /// A std type your code stands in for, taken by `pub use`, is not
    /// imported from mitra-std too (ouivibe's 62: E0252).
    #[test]
    fn a_type_taken_from_your_code_is_not_imported() {
        let text = "pub use ouivibe::Exit;\npub use ouivibe::state::Exit as Exit2;\nimpl App {\n    pub fn main(args: &[String]) -> Exit {\n        Exit::Success\n    }\n}\n";
        assert!(!super::std_imports(text, text).contains(&"Exit"), "{:?}", super::std_imports(text, text));
        let text = "pub use ouivibe::{Exit, Level};\nfn f() -> Exit { Exit::Success }\n";
        assert!(!super::std_imports(text, text).contains(&"Exit"), "{:?}", super::std_imports(text, text));
        // Named in a comment only: no use (ouivibe's 54).
        let text = "/// Reads the backlog from Disk, through Fs.\npub fn f() -> i64 {\n    1 // not Clock\n}\n";
        assert!(super::std_imports(text, text).is_empty(), "{:?}", super::std_imports(text, text));
        // Named in a text only: no use either.
        let text = "fn f() -> bool {\n    mitra_std::world::plays(\"Disk::read\")\n}\n";
        assert!(super::std_imports(text, text).is_empty(), "{:?}", super::std_imports(text, text));
    }

    /// The tests name your `Exit`, taken outside them: not std's (ouivibe's
    /// 62 again: `#[cfg(test)] use mitra_std::Exit` beside yours, E0252).
    #[test]
    fn a_type_of_yours_named_in_tests_only_is_not_imported() {
        let whole = "pub use ouivibe::Exit;\n#[cfg(test)]\nmod t {\n    fn f() -> Exit { Exit::Success }\n}\n";
        let (built, tests) = super::split_tests(whole);
        assert!(super::std_imports(&built, whole).is_empty());
        assert!(super::std_imports(&tests, whole).is_empty());
    }

    /// An environment's type named, its contract's method not called: the
    /// type alone is imported (ouivibe's 54: `Fs` unused).
    #[test]
    fn a_contract_is_imported_where_its_method_is_called() {
        let text = "fn f(d: &Disk) -> i64 { 0 }\n";
        assert_eq!(super::std_imports(text, text), vec!["Disk"]);
        let text = "fn f(d: &Disk) -> String { d.read\u{E000}Fs\u{E000}(x) }\n";
        assert_eq!(super::std_imports(text, text), vec!["Disk", "Fs"]);
        assert_eq!(super::unmarked(text), "fn f(d: &Disk) -> String { d.read(x) }\n");
    }
}
