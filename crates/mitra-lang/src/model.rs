//! The model (`docs/design/model.md`): what you write about a system, as data.
//!
//! A model is parts, contracts and ties. A part is
//! in the system (a subject) or outside it (an environment). It has
//! records and functions, what it requires and what it ensures, and the
//! contracts its functions fit. It reads another part's functions and
//! records through a `use`. Records and functions carry claims,
//! expressions of simulation that must be true of them, and rules,
//! propositions that give a proposition. A contract is a property
//! written once for every function that fits it. A fact says what a
//! function gives at some inputs; an `evals` test, what the system does
//! in a scenario. A tie says where an item is in the real system.
//!
//! `check` (`src/check.rs`) says where a model is not well formed.
//! `props` gives the propositions judgement reasons about, each with
//! the path of what it is about, and `judgement` what the rules among
//! them say, each known by its path. `levels` and `leaves` are read from
//! the model, never declared: how far each record and function is
//! specified, and which propositions nothing concludes, so that only someone
//! taking them can hold them.

use crate::expression::{check as typed, eval, Arg, Expression};
use crate::judgement::{self, Definition, Judgement, Opinion, Prop, State, Taking};
use crate::location::Location;
use crate::simulation::{self, Bound, Callee, Calls, Type, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Where something is in a model, always from its part: a part, then
/// one of its records, functions, requires or ensures, then a claim or
/// a rule of a record or function, or the name of what it takes or
/// gives. A contract's claim, read of a function that fits it, is
/// under the function and the contract: `stone::speed::Monotone::rises`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Path {
    pub names: Vec<String>,
}

impl Path {
    pub fn to(names: &[&str]) -> Path {
        Path {
            names: names.iter().map(|n| n.to_string()).collect(),
        }
    }
    pub(crate) fn then(&self, name: &str) -> Path {
        let mut names = self.names.clone();
        names.push(name.to_string());
        Path { names }
    }
}

/// A part's own name, the last of its whole path: `Settings` of
/// `agree::Settings`. Its record and enum are named by its whole path,
/// and are at its own name inside it: `agree::Settings::Settings`.
pub fn own(name: &str) -> &str {
    name.rsplit_once("::").map_or(name, |(_, n)| n)
}

/// `stone::drop::falls`.
impl std::fmt::Display for Path {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.names.join("::"))
    }
}

/// What you write about a system.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub parts: Vec<Part>,
    pub contracts: Vec<Contract>,
    pub ties: Vec<Tie>,
    /// What whole-number arithmetic does: `[model]` in `mitra.toml`.
    pub arithmetic: simulation::Arithmetic,
    /// Its functions with type parameters as written, once made into
    /// instances (`generic::instances`).
    pub generics: crate::generic::Generics,
}

/// In the system, or outside it. Only explain reads it: what a
/// subject's opaque function was seen to give may be copied as its
/// facts, not what the environment gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// In the system: what is built, or bought and used.
    Subject,
    /// Outside it: what gives the system flows, or takes them.
    Environment,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub kind: Kind,
    /// What it reads of other parts.
    pub uses: Vec<Use>,
    pub records: Vec<Record>,
    pub enums: Vec<Enum>,
    pub functions: Vec<Function>,
    /// The contracts its functions fit.
    pub implements: Vec<Implements>,
    pub requires: Vec<Require>,
    pub ensures: Vec<Ensure>,
    /// Its own claims, `claim sound: all x: T { … };`, of no one function:
    /// what relates several (the user's quantifier, G).
    pub claims: Vec<Claim>,
    /// The parts nested in it, by name: a part holding parts holds only
    /// them, requires, ensures and rows of evals tests (M028).
    pub inner: Vec<String>,
    /// The file it was read from, when not the model's own:
    /// `std/option.mitra`, or `shapes/point.mitra` from the project's root.
    pub file: Option<String>,
    /// Each `use` of it, or name a `use` lists, that changes nothing,
    /// said as A028 says it: set when the project is read.
    pub idle_uses: Vec<String>,
    /// The functions its `evals` blocks wrote, one per test: each a
    /// proposition, that it gives true on each of its rows.
    pub tests: Vec<String>,
    /// How each test's world is played on the system, as its `evals`
    /// block says: the test, the environment, and how.
    pub worlds: Vec<(String, String, World)>,
    /// Each `evals` block as written, for the printer: its tests are
    /// functions of the part, and the block is what reads them back.
    pub evals: Vec<Evals>,
}

/// An `evals` block as written: its name, its text, and the tests it
/// holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Evals {
    pub name: String,
    pub tests: Vec<String>,
    pub text: String,
}

/// How an environment a test reaches is played when the test runs on the
/// system (`stub Git;`, `replay Binary from "runs.values";`, `live
/// Binary;` in an `evals` block): what a pass is worth.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum World {
    /// A stand-in answers what the test's givens say: the logic is right
    /// if the world answers so.
    Stub,
    /// Answers recorded from a run of the real world, read from the file
    /// named: the logic is right on a world that happened.
    Replay(String),
    /// The real world answers, now, and the test is judged on the system
    /// alone: the model has no value for it.
    Live,
}

impl World {
    /// The word an `evals` block writes it with.
    pub fn word(&self) -> &'static str {
        match self {
            World::Stub => "stub",
            World::Replay(_) => "replay",
            World::Live => "live",
        }
    }
}

/// What a part reads of another, as Rust's `use`: the functions it
/// calls and the records it names. A call is written by its path,
/// `sun::light`, in `simulation::Op::Call`.
#[derive(Clone, Debug, PartialEq)]
pub enum Use {
    /// `use Sun::{light, shine};`, `use Ray;` (the whole part, its name
    /// its one name), `use Store::get from "memory/store";`.
    Names {
        part: String,
        names: Vec<String>,
        from: Option<String>,
    },
    /// `use Sun::*;`: all its functions.
    Glob { part: String, from: Option<String> },
}

impl Use {
    /// The part it reads.
    pub fn part(&self) -> &str {
        match self {
            Use::Names { part, .. } | Use::Glob { part, .. } => part,
        }
    }
    /// The path its `from` names, if any.
    pub fn from(&self) -> Option<&str> {
        match self {
            Use::Names { from, .. } | Use::Glob { from, .. } => from.as_deref(),
        }
    }
    /// It lets its part read `name` of `part`.
    pub fn reads(&self, part: &str, name: &str) -> bool {
        match self {
            // `use Reply;`: the whole part, each of its names.
            Use::Names { part: p, names, .. } if names.len() == 1 && names[0] == *p => p == part,
            Use::Names { part: p, names, .. } => p == part && names.iter().any(|n| n == name),
            Use::Glob { part: p, .. } => p == part,
        }
    }
}

/// A property written once, over types it names but does not fix, for
/// every function that fits it: Rust's trait. `contract Monotone<T:
/// Number> { fn f(x: T) -> y: T; claim rises(a: T, b: T): !(a <= b) ||
/// f(a) <= f(b); }`. Its claims call its functions by `Monotone::f`.
/// It is checked once; an `impl` only checks that functions fit.
#[derive(Clone, Debug, PartialEq)]
pub struct Contract {
    pub name: String,
    /// `T`, or `T: Number`.
    pub params: Vec<(String, Bound)>,
    /// Its associated types, `type Op;`: each named by each `impl`,
    /// written `Self::Op` in it.
    pub types: Vec<String>,
    /// What each function that fits takes and gives.
    pub functions: Vec<Signature>,
    pub claims: Vec<Law>,
    /// The contracts it extends, `contract Reading: Standard`: Rust's
    /// supertraits. Each part that fulfils it fulfils them too, and a
    /// type it bounds has their functions and types (`settle_supers`).
    pub supers: Vec<String>,
}

/// Each contract given the types and functions of the contracts it
/// extends, at any depth, after its own: what a bound by it reads.
pub fn settle_supers(model: &mut Model) {
    settle_contract_supers(model);
    // An impl of a contract that extends another takes the associated
    // types the part's impl of that other names: `impl Weight { … }`
    // after `impl Measure { type Unit = integer; … }` need not say
    // `Unit` again.
    let contracts = model.contracts.clone();
    for part in &mut model.parts {
        let named = part.implements.clone();
        for i in &mut part.implements {
            let Some(c) = contracts.iter().find(|c| c.name == i.contract) else { continue };
            for t in &c.types {
                if i.assoc.iter().any(|(n, _)| n == t) {
                    continue;
                }
                let from_super = named.iter().find_map(|j| {
                    let sup = c.supers.contains(&j.contract) && j.types == i.types;
                    let own = contracts.iter().find(|x| x.name == j.contract);
                    let declares = own.is_some_and(|x| x.types.contains(t));
                    match sup && declares {
                        true => j.assoc.iter().find(|(n, _)| n == t).cloned(),
                        false => None,
                    }
                });
                if let Some(a) = from_super {
                    i.assoc.push(a);
                }
            }
        }
    }
}

/// The associated types an impl took from an impl of a contract its
/// contract extends, in the same part: not written in its block.
pub fn inherited_assoc(model: &Model, part: &Part, i: &Implements) -> Vec<String> {
    let Some(c) = model.contracts.iter().find(|c| c.name == i.contract) else { return vec![] };
    i.assoc
        .iter()
        .filter(|(n, t)| {
            part.implements.iter().any(|j| {
                c.supers.contains(&j.contract)
                    && j.types == i.types
                    && j.assoc.iter().any(|(m, u)| m == n && u == t)
            })
        })
        .map(|(n, _)| n.clone())
        .collect()
}

fn settle_contract_supers(model: &mut Model) {
    for _ in 0..model.contracts.len() {
        let all = model.contracts.clone();
        for c in &mut model.contracts {
            for s in c.supers.clone() {
                let Some(sup) = all.iter().find(|x| x.name == s) else { continue };
                for t in &sup.types {
                    if !c.types.contains(t) {
                        c.types.push(t.clone());
                    }
                }
                for f in &sup.functions {
                    if !c.functions.iter().any(|g| g.name == f.name) {
                        c.functions.push(f.clone());
                    }
                }
                for t in &sup.supers {
                    if !c.supers.contains(t) && *t != c.name {
                        c.supers.push(t.clone());
                    }
                }
            }
            // Its claims read a function it extends by its own name:
            // `Standard::gives` in `Reading` is `Reading::gives`.
            let supers = c.supers.clone();
            let own = c.name.clone();
            for law in &mut c.claims {
                law.holds = renamed_calls(&law.holds, &supers, &own);
            }
        }
    }
}

/// `e` with each call `S::m`, `S` one of `supers`, a call `own::m`.
fn renamed_calls(e: &Expression<simulation::Op>, supers: &[String], own: &str) -> Expression<simulation::Op> {
    let Expression::Apply(op, args) = e else { return e.clone() };
    let op = match op {
        simulation::Op::Call(f, site) => match f.rsplit_once("::") {
            Some((c, m)) if supers.iter().any(|s| s == c) => simulation::Op::Call(format!("{own}::{m}"), *site),
            _ => op.clone(),
        },
        _ => op.clone(),
    };
    Expression::Apply(
        op,
        args.iter()
            .map(|a| crate::expression::Arg { binds: a.binds.clone(), body: renamed_calls(&a.body, supers, own) })
            .collect(),
    )
}

/// The contract that declares `m` among `c` and those it extends: the
/// one furthest up that has it, so a function is one function whichever
/// bound reads it.
pub fn declaring(contracts: &[Contract], c: &str, m: &str) -> String {
    let Some(here) = contracts.iter().find(|x| x.name == c) else { return c.to_string() };
    here.supers
        .iter()
        .filter_map(|s| contracts.iter().find(|x| x.name == *s))
        .filter(|s| s.functions.iter().any(|f| f.name == m))
        .max_by_key(|s| s.supers.len())
        .map_or(c.to_string(), |s| s.name.clone())
}

/// What a function takes and gives, by name.
#[derive(Clone, Debug, PartialEq)]
pub struct Signature {
    pub name: String,
    pub takes: Vec<(String, Type)>,
    pub gives: (String, Type),
}

/// A claim of a contract, with its own arguments: true at every value
/// of them. `rises(a: T, b: T) = !(a <= b) || f(a) <= f(b)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Law {
    pub name: String,
    pub over: Vec<(String, Type)>,
    pub holds: Expression<simulation::Op>,
}

/// `impl Monotone<Real> for speed;`: functions of its part, one for each
/// function of the contract in order, fit it with these types, one for
/// each parameter in order. Each claim of the contract is then one about
/// the first of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Implements {
    pub contract: String,
    pub types: Vec<Type>,
    pub functions: Vec<String>,
    /// What it names each associated type of the contract, `type Op =
    /// integer;`, in the contract's order.
    pub assoc: Vec<(String, Type)>,
    /// The functions written in its block, `impl C { fn f(…) … }`: the
    /// part's own, at the part's path. Empty for `impl C for f;`.
    pub written: Vec<String>,
}

/// Data. `fields` is `None` when they are not known: the record is
/// opaque. Its type is named by the record, so record names are unique
/// in a model.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub name: String,
    /// Its type parameters, `record Pair<A, B> { a: A, b: B }`: each
    /// stands in its fields for a type given where the record is used.
    pub params: Vec<(String, Bound)>,
    pub fields: Option<Vec<(String, Type)>>,
    pub claims: Vec<Claim>,
    pub rules: Vec<Rule>,
}

/// The last field of a record with `..`, `record { a: T, .. }`: the
/// fields the model does not state. No value of it is written, so a
/// value of the record is only ever known in part, `R { a: 1, .. }`.
pub const REST: &str = "..";

/// The type of `REST`: an opaque record no model can name.
pub fn rest_type() -> Type {
    Type::Record(crate::simulation::Record {
        name: REST.to_string(),
        args: vec![],
        fields: vec![].into(),
    })
}

impl Record {
    /// It says `..`: the code may hold fields the model does not state.
    pub fn open(&self) -> bool {
        self.fields
            .as_ref()
            .is_some_and(|f| f.last().is_some_and(|(n, _)| n == REST))
    }
}

/// A value that is one of its variants, Rust's `enum`: `enum Option<T>
/// { None, Some(T) }`. Each variant holds values of the types it lists,
/// none for `None`. Its name is a type's, unique among records and
/// enums of the model; its variants' names are read alone, `Some(1)`,
/// wherever it is used.
#[derive(Clone, Debug, PartialEq)]
pub struct Enum {
    pub name: String,
    pub params: Vec<(String, Bound)>,
    pub variants: Vec<(String, Vec<Type>)>,
    /// The names of what each variant holds, `Move { x: integer, y:
    /// integer }`; empty for one that holds its values in order.
    pub fields: Vec<Vec<String>>,
}

impl Enum {
    /// The type it declares, its parameters left open.
    pub fn type_(&self) -> Type {
        Type::Enum(simulation::Enum {
            name: self.name.clone(),
            args: self
                .params
                .iter()
                .map(|(n, b)| Type::Param {
                    name: n.clone(),
                    bound: *b,
                })
                .collect(),
            variants: self.variants.clone().into(),
            fields: self.fields.clone().into(),
        })
    }
}

impl Record {
    /// The type it declares, its parameters left open; an opaque one has
    /// no field to read.
    pub fn type_(&self) -> Type {
        Type::Record(simulation::Record {
            name: self.name.clone(),
            args: self
                .params
                .iter()
                .map(|(n, b)| Type::Param {
                    name: n.clone(),
                    bound: *b,
                })
                .collect(),
            fields: self.fields.clone().unwrap_or_default().into(),
        })
    }
}

/// From what it takes, what it gives, named so that claims can read
/// it. `body` is `None` when how is not known: the function is opaque.
/// `facts` say what it gives at some points.
#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub name: String,
    /// Its type parameters, `fn first<T>(xs: [T]) -> o: Option<T>`: each
    /// stands for a type given at each call. Empty once the model is
    /// read: `generic::instances` makes each a function of its own.
    pub params: Vec<(String, Bound)>,
    /// The parameters bound by a contract, `S: Standard`: the parameter
    /// and the contract. Its associated types are `S::Op`, ….
    pub contracts: Vec<(String, String)>,
    /// Each input bound by a contract with its types, `f: F` with `F:
    /// Monotone<rational>`: the input, the contract and its types. Where
    /// plain functions fulfil the contract, the input is a function
    /// (`Type::Fn`), and `F` no type parameter (functions as values, E).
    pub fn_inputs: Vec<(String, String, Vec<Type>)>,
    pub takes: Vec<(String, Type)>,
    pub gives: (String, Type),
    pub body: Option<Expression<simulation::Op>>,
    pub facts: Vec<Fact>,
    pub claims: Vec<Claim>,
    pub rules: Vec<Rule>,
    /// The range types among what it takes and gives (`a: 0..=9`): each
    /// an `Int` that is checked (finding 11).
    pub ranges: simulation::Ranged,
    /// `steps from start;` (the user's B', 2026-12-05): it is a step,
    /// `step(state, event) -> state`, run from what the function `start`
    /// gives over sequences of free events; its claims are read after
    /// each step, not of any state. The path of `start`.
    pub steps: Option<String>,
}

/// A row of a function's facts, `(6, 2) -> 3`: at what it takes, in
/// order, what it gives. The model's answer at that point, beside the
/// body if there is one, or in its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub takes: Vec<simulation::Value>,
    /// What it gives; `None` when `then` lists only calls (BDD step 2).
    pub gives: Option<simulation::Value>,
    /// What the environment gave (finding 16): `given sun::light() ->
    /// 2.0 when (5.0) then 10.0`. None, for a row `(5.0) -> 10.0`.
    pub given: Given,
    /// What the run does to the world, after the value in `then`:
    /// `then 0, Disk::write("a.txt", "x")` (BDD step 2).
    pub effects: Effects,
    /// Where it was written: a `fact` (`None`), or a test of an `evals`
    /// block.
    pub origin: Option<Origin>,
}

/// A row read from a test of an `evals` block: the block, the test, and
/// the line of its table (`None`, a test with no table).
#[derive(Clone, Debug, PartialEq)]
pub struct Origin {
    pub block: String,
    pub test: String,
    pub line: Option<usize>,
}

impl Fact {
    /// How a finding names the row `i` of its function: `fact 2`, or
    /// `the scenario of test \`five\``, `line 3 of test \`table\``.
    pub fn named(&self, i: usize) -> String {
        match &self.origin {
            None => format!("fact {i}"),
            Some(Origin { test, line: None, .. }) => format!("the scenario of test `{test}`"),
            Some(Origin { test, line: Some(n), .. }) => format!("line {n} of test `{test}`"),
        }
    }
    /// Whether `said` is how a row is named (`named`), and nothing more.
    pub fn is_named(said: &str) -> bool {
        let fact = said.strip_prefix("fact ").is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()));
        let test = said.starts_with("the scenario of test `") && said.ends_with('`');
        let line = said.starts_with("line ") && said.contains(" of test `") && said.ends_with('`');
        fact || test || line
    }
}

/// Calls a run makes to functions with no body, as `then` lists them
/// (BDD step 2): each by its path and arguments, `None` for `_`. Each is
/// made, in any order, with others unlisted not compared.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effects(pub Vec<(String, Vec<Option<Value>>)>, pub Vec<RowRoute>);

/// A route form a row's `then` lists, `at most 1 Disk::write(_, _)`
/// (dry run, choice P7): the route, and the values its patterns compare
/// with, by place (the count first). Read against the run's calls.
#[derive(Clone, Debug, PartialEq)]
pub struct RowRoute {
    pub route: simulation::Route,
    pub values: Vec<Value>,
}

/// What the environment gave, as a row says it (findings 16, 30):
/// each a function with no body by its path, what it was called with,
/// an argument `None` standing for any value (`_`), and what it gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Given(pub Vec<(String, Vec<Option<Value>>, Value)>);

/// A proposition written as an expression: true of its record, read as
/// `self`, or of its function, read with what it takes and gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Claim {
    pub name: String,
    pub holds: Expression<simulation::Op>,
    /// `by induction t`: shown on each variant of the input `t`, a tree,
    /// what the function gives on its parts kept by the claim.
    pub induction: Option<String>,
    /// `by invariant`: the body is a loop, and the claim, read of what it
    /// carries, holds at its start and is kept by each turn.
    pub invariant: Option<Invariant>,
}

/// `by invariant`, or `by invariant n`: `n` the turns a `fold` has made,
/// 0 at its start, one more each turn. Read of what the function gives,
/// `n` is the length of the sequence folded: `holds` is then
/// `{ let n = xs.len(); … }`, and `Claim::kept` what is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Invariant {
    pub turns: Option<String>,
}

impl Claim {
    /// The claim as written: under `by invariant n`, without the `let`
    /// that gives `n` its last value.
    pub fn kept(&self) -> &Expression<simulation::Op> {
        match (&self.invariant, &self.holds) {
            (Some(Invariant { turns: Some(n) }), Expression::Apply(simulation::Op::Let, args))
                if args.len() == 2 && args[1].binds == [n.clone()] =>
            {
                &args[1].body
            }
            _ => &self.holds,
        }
    }
}

/// Its premises give its conclusion. `proof` is `None` when nothing
/// shows it: the rule is assumed, unless `short` names the one step
/// that shows it, `by tollens`, its arguments the premises: Mitra finds
/// the proof (`Index::fills`). A proof reads the premises as opinions,
/// and gives one of the conclusion.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub name: String,
    pub premises: Vec<Term>,
    pub conclusion: Term,
    pub proof: Option<Expression<judgement::Op>>,
    pub short: Option<Step>,
}

/// A step of a proof written alone, `by ponens`: what it is about and
/// its arguments are the rule's premises, put where they fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Ponens,
    Tollens,
    Cases,
    Intro,
    Reductio,
    Instance,
    Witness,
}

impl Step {
    pub const ALL: [Step; 7] = [
        Step::Ponens,
        Step::Tollens,
        Step::Cases,
        Step::Intro,
        Step::Reductio,
        Step::Instance,
        Step::Witness,
    ];
    /// The word that writes it.
    pub fn word(self) -> &'static str {
        match self {
            Step::Ponens => "ponens",
            Step::Tollens => "tollens",
            Step::Cases => "cases",
            Step::Intro => "intro",
            Step::Reductio => "reductio",
            Step::Instance => "instance",
            Step::Witness => "witness",
        }
    }
    /// The step `word` writes.
    pub fn of(word: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|s| s.word() == word)
    }
}

/// A term of a rule: a proposition as the rule writes it. The claim,
/// rule, require or ensure at a path in the rule's part; an expression
/// written in place, read as a claim of the rule's record or function;
/// or where functions of its part are correct: `correct(div, (6, 2))`,
/// or an all or an any of those, `all x in (a: 0..10, b: 0..10):
/// correct(div, x)`, the function by its path.
#[derive(Clone, Debug, PartialEq)]
pub enum Term {
    At(Path),
    Holds(Expression<simulation::Op>),
    Prop(Prop),
}

/// What a part needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Require {
    pub name: String,
    pub from: Source,
}

/// Where a require comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// Said in words. Nothing gives it: it is a hypothesis.
    Prose(String),
    /// What another part ensures, which gives it.
    Ensure(Path),
}

/// What a part promises, in words. `from` is how it follows: from any
/// one of its lists, each of claims, rules, requires and ensures of its
/// part that hold together. When it is empty, only someone taking the
/// ensure holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Ensure {
    pub name: String,
    pub prose: String,
    pub from: Vec<Vec<Path>>,
}

/// Where a part, record or function is in the real system: that it is
/// what is there, and that the model says all that matters of it there.
/// One belief, which can be wrong.
#[derive(Clone, Debug, PartialEq)]
pub struct Tie {
    pub item: Path,
    pub at: Location,
}

impl Tie {
    /// The proposition the tie is: `item at place`.
    pub fn prop(&self) -> Prop {
        Prop::Named(format!("{} at {}", self.item, self.at.path.join("/")))
    }
}

/// How far a record or function is specified. Read, never declared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Nothing but its name and types.
    Opaque,
    /// Claims, rules or facts, but no fields or body.
    Partial,
    /// Fields, or a body.
    Total,
}

/// How far each record and function is specified.
pub fn levels(model: &Model) -> Vec<(Path, Level)> {
    let level = |known: bool, said: bool| match (known, said) {
        (true, _) => Level::Total,
        (false, true) => Level::Partial,
        (false, false) => Level::Opaque,
    };
    let mut levels = Vec::new();
    for part in &model.parts {
        let at = Path::to(&[&part.name]);
        for r in &part.records {
            let said = !r.claims.is_empty() || !r.rules.is_empty();
            levels.push((at.then(own(&r.name)), level(r.fields.is_some(), said)));
        }
        for f in &part.functions {
            let fits = part
                .implements
                .iter()
                .any(|i| i.functions.first() == Some(&f.name));
            let said = !f.claims.is_empty() || !f.rules.is_empty() || !f.facts.is_empty();
            levels.push((at.then(&f.name), level(f.body.is_some(), said || fits)));
        }
    }
    levels
}

/// The propositions of a model, as judgement reads them, each with the
/// path of what it is about:
///
/// - a claim, a rule, a require or an ensure is the proposition named
///   by its path; what a rule says, `judgement` knows;
/// - an expression written in a rule is the proposition named by the
///   rule's path and its place, `0`, `1`, … for a premise and `then` for
///   the conclusion; where functions are correct, written in a rule, is
///   that proposition itself, shared by every rule that writes it;
/// - a contract's claim, read of a function that fits it, is a claim;
/// - a require from an ensure adds `{ensure} require {require}`, and an
///   ensure adds `{list} ensure {ensure}` for each list of its `from`;
/// - a tie is the proposition named `item at place`.
///
/// What names nothing gives no proposition, and a proposition is given once.
pub fn props(model: &Model) -> Vec<(Path, Prop)> {
    let index = Index::of(model);
    let mut props = Vec::new();
    for (at, item) in &index.items {
        let named = Prop::Named(at.to_string());
        match item {
            // A claim of a function made of a generic one is the generic
            // one's claim, read at other types: one proposition, its own.
            Item::Claim
                if at.names.len() >= 2
                    && crate::generic::is_instance(&at.names[at.names.len() - 2]) => {}
            Item::Claim | Item::Test => props.push((at.clone(), named)),
            Item::Rule(rule) => {
                let written = rule.premises.iter().enumerate();
                let written = written.map(|(i, p)| (i.to_string(), p));
                for (place, term) in written.chain([("then".to_string(), &rule.conclusion)]) {
                    match term {
                        Term::Holds(_) => {
                            props.push((at.clone(), Prop::Named(format!("{at}::{place}"))))
                        }
                        Term::Prop(p) if p.well_formed() => props.push((at.clone(), p.clone())),
                        Term::At(_) | Term::Prop(_) => {}
                    }
                }
                props.push((at.clone(), named));
            }
            Item::Require(require) => {
                props.push((at.clone(), named.clone()));
                if let Source::Ensure(ensure) = &require.from {
                    if let Some(Item::Ensure(_)) = index.items.get(ensure) {
                        let pre = vec![Prop::Named(ensure.to_string())];
                        props.push((at.clone(), implies(pre, at, named)));
                    }
                }
            }
            Item::Ensure(ensure) => {
                props.push((at.clone(), named.clone()));
                for list in &ensure.from {
                    let pre: Option<Vec<Prop>> = list.iter().map(|p| index.prop_at(p)).collect();
                    if let Some(pre) = pre.filter(|pre| !pre.is_empty()) {
                        props.push((at.clone(), implies(pre, at, named.clone())));
                    }
                }
            }
            Item::Part | Item::Record | Item::Enum | Item::Function => {}
        }
    }
    for tie in &model.ties {
        if let Some(Item::Part | Item::Record | Item::Enum | Item::Function | Item::Test) =
            index.items.get(&tie.item)
        {
            props.push((tie.item.clone(), tie.prop()));
        }
    }
    let mut given = BTreeSet::new();
    props.retain(|prop| given.insert(prop.clone()));
    props
}

/// Judgement that knows the rules of a model, each by its path: its
/// premises give its conclusion, as `props` gives them. A rule a term of
/// which names nothing is not known, nor one named through itself:
/// `check` finds both.
pub fn judgement(model: &Model) -> Judgement {
    Index::of(model).judgement
}

/// The propositions nothing in the model concludes: only someone taking them
/// holds them. A rule concludes its conclusion, a require from an
/// ensure is concluded by it, and an ensure by its lists. A rule with a
/// proof is a leaf all the same: when the proof shows it, the checker
/// takes it (`machine:mitra-check`), as Lean or Verus could, a firm
/// taking but a taking. A tie is always a leaf. Read from any model,
/// they are all that holds the rest only in one `check` accepts.
pub fn leaves(model: &Model) -> Vec<(Path, Prop)> {
    let index = Index::of(model);
    let props = props(model);
    let mut concluded = BTreeSet::new();
    for (_, prop) in &props {
        if let Some(posts) = index.judgement.posts(prop) {
            concluded.extend(posts.iter().cloned());
        }
    }
    props
        .into_iter()
        .filter(|(_, p)| !concluded.contains(p))
        .collect()
}

/// The link of the piece at `at` from the pieces `from`, as judgement
/// reads it: `{from} at {at}`, as `props` gives it.
pub(crate) fn link(index: &Index, at: &Path, from: &[Path]) -> Option<Prop> {
    let pre: Option<Vec<Prop>> = from.iter().map(|p| index.prop_at(p)).collect();
    let pre = pre.filter(|pre| !pre.is_empty())?;
    Some(implies(pre, at, Prop::Named(at.to_string())))
}

/// `{pre} at {post}`.
fn implies(pre: Vec<Prop>, at: &Path, post: Prop) -> Prop {
    Prop::Implies {
        pre,
        subject: at.to_string(),
        post: vec![post],
    }
}

/// What a path names.
#[derive(Clone, Copy)]
pub(crate) enum Item<'m> {
    Part,
    Record,
    Enum,
    Function,
    /// A test of an `evals` block: a function, and the proposition
    /// that it gives true on each of its rows.
    Test,
    Claim,
    Rule(&'m Rule),
    Require(&'m Require),
    Ensure(&'m Ensure),
}

/// Every path of a model, and each record by name with its part, each
/// function by its path, and each contract by name: the first, where a
/// name is declared twice (`check` says so). And judgement, knowing
/// every rule it can, by path: not those named through themselves
/// (`cyclic`), nor those a term of which names nothing.
pub(crate) struct Index<'m> {
    pub(crate) items: BTreeMap<Path, Item<'m>>,
    pub(crate) records: BTreeMap<&'m str, &'m Record>,
    pub(crate) record_parts: BTreeMap<&'m str, &'m str>,
    pub(crate) enums: BTreeMap<&'m str, &'m Enum>,
    pub(crate) enum_parts: BTreeMap<&'m str, &'m str>,
    pub(crate) functions: BTreeMap<String, &'m Function>,
    pub(crate) contracts: BTreeMap<&'m str, &'m Contract>,
    pub(crate) judgement: Judgement,
    /// What each rule judgement knows says, by path.
    pub(crate) definitions: BTreeMap<String, Definition>,
    pub(crate) cyclic: BTreeSet<String>,
    /// The rules judgement does not know.
    unknown: BTreeSet<String>,
    /// What a call by a name alone names, for messages.
    pub(crate) calling: crate::parse::Calling,
}

impl<'m> Index<'m> {
    /// The path a text names, `agree::Settings::f::c`: its part whole,
    /// the longest of its first names that is a part, then the rest.
    pub(crate) fn path_of(&self, text: &str) -> Path {
        let names: Vec<&str> = text.split("::").collect();
        for k in (1..=names.len()).rev() {
            let part = names[..k].join("::");
            if matches!(self.items.get(&Path::to(&[&part])), Some(Item::Part)) {
                let mut whole = vec![part];
                whole.extend(names[k..].iter().map(|n| n.to_string()));
                return Path { names: whole };
            }
        }
        Path::to(&names)
    }

    pub(crate) fn of(model: &'m Model) -> Index<'m> {
        let mut index = Index {
            items: BTreeMap::new(),
            records: BTreeMap::new(),
            record_parts: BTreeMap::new(),
            enums: BTreeMap::new(),
            enum_parts: BTreeMap::new(),
            functions: BTreeMap::new(),
            contracts: BTreeMap::new(),
            judgement: Judgement::default(),
            definitions: BTreeMap::new(),
            cyclic: BTreeSet::new(),
            unknown: BTreeSet::new(),
            calling: crate::parse::Calling::of(model),
        };
        for c in &model.contracts {
            index.contracts.entry(&c.name).or_insert(c);
        }
        for part in &model.parts {
            let at = Path::to(&[&part.name]);
            index.add(&at, Item::Part);
            for r in &part.records {
                index.records.entry(&r.name).or_insert(r);
                index.record_parts.entry(&r.name).or_insert(&part.name);
                index.add_said(&at.then(own(&r.name)), Item::Record, &r.claims, &r.rules);
            }
            for e in &part.enums {
                index.enums.entry(&e.name).or_insert(e);
                index.enum_parts.entry(&e.name).or_insert(&part.name);
                index.add(&at.then(own(&e.name)), Item::Enum);
            }
            for f in &part.functions {
                index
                    .functions
                    .entry(at.then(&f.name).to_string())
                    .or_insert(f);
                let item = match part.tests.contains(&f.name) {
                    true => Item::Test,
                    false => Item::Function,
                };
                index.add_said(&at.then(&f.name), item, &f.claims, &f.rules);
            }
            for i in &part.implements {
                let (Some(c), Some(first)) = (
                    index.contracts.get(i.contract.as_str()),
                    i.functions.first(),
                ) else {
                    continue;
                };
                for law in &c.claims {
                    index.add(
                        &at.then(first).then(&i.contract).then(&law.name),
                        Item::Claim,
                    );
                }
            }
            for q in &part.requires {
                index.add(&at.then(&q.name), Item::Require(q));
            }
            for e in &part.ensures {
                index.add(&at.then(&e.name), Item::Ensure(e));
            }
            for c in &part.claims {
                index.add(&at.then(&c.name), Item::Claim);
            }
        }
        // Every rule as far as its terms name propositions, and the rules
        // all of whose terms do.
        let (mut all, mut whole) = (BTreeMap::new(), BTreeMap::new());
        for (at, item) in &index.items {
            if let Item::Rule(rule) = item {
                let (definition, named) = index.definition(at, rule);
                if named {
                    whole.insert(at.to_string(), definition.clone());
                } else {
                    index.unknown.insert(at.to_string());
                }
                all.insert(at.to_string(), definition);
            }
        }
        // A rule is named through itself whatever else is wrong with it.
        index.cyclic = Judgement::with(all).err().unwrap_or_default();
        whole.retain(|name, _| !index.cyclic.contains(name));
        index.unknown.extend(index.cyclic.iter().cloned());
        // Without those, none left is named through itself.
        index.definitions = whole.clone();
        index.judgement = Judgement::with(whole).unwrap_or_default();
        index
    }
    /// `at` names `item`, unless it names something already.
    fn add(&mut self, at: &Path, item: Item<'m>) {
        self.items.entry(at.clone()).or_insert(item);
    }
    /// A record or function, and what it says.
    fn add_said(&mut self, at: &Path, item: Item<'m>, claims: &[Claim], rules: &'m [Rule]) {
        self.add(at, item);
        for c in claims {
            self.add(&at.then(&c.name), Item::Claim);
        }
        for r in rules {
            self.add(&at.then(&r.name), Item::Rule(r));
        }
    }
    /// The proposition at `at`, named by its path: a claim, a rule, a
    /// require or an ensure. `None` for anything else.
    pub(crate) fn prop_at(&self, at: &Path) -> Option<Prop> {
        match self.items.get(at)? {
            Item::Claim | Item::Test | Item::Rule(_) | Item::Require(_) | Item::Ensure(_) => {
                Some(Prop::Named(at.to_string()))
            }
            Item::Part | Item::Record | Item::Enum | Item::Function => None,
        }
    }
    /// `term`, at `place` in the rule at `rule`, as judgement reads it: `None`
    /// when it names no proposition.
    fn prop(&self, rule: &Path, place: &str, term: &Term) -> Option<Prop> {
        match term {
            Term::At(at) => self.prop_at(at),
            Term::Holds(_) => Some(Prop::Named(format!("{rule}::{place}"))),
            Term::Prop(p) => Some(p.clone()).filter(Prop::well_formed),
        }
    }
    /// What the rule at `at` says, as judgement reads it, but for the
    /// terms that name no proposition; and whether every term names one.
    fn definition(&self, at: &Path, rule: &Rule) -> (Definition, bool) {
        let pre = rule.premises.iter().enumerate();
        let pre: Vec<_> = pre.map(|(i, p)| self.prop(at, &i.to_string(), p)).collect();
        let post = self.prop(at, "then", &rule.conclusion);
        let named = post.is_some() && pre.iter().all(Option::is_some);
        let pre = pre.into_iter().flatten().collect();
        (
            Definition {
                pre,
                post: post.into_iter().collect(),
            },
            named,
        )
    }
    /// Whether the proof of the rule at `at` shows it. It reads the
    /// rule's premises, each by its path or, written in place, by its
    /// place: nothing else has a type. It must check to an opinion of
    /// the conclusion. And since an opinion can be against its
    /// proposition (modus tollens) or come from a conflict (reductio), it
    /// is run once, on all it reads taken true: it must give the
    /// conclusion true. `None` when there is no proof, or when a term
    /// names no proposition, or the proof applies a rule of the model
    /// judgement does not know: a problem found where it is.
    pub(crate) fn shows(&self, at: &Path, rule: &Rule) -> Option<bool> {
        if let (None, Some(_)) = (&rule.proof, rule.short) {
            return Some(self.fills(at, rule)?.len() == 1);
        }
        let proof = rule.proof.as_ref()?;
        let conclusion = self.prop(at, "then", &rule.conclusion)?;
        let mut reads = BTreeMap::new();
        for (i, p) in rule.premises.iter().enumerate() {
            let name = match p {
                Term::At(path) => path.to_string(),
                Term::Holds(_) | Term::Prop(_) => i.to_string(),
            };
            reads.insert(name, self.prop(at, &i.to_string(), p)?);
        }
        let unknown = |t: &Prop| matches!(t, Prop::Named(n) if self.unknown.contains(n));
        if applied(proof).into_iter().any(unknown) {
            return None;
        }
        let types = reads.iter().map(|(name, prop)| {
            let opinion = judgement::Type::Opinion(prop.clone());
            (name.clone(), opinion)
        });
        let gives = typed(&self.judgement, &types.collect(), proof);
        if gives != Some(judgement::Type::Opinion(conclusion)) {
            return Some(false);
        }
        let mut values = BTreeMap::new();
        for (name, prop) in reads {
            let taking = Taking {
                prop: prop.clone(),
                value: true,
                count: 1,
                by: name.clone(),
            };
            let opinion = Opinion::taken(prop, vec![taking])?;
            values.insert(name, judgement::Value::Opinion(opinion));
        }
        let given = eval(&self.judgement, &values, proof);
        Some(matches!(given, Ok(judgement::Value::Opinion(o)) if o.state() == State::True))
    }
}

type J = Expression<judgement::Op>;

impl Index<'_> {
    /// The proofs the short form of the rule at `at` may stand for that
    /// show it, each once: its step, about a premise, the conclusion, or a
    /// point either writes, its arguments the premises, each read as it
    /// is or as its negation (`!p`), in every place it fits. A tollens
    /// argues against what it blames, and a reductio against what it is
    /// of, so each is read negated: `!reductio[!c](…)` for the
    /// conclusion `c`, from a premise, a ponens of premises, or two of
    /// those joined, that conflict where `!c` is taken. `None` when there is no short
    /// form, or a term names no proposition.
    pub(crate) fn fills(&self, at: &Path, rule: &Rule) -> Option<Vec<J>> {
        use judgement::Op as O;
        let step = rule.short?;
        let conclusion = self.prop(at, "then", &rule.conclusion)?;
        // Each premise as it is and negated, by the name `shows` reads.
        let mut atoms: Vec<(J, Prop)> = Vec::new();
        for (i, p) in rule.premises.iter().enumerate() {
            let name = match p {
                Term::At(path) => path.to_string(),
                Term::Holds(_) | Term::Prop(_) => i.to_string(),
            };
            let prop = self.prop(at, &i.to_string(), p)?;
            atoms.push((Expression::Name(name.clone()), prop.clone()));
            atoms.push((one(O::Not, vec![Expression::Name(name)]), prop.not()));
        }
        let mut found: Vec<J> = Vec::new();
        match step {
            Step::Ponens => {
                for (_, t) in &atoms {
                    let (Some(premises), Some(posts)) =
                        (self.judgement.premises(t), self.judgement.posts(t))
                    else {
                        continue;
                    };
                    for post in 0..posts.len() {
                        let op = O::Ponens { t: t.clone(), post };
                        found.extend(fill(&op, &premises, &atoms));
                    }
                }
            }
            Step::Tollens => {
                for (_, t) in &atoms {
                    let (Some(premises), Some(posts)) =
                        (self.judgement.premises(t), self.judgement.posts(t))
                    else {
                        continue;
                    };
                    for (post, q) in posts.iter().enumerate() {
                        for blame in 0..premises.len() {
                            if premises[blame].not() != conclusion {
                                continue;
                            }
                            let mut takes = premises.clone();
                            takes.remove(blame);
                            let takes = [vec![q.clone()], takes].concat();
                            let op = O::Tollens {
                                t: t.clone(),
                                post,
                                blame,
                            };
                            let steps = fill(&op, &takes, &atoms);
                            found.extend(steps.into_iter().map(|e| one(O::Not, vec![e])));
                        }
                    }
                }
            }
            Step::Cases => {
                // No more points than premises: each case is one.
                if let Some(bodies) = conclusion.case_bodies(rule.premises.len()) {
                    let op = O::Cases {
                        q: conclusion.clone(),
                    };
                    found.extend(fill(&op, &bodies, &atoms));
                }
            }
            Step::Instance => {
                for (e, q) in atoms.iter().filter(|(_, q)| quantified(q)) {
                    for point in conclusion.points_in() {
                        let at = one(O::Point(point), vec![]);
                        found.push(one(O::Instance { q: q.clone() }, vec![e.clone(), at]));
                    }
                }
            }
            Step::Witness => {
                if quantified(&conclusion) {
                    for (e, p) in &atoms {
                        for point in p.points_in() {
                            let at = one(O::Point(point), vec![]);
                            let op = O::Witness {
                                q: conclusion.clone(),
                            };
                            found.push(one(op, vec![e.clone(), at]));
                        }
                    }
                }
            }
            Step::Intro => {
                let (Prop::All { name, .. } | Prop::Any { name, .. }) = &conclusion else {
                    return Some(vec![]);
                };
                // The body: a premise, or one's instance at the point.
                let x = Expression::Name(name.clone());
                let mut bodies: Vec<J> = atoms.iter().map(|(e, _)| e.clone()).collect();
                for (e, q) in atoms.iter().filter(|(_, q)| quantified(q)) {
                    bodies.push(one(
                        O::Instance { q: q.clone() },
                        vec![e.clone(), x.clone()],
                    ));
                }
                for body in bodies {
                    let arg = Arg {
                        binds: vec![name.clone()],
                        body,
                    };
                    found.push(Expression::Apply(
                        O::Intro {
                            q: conclusion.clone(),
                        },
                        vec![arg],
                    ));
                }
            }
            Step::Reductio => {
                // What it reads: a premise, a ponens of premises, or two
                // of those about one proposition, joined.
                let mut read: Vec<(J, Prop)> = atoms.clone();
                for (_, t) in &atoms {
                    let (Some(premises), Some(posts)) =
                        (self.judgement.premises(t), self.judgement.posts(t))
                    else {
                        continue;
                    };
                    for (post, gives) in posts.iter().enumerate() {
                        let op = O::Ponens { t: t.clone(), post };
                        let steps = fill(&op, &premises, &atoms);
                        read.extend(steps.into_iter().map(|e| (e, gives.clone())));
                    }
                }
                let n = read.len();
                for i in 0..n {
                    for j in i + 1..n {
                        if read[i].1 == read[j].1 {
                            let joined = one(O::Join, vec![read[i].0.clone(), read[j].0.clone()]);
                            read.push((joined, read[i].1.clone()));
                        }
                    }
                }
                for (e, _) in &read {
                    let against = one(
                        O::Reductio {
                            of: conclusion.not(),
                        },
                        vec![e.clone()],
                    );
                    found.push(one(O::Not, vec![against]));
                }
            }
        }
        let mut shown: Vec<J> = Vec::new();
        for proof in found {
            if shown.contains(&proof) {
                continue;
            }
            let mut tried = rule.clone();
            (tried.proof, tried.short) = (Some(proof.clone()), None);
            if self.shows(at, &tried) == Some(true) {
                shown.push(proof);
            }
        }
        Some(shown)
    }
}

/// `op` on `args`, none binding.
fn one(op: judgement::Op, args: Vec<J>) -> J {
    let args = args.into_iter().map(|body| Arg {
        binds: vec![],
        body,
    });
    Expression::Apply(op, args.collect())
}

/// An all or an any.
fn quantified(p: &Prop) -> bool {
    matches!(p, Prop::All { .. } | Prop::Any { .. })
}

/// `op` on arguments of `takes`, in order, each an opinion of its
/// proposition among `atoms`: the first that fits each, then for each
/// place one other that fits there, so that two ways to fill it are
/// seen without trying every mix. None when a place has none.
fn fill(op: &judgement::Op, takes: &[Prop], atoms: &[(J, Prop)]) -> Vec<J> {
    let fits: Vec<Vec<&J>> = takes
        .iter()
        .map(|p| {
            atoms
                .iter()
                .filter(|(_, q)| q == p)
                .map(|(e, _)| e)
                .collect()
        })
        .collect();
    if fits.iter().any(Vec::is_empty) {
        return vec![];
    }
    let first: Vec<J> = fits.iter().map(|f| f[0].clone()).collect();
    let mut all = vec![one(op.clone(), first.clone())];
    for (i, f) in fits.iter().enumerate() {
        for other in f.iter().skip(1) {
            let mut args = first.clone();
            args[i] = (*other).clone();
            all.push(one(op.clone(), args));
        }
    }
    all
}

/// The rules a proof applies, by modus ponens or tollens.
fn applied(proof: &Expression<judgement::Op>) -> Vec<&Prop> {
    let (mut applied, mut todo) = (Vec::new(), vec![proof]);
    while let Some(e) = todo.pop() {
        if let Expression::Apply(op, args) = e {
            if let judgement::Op::Ponens { t, .. } | judgement::Op::Tollens { t, .. } = op {
                applied.push(t);
            }
            todo.extend(args.iter().map(|arg| &arg.body));
        }
    }
    applied
}

/// The model's functions as simulation calls them, each by its path:
/// what it takes and gives, its body, and its facts as rows. The
/// names of the functions `Calls::with` refuses, when it does: `check`
/// says why.
pub fn calls(model: &Model) -> Result<Calls, BTreeSet<String>> {
    let mut callees = BTreeMap::new();
    for part in &model.parts {
        for f in &part.functions {
            // A row in a world is what it gave there only.
            let rows = f
                .facts
                .iter()
                .filter(|e| e.given.0.is_empty())
                .filter_map(|e| Some((e.takes.clone(), e.gives.clone()?)));
            let path = Path::to(&[&part.name, &f.name]);
            // With no body, its claims promise what it gives.
            let promises = f.body.is_none().then(|| simulation::Promises {
                gives: f.gives.0.clone(),
                claims: f
                    .claims
                    .iter()
                    .map(|c| (path.then(&c.name).to_string(), c.holds.clone()))
                    .collect(),
            });
            let callee = Callee {
                promises,
                takes: f.takes.clone(),
                gives: f.gives.1.clone(),
                body: f.body.clone(),
                rows: rows.collect(),
                ranges: simulation::Ranged {
                    named: f.gives.0.clone(),
                    ..f.ranges.clone()
                },
            };
            let path = Path::to(&[&part.name, &f.name]).to_string();
            callees.entry(path).or_insert(callee);
        }
    }
    Calls::with(callees).map(|c| c.arithmetic(model.arithmetic))
}

/// The model's functions as a set's condition reads them (finding 12b):
/// by their bodies, as simulation calls them. None when `calls` refuses
/// them: `check` says why.
pub fn definitions(model: &Model, budget: simulation::Budget) -> judgement::Definitions {
    judgement::Definitions(
        calls(model)
            .ok()
            .map(|c| std::sync::Arc::new(c.budget(budget))),
    )
}

/// The definitions the sets of the model's rules carry: the first set
/// that carries some, else the model's `definitions` by the default
/// budget. A proposition read later (a store's) reads its sets by the
/// same ones as the model's.
pub fn defs_of(model: &Model) -> judgement::Definitions {
    let mut found = None;
    for part in &model.parts {
        for f in &part.functions {
            for r in &f.rules {
                for t in r.premises.iter().chain([&r.conclusion]) {
                    if let (Term::Prop(p), None) = (t, &found) {
                        found = p.defs();
                    }
                }
            }
        }
    }
    found.unwrap_or_else(|| definitions(model, simulation::Budget::default()))
}

/// Each function a world of a row names by its name alone, `light`,
/// by its whole path, `sun::light`, when one function of the model has
/// that name (finding 16): check says the rest.
/// Each environment an `evals` block plays, by its whole path: `stub
/// Llm;` in `Assistant` is `Assistant::Llm` when that part is nested
/// there, the nearest enclosing part first.
pub fn settle_played(model: &mut Model) {
    let names: BTreeSet<String> = model.parts.iter().map(|p| p.name.clone()).collect();
    for part in &mut model.parts {
        let segments: Vec<&str> = part.name.split("::").collect();
        for (_, env, _) in &mut part.worlds {
            if names.contains(env.as_str()) {
                continue;
            }
            let found = (1..=segments.len())
                .rev()
                .map(|k| format!("{}::{env}", segments[..k].join("::")))
                .find(|whole| names.contains(whole));
            if let Some(whole) = found {
                *env = whole;
            }
        }
    }
}

/// `from (block)`: each test of the `evals` block, in a list of its own
/// (the user's `ensure … from {factory_ends}`), whichever file of the
/// part declares the block.
pub fn settle_blocks(model: &mut Model) {
    for part in &mut model.parts {
        for ensure in &mut part.ensures {
            for list in &mut ensure.from {
                let mut out = vec![];
                for p in list.drain(..) {
                    let block = match p.names.split_last() {
                        Some((b, of)) if of.is_empty() || of.join("::") == part.name => Some(b),
                        _ => None,
                    };
                    let mut tests = part.evals.iter().filter(|e| Some(&e.name) == block).flat_map(|e| &e.tests).peekable();
                    match tests.peek() {
                        Some(_) => out.extend(tests.map(|t| Path::to(&[&part.name, t]))),
                        None => out.push(p),
                    }
                }
                *list = out;
            }
        }
    }
}

pub fn settle_worlds(model: &mut Model) {
    let mut paths: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for part in &model.parts {
        for f in &part.functions {
            paths
                .entry(f.name.clone())
                .or_default()
                .push(format!("{}::{}", part.name, f.name));
        }
    }
    // Each function of the model, by its whole path: what it takes and gives.
    type Signature = (Vec<(String, Type)>, (String, Type));
    let functions: BTreeMap<String, Signature> = model
        .parts
        .iter()
        .flat_map(|p| {
            p.functions.iter().map(move |f| {
                (
                    format!("{}::{}", p.name, f.name),
                    (f.takes.clone(), f.gives.clone()),
                )
            })
        })
        .collect();
    // Each row `given g(args) -> v`: `g` by its whole path, and its
    // arguments and value read by the types `g` takes and gives, as an
    // input of `g` would be (`Ok(..)` of its `Result`, a bare variant).
    let settle = |given: &mut Given| {
        for (g, args, v) in &mut given.0 {
            if let Some([one]) = paths.get(g.as_str()).map(Vec::as_slice) {
                *g = one.clone();
            }
            let Some((takes, out)) = functions.get(g.as_str()) else {
                continue;
            };
            if takes.len() == args.len() {
                for (a, (_, t)) in args.iter_mut().zip(takes) {
                    if let Some(a) = a {
                        *a = crate::parse::settle_value(a.clone(), t);
                    }
                }
            }
            *v = crate::parse::settle_value(v.clone(), &out.1);
        }
    };
    // Each call `then` lists, so too: by its whole path, its arguments
    // read by what it takes.
    let settle_calls = |effects: &mut Effects| {
        for (g, args) in &mut effects.0 {
            if let Some([one]) = paths.get(g.as_str()).map(Vec::as_slice) {
                *g = one.clone();
            }
            if let Some((takes, _)) = functions
                .get(g.as_str())
                .filter(|(t, _)| t.len() == args.len())
            {
                for (a, (_, t)) in args.iter_mut().zip(takes) {
                    if let Some(a) = a {
                        *a = crate::parse::settle_value(a.clone(), t);
                    }
                }
            }
        }
        for r in &mut effects.1 {
            let RowRoute { route, values } = r;
            for p in std::iter::once(&mut route.call).chain(route.after.iter_mut()) {
                if let Some([one]) = paths.get(p.f.as_str()).map(Vec::as_slice) {
                    p.f = one.clone();
                }
                let Some((takes, out)) = functions.get(p.f.as_str()) else { continue };
                let places = takes.iter().map(|(_, t)| t.clone()).chain(std::iter::once(out.1.clone()));
                let pats = p.args.iter().map(Some).chain(std::iter::once(p.gives.as_ref()));
                for (pat, t) in pats.zip(places) {
                    if let Some(simulation::Pat::Is(k)) = pat {
                        if let Some(v) = values.get_mut(*k) {
                            *v = crate::parse::settle_value(v.clone(), &t);
                        }
                    }
                }
            }
        }
    };
    for part in &mut model.parts {
        for f in &mut part.functions {
            for e in &mut f.facts {
                settle(&mut e.given);
                settle_calls(&mut e.effects);
            }
        }
    }
}

/// Each set of each rule of the model, and of its proof, read by the
/// model's `definitions` within `budget`: once the whole model is read,
/// and again when the settings give another budget.
pub fn define_sets(model: &mut Model, budget: simulation::Budget) {
    let defs = definitions(model, budget);
    for part in &mut model.parts {
        for f in &mut part.functions {
            for r in &mut f.rules {
                for t in r.premises.iter_mut().chain([&mut r.conclusion]) {
                    if let Term::Prop(p) = t {
                        p.define(&defs);
                    }
                }
                if let Some(proof) = &mut r.proof {
                    judgement::define_proof(proof, &defs);
                }
            }
        }
    }
}

/// For each claim shown `by induction`, by its path: the model's
/// functions where its own has no body and promises that claim only,
/// read on its parts (trees, the user's go 12:33).
pub fn hypotheses(model: &Model) -> Vec<(String, Calls)> {
    let mut out = Vec::new();
    for part in &model.parts {
        for f in &part.functions {
            let path = Path::to(&[&part.name, &f.name]);
            for c in f.claims.iter().filter(|c| c.induction.is_some()) {
                let mut hypothesis = model.clone();
                let g = hypothesis
                    .parts
                    .iter_mut()
                    .find(|p| p.name == part.name)
                    .and_then(|p| p.functions.iter_mut().find(|g| g.name == f.name))
                    .expect("there");
                g.body = None;
                g.claims = vec![c.clone()];
                g.facts = vec![];
                if let Ok(calls) = calls(&hypothesis) {
                    out.push((path.then(&c.name).to_string(), calls));
                }
            }
        }
    }
    out
}

/// The name, in its part, of the function `invariants` adds for the claim
/// `c` of `f`.
pub fn carrier(f: &str, c: &str) -> String {
    format!("__{f}__{c}")
}

/// For each claim `by invariant` (`Function::Claim`'s path), the library
/// with one more function in the part, `carrier(f, c)`: what `f` takes,
/// and the turns `n` under `by invariant n`, giving what `f` gives, with
/// no body, promising only the claim. It stands for any value the loop
/// carries that keeps the claim: a turn from there must keep it.
pub fn invariants(model: &Model) -> Vec<(String, Calls)> {
    let mut out = Vec::new();
    for (i, part) in model.parts.iter().enumerate() {
        for f in &part.functions {
            for c in &f.claims {
                let Some(invariant) = &c.invariant else {
                    continue;
                };
                let mut takes = f.takes.clone();
                takes.extend(invariant.turns.iter().map(|n| (n.clone(), Type::Int)));
                let carrier = Function {
                    params: vec![],
                    contracts: vec![],
                    fn_inputs: vec![],
                    name: carrier(&f.name, &c.name),
                    takes,
                    gives: f.gives.clone(),
                    body: None,
                    claims: vec![Claim {
                        name: c.name.clone(),
                        holds: c.kept().clone(),
                        induction: None,
                        invariant: None,
                    }],
                    rules: vec![],
                    facts: vec![],
                    ranges: f.ranges.clone(),
                    steps: None,
                };
                let mut hypothesis = model.clone();
                hypothesis.parts[i].functions.push(carrier);
                if let Ok(calls) = calls(&hypothesis) {
                    let at = Path::to(&[&part.name, &f.name, &c.name]);
                    out.push((at.to_string(), calls));
                }
            }
        }
    }
    out
}

/// The model's functions by what they take and give only, each by its
/// path: enough to type a call, whatever their bodies.
pub(crate) fn signatures(model: &Model) -> Calls {
    let mut callees = BTreeMap::new();
    for part in &model.parts {
        for f in &part.functions {
            let path = Path::to(&[&part.name, &f.name]).to_string();
            callees
                .entry(path)
                .or_insert_with(|| bare(&f.takes, &f.gives));
        }
    }
    // Each contract's methods, `<Standard>::gives`: what a generic
    // function calls on a value of a parameter the contract bounds.
    let bounds: BTreeSet<(&String, &String)> = model
        .parts
        .iter()
        .flat_map(|p| p.functions.iter().flat_map(|f| f.contracts.iter().map(|(p, c)| (p, c))))
        .collect();
    for (p, name) in bounds {
        let Some(c) = model.contracts.iter().find(|c| c.name == *name) else {
            continue;
        };
        // `Self::Op` of the contract is `S::Op` of the parameter.
        let at: BTreeMap<String, Type> = c
            .types
            .iter()
            .map(|x| (format!("Self::{x}"), Type::Param { name: format!("{p}::{x}"), bound: simulation::Bound::Any }))
            .collect();
        for f in c.functions.iter().filter(|f| f.takes.first().is_some_and(|(n, _)| n == "self")) {
            let takes: Vec<(String, Type)> = f.takes.iter().map(|(n, t)| (n.clone(), t.given(&at))).collect();
            let gives = (f.gives.0.clone(), f.gives.1.given(&at));
            callees
                .entry(crate::generic::method_path(p, &c.name, &f.name))
                .or_insert_with(|| bare(&takes, &gives));
        }
    }
    Calls::with(callees).unwrap_or_default()
}

/// A contract's functions, each by `Contract::f`, to type its claims.
pub(crate) fn contract_calls(contract: &Contract) -> Calls {
    let mut callees = BTreeMap::new();
    for f in &contract.functions {
        let path = format!("{}::{}", contract.name, f.name);
        callees
            .entry(path)
            .or_insert_with(|| bare(&f.takes, &f.gives));
    }
    Calls::with(callees).unwrap_or_default()
}

/// The functions of `contract` and of each contract it extends, each by
/// the contract that declares it: what a law, as written, may call.
pub(crate) fn contract_calls_written(model: &Model, contract: &Contract) -> Calls {
    let mut callees = BTreeMap::new();
    let mut todo = vec![contract];
    let mut seen = BTreeSet::new();
    while let Some(c) = todo.pop() {
        if !seen.insert(c.name.clone()) {
            continue;
        }
        for f in &c.functions {
            callees
                .entry(format!("{}::{}", c.name, f.name))
                .or_insert_with(|| bare(&f.takes, &f.gives));
        }
        todo.extend(model.contracts.iter().filter(|s| c.supers.contains(&s.name)));
    }
    Calls::with(callees).unwrap_or_default()
}

fn bare(takes: &[(String, Type)], gives: &(String, Type)) -> Callee {
    Callee {
        promises: None,
        takes: takes.to_vec(),
        gives: gives.1.clone(),
        body: None,
        rows: vec![],
        ranges: simulation::Ranged {
            named: gives.0.clone(),
            ..simulation::Ranged::default()
        },
    }
}

/// A contract's claim read of the functions that fit it: at its path,
/// over its arguments with the contract's types given, each call of a
/// function of the contract a call of the one that fits it.
#[derive(Clone, Debug, PartialEq)]
pub struct ContractClaim {
    pub at: Path,
    pub over: Vec<(String, Type)>,
    pub holds: Expression<simulation::Op>,
}

/// Each contract's claim, read of each `impl` of the contract. An
/// `impl` that does not fit (`check` says why) gives none.
pub fn contract_claims(model: &Model) -> Vec<ContractClaim> {
    let index = Index::of(model);
    let mut claims = Vec::new();
    for part in &model.parts {
        let at = Path::to(&[&part.name]);
        for i in &part.implements {
            let Some(contract) = index.contracts.get(i.contract.as_str()) else {
                continue;
            };
            let Some(first) = i.functions.first() else {
                continue;
            };
            if crate::check::misfit(&index, part, i).is_some() {
                continue;
            }
            let given: BTreeMap<String, Type> = contract
                .params
                .iter()
                .map(|(n, _)| n.clone())
                .zip(i.types.iter().cloned())
                .chain(i.assoc.iter().map(|(n, t)| (format!("Self::{n}"), t.clone())))
                .collect();
            let to: BTreeMap<String, String> = contract
                .functions
                .iter()
                .zip(&i.functions)
                .map(|(c, f)| {
                    (
                        format!("{}::{}", contract.name, c.name),
                        at.then(f).to_string(),
                    )
                })
                .collect();
            for law in &contract.claims {
                claims.push(ContractClaim {
                    at: at.then(first).then(&i.contract).then(&law.name),
                    over: law
                        .over
                        .iter()
                        .map(|(n, t)| (n.clone(), t.given(&given)))
                        .collect(),
                    holds: fitted(&law.holds, &to, &given),
                });
            }
        }
    }
    claims
}

/// `e` with each call `to` names made a call of the function it gives,
/// and each type parameter `given` names fixed, in what it makes.
fn fitted(
    e: &Expression<simulation::Op>,
    to: &BTreeMap<String, String>,
    given: &BTreeMap<String, Type>,
) -> Expression<simulation::Op> {
    use simulation::Op;
    match e {
        Expression::Name(n) => Expression::Name(n.clone()),
        Expression::Apply(op, args) => {
            let op = match op {
                Op::Call(f, site) => Op::Call(to.get(f).cloned().unwrap_or_else(|| f.clone()), *site),
                Op::Make(r) => match Type::Record(r.clone()).given(given) {
                    Type::Record(r) => Op::Make(r),
                    _ => op.clone(),
                },
                Op::Variant(e, i) => match Type::Enum(e.clone()).given(given) {
                    Type::Enum(e) => Op::Variant(e, *i),
                    _ => op.clone(),
                },
                Op::Match(e) => match Type::Enum(e.clone()).given(given) {
                    Type::Enum(e) => Op::Match(e),
                    _ => op.clone(),
                },
                Op::Seq(t) => Op::Seq(t.given(given)),
                _ => op.clone(),
            };
            let args = args.iter().map(|a| Arg {
                binds: a.binds.clone(),
                body: fitted(&a.body, to, given),
            });
            Expression::Apply(op, args.collect())
        }
    }
}
