//! Functions with type parameters, `fn first<T>(xs: [T]) -> o: Option<T>`,
//! made into functions with none once the model is read (the user's
//! topic 1, 2026-11-30): every other layer sees only those.
//!
//! - The function itself is checked once, at **stand-in** types: each
//!   parameter a small enum of its own, `op₁`, `op₂`, `op₃` for `Op`.
//!   Its body can only pass such a value on and compare it, so what holds
//!   at the stand-in holds at every type (parametricity, as QuickCheck
//!   tests `reverse` at one type). A parameter `T: Number` stands for
//!   `integer`, and the claims are read at `rational` too.
//! - Each call made at other types, `size(t)` with `t: Tree<integer>`,
//!   calls a function of its own, `size<integer>`, the same body at
//!   those types; so does each example row written at them, and such a
//!   function keeps the claims, which each row is read against.

use crate::expression::{Arg, Expression};
use crate::model::{Claim, Example, Function, Law, Model, Signature};
use crate::simulation::{Bound, Enum, Op, Record, Type, Value};
use std::collections::{BTreeMap, BTreeSet};

/// How many values a stand-in type has.
pub const STAND_INS: usize = 3;

const SUBSCRIPTS: [char; 9] = ['₁', '₂', '₃', '₄', '₅', '₆', '₇', '₈', '₉'];

/// The stand-in type of the parameter `name`: an enum of its own, of
/// `STAND_INS` values that hold nothing, `op₁`, `op₂`, `op₃` for `Op`.
pub fn stand_in(name: &str) -> Type {
    // `S::Op`'s are `op₁`, ….
    let lower = name.rsplit("::").next().unwrap_or(name).to_lowercase();
    Type::Enum(Enum {
        name: name.to_string(),
        args: vec![],
        variants: SUBSCRIPTS[..STAND_INS]
            .iter()
            .map(|s| (format!("{lower}{s}"), vec![]))
            .collect(),
        fields: Default::default(),
    })
}

/// `e` is the stand-in type of a parameter.
pub fn is_stand_in(e: &Enum) -> bool {
    Type::Enum(e.clone()) == stand_in(&e.name)
}

/// The types a function's parameters stand for when it is checked:
/// with each associated type of a parameter a contract bounds.
fn stand_ins(f: &Function, tables: &Tables) -> BTreeMap<String, Type> {
    let mut stand: BTreeMap<String, Type> = f
        .params
        .iter()
        .map(|(n, b)| {
            let t = match b {
                Bound::Number => Type::Int,
                Bound::Any => stand_in(n),
            };
            (n.clone(), t)
        })
        .collect();
    for (p, c) in &f.contracts {
        for x in tables.types.get(c).into_iter().flatten() {
            let n = format!("{p}::{x}");
            stand.insert(n.clone(), stand_in(&n));
        }
    }
    stand
}

/// What the model says of its contracts: each part's associated types
/// by part and contract, each contract's own, and its functions.
#[derive(Clone, Debug, Default, PartialEq)]
struct Tables {
    assoc: BTreeMap<(String, String), Vec<(String, Type)>>,
    types: BTreeMap<String, Vec<String>>,
    functions: BTreeMap<String, Vec<Signature>>,
    laws: BTreeMap<String, Vec<Law>>,
    /// The contract declaring each function of each contract.
    declaring: BTreeMap<(String, String), String>,
}

impl Tables {
    fn of(model: &Model) -> Tables {
        Tables {
            assoc: model
                .parts
                .iter()
                .flat_map(|p| p.implements.iter().map(move |i| ((p.name.clone(), i.contract.clone()), i.assoc.clone())))
                .collect(),
            types: model.contracts.iter().map(|c| (c.name.clone(), c.types.clone())).collect(),
            functions: model.contracts.iter().map(|c| (c.name.clone(), c.functions.clone())).collect(),
            laws: model.contracts.iter().map(|c| (c.name.clone(), c.claims.clone())).collect(),
            declaring: model
                .contracts
                .iter()
                .flat_map(|c| {
                    c.functions.iter().map(move |f| {
                        ((c.name.clone(), f.name.clone()), crate::model::declaring(&model.contracts, &c.name, &f.name))
                    })
                })
                .collect(),
        }
    }
}

/// The name of the function `name` made at `types`: `size<integer>`. A
/// path in a type is written with `.`, so the name stays one name.
pub fn instance_name(name: &str, types: &[Type]) -> String {
    let shown: Vec<String> = types
        .iter()
        .map(|t| crate::print::type_(&marked(t)).replace("::", "."))
        .collect();
    format!("{name}<{}>", shown.join(", "))
}

/// `t`, each stand-in in it named with a `'`, `Op'`: a function made at
/// a parameter's stand-in is not the one made at a model's type of the
/// parameter's name (finding 46 E28).
fn marked(t: &Type) -> Type {
    match t {
        Type::Enum(e) if e.stands_in() => Type::Enum(Enum { name: format!("{}'", e.name), ..e.clone() }),
        Type::Enum(e) => Type::Enum(Enum { args: e.args.iter().map(marked).collect(), ..e.clone() }),
        Type::Record(r) => Type::Record(crate::simulation::Record {
            name: r.name.clone(),
            args: r.args.iter().map(marked).collect(),
            fields: r.fields.iter().map(|(n, t)| (n.clone(), marked(t))).collect(),
        }),
        Type::Seq(t) => Type::Seq(Box::new(marked(t))),
        Type::Encoded(t) => Type::Encoded(Box::new(marked(t))),
        Type::Fn(ts, g) => Type::Fn(ts.iter().map(marked).collect(), Box::new(marked(g))),
        other => other.clone(),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Generic {
    part: usize,
    part_name: String,
    function: Function,
    stand: BTreeMap<String, Type>,
}

impl Generic {
    fn types(&self, given: &BTreeMap<String, Type>) -> Vec<Type> {
        self.function
            .params
            .iter()
            .map(|(n, _)| given.get(n).cloned().unwrap_or_else(|| self.stand[n].clone()))
            .collect()
    }
    /// Its parameters at `types`, with the associated types each part
    /// `impl` names, or the stand-in's own.
    fn given(&self, types: &[Type], tables: &Tables) -> BTreeMap<String, Type> {
        let mut given: BTreeMap<String, Type> = self
            .function
            .params
            .iter()
            .map(|(n, _)| n.clone())
            .zip(types.iter().cloned())
            .collect();
        for (p, c) in &self.function.contracts {
            match given.get(p).cloned() {
                // The stand-in of a parameter `q` of a caller: `q`'s own.
                Some(Type::Enum(e)) if is_stand_in(&e) => {
                    for x in tables.types.get(c).into_iter().flatten() {
                        given.insert(format!("{p}::{x}"), stand_in(&format!("{}::{x}", e.name)));
                    }
                }
                Some(Type::Record(crate::simulation::Record { name, .. }))
                | Some(Type::Enum(Enum { name, .. })) => {
                    for (x, t) in tables.assoc.get(&(name, c.clone())).into_iter().flatten() {
                        given.insert(format!("{p}::{x}"), t.clone());
                    }
                }
                _ => {}
            }
        }
        given
    }
    fn stand_types(&self) -> Vec<Type> {
        self.types(&self.stand)
    }
}

/// Every function with type parameters made into functions with none.
pub fn instances(model: &mut Model) {
    let tables = Tables::of(model);
    let mut generics: BTreeMap<String, Generic> = BTreeMap::new();
    for (k, part) in model.parts.iter().enumerate() {
        for f in &part.functions {
            if !f.params.is_empty() {
                generics.insert(
                    format!("{}::{}", part.name, f.name),
                    Generic {
                        part: k,
                        part_name: part.name.clone(),
                        stand: stand_ins(f, &tables),
                        function: f.clone(),
                    },
                );
            }
        }
    }
    if generics.is_empty() {
        return;
    }
    model.generics = Generics {
        list: generics.clone(),
        tables: tables.clone(),
    };
    let mut asked: Vec<(String, Vec<Type>)> = vec![];
    let mut fitter = Fitter {
        generics: &generics,
        asked: &mut asked,
        tables: &tables,
        part: String::new(),
        stubs: BTreeMap::new(),
    };
    // The functions with none: their calls made calls of instances.
    for part in &mut model.parts {
        for f in &mut part.functions {
            if !f.params.is_empty() {
                continue;
            }
            let none = BTreeMap::new();
            f.body = f.body.as_ref().map(|b| fitter.fit(b, &none));
            for c in &mut f.claims {
                c.holds = fitter.fit(&c.holds, &none);
            }
        }
    }
    // Each row of a generic function, by the types it is written at.
    let mut rows: BTreeMap<(String, Vec<Type>), Vec<Example>> = BTreeMap::new();
    for (path, g) in &generics {
        for e in &g.function.examples {
            let mut learnt = BTreeMap::new();
            for ((_, t), v) in g.function.takes.iter().zip(&e.takes) {
                learn(t, &value_type(model, v), &mut learnt);
            }
            if let Some(v) = &e.gives {
                learn(&g.function.gives.1, &value_type(model, v), &mut learnt);
            }
            let types = g.types(&learnt);
            let given = g.given(&types, &tables);
            let row = Example {
                takes: e.takes.iter().map(|v| fit_value(v, &given)).collect(),
                gives: e.gives.as_ref().map(|v| fit_value(v, &given)),
                ..e.clone()
            };
            rows.entry((path.clone(), types)).or_default().push(row);
        }
    }
    // The generic functions, each at its stand-in types, under its own
    // name; at `rational` too when a parameter is a number.
    let mut made: BTreeMap<(String, Vec<Type>), Function> = BTreeMap::new();
    for (path, g) in &generics {
        let stand = g.stand_types();
        let mut f = fitter.function(g, &stand, g.function.name.clone(), true);
        f.examples = rows.remove(&(path.clone(), stand.clone())).unwrap_or_default();
        made.insert((path.clone(), stand.clone()), f);
        if g.function.params.iter().any(|(_, b)| *b == Bound::Number) {
            let real: Vec<Type> = g
                .function
                .params
                .iter()
                .zip(&stand)
                .map(|((_, b), t)| match b {
                    Bound::Number => Type::Real,
                    Bound::Any => t.clone(),
                })
                .collect();
            let name = instance_name(&g.function.name, &real);
            let f = fitter.function(g, &real, name, true);
            made.insert((path.clone(), real), f);
        }
    }
    // Rows at other types ask for the function at those types.
    for key in rows.keys() {
        fitter.asked.push(key.clone());
    }
    while let Some((path, types)) = fitter.asked.pop() {
        if made.contains_key(&(path.clone(), types.clone())) {
            continue;
        }
        let g = &generics[&path];
        let name = instance_name(&g.function.name, &types);
        // Made for rows: each row is read against the claims too.
        let rowed = rows.contains_key(&(path.clone(), types.clone()));
        let f = fitter.function(g, &types, name, rowed);
        made.insert((path, types), f);
    }
    for ((path, types), f) in made.iter_mut() {
        if let Some(r) = rows.remove(&(path.clone(), types.clone())) {
            f.examples.extend(r);
        }
    }
    // In each part, the function in place of the generic one, the
    // others it made after it.
    let mut by_part: BTreeMap<usize, Vec<(String, Function)>> = BTreeMap::new();
    for ((path, _), f) in made {
        let g = &generics[&path];
        by_part.entry(g.part).or_default().push((g.function.name.clone(), f));
    }
    for (k, fs) in by_part {
        let part = &mut model.parts[k];
        let mut functions = vec![];
        for f in std::mem::take(&mut part.functions) {
            if f.params.is_empty() {
                functions.push(f);
                continue;
            }
            let mine: Vec<&Function> = fs.iter().filter(|(n, _)| *n == f.name).map(|(_, f)| f).collect();
            // The one under the generic's own name first.
            functions.extend(mine.iter().filter(|g| g.name == f.name).map(|g| (*g).clone()));
            functions.extend(mine.iter().filter(|g| g.name != f.name).map(|g| (*g).clone()));
        }
        part.functions = functions;
    }
    for ((part, _), f) in std::mem::take(&mut fitter.stubs) {
        if let Some(p) = model.parts.iter_mut().find(|p| p.name == part) {
            p.functions.push(f);
        }
    }
}

/// The generic functions as written, kept once their instances are made
/// (`instances`), so a row measured at other types can ask for the
/// function at those types (finding 46 E19).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Generics {
    list: BTreeMap<String, Generic>,
    tables: Tables,
}

impl Generics {
    /// The generic function at `path` as written, its type parameters
    /// and contract bounds kept: what `mitra generate` writes once.
    pub fn written(&self, path: &str) -> Option<&Function> {
        self.list.get(path).map(|g| &g.function)
    }
}

/// The types of the generic `path` that a row `takes -> gives` is
/// written at: none when `path` is no generic, or the row tells no
/// type the stand-ins do not already have.
pub fn types_of_row(model: &Model, path: &str, takes: &[Value], gives: Option<&Value>) -> Option<Vec<Type>> {
    let g = model.generics.list.get(path)?;
    let mut learnt = BTreeMap::new();
    for ((_, t), v) in g.function.takes.iter().zip(takes) {
        learn(t, &value_type(model, v), &mut learnt);
    }
    if let Some(v) = gives {
        learn(&g.function.gives.1, &value_type(model, v), &mut learnt);
    }
    let types = g.types(&learnt);
    (types != g.stand_types()).then_some(types)
}

/// The generic `path` made at `types` in `model`, with every instance and
/// stand-in method its body asks for, each once: the path of the
/// function made, which keeps the generic's claims. Nothing when `path`
/// is no generic.
pub fn make(model: &mut Model, path: &str, types: &[Type]) -> Option<String> {
    let generics = model.generics.list.clone();
    let tables = model.generics.tables.clone();
    let g = generics.get(path)?;
    let wanted = types.to_vec();
    let mut asked: Vec<(String, Vec<Type>)> = vec![(path.to_string(), types.to_vec())];
    let mut fitter = Fitter {
        generics: &generics,
        asked: &mut vec![],
        tables: &tables,
        part: String::new(),
        stubs: BTreeMap::new(),
    };
    let have = |model: &Model, part: &str, name: &str| {
        model.parts.iter().any(|p| p.name == part && p.functions.iter().any(|f| f.name == name))
    };
    while let Some((at, types)) = asked.pop() {
        let Some(h) = generics.get(&at) else { continue };
        let name = match types == h.stand_types() {
            true => h.function.name.clone(),
            false => instance_name(&h.function.name, &types),
        };
        if have(model, &h.part_name, &name) {
            continue;
        }
        // Only the one the row is of keeps the claims, as in `instances`.
        let rowed = at == path && types == wanted;
        let f = fitter.function(h, &types, name, rowed);
        asked.append(fitter.asked);
        if let Some(p) = model.parts.iter_mut().find(|p| p.name == h.part_name) {
            p.functions.push(f);
        }
    }
    for ((part, name), f) in std::mem::take(&mut fitter.stubs) {
        if !have(model, &part, &name) {
            if let Some(p) = model.parts.iter_mut().find(|p| p.name == part) {
                p.functions.push(f);
            }
        }
    }
    Some(format!("{}::{}", g.part_name, instance_name(&g.function.name, types)))
}

/// Each function a measurement is of that the model does not have yet,
/// made: a row at types the model never calls a generic at
/// (`store::measured` reads it at them).
pub fn make_measured(model: &mut Model, measurements: &[crate::evidence::Measurement]) {
    for m in measurements {
        let Some((out, _)) = m.outputs.first() else { continue };
        let names = &out.names;
        if names.len() < 2 {
            continue;
        }
        let function = &names[names.len() - 2];
        let part = names[..names.len() - 2].join("::");
        let Some((base, _)) = function.split_once('<') else { continue };
        let known = model.parts.iter().any(|p| p.name == part && p.functions.iter().any(|f| f.name == *function));
        if known {
            continue;
        }
        let path = format!("{part}::{base}");
        let takes: Vec<Value> = m.inputs.iter().map(|(_, v)| v.clone()).collect();
        let gives = m.outputs.first().map(|(_, v)| v);
        if let Some(types) = types_of_row(model, &path, &takes, gives) {
            make(model, &path, &types);
        }
    }
}

/// The type of the value `v` of a row: a function a row names,
/// `S::is_pos`, is of the type of that function, so `count<T>(xs: [T],
/// p: fn(T) -> bool)` at `([], S::is_pos)` is at `integer`.
fn value_type(model: &Model, v: &Value) -> Type {
    if let Value::Fn(path) = v {
        let (part, name) = path.rsplit_once("::").unwrap_or(("", path));
        let f = model
            .parts
            .iter()
            .filter(|p| p.name == part)
            .flat_map(|p| p.functions.iter())
            .find(|f| f.name == name && f.params.is_empty());
        if let Some(f) = f {
            return Type::Fn(f.takes.iter().map(|(_, t)| t.clone()).collect(), Box::new(f.gives.1.clone()));
        }
    }
    crate::parse::type_of(v)
}

/// `learn`, keeping only what tells a type: a parameter or a type not
/// told yet learns nothing.
fn learn(open: &Type, actual: &Type, learnt: &mut BTreeMap<String, Type>) {
    let mut more = BTreeMap::new();
    if open.learn(actual, &mut more) {
        for (n, t) in more {
            if !t.open() && !matches!(t, Type::Param { .. }) && !holds_param(&t) {
                learnt.entry(n).or_insert(t);
            }
        }
    }
}

/// `t` names a type parameter, at any depth.
pub fn holds_param(t: &Type) -> bool {
    match t {
        Type::Param { .. } => true,
        Type::Record(r) => r.args.iter().any(holds_param) || r.fields.iter().any(|(_, t)| holds_param(t)),
        Type::Enum(e) => e.args.iter().any(holds_param),
        Type::Seq(t) | Type::Encoded(t) => holds_param(t),
        _ => false,
    }
}

struct Fitter<'g> {
    generics: &'g BTreeMap<String, Generic>,
    asked: &'g mut Vec<(String, Vec<Type>)>,
    tables: &'g Tables,
    /// The part of the function being fitted.
    part: String,
    /// The contract methods called at a stand-in, each opaque, by part.
    stubs: BTreeMap<(String, String), Function>,
}

impl Fitter<'_> {
    /// The generic function `g` at `types`, named `name`; its claims
    /// kept when `claims`.
    fn function(&mut self, g: &Generic, types: &[Type], name: String, claims: bool) -> Function {
        let given = g.given(types, self.tables);
        self.part = g.part_name.clone();
        let f = &g.function;
        Function {
            name,
            params: vec![],
            contracts: vec![],
            // An input a contract bounds stays bound, at these types:
            // `F: Pred<T>` is `Pred<integer>` in `kept<integer>`.
            fn_inputs: f
                .fn_inputs
                .iter()
                .map(|(n, c, ts)| (n.clone(), c.clone(), ts.iter().map(|t| t.given(&given)).collect()))
                .collect(),
            takes: f.takes.iter().map(|(n, t)| (n.clone(), t.given(&given))).collect(),
            gives: (f.gives.0.clone(), f.gives.1.given(&given)),
            body: f.body.as_ref().map(|b| self.fit(b, &given)),
            examples: vec![],
            claims: match claims {
                true => f
                    .claims
                    .iter()
                    .map(|c| Claim {
                        holds: self.fit(&c.holds, &given),
                        ..c.clone()
                    })
                    .collect(),
                false => vec![],
            },
            rules: match claims {
                true => f.rules.clone(),
                false => vec![],
            },
            ranges: f.ranges.clone(),
            steps: f.steps.clone(),
        }
    }

    /// `e`, each type parameter `given` names fixed, and each call to a
    /// generic function a call of the one made at its types.
    fn fit(&mut self, e: &Expression<Op>, given: &BTreeMap<String, Type>) -> Expression<Op> {
        match e {
            Expression::Name(n) => Expression::Name(n.clone()),
            Expression::Apply(op, args) => {
                let op = match op {
                    Op::Make(r) => Op::Make(record(r, given)),
                    Op::Variant(e, i) => Op::Variant(enum_(e, given), *i),
                    Op::Match(e) => Op::Match(enum_(e, given)),
                    Op::Seq(t) => Op::Seq(t.given(given)),
                    Op::Every(ts) => Op::Every(ts.iter().map(|t| t.given(given)).collect()),
                    Op::Hole(t) => Op::Hole(t.given(given)),
                    Op::Generic(f, told, site) => {
                        let told: BTreeMap<String, Type> =
                            told.iter().map(|(n, t)| (n.clone(), t.given(given))).collect();
                        match self.generics.get(f) {
                            Some(g) => {
                                let types = g.types(&told);
                                let path = match types == g.stand_types() {
                                    true => f.clone(),
                                    false => {
                                        let (part, name) = f.rsplit_once("::").unwrap_or(("", f));
                                        format!("{part}::{}", instance_name(name, &types))
                                    }
                                };
                                self.asked.push((f.clone(), types));
                                Op::Call(path, *site)
                            }
                            None => Op::Call(f.clone(), *site),
                        }
                    }
                // A contract's method on a parameter: the part's own
                // method, or at a stand-in, an opaque one of its own.
                Op::Call(path, site) => match crate::generic::method_of(path) {
                    Some((p, c, m)) => match given.get(p) {
                        Some(Type::Enum(e)) if is_stand_in(e) => {
                            let q = e.name.clone();
                            Op::Call(self.stub(p, &q, c, m, given), *site)
                        }
                        Some(Type::Record(Record { name, .. })) | Some(Type::Enum(Enum { name, .. })) => {
                            Op::Call(format!("{name}::{m}"), *site)
                        }
                        _ => op.clone(),
                    },
                    None => op.clone(),
                },
                other => other.clone(),
                };
                let args = args.iter().map(|a| Arg {
                    binds: a.binds.clone(),
                    body: self.fit(&a.body, given),
                });
                Expression::Apply(op, args.collect())
            }
        }
    }
}

impl Fitter<'_> {
    /// The path of the opaque method `m` of contract `c` on `p`, whose
    /// type is the stand-in of `q`, made once in the part being fitted:
    /// `S.Standard.gives`.
    fn stub(&mut self, p: &str, q: &str, c: &str, m: &str, given: &BTreeMap<String, Type>) -> String {
        // Named by the contract that declares it: `R: Reading` and
        // `S: Standard` at one stand-in call one `gives`.
        let declared = self.tables.declaring.get(&(c.to_string(), m.to_string())).cloned();
        let bound = Some(c).filter(|_| declared.as_deref().is_some_and(|d| d != c));
        let c = declared.as_deref().unwrap_or(c);
        let name = format!("{q}.{c}.{m}");
        let path = format!("{}::{name}", self.part);
        let key = (self.part.clone(), name.clone());
        if self.stubs.contains_key(&key) {
            return path;
        }
        let Some(sig) = self.tables.functions.get(c).and_then(|fs| fs.iter().find(|f| f.name == m)).cloned() else {
            return path;
        };
        // `Self` is the stand-in of `p`, `Self::X` the one of `p::X`.
        let mut at: BTreeMap<String, Type> = BTreeMap::new();
        if let Some(t) = given.get(p) {
            at.insert("Self".to_string(), t.clone());
        }
        for x in self.tables.types.get(c).into_iter().flatten() {
            if let Some(t) = given.get(&format!("{p}::{x}")) {
                at.insert(format!("Self::{x}"), t.clone());
            }
        }
        self.stubs.insert(
            key.clone(),
            Function {
                name,
                params: vec![],
                contracts: vec![],
                fn_inputs: vec![],
                // Not a method of the part: what it is called on, by name.
                takes: sig
                    .takes
                    .iter()
                    .map(|(n, t)| (if n == "self" { "value".to_string() } else { n.clone() }, t.given(&at)))
                    .collect(),
                gives: (sig.gives.0.clone(), sig.gives.1.given(&at)),
                body: None,
                examples: vec![],
                claims: vec![],
                rules: vec![],
                ranges: Default::default(),
                steps: None,
            },
        );
        // The contract's claims on one call of it, each other function
        // of the contract it calls read as that function's stand-in.
        let wanted = bound.unwrap_or(c).to_string();
        let mut claims: Vec<Claim> = vec![];
        for (law_of, laws) in [(wanted.clone(), self.tables.laws.get(&wanted).cloned()), (c.to_string(), self.tables.laws.get(c).cloned())] {
            if law_of == c && law_of == wanted && !claims.is_empty() {
                continue;
            }
            for law in laws.into_iter().flatten() {
                if let Some(claim) = promise(&law, &format!("{law_of}::{m}"), &sig) {
                    if !claims.iter().any(|k| k.name == claim.name) {
                        claims.push(claim);
                    }
                }
            }
        }
        let mut others = BTreeSet::new();
        for k in &claims {
            calls_of(&k.holds, &wanted, &mut others);
        }
        let mut paths = BTreeMap::new();
        for m2 in others {
            let at = self.stub(p, q, &wanted, &m2, given);
            paths.insert(format!("{wanted}::{m2}"), at);
        }
        for k in &mut claims {
            k.holds = calls_renamed(&k.holds, &paths);
        }
        if let Some(f) = self.stubs.get_mut(&key) {
            f.claims = claims;
        }
        path
    }
}

/// A contract's claim read as a promise of each call of its function
/// `path` (finding 46 E7): when the claim calls `path` once, on its own
/// arguments each once, the claim of a stand-in of `sig`, with what the
/// call takes and gives in place of those arguments and the call.
/// `claim at_least_one(l: Self, o: Self::Op): Language::arity(l, o) >= 1`
/// is `n >= 1` of `arity(value, op) -> n`. Else none: a claim over two
/// calls (`f(a) <= f(b)`) is no promise of one.
pub(crate) fn promise(law: &Law, path: &str, sig: &Signature) -> Option<Claim> {
    let mut calls = vec![];
    let mut todo = vec![&law.holds];
    while let Some(e) = todo.pop() {
        if let Expression::Apply(op, args) = e {
            if matches!(op, Op::Call(f, _) if f == path) {
                calls.push(args);
            }
            todo.extend(args.iter().map(|a| &a.body));
        }
    }
    // Over two calls or more, `f(a) <= f(b)`: a promise of the first,
    // for every value of the law's other variables (the user's
    // quantifier, F): `all b: T { !(x <= b) || y <= f(b) }`.
    if calls.len() >= 2 {
        return promise_over(law, path, sig, calls[calls.len() - 1]);
    }
    let [args] = calls.as_slice() else {
        return None;
    };
    let names: Vec<&str> = args
        .iter()
        .map(|a| match (&a.body, a.binds.is_empty()) {
            (Expression::Name(n), true) => Some(n.as_str()),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let distinct: BTreeSet<&str> = names.iter().copied().collect();
    let over: BTreeSet<&str> = law.over.iter().map(|(n, _)| n.as_str()).collect();
    if distinct.len() != names.len() || distinct != over || names.len() != sig.takes.len() {
        return None;
    }
    let result = Expression::Name(sig.gives.0.clone());
    let mut holds = replace_call(&law.holds, path, &result);
    // Through new names first, so no argument is caught by another.
    let temp = |i: usize| format!("__law{i}");
    for (i, n) in names.iter().enumerate() {
        holds = crate::expression::substitute(&holds, n, &Expression::Name(temp(i)));
    }
    for (i, (n, _)) in sig.takes.iter().enumerate() {
        let n = if n == "self" { "value" } else { n.as_str() };
        holds = crate::expression::substitute(&holds, &temp(i), &Expression::Name(n.to_string()));
    }
    Some(Claim {
        name: law.name.clone(),
        holds,
        induction: None,
        invariant: None,
    })
}

/// `law` as a promise of its call of `path` on `args`, its variables
/// other than those for every value: `None` when that call's arguments
/// are not each a variable of its own.
fn promise_over(law: &Law, path: &str, sig: &Signature, args: &[Arg<Op>]) -> Option<Claim> {
    let names: Vec<&str> = args
        .iter()
        .map(|a| match (&a.body, a.binds.is_empty()) {
            (Expression::Name(n), true) => Some(n.as_str()),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let distinct: BTreeSet<&str> = names.iter().copied().collect();
    if distinct.len() != names.len() || names.len() != sig.takes.len() || !distinct.iter().all(|n| law.over.iter().any(|(m, _)| m == n)) {
        return None;
    }
    let this = Expression::Apply(Op::Call(path.to_string(), Default::default()), args.to_vec());
    let result = Expression::Name(sig.gives.0.clone());
    let mut holds = replace_exact(&law.holds, &this, &result);
    // Each input of the call named as the stand-in takes it, through
    // new names first, so that no argument is caught by another.
    let temp = |i: usize| format!("__law{i}");
    for (i, n) in names.iter().enumerate() {
        holds = crate::expression::substitute(&holds, n, &Expression::Name(temp(i)));
    }
    // The other variables apart from what the stand-in takes and gives.
    let taken: BTreeSet<String> = sig
        .takes
        .iter()
        .map(|(n, _)| if n == "self" { "value".to_string() } else { n.clone() })
        .chain(std::iter::once(sig.gives.0.clone()))
        .collect();
    // The law's types at the stand-in's: each parameter as the
    // argument at its place takes it.
    let mut at: BTreeMap<String, Type> = BTreeMap::new();
    for (n, (_, here)) in names.iter().zip(&sig.takes) {
        if let Some((_, Type::Param { name, .. })) = law.over.iter().find(|(m, _)| m == n) {
            at.insert(name.clone(), here.clone());
        }
    }
    let mut rest: Vec<(String, Type)> = vec![];
    for (n, t) in law.over.iter().filter(|(n, _)| !distinct.contains(n.as_str())) {
        let t = &t.given(&at);
        let mut m = n.clone();
        while taken.contains(&m) {
            m.push('\'');
        }
        if m != *n {
            holds = crate::expression::substitute(&holds, n, &Expression::Name(m.clone()));
        }
        rest.push((m, t.clone()));
    }
    for (i, (n, _)) in sig.takes.iter().enumerate() {
        let n = if n == "self" { "value" } else { n.as_str() };
        holds = crate::expression::substitute(&holds, &temp(i), &Expression::Name(n.to_string()));
    }
    if !rest.is_empty() {
        holds = Expression::Apply(
            Op::Every(rest.iter().map(|(_, t)| t.clone()).collect()),
            vec![Arg { binds: rest.iter().map(|(n, _)| n.clone()).collect(), body: holds }],
        );
    }
    Some(Claim {
        name: law.name.clone(),
        holds,
        induction: None,
        invariant: None,
    })
}

/// `e` with each `this` written `with`.
fn replace_exact(e: &Expression<Op>, this: &Expression<Op>, with: &Expression<Op>) -> Expression<Op> {
    if e == this {
        return with.clone();
    }
    match e {
        Expression::Apply(op, args) => Expression::Apply(
            op.clone(),
            args.iter()
                .map(|a| Arg { binds: a.binds.clone(), body: replace_exact(&a.body, this, with) })
                .collect(),
        ),
        other => other.clone(),
    }
}

/// `e` with each call of `path` written `with`.
fn replace_call(e: &Expression<Op>, path: &str, with: &Expression<Op>) -> Expression<Op> {
    match e {
        Expression::Apply(Op::Call(f, _), _) if f == path => with.clone(),
        Expression::Apply(op, args) => Expression::Apply(
            op.clone(),
            args.iter()
                .map(|a| Arg {
                    binds: a.binds.clone(),
                    body: replace_call(&a.body, path, with),
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

fn record(r: &Record, given: &BTreeMap<String, Type>) -> Record {
    match Type::Record(r.clone()).given(given) {
        Type::Record(r) => r,
        _ => r.clone(),
    }
}

fn enum_(e: &Enum, given: &BTreeMap<String, Type>) -> Enum {
    match Type::Enum(e.clone()).given(given) {
        Type::Enum(e) => e,
        _ => e.clone(),
    }
}

/// `v`, each type parameter `given` names fixed in the types it carries.
fn fit_value(v: &Value, given: &BTreeMap<String, Type>) -> Value {
    let all = |vs: &[Value]| vs.iter().map(|v| fit_value(v, given)).collect::<Vec<_>>();
    match v {
        Value::Record(r, vs) => Value::Record(record(r, given), all(vs)),
        Value::Partial(r, vs) => Value::Partial(
            record(r, given),
            vs.iter().map(|v| v.as_ref().map(|v| fit_value(v, given))).collect(),
        ),
        Value::Variant(e, i, vs) => Value::Variant(enum_(e, given), *i, all(vs)),
        Value::Seq(t, vs) => Value::Seq(t.given(given), all(vs)),
        Value::Any(t) => Value::Any(t.given(given)),
        Value::Named(t, n) => Value::Named(t.given(given), n.clone()),
        other => other.clone(),
    }
}

/// The path of the method `m` of the contract `c`, as a generic
/// function calls it on a value of its parameter `p`, which `c` bounds:
/// `<S: Standard>::gives`. Only while the model is read.
pub fn method_path(p: &str, c: &str, m: &str) -> String {
    format!("<{p}: {c}>::{m}")
}

/// The parameter, contract and method a `method_path` names.
pub fn method_of(path: &str) -> Option<(&str, &str, &str)> {
    let (pc, m) = path.strip_prefix('<')?.split_once(">::")?;
    let (p, c) = pc.split_once(": ")?;
    Some((p, c, m))
}

/// `name` is of an opaque contract method `instances` made for a
/// stand-in: `S.Standard.gives`.
pub fn is_stub(name: &str) -> bool {
    let parts: Vec<&str> = name.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty())
}

/// `name` is of a function `instances` made at other types than the
/// stand-ins: `size<integer>`.
pub fn is_instance(name: &str) -> bool {
    name.ends_with('>') && name.contains('<')
}

/// The generic function the one at `path` was made of, when it was:
/// `S::size` of `S::size<integer>`.
pub fn generic_of(path: &crate::model::Path) -> Option<crate::model::Path> {
    let last = path.names.last()?;
    if !is_instance(last) {
        return None;
    }
    let own = &last[..last.find('<')?];
    let mut names = path.names.clone();
    *names.last_mut()? = own.to_string();
    Some(crate::model::Path { names })
}

/// The paths of the functions `instances` made, of the generic at `path`.
pub fn made_of(model: &Model, path: &str) -> BTreeSet<String> {
    let Some((part, name)) = path.rsplit_once("::") else {
        return BTreeSet::new();
    };
    let prefix = format!("{name}<");
    model
        .parts
        .iter()
        .filter(|p| p.name == part)
        .flat_map(|p| p.functions.iter())
        .filter(|f| f.name.starts_with(&prefix))
        .map(|f| format!("{part}::{}", f.name))
        .collect()
}

/// The functions of contract `c` that `e` calls, by name.
fn calls_of(e: &Expression<Op>, c: &str, out: &mut BTreeSet<String>) {
    if let Expression::Apply(op, args) = e {
        if let Op::Call(f, _) = op {
            if let Some((d, m)) = f.rsplit_once("::") {
                if d == c {
                    out.insert(m.to_string());
                }
            }
        }
        for a in args {
            calls_of(&a.body, c, out);
        }
    }
}

/// `e` with each call of a path in `paths` a call of what it maps to.
fn calls_renamed(e: &Expression<Op>, paths: &BTreeMap<String, String>) -> Expression<Op> {
    let Expression::Apply(op, args) = e else { return e.clone() };
    let op = match op {
        Op::Call(f, site) => match paths.get(f) {
            Some(p) => Op::Call(p.clone(), *site),
            None => op.clone(),
        },
        _ => op.clone(),
    };
    Expression::Apply(
        op,
        args.iter()
            .map(|a| Arg { binds: a.binds.clone(), body: calls_renamed(&a.body, paths) })
            .collect(),
    )
}
