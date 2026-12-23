//! The plan of `mitra generate` (review/generate-design.md, step P2):
//! how each function of a read model becomes code. The model, once read,
//! is already the program's intermediate form: each function one
//! `Expression<Op>` tree, with no type parameter left but at stand-ins,
//! no function value, and each `_` a call of an opaque function of its
//! own (`holes::settle_holes`). The plan reads that form and says, of
//! each function, by its shape alone (the user's choice C1):
//!
//! - a body is **compiled**: Mitra writes its code;
//! - an opaque function, or a `_` of a body, with no tie is **generated**,
//!   against its claims, its facts and its contract's laws;
//! - an opaque function tied to code is **linked**: the code is the
//!   user's own;
//! - a function of an environment is the **world**: what the program
//!   runs against, never written by `generate`;
//! - a test of an `evals` block is a **test** of the program.
//!
//! Each compiled body is listed with what it does to the world: the calls
//! it makes of an environment, or of a contract that bounds what it is
//! given (`io.write(…)` with `S: Stdio`). Forms that only judge, never
//! run, are ghost (the design's D): a body to compile that holds one is
//! refused (G001). A function to generate with nothing to generate
//! against is refused (G002): what it must give is then only in words.
//!
//! The prove stage (`prove`, the design's P2b) reads what Mitra's own
//! kernel decided of each claim of a body to compile (`agree`): proven,
//! for every input, maybe assuming the claims of the opaque functions it
//! calls; refuted, and then the body is refused (G003); or undecided, and
//! then the claim is a test to run on the compiled code. A claim of a
//! function to generate is always a test of the code generated for it.

use crate::agree::{Agreed, Agreement};
use crate::catalogue::{Code, Error, Finding, A001, A002, A003, A004, A005, A013, A017, A018, A023, A024, A025, A030, G001, G002, G003};
use crate::expression::Expression;
use crate::holes::{hole_of, is_hole};
use crate::model::{Kind, Model, Part, Path};
use crate::simulation::Op;
use std::collections::BTreeSet;

/// How a function becomes code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Way {
    Compile,
    Generate,
    Link,
    World,
    Test,
}

impl Way {
    pub fn word(self) -> &'static str {
        match self {
            Way::Compile => "compile",
            Way::Generate => "generate",
            Way::Link => "link",
            Way::World => "world",
            Way::Test => "test",
        }
    }
}

/// One function's way, and what the plan read to choose it.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// Its path, `Wc::run`.
    pub path: String,
    pub way: Way,
    /// For a compiled body: the environments and contracts it calls,
    /// `Terminal::write`, `Stdio::write`. Empty otherwise.
    pub world: Vec<String>,
    /// For a compiled body: its `_`, each generated apart.
    pub holes: Vec<String>,
    /// For a function to generate: how many claims, facts, laws of its
    /// contract and tests of evals blocks it is generated against.
    pub against: (usize, usize, usize, usize),
    /// For a compiled body: its code is written by hand or by an agent
    /// instead of compiled, the body kept as the oracle it must agree
    /// with (`--override`; the user's, 2026-12-22); why, as said.
    pub overridden: Option<String>,
    /// Its claims, by name, and what the prove stage made of each
    /// (empty until `prove`).
    pub claims: Vec<(String, Proof)>,
}

/// What the prove stage made of a claim.
#[derive(Clone, Debug, PartialEq)]
pub enum Proof {
    /// True for every input; `assuming` the claims of the opaque
    /// functions the body calls that the proof read, by path.
    Proven { assuming: Vec<String> },
    /// False at some input: the body breaks it.
    Refuted { why: String },
    /// True on every path the model checker read, all of them (no sample,
    /// no budget cut), the claims of the opaque callees assumed: `mc`.
    Checked { paths: usize },
    /// Not decided by the kernel, or of a function to generate: a test
    /// of the code, why.
    ToTest { why: String },
}

/// What a gate finds that stops the writing (the user's V1, 2026-12-19):
/// the model contradicts itself. A body breaks a claim (A001) or a fact
/// (A002), a fact breaks a claim (A003), claims no value keeps (A004),
/// a contract's law (A005), a loop that never ends (A013), a fact a callee's
/// claims refuse (A017), a given breaking its function's claim (A018), a
/// route broken (A023), a symbolic run breaking a claim (A024), a body
/// with no value at some inputs, an overflow no claim reads (A030). What
/// is only undecided is no block: it is tested on the code.
pub const BLOCKING: [Code; 11] = [A001, A002, A003, A004, A005, A013, A017, A018, A023, A024, A030];

/// The whole plan: the entries (a program each), each step in the model's order, and what
/// refuses it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub entries: Vec<String>,
    pub steps: Vec<Step>,
    pub refused: Vec<Error>,
    /// What check, mc and search found that stops the writing.
    pub blocked: Vec<Finding>,
    /// What search found a claim needs of opaque results that no claim
    /// states (A025): a test on the callees' code, and an ask.
    pub needs: Vec<Finding>,
    /// The environments the program never meets: what only the tests of
    /// evals blocks play, live, on code compiled for tests (`leave_out`).
    pub left_out: BTreeSet<String>,
}

/// The plan of `model`: `tied` holds the paths of its functions a tie
/// reaches (`mitra ties`). The model is well formed (`check`).
pub fn plan(model: &Model, tied: &BTreeSet<String>) -> Plan {
    // A promise that rests on nothing (M043) refuses the model: what is
    // written from it could never be said to keep that promise.
    let mut out = Plan { refused: crate::structure::incomplete(model), ..Plan::default() };
    for part in &model.parts {
        // Std's subjects are Rust's own (`u8::try_from`); its
        // environments are the world, listed where a body calls them.
        if part.file.as_deref().is_some_and(|f| f.starts_with("std/")) {
            continue;
        }
        for f in &part.functions {
            // An instance of a generic function is written once, as the
            // generic it was made of (the stand-in keeps the plain name).
            // A contract's method at a stand-in (`Wc::S.Stdio.write`) is
            // the bound, not a function: what fulfils it is chosen at a call.
            if f.name.contains('<') || (f.name.contains('.') && !is_hole(&f.name)) {
                continue;
            }
            let path = format!("{}::{}", part.name, f.name);
            if f.name == crate::check::MAIN && part.kind == Kind::Subject {
                out.entries.push(path.clone());
            }
            let mut step = Step { path: path.clone(), way: Way::Compile, world: vec![], holes: vec![], against: (0, 0, 0, 0), overridden: None, claims: vec![] };
            if part.kind == Kind::Environment {
                step.way = Way::World;
            } else if part.tests.contains(&f.name) {
                step.way = Way::Test;
            } else if let Some(body) = &f.body {
                let mut calls = vec![];
                let mut ghost = vec![];
                walk(body, &mut |e| {
                    if let Expression::Apply(op, _) = e {
                        match op {
                            Op::Call(g, _) => calls.push(g.clone()),
                            // An environment made here is picked here:
                            // `Terminal {}` in `main`.
                            Op::Make(r) if is_environment(model, &r.name) => calls.push(r.name.clone()),
                            Op::Calls(g) => ghost.push(format!("`calls({g})`")),
                            Op::Route(_) | Op::Traced => ghost.push("a route (`once`, `never`, `at most`, `only after`)".to_string()),
                            _ => {}
                        }
                    }
                });
                for g in &calls {
                    if is_hole(g) {
                        step.holes.push(g.clone());
                    } else if let Some(w) = world_call(model, g).or_else(|| is_environment(model, g).then(|| g.clone())) {
                        if !step.world.contains(&w) {
                            step.world.push(w);
                        }
                    }
                }
                ghost.dedup();
                for form in ghost {
                    let message = format!(
                        "`{path}` is to be compiled, and its body holds {form}, which judges a run and never runs: say it in a claim of `{path}`, and give the body what it computes"
                    );
                    out.refused.push(Error { code: G001, at: at(&path), message });
                }
            } else if tied.contains(&path) || hole_of(&path).is_some_and(|h| tied.contains(h)) {
                step.way = Way::Link;
            } else {
                step.way = Way::Generate;
                step.against = against(model, part, &f.name);
                let unsaid = out.refused.iter().any(|e| e.code == crate::catalogue::M044 && e.at.to_string() == path);
                if step.against == (0, 0, 0, 0) && !unsaid {
                    let message = format!(
                        "`{path}` is to be generated, and nothing says what it gives: no claim, no fact, no law of a contract, no test of an evals block calls it; give it one, or tie it to code"
                    );
                    out.refused.push(Error { code: G002, at: at(&path), message });
                }
            }
            out.steps.push(step);
        }
    }
    out
}

/// Leaves out of the plan each environment that only tests meet: its
/// functions, some of them in `of_tests` (tied to code compiled for tests
/// only, which no crate can call), are called by no body to compile,
/// stood in for by no given and no stub, and its record is held by no
/// function to write. Your crate's own tests play it (ouivibe's 65).
pub fn leave_out(model: &Model, plan: &mut Plan, of_tests: &BTreeSet<String>) {
    for part in model.parts.iter().filter(|p| p.kind == Kind::Environment) {
        let own = |path: &str| path.rsplit_once("::").is_some_and(|(p, _)| p == part.name);
        if !of_tests.contains(&part.name) && !of_tests.iter().any(|t| own(t)) {
            continue;
        }
        let called = plan.steps.iter().any(|s| s.world.iter().any(|w| own(w) || *w == part.name));
        let stubbed = model.parts.iter().any(|p| {
            p.worlds.iter().any(|(_, e, w)| *e == part.name && !matches!(w, crate::model::World::Live))
                || p.functions.iter().any(|f| f.facts.iter().any(|e| e.given.0.iter().any(|(g, _, _)| own(g))))
        });
        let held = model.parts.iter().filter(|p| p.name != part.name).any(|p| {
            p.functions
                .iter()
                .filter(|f| !p.tests.contains(&f.name))
                .any(|f| f.takes.iter().map(|(_, t)| t).chain([&f.gives.1]).any(|t| crate::emit::names_type(t, &part.name)))
        });
        if !called && !stubbed && !held {
            plan.steps.retain(|s| !own(&s.path));
            plan.left_out.insert(part.name.clone());
        }
    }
}

/// The prove stage: each claim of a body to compile, as `agreed` (Mitra's
/// own kernel, `agree`) decided it; each claim of a function to generate,
/// a test of its code. A refuted claim refuses its body (G003).
pub fn prove(model: &Model, plan: &mut Plan, agreed: &[Agreed]) {
    for step in &mut plan.steps {
        let Some((part, name)) = step.path.rsplit_once("::") else { continue };
        let Some(f) = model.parts.iter().find(|p| p.name == part).and_then(|p| p.functions.iter().find(|f| f.name == name)) else {
            continue;
        };
        for c in &f.claims {
            let proof = match step.way {
                Way::Compile => {
                    let against = format!("claim `{}`", c.name);
                    let decided = agreed.iter().find(|a| a.at.to_string() == step.path && a.against == against);
                    match decided.map(|a| (&a.agreement, &a.given)) {
                        Some((Agreement::Holds, given)) => Proof::Proven { assuming: given.clone() },
                        Some((Agreement::Fails { at, .. }, _)) => {
                            let shown: Vec<String> = at.iter().map(|(n, v)| format!("{n} = {}", crate::print::value(v))).collect();
                            Proof::Refuted { why: format!("false at {}", shown.join(", ")) }
                        }
                        Some((Agreement::Unknown { why }, _)) => Proof::ToTest { why: why.clone() },
                        Some((other, _)) => Proof::ToTest { why: format!("{other:?}") },
                        None => Proof::ToTest { why: "not read by the kernel".to_string() },
                    }
                }
                Way::Generate => Proof::ToTest { why: "a claim of generated code".to_string() },
                Way::Link => Proof::ToTest { why: "a claim of the user's code".to_string() },
                _ => continue,
            };
            if let Proof::Refuted { why } = &proof {
                let message = format!("`{}` is to be compiled, and its body breaks its claim `{}`: {why}; fix the body or the claim", step.path, c.name);
                plan.refused.push(Error { code: G003, at: at(&step.path).then(&c.name), message });
            }
            step.claims.push((c.name.clone(), proof));
        }
    }
}

/// The gates' findings (check's agree, mc, search) on `plan`: a
/// contradiction blocks the writing; a need of search (A025) is a test.
pub fn gate(plan: &mut Plan, findings: &[Finding]) {
    for f in findings {
        let list = match f.code {
            c if BLOCKING.contains(&c) => &mut plan.blocked,
            A025 => &mut plan.needs,
            _ => continue,
        };
        if !list.contains(f) {
            list.push(f.clone());
        }
    }
}

/// The model checker's (or search's) verdicts on `plan`: a claim left to
/// test that holds on every path, all read, is checked; a path that
/// breaks one blocks (A024, through `gate`), unless every such path read
/// a result of a function with no body: then it is a need.
pub fn checked(plan: &mut Plan, report: &crate::search::Report) {
    let mut findings = report.findings.clone();
    for o in &report.outcomes {
        // A break on a path that read an opaque result is a promise the
        // callee does not state yet: a need, tested on its code (V2).
        if o.verdict == crate::search::Verdict::Fails && o.through_opaque {
            let claim = format!("claim `{}` ", o.claim);
            for f in findings.iter().filter(|f| f.code == A024 && f.at == o.at && f.message.starts_with(&claim)) {
                if !plan.needs.contains(f) {
                    plan.needs.push(f.clone());
                }
            }
            findings.retain(|f| !(f.code == A024 && f.at == o.at && f.message.starts_with(&claim)));
        }
        if o.verdict != crate::search::Verdict::Holds {
            continue;
        }
        let path = o.at.to_string();
        let Some(step) = plan.steps.iter_mut().find(|s| s.path == path && s.way == Way::Compile) else { continue };
        for (name, proof) in &mut step.claims {
            if *name == o.claim && matches!(proof, Proof::ToTest { .. }) {
                *proof = Proof::Checked { paths: o.paths };
            }
        }
    }
    gate(plan, &findings);
}

/// What a function to generate is generated against: its claims, its
/// facts, and the laws of the contracts it fulfils. A `_` is generated
/// against those of the function it is a `_` of.
fn against(model: &Model, part: &Part, name: &str) -> (usize, usize, usize, usize) {
    let own = match hole_of(&format!("{}::{name}", part.name)) {
        Some(h) => h.rsplit_once("::").map_or(name.to_string(), |(_, f)| f.to_string()),
        None => name.to_string(),
    };
    let Some(f) = part.functions.iter().find(|f| f.name == own) else { return (0, 0, 0, 0) };
    let laws = part
        .implements
        .iter()
        .filter(|i| i.functions.contains(&own))
        .filter_map(|i| model.contracts.iter().find(|c| c.name == i.contract))
        .map(|c| c.claims.len())
        .sum();
    // The tests of evals blocks that call it: each a scenario its code
    // must pass (the coordinator's SG31: 60 of them said nothing before).
    let path = format!("{}::{own}", part.name);
    let mut tests = 0;
    for p in &model.parts {
        for t in p.functions.iter().filter(|t| p.tests.contains(&t.name)) {
            let mut calls = false;
            if let Some(body) = &t.body {
                walk(body, &mut |e| {
                    if let Expression::Apply(Op::Call(g, _), _) = e {
                        calls |= crate::emit::strip_instance(g) == path;
                    }
                });
            }
            tests += usize::from(calls);
        }
    }
    (f.claims.len(), f.facts.len(), laws, tests)
}

/// The functions of `model` with a body that reach the world, through
/// any calls: a run of one, unless played, acts on it.
pub(crate) fn reaches_world(model: &Model) -> BTreeSet<String> {
    let mut calls: Vec<(String, BTreeSet<String>)> = vec![];
    let mut out = BTreeSet::new();
    for part in &model.parts {
        for f in &part.functions {
            let path = format!("{}::{}", part.name, f.name);
            let mut called = BTreeSet::new();
            if let Some(body) = &f.body {
                walk(body, &mut |e| {
                    if let Expression::Apply(Op::Call(g, _), _) = e {
                        called.insert(g.clone());
                    }
                });
            }
            if part.kind == Kind::Environment || called.iter().any(|g| world_call(model, g).is_some()) {
                out.insert(path.clone());
            }
            calls.push((path, called));
        }
    }
    loop {
        let more: Vec<String> = calls.iter().filter(|(p, c)| !out.contains(p) && c.iter().any(|g| out.contains(g))).map(|(p, _)| p.clone()).collect();
        if more.is_empty() {
            return out;
        }
        out.extend(more);
    }
}

/// `g` as a call of the world: a function of an environment, or a
/// method of a contract that bounds a stand-in (`Wc::S.Stdio.write`, the
/// contract's `Stdio::write`).
fn world_call(model: &Model, g: &str) -> Option<String> {
    let (part, f) = g.rsplit_once("::")?;
    if let Some((_, contract)) = f.split_once('.') {
        return Some(contract.replace('.', "::"));
    }
    let p = model.parts.iter().find(|p| p.name == part)?;
    (p.kind == Kind::Environment).then(|| g.to_string())
}

fn is_environment(model: &Model, name: &str) -> bool {
    model.parts.iter().any(|p| p.name == name && p.kind == Kind::Environment)
}

fn at(path: &str) -> Path {
    Path::to(&path.split("::").collect::<Vec<_>>())
}

fn walk(e: &Expression<Op>, f: &mut impl FnMut(&Expression<Op>)) {
    f(e);
    if let Expression::Apply(_, args) = e {
        for a in args {
            walk(&a.body, f);
        }
    }
}

/// The functions whose code may be written instead of compiled from
/// their body (`--override`): compiled, a body of their own, no `_` in
/// it, not a test of an evals block; on a part of the model or a type of
/// your code (ouivibe's 61), never your code linked (no step compiles it).
pub fn overridable(model: &Model, plan: &Plan) -> Vec<String> {
    plan.steps
        .iter()
        .filter(|s| s.way == Way::Compile && s.holes.is_empty())
        .filter(|s| {
            let Some((part, name)) = s.path.rsplit_once("::") else { return false };
            let Some(p) = model.parts.iter().find(|p| p.name == part) else { return false };
            !p.file.as_deref().is_some_and(|f| f.starts_with("std/"))
                && p.functions.iter().any(|f| crate::emit::strip_instance(&f.name) == name && f.body.is_some() && f.params.is_empty())
        })
        .map(|s| s.path.clone())
        .collect()
}

/// The plan as `mitra generate --plan` prints it: one line per step,
/// then the refusals, then the count.
pub fn print(plan: &Plan) -> String {
    let mut text = String::new();
    let width = plan.steps.iter().map(|s| s.path.len()).max().unwrap_or(0);
    for s in &plan.steps {
        let mut why = vec![];
        match s.way {
            Way::Compile => {
                if let Some(said) = &s.overridden {
                    why.push(format!("overridden: {said}"));
                }
                if !s.world.is_empty() {
                    why.push(format!("world: {}", s.world.join(", ")));
                }
                if !s.holes.is_empty() {
                    why.push(format!("its `_` generated: {}", s.holes.join(", ")));
                }
            }
            Way::Generate => {
                let (c, f, l, t) = s.against;
                why.push(format!("against {c} claims, {f} facts, {l} laws, {t} evals tests"));
            }
            Way::Link => why.push("tied to code".to_string()),
            Way::World => why.push("an environment".to_string()),
            Way::Test => why.push("a test of an evals block".to_string()),
        }
        if plan.entries.contains(&s.path) {
            why.insert(0, "the entry".to_string());
        }
        if !s.claims.is_empty() {
            let shown: Vec<String> = s
                .claims
                .iter()
                .map(|(n, p)| match p {
                    Proof::Proven { assuming } if assuming.is_empty() => format!("{n} proven"),
                    Proof::Proven { assuming } => format!("{n} proven assuming {}", assuming.join(", ")),
                    Proof::Refuted { .. } => format!("{n} refuted"),
                    Proof::Checked { paths } => format!("{n} checked on {paths} paths"),
                    Proof::ToTest { .. } => format!("{n} to test"),
                })
                .collect();
            why.push(format!("claims: {}", shown.join(", ")));
        }
        text.push_str(&format!("{:<8}  {:<width$}  {}\n", s.way.word(), s.path, why.join("; ")));
    }
    for e in &plan.refused {
        text.push_str(&format!("\n{e}\n"));
    }
    for f in &plan.blocked {
        text.push_str(&format!("\n{f}\n"));
    }
    for f in &plan.needs {
        text.push_str(&format!("\n{f}\n= note: tested on the code of the functions it reads\n"));
    }
    let count = |w: Way| plan.steps.iter().filter(|s| s.way == w).count();
    let proofs: Vec<&Proof> = plan.steps.iter().flat_map(|s| s.claims.iter().map(|(_, p)| p)).collect();
    if !proofs.is_empty() {
        let proven = proofs.iter().filter(|p| matches!(p, Proof::Proven { .. })).count();
        let assuming = proofs.iter().filter(|p| matches!(p, Proof::Proven { assuming } if !assuming.is_empty())).count();
        let refuted = proofs.iter().filter(|p| matches!(p, Proof::Refuted { .. })).count();
        let checked = proofs.iter().filter(|p| matches!(p, Proof::Checked { .. })).count();
        let tests = proofs.iter().filter(|p| matches!(p, Proof::ToTest { .. })).count();
        text.push_str(&format!(
            "\nprove: {} claims, {proven} proven ({assuming} assuming the claims of what they call), {checked} checked on every path (mc), {refuted} refuted, {tests} to test on the code\n",
            proofs.len()
        ));
    }
    let shown: Vec<String> = plan.entries.iter().map(|e| format!("`{e}`")).collect();
    let entry = match shown.len() {
        0 => "no entry (`main`): a library".to_string(),
        1 => format!("entry {}", shown[0]),
        _ => format!("entries {}", shown.join(", ")),
    };
    text.push_str(&format!(
        "\nplan: {entry}; {} compile, {} generate, {} link, {} world, {} test; {} needs to test; {} refused, {} blocked\n",
        count(Way::Compile),
        count(Way::Generate),
        count(Way::Link),
        count(Way::World),
        count(Way::Test),
        plan.needs.len(),
        plan.refused.len(),
        plan.blocked.len()
    ));
    text
}
