//! The text of evidence, in Mitra's own syntax, read against a model
//! (`docs/design/reader.md`): a store of what people measured and
//! reviewed, the `mitra:` comments of code, and rows. Text only: no file
//! is read here (mitra-store reads the store's file, mitra-rust-reader the
//! code and what the tests printed).
//!
//! Nothing given is dropped quietly: what cannot be used is a
//! `ReaderFinding`, with a code of suit `R` and where it is.

use crate::catalogue::{Code, R006, R007, R008, R015, R016, R018};
use crate::model::{Function, Model, Path, Tie};
use crate::parse::{lex, type_of, ParseError, Parser, Pos};
use crate::print;
use crate::simulation::Value;

// ---------------------------------------------------------------- the ledger

pub use crate::evidence::{Ledger, Measurement, Review};

/// What the reader was given and cannot use, at `file:line`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReaderFinding {
    pub code: Code,
    pub file: String,
    pub line: usize,
    pub message: String,
}

/// `finding[R002]: …`, then where, as rustc writes it.
impl std::fmt::Display for ReaderFinding {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(
            f,
            "finding[{}]: {}\n --> {}:{}",
            self.code, self.message, self.file, self.line
        )
    }
}

pub fn finding(code: Code, file: &str, line: usize, message: impl Into<String>) -> ReaderFinding {
    ReaderFinding {
        code,
        file: file.to_string(),
        line,
        message: message.into(),
    }
}

/// A `mitra:` comment of code: a tie, or a row a test measures.
#[derive(Clone, Debug, PartialEq)]
pub enum Comment {
    Implements(Path),
    Measures(Path, Vec<Value>, Value),
    /// `supports a::e`: the test under it shows the ensure `a::e`.
    Supports(Path),
}

/// `implements a::b` or `measures a::f (6, 2) -> 3`, after `// mitra:`.
/// Main's `evidence for …` is not read here: it is a finding.
pub fn read_comment(said: &str, model: &Model) -> Result<Comment, String> {
    let shown = |e: ParseError| {
        format!(
            "{}, at column {} of what follows `mitra:`",
            e.message, e.at.column
        )
    };
    let tokens = lex(said).map_err(shown)?;
    let context = crate::parse::Context::of(model);
    let mut p = Parser::new(tokens, Some(&context));
    if p.eat_word("implements") {
        let path = Path {
            names: p.raw_path().map_err(shown)?,
        };
        p.end().map_err(shown)?;
        return Ok(Comment::Implements(path));
    }
    if p.eat_word("supports") {
        let path = Path {
            names: p.raw_path().map_err(shown)?,
        };
        p.end().map_err(shown)?;
        return Ok(Comment::Supports(path));
    }
    if p.eat_word("measures") {
        let path = Path {
            names: p.raw_path().map_err(shown)?,
        };
        let (takes, gives) = p.row().map_err(shown)?;
        p.end().map_err(shown)?;
        return Ok(Comment::Measures(path, takes, gives));
    }
    Err(format!("`mitra: {said}` is no comment the reader knows: `implements a::b`, `measures a::f (6, 2) -> 3` or `supports a::e`"))
}

// ---------------------------------------------------------------- tests run

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Failed,
    Ignored,
}

/// A test the report says ran, by the name cargo gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestRun {
    pub name: String,
    pub outcome: Outcome,
    /// The binary it ran in, by its `Running` line: `tests/model.rs`,
    /// `src/lib.rs` for unit tests; empty when the report says none.
    pub binary: String,
}

/// The function at `path`: whole, or its name alone when only one
/// function has it.
pub fn function_at<'m>(model: &'m Model, path: &Path) -> Option<(Path, &'m Function)> {
    let all = model.parts.iter().flat_map(|p| {
        p.functions
            .iter()
            .map(move |f| (Path::to(&[&p.name, &f.name]), f))
    });
    let exact: Vec<_> = all.clone().filter(|(at, _)| at == path).collect();
    if let [one] = &exact[..] {
        return Some(one.clone());
    }
    let named: Vec<_> = all
        .filter(|(at, _)| path.names.len() == 1 && at.names[1] == path.names[0])
        .collect();
    match &named[..] {
        [one] => Some(one.clone()),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn measured(
    model: &Model,
    ties: &[Tie],
    path: &Path,
    takes: &[Value],
    gives: &Value,
    seen: bool,
    count: u64,
    by: String,
) -> Result<Measurement, (Code, String)> {
    let Some((at, f)) = function_at(model, path) else {
        return Err((
            R006,
            format!("`{path}` is no function of the model, or names several"),
        ));
    };
    if !ties.iter().any(|t| t.item == at) {
        return Err((
            R007,
            format!("`{at}` is tied to nothing: a measurement is always through a tie"),
        ));
    }
    // A variant whose parameters the row does not tell (`None`) takes
    // them from where it goes.
    let settled = |f: &Function| -> (Vec<Value>, Value, bool) {
        let takes: Vec<Value> = takes
            .iter()
            .zip(
                f.takes
                    .iter()
                    .map(|(_, t)| Some(t))
                    .chain(std::iter::repeat(None)),
            )
            .map(|(v, t)| match t {
                Some(t) => crate::parse::settle_value(v.clone(), t),
                None => v.clone(),
            })
            .collect();
        let gives = crate::parse::settle_value(gives.clone(), &f.gives.1);
        let fits = takes.len() == f.takes.len()
            && takes
                .iter()
                .zip(&f.takes)
                .all(|(v, (_, t))| type_of(v) == *t)
            && type_of(&gives) == f.gives.1;
        (takes, gives, fits)
    };
    let (mut takes, mut gives, mut fits) = settled(f);
    let (mut at, mut f) = (at, f);
    // A function with type parameters is checked at stand-in types: a
    // row at other types is of the function made at them, when the model
    // made one (`size<integer>`, `generic::instances`).
    if !fits {
        let made = crate::generic::made_of(model, &at.to_string());
        for path in made {
            let Some((there, g)) = function_at(model, &function_path(&path)) else {
                continue;
            };
            let (t, v, ok) = settled(g);
            if ok {
                (takes, gives, fits, at, f) = (t, v, ok, there, g);
                break;
            }
        }
    }
    // At types the model never calls it at: the function made at the
    // row's types (finding 46 E19), which `generic::make_measured` then
    // adds to the model.
    let asked;
    if !fits {
        if let Some(types) = crate::generic::types_of_row(model, &at.to_string(), &takes, Some(&gives)) {
            let mut wider = model.clone();
            if let Some(path) = crate::generic::make(&mut wider, &at.to_string(), &types) {
                asked = wider;
                if let Some((there, g)) = function_at(&asked, &function_path(&path)) {
                    let (t, v, ok) = settled(g);
                    if ok {
                        (takes, gives, fits, at, f) = (t, v, ok, there, g);
                    }
                }
            }
        }
    }
    let takes = takes.as_slice();
    let gives = &gives;
    let row = print::print_row(takes, gives);
    if !fits {
        let types: Vec<String> = f.takes.iter().map(|(_, t)| print::type_(t)).collect();
        // Why: the first place the row and the function part (finding 21).
        let why = match takes.len() == f.takes.len() {
            false => format!("the row gives {} inputs, the function takes {}", takes.len(), f.takes.len()),
            true => match takes.iter().zip(&f.takes).find(|(v, (_, t))| crate::parse::type_of(v) != *t) {
                Some((v, (n, _))) => format!(
                    "the row's `{n}`, {}, is {}",
                    print::value(v),
                    print::type_(&crate::parse::type_of(v))
                ),
                None => format!(
                    "what the row gives, {}, is {}",
                    print::value(gives),
                    print::type_(&crate::parse::type_of(gives))
                ),
            },
        };
        let message = format!(
            "`{row}` is not of `{at}`, which takes ({}) and gives {}: {why}",
            types.join(", "),
            print::type_(&f.gives.1)
        );
        return Err((R006, message));
    }
    let inputs = f
        .takes
        .iter()
        .zip(takes)
        .map(|((n, _), v)| (at.then(n), v.clone()))
        .collect();
    Ok(Measurement {
        inputs,
        outputs: vec![(at.then(&f.gives.0), gives.clone())],
        seen,
        count,
        by,
        effects: Default::default(),
        world: Default::default(),
    })
}

/// The path of a function by its text, `agree::Settings::defaults`: its
/// part, all but the last name, then the function.
fn function_path(g: &str) -> Path {
    match g.rsplit_once("::") {
        Some((part, f)) => Path::to(&[part, f]),
        None => Path::to(&[g]),
    }
}

/// `m`, with the calls the system made, as `then` lists them (BDD
/// step 2): each to a function with no body of the model, by its whole
/// path, its arguments read by what it takes; R006 otherwise.
pub fn with_calls(
    model: &Model,
    mut m: Measurement,
    effects: crate::model::Effects,
) -> Result<Measurement, (Code, String)> {
    for (g, args) in effects.0 {
        let path = function_path(&g);
        let Some((at, f)) = function_at(model, &path) else {
            return Err((
                R006,
                format!("`{g}` in `then` is no function of the model, or names several"),
            ));
        };
        if f.body.is_some() {
            return Err((
                R006,
                format!("`{at}` in `then` has a body: `then` lists calls the run made to the world, each a function with no body"),
            ));
        }
        let n = args.len();
        let args: Vec<Option<Value>> = args
            .into_iter()
            .zip(&f.takes)
            .map(|(a, (_, t))| a.map(|a| crate::parse::settle_value(a, t)))
            .collect();
        let fits = n == f.takes.len()
            && args
                .iter()
                .zip(&f.takes)
                .all(|(a, (_, t))| a.as_ref().is_none_or(|a| type_of(a) == *t));
        if !fits {
            let types: Vec<String> = f.takes.iter().map(|(_, t)| print::type_(t)).collect();
            return Err((
                R006,
                format!(
                    "`{}` in `then` is not of `{at}`, which takes ({})",
                    print::effects(&crate::model::Effects(vec![(at.to_string(), args)], vec![])),
                    types.join(", ")
                ),
            ));
        }
        m.effects.0.push((at.to_string(), args));
    }
    Ok(m)
}

/// `m`, with what the environment gave the run (finding 16): each row
/// of `world` a function with no body, its arguments and what it gave.
/// Read as a model's `given` is, a table matched by arguments: a
/// function called at one point is added to the inputs as its ports
/// (`sun::light::w = 2.0`), one called at several to `m.world`, a row a
/// point. The same call printed twice with the same answer is one row;
/// with two answers, R016: answers in turn are not read yet.
pub fn with_world(
    model: &Model,
    mut m: Measurement,
    world: &crate::judgement::World,
) -> Result<Measurement, (Code, String)> {
    let mut rows: Vec<(Path, Vec<Value>, Value)> = Vec::new();
    for (g, args, v) in &world.0 {
        let path = function_path(g);
        let Some((at, f)) = function_at(model, &path) else {
            return Err((
                R006,
                format!("`{g}` in `given` is no function of the model, or names several"),
            ));
        };
        if f.body.is_some() {
            return Err((
                R006,
                format!("`{at}` in `given` has a body: `given` says what the environment gave, a function with no body"),
            ));
        }
        let args: Vec<Value> = args
            .iter()
            .zip(&f.takes)
            .map(|(v, (_, t))| crate::parse::settle_value(v.clone(), t))
            .collect();
        let v = crate::parse::settle_value(v.clone(), &f.gives.1);
        let fits = args.len() == f.takes.len()
            && args
                .iter()
                .zip(&f.takes)
                .all(|(v, (_, t))| type_of(v) == *t)
            && type_of(&v) == f.gives.1;
        if !fits {
            let types: Vec<String> = f.takes.iter().map(|(_, t)| print::type_(t)).collect();
            return Err((
                R006,
                format!(
                    "`{g}{} -> {}` is not of `{at}`, which takes ({}) and gives {}",
                    print::values(&args),
                    print::value(&v),
                    types.join(", "),
                    print::type_(&f.gives.1)
                ),
            ));
        }
        match rows.iter().find(|(h, a, _)| *h == at && *a == args) {
            Some((_, _, w)) if *w == v => {}
            // Arguments known in part (`Tree { .. }`) cannot tell two
            // calls apart: said so, not read as answers in turn.
            Some((_, _, w)) if !args.iter().all(crate::simulation::known) => {
                return Err((
                    R016,
                    format!(
                        "`{at}{}` gave two answers, {} then {}, and its arguments are known only in part: the two calls cannot be told apart",
                        print::values(&args),
                        print::value(w),
                        print::value(&v)
                    ),
                ));
            }
            Some((_, _, w)) => {
                return Err((
                    R016,
                    format!(
                        "`{at}{}` gave two answers to the same call, {} then {}: answers in turn are not read yet",
                        print::values(&args),
                        print::value(w),
                        print::value(&v)
                    ),
                ));
            }
            None => rows.push((at, args, v)),
        }
    }
    for (at, args, v) in &rows {
        let f = function_at(model, at).expect("read above").1;
        match rows.iter().filter(|(h, _, _)| h == at).count() {
            1 => {
                for ((n, _), a) in f.takes.iter().zip(args) {
                    m.inputs.push((at.then(n), a.clone()));
                }
                m.inputs.push((at.then(&f.gives.0), v.clone()));
            }
            _ => m.world.0.push((at.to_string(), args.clone(), v.clone())),
        }
    }
    Ok(m)
}

/// The rows of the world a measurement was given: the inputs that are
/// not of the function it measures, each function's arguments then
/// what it gave, as `with_world` wrote them.
fn world_of(m: &Measurement, function: &str) -> (Vec<Value>, Vec<String>) {
    let mut takes = Vec::new();
    let mut rows: Vec<(String, Vec<Value>)> = Vec::new();
    for (p, v) in &m.inputs {
        let f = Path {
            names: p.names[..p.names.len().saturating_sub(1)].to_vec(),
        }
        .to_string();
        if f == function {
            takes.push(v.clone());
            continue;
        }
        match rows.last_mut() {
            Some((g, vs)) if *g == f => vs.push(v.clone()),
            _ => rows.push((f, vec![v.clone()])),
        }
    }
    let mut rows: Vec<String> = rows
        .into_iter()
        .map(|(g, mut vs)| {
            let v = vs.pop().unwrap_or(Value::Truth(true));
            format!("{g}{} -> {}", print::values(&vs), print::value(&v))
        })
        .collect();
    rows.extend(
        m.world.0.iter().map(|(g, args, v)| format!("{g}{} -> {}", print::values(args), print::value(v))),
    );
    (takes, rows)
}

// ---------------------------------------------------------------- the store

/// A store of what people measured and reviewed, written by hand
/// (`docs/design/reader.md`):
///
/// ```text
/// measure calc::div (6, 2) -> 3 by "human:ana";
/// measure stone::drop (5.0) -> 9.9 count 3 by "human:ana";
/// measure calc::div (7, 0) -> 0 failed by "human:ana";
/// review stone::air holds by "human:ana";
/// review stone::drop::slows fails by "agent:anthropic/opus/s-1";
/// tie stone::drop at "lab/tower/stone";
/// ```
///
/// A text the store cannot read is a `ParseError`; a line read but not
/// of the model, a finding. `ties` are all the ties known besides the
/// store's own, which are read first, wherever they are written, and
/// given back in the ledger.
pub fn read_store(
    file: &str,
    source: &str,
    model: &Model,
    ties: &[Tie],
) -> Result<(Ledger, Vec<ReaderFinding>), ParseError> {
    read_store_seeing(file, source, model, ties, None)
}

/// `read_store`, each review that sees a test kept only where `runs`
/// say it passed: one that failed, was ignored or did not run is
/// dropped, and R008 says so. `None` reads no test.
pub fn read_store_seeing(
    file: &str,
    source: &str,
    model: &Model,
    ties: &[Tie],
    runs: Option<&[TestRun]>,
) -> Result<(Ledger, Vec<ReaderFinding>), ParseError> {
    read_with(file, source, model, ties, runs, false)
}

/// `read_store`, of what the code printed (`mitra: row`): a value of a
/// record with `..` is printed whole, every field of the struct, and is
/// read known in part, its fields the model states, the others its `..`.
pub fn read_printed(
    file: &str,
    source: &str,
    model: &Model,
    ties: &[Tie],
) -> Result<(Ledger, Vec<ReaderFinding>), ParseError> {
    read_with(file, source, model, ties, None, true)
}

fn read_with(
    file: &str,
    source: &str,
    model: &Model,
    ties: &[Tie],
    runs: Option<&[TestRun]>,
    printed: bool,
) -> Result<(Ledger, Vec<ReaderFinding>), ParseError> {
    // The store's ties first: a measurement above its tie is read through it.
    let (own, mut findings) = match printed {
        true => (vec![], vec![]),
        false => store_ties(file, source, model)?,
    };
    let own: Vec<Tie> = own.into_iter().map(|(t, _)| t).collect();
    let mut all = ties.to_vec();
    all.extend(own.iter().filter(|t| !ties.contains(t)).cloned());
    let ties = &all[..];
    let context = crate::parse::Context::of(model);
    let mut p = Parser::new(lex(source)?, Some(&context));
    p.printed = printed;
    let mut ledger = Ledger {
        ties: own,
        ..Ledger::default()
    };
    let items = items(model, ties);
    let index = crate::model::Index::of(model);
    let mut pins: Option<crate::pin::Pins> = None;
    loop {
        let Pos { line, .. } = p.pos();
        if !printed && p.is_word("tie") {
            // Read by `store_ties`.
            tie_line(&mut p)?;
        } else if p.eat_word("measure") {
            // `given … when f(x) then y` (finding 16), or `f (x) -> y`.
            let world = match p.is_word("given") {
                true => p.world()?,
                false => crate::judgement::World::default(),
            };
            let bdd = p.eat_word("when");
            let path = Path {
                names: p.raw_path()?,
            };
            let (takes, gives, effects) = match bdd {
                true => {
                    let takes = p.values()?;
                    p.expect_word("then")?;
                    let at = p.pos();
                    let (gives, effects) = p.then_list()?;
                    let Some(gives) = gives else {
                        return Err(crate::parse::error(
                            crate::catalogue::P003,
                            at,
                            "a measurement's `then` says what the function gave first, then the calls it made: `then 0, Disk::write(\"a.txt\", \"x\")`",
                        ));
                    };
                    (takes, gives, effects)
                }
                false if !world.0.is_empty() => return p.expected("`when`"),
                false => {
                    let (takes, gives) = p.row()?;
                    (takes, gives, Default::default())
                }
            };
            let count = match p.eat_word("count") {
                true => p.number()? as u64,
                false => 1,
            };
            let seen = !p.eat_word("failed");
            p.expect_word("by")?;
            let by = p.string()?;
            p.expect(";")?;
            let m = measured(model, ties, &path, &takes, &gives, seen, count, by)
                .and_then(|m| with_world(model, m, &world))
                .and_then(|m| with_calls(model, m, effects));
            match m {
                Ok(m) => ledger.measurements.push(m),
                Err((code, message)) => findings.push(finding(code, file, line, message)),
            }
        } else if p.eat_word("review") {
            let prop = Path {
                names: p.raw_path()?,
            };
            // `from`, alone or with the list it is from.
            let from = match p.eat_word("from") {
                false => None,
                true if p.eat("(") => Some(Some(p.list(")", |p| {
                    Ok(Path {
                        names: p.raw_path()?,
                    })
                })?)),
                true => Some(None),
            };
            let holds = match (p.eat_word("holds"), p.eat_word("fails")) {
                (true, _) => true,
                (_, true) => false,
                _ => return p.expected("`holds` or `fails`"),
            };
            p.expect_word("by")?;
            let by = p.string()?;
            let mut seeing = vec![];
            if p.eat_word("seeing") {
                seeing.push(p.string()?);
                while p.eat(",") {
                    seeing.push(p.string()?);
                }
            }
            let pin = match p.eat_word("at") {
                true => Some(p.string()?),
                false => None,
            };
            p.expect(";")?;
            let review = Review {
                prop,
                from: None,
                holds,
                by,
                seeing,
                pin,
            };
            let review = match reviewed(&index, &items, review, from) {
                Ok(r) => r,
                Err((code, message)) => {
                    findings.push(finding(code, file, line, message));
                    continue;
                }
            };
            // What its voice read, as it is now (the user's pin).
            if let Some(was) = &review.pin {
                let now = pins.get_or_insert_with(|| crate::pin::Pins::of(model)).pin(&review);
                if *was != now {
                    let message = format!(
                        "`{}` is not what `{}` reviewed at {was:?}: its words, its `from` list or a piece it is from changed since, so the review does not count; once it is read again, end the review with `at {now:?}`",
                        review.said(),
                        review.by
                    );
                    findings.push(finding(R018, file, line, message));
                    continue;
                }
            }
            let said = (review.prop.clone(), review.from.is_none() && review.holds);
            match seen(review, runs) {
                Ok(r) => ledger.reviews.push(r),
                Err((code, mut message, failed)) => {
                    // A test a review of an ensure sees, that failed: the
                    // reviewer said it shows the ensure, so it counts
                    // against it, as a tied test that failed (finding 1).
                    let ensure = matches!(
                        index.items.get(&said.0),
                        Some(crate::model::Item::Ensure(_))
                    );
                    if let (Some(by), true, true) = (failed, said.1, ensure) {
                        message.push_str(&format!("; it counts against `{}`", said.0));
                        ledger.supports.push(crate::evidence::Support {
                            prop: said.0,
                            by,
                            passed: false,
                        });
                    }
                    findings.push(finding(code, file, line, message));
                }
            }
        } else {
            p.end()
                .or_else(|_| p.expected("`measure`, `review`, `tie` or the end"))?;
            break;
        }
    }
    Ok((ledger, findings))
}

/// `tie a::b at "src/lib.rs/b";`: the item at a path is what is at a
/// place.
fn tie_line(p: &mut Parser) -> Result<Tie, ParseError> {
    p.expect_word("tie")?;
    let item = Path {
        names: p.raw_path()?,
    };
    p.expect_word("at")?;
    let at = crate::parse::location(&p.string()?);
    p.expect(";")?;
    Ok(Tie { item, at })
}

/// `model` with the ties `store` writes besides its own, and the R015
/// of those of nothing: what the reader gives explain and blame, the
/// code's comments aside.
pub fn tied(model: &Model, store: &str) -> Result<(Model, Vec<ReaderFinding>), ParseError> {
    let mut tied = model.clone();
    let (ties, findings) = store_ties("store", store, model)?;
    for (t, _) in ties {
        if !tied.ties.contains(&t) {
            tied.ties.push(t);
        }
    }
    Ok((tied, findings))
}

/// The ties a store writes, each of a part, record, enum or function of
/// the model, with its line; one of nothing is R015, and is not read. A
/// tie written twice is one.
pub fn store_ties(
    file: &str,
    source: &str,
    model: &Model,
) -> Result<(Vec<(Tie, usize)>, Vec<ReaderFinding>), ParseError> {
    let context = crate::parse::Context::of(model);
    let mut p = Parser::new(lex(source)?, Some(&context));
    let index = crate::model::Index::of(model);
    let (mut ties, mut findings) = (vec![], vec![]);
    // A line begins the text or follows a `;`.
    let mut start = true;
    loop {
        let Pos { line, .. } = p.pos();
        if start && p.is_word("tie") {
            let tie = tie_line(&mut p)?;
            use crate::model::Item;
            match index.items.get(&tie.item) {
                Some(Item::Part | Item::Record | Item::Enum | Item::Function | Item::Test) => {
                    if !ties.iter().any(|(t, _)| *t == tie) {
                        ties.push((tie, line));
                    }
                }
                _ => {
                    let message = format!(
                        "`{}` is tied to `{}`, and is no part, record, enum or function of the model",
                        tie.item,
                        tie.at.path.join("/")
                    );
                    findings.push(finding(R015, file, line, message));
                }
            }
        } else if matches!(p.peek(), crate::parse::Tok::End) {
            break;
        } else {
            start = p.is(";");
            p.bump();
        }
    }
    Ok((ties, findings))
}

/// The review read, made whole, or why it is of nothing: its piece, and
/// the link it names, `from` alone where the piece has one link.
fn reviewed(
    index: &crate::model::Index,
    items: &[Path],
    mut review: Review,
    from: Option<Option<Vec<Path>>>,
) -> Result<Review, (Code, String)> {
    let prop = &review.prop;
    if !items.contains(prop) {
        let message =
            format!("`{prop}` is no claim, rule, require, ensure or tied item of the model");
        return Err((R006, message));
    }
    let links = crate::evidence::links(index, prop);
    let shown = |list: &[Path]| {
        let list: Vec<String> = list.iter().map(|p| p.to_string()).collect();
        format!("({})", list.join(", "))
    };
    review.from = match from {
        None => None,
        Some(None) => match &links[..] {
            [one] => Some(one.clone()),
            [] => return Err((R006, format!("`{prop}` is from nothing: no link to review"))),
            more => {
                let lists: Vec<String> = more.iter().map(|l| shown(l)).collect();
                let message = format!(
                    "`{prop}` is from {}: name the one reviewed, `from {}`",
                    lists.join(" | "),
                    lists[0]
                );
                return Err((R006, message));
            }
        },
        Some(Some(list)) if links.contains(&list) => Some(list),
        Some(Some(list)) => {
            let message = match links.is_empty() {
                true => format!("`{prop}` is from nothing: no link to review"),
                false => {
                    let lists: Vec<String> = links.iter().map(|l| shown(l)).collect();
                    format!(
                        "`{prop}` is not from {}: it is from {}",
                        shown(&list),
                        lists.join(" | ")
                    )
                }
            };
            return Err((R006, message));
        }
    };
    for test in &review.seeing {
        if !test.strip_prefix("test:").is_some_and(|n| !n.is_empty()) {
            let message = format!("`{test}` is no test: a review sees `test:name`");
            return Err((R008, message));
        }
    }
    Ok(review)
}

/// The review, where each test it sees passed in `runs`; why not, if not.
/// Of a test that failed, its voice too.
fn seen(
    review: Review,
    runs: Option<&[TestRun]>,
) -> Result<Review, (Code, String, Option<String>)> {
    let Some(runs) = runs else {
        return Ok(review);
    };
    for test in &review.seeing {
        let name = test.trim_start_matches("test:");
        // `tests/model.rs::name`, `mitra-lang/src/lib.rs::name`: the
        // test of that binary, named by its end.
        let (binary, name) = match name.split_once(".rs::") {
            Some((b, n)) => (Some(format!("{b}.rs").replace('-', "_")), n),
            None => (None, name),
        };
        // A doc test, `src/lib.rs - geo::flip (line 12)`, by its name
        // with or without its line.
        let undated = |n: &str| match n.rsplit_once(" (line ") {
            Some((n, _)) => n.to_string(),
            None => n.to_string(),
        };
        let matching: Vec<&TestRun> = runs
            .iter()
            .filter(|r| {
                r.name == name || r.name.ends_with(&format!("::{name}")) || undated(&r.name) == name
            })
            .filter(|r| {
                binary.as_ref().is_none_or(|b| {
                    let run = r.binary.replace('-', "_");
                    &run == b || run.ends_with(&format!("/{b}"))
                })
            })
            .collect();
        let mut failed = None;
        let why = match matching[..] {
            [] => format!("the test `{name}` is not in the report"),
            [run] => match run.outcome {
                Outcome::Passed => continue,
                Outcome::Failed => {
                    failed = Some(format!("test:{}", run.name));
                    format!("the test `{}` failed", run.name)
                }
                Outcome::Ignored => format!("the test `{}` was ignored", run.name),
            },
            _ => {
                let names: Vec<String> = matching
                    .iter()
                    .map(|r| format!("`{}::{}`", r.binary, r.name))
                    .collect();
                format!(
                    "the test `{name}` is any of {}: name its binary",
                    names.join(", ")
                )
            }
        };
        let message = format!(
            "{why}: the review of `{}` by `{}` counts only while it passes",
            review.said(),
            review.by
        );
        return Err((R008, message, failed));
    }
    Ok(review)
}

/// What a review can be of: a claim, rule, require or ensure, or a tied item.
fn items(model: &Model, ties: &[Tie]) -> Vec<Path> {
    let mut items: Vec<Path> = ties.iter().map(|t| t.item.clone()).collect();
    for part in &model.parts {
        let here = Path::to(&[&part.name]);
        items.extend(part.requires.iter().map(|q| here.then(&q.name)));
        items.extend(part.ensures.iter().map(|e| here.then(&e.name)));
        for r in &part.records {
            let at = here.then(&r.name);
            items.extend(r.claims.iter().map(|c| at.then(&c.name)));
            items.extend(r.rules.iter().map(|c| at.then(&c.name)));
        }
        for f in &part.functions {
            let at = here.then(&f.name);
            items.extend(f.claims.iter().map(|c| at.then(&c.name)));
            items.extend(f.rules.iter().map(|c| at.then(&c.name)));
        }
    }
    items
}

/// The store's text of a ledger: `read_store` reads it back.
pub fn print_store(ledger: &Ledger) -> String {
    let mut out = String::new();
    for t in &ledger.ties {
        out.push_str(&format!("tie {} at {:?};\n", t.item, t.at.path.join("/")));
    }
    for m in &ledger.measurements {
        let function = m.outputs.first().or(m.inputs.first()).map(|(p, _)| Path {
            names: p.names[..p.names.len().saturating_sub(1)].to_vec(),
        });
        let function = function.map(|p| p.to_string()).unwrap_or_default();
        let (takes, world) = world_of(m, &function);
        let gives = m
            .outputs
            .first()
            .map(|(_, v)| v.clone())
            .unwrap_or(Value::Truth(true));
        let count = match m.count {
            1 => String::new(),
            n => format!(" count {n}"),
        };
        let failed = if m.seen { "" } else { " failed" };
        match world.is_empty() && m.effects.0.is_empty() {
            true => {
                let row = print::print_row(&takes, &gives);
                out.push_str(&format!(
                    "measure {function} {row}{count}{failed} by {:?};\n",
                    m.by
                ));
            }
            false => {
                let given = match world.is_empty() {
                    true => String::new(),
                    false => format!("given {} ", world.join(", ")),
                };
                out.push_str(&format!(
                    "measure {given}when {function}{} then {}{count}{failed} by {:?};\n",
                    print::values(&takes),
                    print::then(Some(&gives), &m.effects),
                    m.by
                ))
            }
        }
    }
    for r in &ledger.reviews {
        out.push_str(&print_review(r));
        out.push('\n');
    }
    out
}

/// A review as a store writes it.
pub fn print_review(r: &Review) -> String {
    let said = if r.holds { "holds" } else { "fails" };
    let seeing: Vec<String> = r.seeing.iter().map(|t| format!("{t:?}")).collect();
    let seeing = match seeing.is_empty() {
        true => String::new(),
        false => format!(" seeing {}", seeing.join(", ")),
    };
    let pin = r.pin.as_ref().map_or(String::new(), |p| format!(" at {p:?}"));
    format!("review {} {said} by {:?}{seeing}{pin};", r.said(), r.by)
}
