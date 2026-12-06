//! Functions as values (the user's A to F, 2026-11-30): an input that is
//! a function, `f: fn(rational) -> rational`, or a type parameter bound
//! by a contract plain functions fulfil, `f: F` with `F:
//! Monotone<rational>`. A function is only called or passed on: no
//! record, sequence or result holds one, and none is compared.
//!
//! Each such function is made into functions with none, as Rust makes a
//! generic function at each type: at each named function a call gives
//! it, `twice(with_tax, p)` calls `twice<Prices.with_tax>(p)`, whose body
//! calls `Prices::with_tax` where it called `f`; and under its own name,
//! checked once with `f` opaque, `twice.f.fn`, which keeps the claims of
//! the contract that bounds it (E).

use crate::expression::{Arg, Expression};
use crate::model::{Claim, Example, Function, Model, Signature};
use crate::simulation::{Op, Site, Type, Value};
use std::collections::BTreeMap;

/// A contract plain functions fulfil, `contract Monotone<T: Number> {
/// fn f(x: T) -> y: T; … }`: its parameters, and its one function.
#[derive(Clone, Debug, PartialEq)]
pub struct FnContract {
    pub params: Vec<String>,
    pub function: Signature,
}

impl FnContract {
    /// The type of a function that fulfils it at `types`.
    pub fn at(&self, types: &[Type]) -> Type {
        let given: BTreeMap<String, Type> = self.params.iter().cloned().zip(types.iter().cloned()).collect();
        Type::Fn(
            self.function.takes.iter().map(|(_, t)| t.given(&given)).collect(),
            Box::new(self.function.gives.1.given(&given)),
        )
    }
}

/// Each contract of one function that takes no `self`.
pub fn fn_contracts(model: &Model) -> BTreeMap<String, FnContract> {
    model
        .contracts
        .iter()
        .filter_map(|c| {
            let [f] = c.functions.as_slice() else { return None };
            if f.takes.first().is_some_and(|(n, _)| n == "self") {
                return None;
            }
            Some((
                c.name.clone(),
                FnContract {
                    params: c.params.iter().map(|(n, _)| n.clone()).collect(),
                    function: f.clone(),
                },
            ))
        })
        .collect()
}

/// Each input bound by a contract plain functions fulfil, made a
/// function of its type, and its type parameter dropped: what the first
/// reading of the model, which knew no contract yet, left.
pub fn settle_fn_inputs(model: &mut Model) {
    let contracts = fn_contracts(model);
    for part in &mut model.parts {
        for f in &mut part.functions {
            for (input, c, types) in f.fn_inputs.clone() {
                let Some(contract) = contracts.get(&c) else { continue };
                let Some((_, t)) = f.takes.iter_mut().find(|(n, _)| *n == input) else { continue };
                let Type::Param { name: p, .. } = t.clone() else { continue };
                *t = contract.at(&types);
                f.params.retain(|(q, _)| *q != p);
                f.contracts.retain(|(q, _)| *q != p);
            }
        }
    }
}

/// Why a call cannot give a function: where it is, in which file, and
/// what to say (P020).
#[derive(Clone, Debug, PartialEq)]
pub struct Refused {
    pub file: String,
    pub site: Site,
    pub message: String,
}

/// A function that takes a function: where, and which of its inputs.
#[derive(Clone)]
struct Higher {
    part: usize,
    function: Function,
    /// The places of the inputs that are functions.
    places: Vec<usize>,
}

/// Every function that takes a function made into functions with none.
pub fn instances(model: &mut Model) -> Result<(), Refused> {
    let mut higher: BTreeMap<String, Higher> = BTreeMap::new();
    for (k, part) in model.parts.iter().enumerate() {
        for f in &part.functions {
            let places: Vec<usize> = f
                .takes
                .iter()
                .enumerate()
                .filter(|(_, (_, t))| matches!(t, Type::Fn(..)))
                .map(|(i, _)| i)
                .collect();
            if !places.is_empty() {
                higher.insert(
                    format!("{}::{}", part.name, f.name),
                    Higher {
                        part: k,
                        function: f.clone(),
                        places,
                    },
                );
            }
        }
    }
    if higher.is_empty() {
        return Ok(());
    }
    let mut maker = Maker {
        higher: &higher,
        asked: vec![],
        model,
        refused: None,
    };
    // The functions that take none: their calls made calls of instances.
    let mut bodies: Vec<(usize, usize, Function)> = vec![];
    for (k, part) in maker.model.parts.iter().enumerate() {
        for (j, f) in part.functions.iter().enumerate() {
            if !f.takes.iter().any(|(_, t)| matches!(t, Type::Fn(..))) {
                bodies.push((k, j, f.clone()));
            }
        }
    }
    let file_of = |model: &Model, k: usize| model.parts[k].file.clone().unwrap_or_default();
    for (k, j, f) in bodies {
        let file = file_of(maker.model, k);
        let none = BTreeMap::new();
        let body = f.body.as_ref().map(|b| maker.fit(b, &none, &file));
        let claims: Vec<Claim> = f
            .claims
            .iter()
            .map(|c| Claim {
                holds: maker.fit(&c.holds, &none, &file),
                ..c.clone()
            })
            .collect();
        let g = &mut maker.model.parts[k].functions[j];
        g.body = body;
        g.claims = claims;
    }
    // Each function that takes one, under its own name with each opaque,
    // and at the functions its rows give it.
    let mut made: BTreeMap<(String, Vec<String>), Function> = BTreeMap::new();
    let mut stubs: Vec<(usize, Function)> = vec![];
    for (path, h) in &higher {
        let file = file_of(maker.model, h.part);
        let f = &h.function;
        let mut sub = BTreeMap::new();
        for &i in &h.places {
            let (n, t) = &f.takes[i];
            let mut stub = stub(maker.model, f, n, t);
            let at = format!("{}::{}", maker.model.parts[h.part].name, stub.name);
            // A law over two calls calls the stand-in again (F).
            if let Some((_, c, _)) = f.fn_inputs.iter().find(|(i, _, _)| i == n) {
                if let Some(sig) = maker.model.contracts.iter().find(|x| x.name == *c).and_then(|x| x.functions.first()) {
                    let from = format!("{c}::{}", sig.name);
                    for k in &mut stub.claims {
                        k.holds = calls_to(&k.holds, &from, &at);
                    }
                }
            }
            sub.insert(n.clone(), at);
            stubs.push((h.part, stub));
        }
        let mut own = maker.function(h, &sub, f.name.clone(), &file);
        own.examples = vec![];
        made.insert((path.clone(), vec![]), own);
        // Its rows, each at the functions it names.
        for e in &f.examples {
            let given: Vec<String> = h
                .places
                .iter()
                .filter_map(|&i| match e.takes.get(i) {
                    Some(Value::Fn(p)) => Some(p.clone()),
                    _ => None,
                })
                .collect();
            if given.len() != h.places.len() {
                continue;
            }
            maker.asked.push((path.clone(), given.clone(), Site::default()));
            let row = Example {
                takes: e
                    .takes
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !h.places.contains(i))
                    .map(|(_, v)| v.clone())
                    .collect(),
                ..e.clone()
            };
            pending_rows(&mut made, path, &given).push(row);
        }
    }
    while let Some((path, given, site)) = maker.asked.pop() {
        let h = &higher[&path];
        let key = (path.clone(), given.clone());
        if made.get(&key).is_some_and(|f| f.body.is_some() || h.function.body.is_none()) && !made[&key].name.is_empty() {
            continue;
        }
        let file = file_of(maker.model, h.part);
        maker.bound(h, &given, site, &file);
        let sub: BTreeMap<String, String> = h
            .places
            .iter()
            .map(|&i| h.function.takes[i].0.clone())
            .zip(given.iter().cloned())
            .collect();
        let name = instance_name(&h.function.name, &given);
        let mut f = maker.function(h, &sub, name, &file);
        if let Some(rows) = made.remove(&key) {
            f.examples = rows.examples;
        }
        made.insert(key, f);
    }
    if let Some(refused) = maker.refused {
        return Err(refused);
    }
    // In each part, in place of the function that takes one, those made.
    let mut by_part: BTreeMap<usize, Vec<(String, Function)>> = BTreeMap::new();
    for ((path, _), f) in made {
        if f.name.is_empty() {
            continue;
        }
        let h = &higher[&path];
        by_part.entry(h.part).or_default().push((h.function.name.clone(), f));
    }
    for (k, fs) in by_part {
        let part = &mut model.parts[k];
        let mut functions = vec![];
        for f in std::mem::take(&mut part.functions) {
            if !f.takes.iter().any(|(_, t)| matches!(t, Type::Fn(..))) {
                functions.push(f);
                continue;
            }
            let mine: Vec<&Function> = fs.iter().filter(|(n, _)| *n == f.name).map(|(_, g)| g).collect();
            functions.extend(mine.iter().filter(|g| g.name == f.name).map(|g| (*g).clone()));
            functions.extend(mine.iter().filter(|g| g.name != f.name).map(|g| (*g).clone()));
        }
        part.functions = functions;
    }
    for (k, s) in stubs {
        model.parts[k].functions.push(s);
    }
    Ok(())
}

/// The rows waiting for the function `path` made at `given`: kept in a
/// function with no name until it is made.
fn pending_rows<'a>(made: &'a mut BTreeMap<(String, Vec<String>), Function>, path: &str, given: &[String]) -> &'a mut Vec<Example> {
    &mut made
        .entry((path.to_string(), given.to_vec()))
        .or_insert_with(|| Function {
            name: String::new(),
            params: vec![],
            contracts: vec![],
            fn_inputs: vec![],
            takes: vec![],
            gives: (String::new(), Type::Truth),
            body: None,
            examples: vec![],
            claims: vec![],
            rules: vec![],
            ranges: Default::default(),
            steps: None,
        })
        .examples
}

/// The name of `name` made at the functions `given`: `twice<Prices.with_tax>`.
pub fn instance_name(name: &str, given: &[String]) -> String {
    let shown: Vec<String> = given.iter().map(|p| p.replace("::", ".")).collect();
    format!("{name}<{}>", shown.join(", "))
}

/// The opaque function standing for the input `n` of `f`, of type `t`,
/// when `f` is checked once: `twice.f.fn`, or `both.f.Monotone` with the
/// claims of the contract that bounds it.
fn stub(model: &Model, f: &Function, n: &str, t: &Type) -> Function {
    let Type::Fn(takes, gives) = t else { unreachable!("a function input") };
    let bound = f.fn_inputs.iter().find(|(i, _, _)| i == n);
    let contract = bound.and_then(|(_, c, _)| model.contracts.iter().find(|x| x.name == *c));
    let (takes, gives, claims) = match (contract, bound) {
        (Some(c), Some((_, _, _types))) if c.functions.len() == 1 => {
            let sig = &c.functions[0];
            let named: Vec<(String, Type)> = sig.takes.iter().map(|(n, _)| n.clone()).zip(takes.iter().cloned()).collect();
            let here = Signature {
                name: sig.name.clone(),
                takes: named.clone(),
                gives: (sig.gives.0.clone(), (**gives).clone()),
            };
            let path = format!("{}::{}", c.name, sig.name);
            let claims = c
                .claims
                .iter()
                .filter_map(|law| crate::generic::promise(law, &path, &here))
                .collect();
            (named, (sig.gives.0.clone(), (**gives).clone()), claims)
        }
        _ => (
            takes.iter().enumerate().map(|(i, t)| (format!("x{}", i + 1), t.clone())).collect(),
            ("y".to_string(), (**gives).clone()),
            vec![],
        ),
    };
    let kind = bound.map_or("fn".to_string(), |(_, c, _)| c.clone());
    Function {
        name: format!("{}.{n}.{kind}", f.name),
        params: vec![],
        contracts: vec![],
        fn_inputs: vec![],
        takes,
        gives,
        body: None,
        examples: vec![],
        claims,
        rules: vec![],
        ranges: Default::default(),
        steps: None,
    }
}

struct Maker<'h> {
    higher: &'h BTreeMap<String, Higher>,
    asked: Vec<(String, Vec<String>, Site)>,
    model: &'h mut Model,
    refused: Option<Refused>,
}

impl Maker<'_> {
    /// `h` with each function input `sub` names fixed: those inputs
    /// dropped, each call of one a call of what it names.
    fn function(&mut self, h: &Higher, sub: &BTreeMap<String, String>, name: String, file: &str) -> Function {
        let f = &h.function;
        Function {
            name,
            params: f.params.clone(),
            contracts: f.contracts.clone(),
            fn_inputs: vec![],
            takes: f
                .takes
                .iter()
                .enumerate()
                .filter(|(i, _)| !h.places.contains(i))
                .map(|(_, t)| t.clone())
                .collect(),
            gives: f.gives.clone(),
            body: f.body.as_ref().map(|b| self.fit(b, sub, file)),
            examples: vec![],
            claims: f
                .claims
                .iter()
                .map(|c| Claim {
                    holds: self.fit(&c.holds, sub, file),
                    ..c.clone()
                })
                .collect(),
            rules: f.rules.clone(),
            ranges: f.ranges.clone(),
            steps: f.steps.clone(),
        }
    }

    /// Each input of `h` a contract bounds is given a function that
    /// fulfils it: `impl Monotone<rational> for with_tax` (P020).
    fn bound(&mut self, h: &Higher, given: &[String], site: Site, file: &str) {
        for (&i, p) in h.places.iter().zip(given) {
            let n = &h.function.takes[i].0;
            let Some((_, c, types)) = h.function.fn_inputs.iter().find(|(x, _, _)| x == n) else { continue };
            let (part, name) = p.rsplit_once("::").unwrap_or(("", p));
            let fulfils = self.model.parts.iter().filter(|q| q.name == part).any(|q| {
                q.implements
                    .iter()
                    .any(|m| m.contract == *c && m.types == *types && m.functions.iter().any(|f| f == name))
            });
            if !fulfils && self.refused.is_none() {
                let shown: Vec<String> = types.iter().map(crate::print::type_).collect();
                let at = match shown.is_empty() {
                    true => c.clone(),
                    false => format!("{c}<{}>", shown.join(", ")),
                };
                self.refused = Some(Refused {
                    file: file.to_string(),
                    site,
                    message: format!(
                        "`{}` takes `{n}: {at}`, and `{name}` has no `impl {at} for {name}`",
                        h.function.name
                    ),
                });
            }
        }
    }

    /// `e` with each call of a function input a call of what `sub` names,
    /// and each call of a function that takes one a call of the one made
    /// at what it is given.
    fn fit(&mut self, e: &Expression<Op>, sub: &BTreeMap<String, String>, file: &str) -> Expression<Op> {
        let Expression::Apply(op, args) = e else { return e.clone() };
        let fitted: Vec<Arg<Op>> = args
            .iter()
            .map(|a| Arg {
                binds: a.binds.clone(),
                body: self.fit(&a.body, sub, file),
            })
            .collect();
        match op {
            Op::CallInput(n, _) => match sub.get(n) {
                Some(p) => Expression::Apply(Op::Call(p.clone(), Site::default()), fitted),
                None => Expression::Apply(op.clone(), fitted),
            },
            Op::Call(g, site) if self.higher.contains_key(g) => {
                let h = &self.higher[g];
                let mut given = vec![];
                for &i in &h.places {
                    let p = match args.get(i).map(|a| &a.body) {
                        Some(Expression::Apply(Op::FnRef(p, _), _)) => Some(p.clone()),
                        Some(Expression::Name(n)) => sub.get(n).cloned(),
                        _ => None,
                    };
                    match p {
                        Some(p) => given.push(p),
                        None => return Expression::Apply(op.clone(), fitted),
                    }
                }
                let (part, name) = g.rsplit_once("::").unwrap_or(("", g));
                self.asked.push((g.clone(), given.clone(), *site));
                let rest = fitted
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| !h.places.contains(i))
                    .map(|(_, a)| a)
                    .collect();
                Expression::Apply(Op::Call(format!("{part}::{}", instance_name(name, &given)), *site), rest)
            }
            _ => Expression::Apply(op.clone(), fitted),
        }
    }
}

/// `e` with each call of `from` a call of `to`.
fn calls_to(e: &Expression<Op>, from: &str, to: &str) -> Expression<Op> {
    let Expression::Apply(op, args) = e else { return e.clone() };
    let op = match op {
        Op::Call(f, site) if f == from => Op::Call(to.to_string(), *site),
        _ => op.clone(),
    };
    Expression::Apply(
        op,
        args.iter()
            .map(|a| Arg { binds: a.binds.clone(), body: calls_to(&a.body, from, to) })
            .collect(),
    )
}
