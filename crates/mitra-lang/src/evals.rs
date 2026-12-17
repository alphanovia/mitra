//! `evals`: scenarios in given / when / then, written in a subject or an
//! environment (the user's design of 2026-12-14, review/evals-draft.md).
//!
//! ```text
//! evals refused {
//!     background { given Machine::probe(_, _) -> Ok(#folder); }
//!     context failed(r: Result<Delivery, Report>, cause: Failure) {
//!         then match r { Err(x) => x.stop == Stop::Failed(cause), Ok(_d) => false };
//!     }
//!     test model_refused {
//!         given Mitra::check(#model) -> Err(#why);
//!         let f: Factory = Factory { budget: Budget { cycles: 3, .. }, .. };
//!         when let r = f.run(#q);
//!         failed(r, Failure::ModelRefused);
//!         then never Coder::work(_, _, _);
//!     }
//! }
//! ```
//!
//! Each test is read as a function of the part, named after it, and its
//! scenario as the rows of that function: Mitra already runs rows on the
//! model and measures them on the system. So the block is rewritten, as
//! tokens, before the part goes on being read:
//!
//! ```text
//! fn model_refused(f: Factory) -> ok: bool {
//!     let r = f.run(#q);
//!     match r { Err(x) => x.stop == Stop::Failed(Failure::ModelRefused), Ok(_d) => false }
//! } where {
//!     examples {
//!         given Machine::probe(_, _) -> Ok(#folder), Mitra::check(#model) -> Err(#why)
//!         when (Factory { budget: Budget { cycles: 3, .. }, .. })
//!         then true, never Coder::work(_, _, _)
//!     }
//! }
//! ```
//!
//! The steps:
//! - `given F(args) -> v;` what the world answers. A test's given
//!   replaces the background's or a context's on the same call.
//! - `let x: T = v;` a value the scenario sets, written as a row writes
//!   values (`..`, `#a`, `_`): it becomes an input of the test.
//! - `let x = e;` and `when let x = e;` an expression, run in order.
//!   `when e;` runs `e` and names it nowhere.
//! - `then e;` a truth; several are each told apart in what the test
//!   gives, `(true, true)`. `then never F(_)`, `then once …`, `then
//!   exactly n …`, `then at most n …`, `then at least n …`: a route the
//!   run takes, read as a row reads it.
//! - `name;` or `name(a, b);` a context of the block, its steps written
//!   here with each parameter replaced by what is passed.
//! - `test t for (a: A, b: B) in [(1, 2), (3, 4)] { … }`: one row per
//!   line (Gherkin's outline). A parameter may be named in a given.

use crate::catalogue::{P027, P028};
use crate::model::World;
use crate::parse::{error, ParseError, Pos, Tok};

type Toks = Vec<(Tok, Pos)>;
/// A test's table: its parameters with their types, and its lines.
type Table = (Vec<(String, Toks)>, Vec<Vec<Toks>>);
type Result<T> = std::result::Result<T, ParseError>;

/// A step, as tokens: the words after its keyword, up to its `;`.
#[derive(Clone, Debug)]
enum Step {
    Given(Toks),
    Input(String, Toks, Toks),
    Let(String, Toks),
    When(Toks),
    Then(Toks),
    Route(Toks),
    Include(String, Vec<Toks>, Pos),
}

#[derive(Clone, Debug)]
struct Context {
    params: Vec<String>,
    steps: Vec<Step>,
}

struct Test {
    name: String,
    at: Pos,
    /// `for (a: A, b: B) in [ … ]`: the parameters as written, and the
    /// lines, each one value per parameter.
    table: Option<Table>,
    steps: Vec<Step>,
}

/// The block's name and its tests' names, for `from (block)` in an
/// ensure; with the tokens it is rewritten into and how many it took.
pub(crate) struct Rewritten {
    pub block: String,
    pub tests: Vec<String>,
    /// How each environment the block names is played on the system.
    pub worlds: Vec<(String, World)>,
    pub tokens: Toks,
    pub taken: usize,
}

struct Reader<'a> {
    t: &'a [(Tok, Pos)],
    i: usize,
}

fn sym(s: &'static str, at: Pos) -> (Tok, Pos) {
    (Tok::Sym(s), at)
}
fn word(w: &str, at: Pos) -> (Tok, Pos) {
    (Tok::Word(w.to_string()), at)
}

impl Reader<'_> {
    fn peek(&self) -> &Tok {
        &self.t[self.i.min(self.t.len() - 1)].0
    }
    fn at(&self) -> Pos {
        self.t[self.i.min(self.t.len() - 1)].1
    }
    fn is(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Sym(x) if *x == s)
    }
    fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Tok::Word(x) if x == w)
    }
    fn word_at(&self, k: usize) -> Option<&str> {
        match self.t.get(self.i + k).map(|t| &t.0) {
            Some(Tok::Word(w)) => Some(w),
            _ => None,
        }
    }
    fn bad<T>(&self, what: &str) -> Result<T> {
        Err(error(P027, self.at(), format!("in `evals`: {what}")))
    }
    fn expect(&mut self, s: &str) -> Result<()> {
        if !self.is(s) {
            return self.bad(&format!("expected `{s}`"));
        }
        self.i += 1;
        Ok(())
    }
    fn name(&mut self) -> Result<String> {
        match self.peek().clone() {
            Tok::Word(w) | Tok::Raw(w) => {
                self.i += 1;
                Ok(w)
            }
            _ => self.bad("expected a name"),
        }
    }
    /// The tokens up to the first of `ends` outside brackets, not taken.
    fn until(&mut self, ends: &[&str]) -> Result<Toks> {
        self.until_in(ends, false)
    }
    /// The same, `<` and `>` brackets too when `types`: in parameters.
    fn until_in(&mut self, ends: &[&str], types: bool) -> Result<Toks> {
        let mut angles = 0usize;
        let mut depth = 0usize;
        let mut out = vec![];
        loop {
            match self.peek() {
                Tok::End => return self.bad("the block is not closed"),
                Tok::Sym("<") if types => angles += 1,
                Tok::Sym(">") if types && angles > 0 => angles -= 1,
                Tok::Sym(s) if depth == 0 && angles == 0 && ends.contains(s) => return Ok(out),
                Tok::Sym("(" | "[" | "{") => depth += 1,
                Tok::Sym(")" | "]" | "}") => {
                    if depth == 0 {
                        return self.bad("a bracket closes that was not opened");
                    }
                    depth -= 1
                }
                _ => {}
            }
            out.push(self.t[self.i].clone());
            self.i += 1;
        }
    }
    /// `( a, b )` or `[ a, b ]`: each item's tokens.
    fn items(&mut self, open: &str, close: &'static str) -> Result<Vec<Toks>> {
        self.items_in(open, close, false)
    }
    /// `( a: A<B, C>, b: D )`: each parameter's tokens.
    fn params(&mut self) -> Result<Vec<Toks>> {
        self.items_in("(", ")", true)
    }
    fn items_in(&mut self, open: &str, close: &'static str, types: bool) -> Result<Vec<Toks>> {
        self.expect(open)?;
        let mut items = vec![];
        while !self.is(close) {
            items.push(self.until_in(&[",", close], types)?);
            if self.is(",") {
                self.i += 1;
            }
        }
        self.i += 1;
        Ok(items)
    }

    fn steps(&mut self) -> Result<Vec<Step>> {
        self.expect("{")?;
        let mut steps = vec![];
        while !self.is("}") {
            steps.push(self.step()?);
        }
        self.i += 1;
        Ok(steps)
    }
    fn step(&mut self) -> Result<Step> {
        let at = self.at();
        let step = if self.is_word("given") {
            self.i += 1;
            Step::Given(self.until(&[";"])?)
        } else if self.is_word("when") {
            self.i += 1;
            if self.is_word("let") {
                self.i += 1;
                let x = self.name()?;
                self.expect("=")?;
                Step::Let(x, self.until(&[";"])?)
            } else {
                Step::When(self.until(&[";"])?)
            }
        } else if self.is_word("then") {
            self.i += 1;
            let route = matches!(self.word_at(0), Some("never" | "once" | "exactly"))
                || (self.word_at(0) == Some("at") && matches!(self.word_at(1), Some("least" | "most")));
            let toks = self.until(&[";"])?;
            match route {
                true => Step::Route(toks),
                false => Step::Then(toks),
            }
        } else if self.is_word("let") {
            self.i += 1;
            let x = self.name()?;
            if self.is(":") {
                self.i += 1;
                let t = self.until(&["="])?;
                self.expect("=")?;
                Step::Input(x, t, self.until(&[";"])?)
            } else {
                self.expect("=")?;
                Step::Let(x, self.until(&[";"])?)
            }
        } else if matches!(self.peek(), Tok::Word(_)) {
            let name = self.name()?;
            let args = match self.is("(") {
                true => self.items("(", ")")?,
                false => vec![],
            };
            Step::Include(name, args, at)
        } else {
            return self.bad("expected a step: `given`, `let`, `when`, `then` or a context's name");
        };
        self.expect(";")?;
        Ok(step)
    }
}

/// `name: Type` items: the names, with their types.
fn params(items: Vec<Toks>, at: Pos) -> Result<Vec<(String, Toks)>> {
    items
        .into_iter()
        .map(|it| match it.split_first() {
            Some(((Tok::Word(n), _), rest)) if matches!(rest.first(), Some((Tok::Sym(":"), _))) => Ok((n.clone(), rest[1..].to_vec())),
            _ => Err(error(P027, at, "in `evals`: a parameter is written `name: Type`")),
        })
        .collect()
}

/// `toks` with each word `name` that names a value (not a field, not a
/// path's tail, not a record field being written) replaced by `with`.
fn replace(toks: &Toks, name: &str, with: &Toks) -> Toks {
    let mut out = vec![];
    for (k, (t, at)) in toks.iter().enumerate() {
        let prev = k.checked_sub(1).map(|j| &toks[j].0);
        let next = toks.get(k + 1).map(|t| &t.0);
        let named = matches!(t, Tok::Word(w) if w == name) && !matches!(prev, Some(Tok::Sym("." | "::"))) && !matches!(next, Some(Tok::Sym(":" | "::")));
        match named {
            true => {
                let wrap = with.len() > 1;
                if wrap {
                    out.push(sym("(", *at));
                }
                out.extend(with.iter().cloned());
                if wrap {
                    out.push(sym(")", *at));
                }
            }
            false => out.push((t.clone(), *at)),
        }
    }
    out
}

fn replace_step(s: &Step, name: &str, with: &Toks) -> Step {
    let r = |t: &Toks| replace(t, name, with);
    match s {
        Step::Given(t) => Step::Given(r(t)),
        Step::Input(x, ty, v) => Step::Input(x.clone(), ty.clone(), r(v)),
        Step::Let(x, t) => Step::Let(x.clone(), r(t)),
        Step::When(t) => Step::When(r(t)),
        Step::Then(t) => Step::Then(r(t)),
        Step::Route(t) => Step::Route(r(t)),
        Step::Include(n, args, at) => Step::Include(n.clone(), args.iter().map(r).collect(), *at),
    }
}

/// The steps with each context written out, in order.
fn expand(steps: &[Step], contexts: &[(String, Context)], depth: usize) -> Result<Vec<Step>> {
    let mut out = vec![];
    for s in steps {
        let Step::Include(name, args, at) = s else {
            out.push(s.clone());
            continue;
        };
        let Some((_, c)) = contexts.iter().find(|(n, _)| n == name) else {
            let known: Vec<_> = contexts.iter().map(|(n, _)| format!("`{n}`")).collect();
            let message = match known.is_empty() {
                true => format!("`{name}` is no context of this block: it has none"),
                false => format!("`{name}` is no context of this block, which has {}", known.join(", ")),
            };
            return Err(error(P028, *at, message));
        };
        if args.len() != c.params.len() {
            let message = format!("the context `{name}` takes {} values, and is given {}", c.params.len(), args.len());
            return Err(error(P028, *at, message));
        }
        if depth > 8 {
            return Err(error(P028, *at, format!("the context `{name}` includes itself")));
        }
        let mut body = c.steps.clone();
        for (p, a) in c.params.iter().zip(args) {
            body = body.iter().map(|s| replace_step(s, p, a)).collect();
        }
        out.extend(expand(&body, contexts, depth + 1)?);
    }
    Ok(out)
}

/// The call a given answers, as tokens up to its `->`: a later given on
/// the same call replaces an earlier one.
fn key(given: &Toks) -> String {
    let mut depth = 0usize;
    let mut out = String::new();
    for (t, _) in given {
        match t {
            Tok::Sym("->") if depth == 0 => break,
            Tok::Sym("(" | "[" | "{") => depth += 1,
            Tok::Sym(")" | "]" | "}") => depth = depth.saturating_sub(1),
            _ => {}
        }
        out.push_str(&format!("{t:?} "));
    }
    out
}

/// The givens of a `given` step: one or several, `,` between.
fn split_givens(toks: &Toks) -> Vec<Toks> {
    let mut r = Reader { t: toks, i: 0 };
    let mut out = vec![];
    let mut cur = vec![];
    let mut depth = 0usize;
    while r.i < toks.len() {
        let t = &toks[r.i];
        match &t.0 {
            Tok::Sym(",") if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                r.i += 1;
                continue;
            }
            Tok::Sym("(" | "[" | "{") => depth += 1,
            Tok::Sym(")" | "]" | "}") => depth = depth.saturating_sub(1),
            _ => {}
        }
        cur.push(t.clone());
        r.i += 1;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// `evals name { … }` at the start of `t`, rewritten as functions of the
/// part with their rows.
pub(crate) fn rewrite(t: &[(Tok, Pos)]) -> Result<Rewritten> {
    let mut r = Reader { t, i: 0 };
    r.i += 1; // `evals`
    let block = r.name()?;
    r.expect("{")?;
    let mut background: Vec<Step> = vec![];
    let mut contexts: Vec<(String, Context)> = vec![];
    let mut tests: Vec<Test> = vec![];
    let mut worlds: Vec<(String, World)> = vec![];
    // A replay's recording: its givens, played before each test's own.
    let mut recorded: Vec<Step> = vec![];
    while !r.is("}") {
        let at = r.at();
        let word = r.word_at(0).unwrap_or_default().to_string();
        let declares = matches!(word.as_str(), "stub" | "live" | "replay") && matches!(r.t.get(r.i + 1).map(|t| &t.0), Some(Tok::Word(_)));
        if declares {
            r.i += 1;
            let mut names = vec![r.name()?];
            while r.is(",") {
                r.i += 1;
                names.push(r.name()?);
            }
            let world = match word.as_str() {
                "stub" => World::Stub,
                "live" => World::Live,
                _ => {
                    if !r.is_word("from") {
                        return r.bad("a replay names its recording: `replay Binary from \"runs.values\";`");
                    }
                    r.i += 1;
                    let Tok::Str(path) = r.peek().clone() else {
                        return r.bad("expected the recording's path, a string");
                    };
                    r.i += 1;
                    let (file, text) = crate::parse::data_file(&path).map_err(|why| error(P027, at, format!("in `evals`: {why}")))?;
                    recorded.extend(recording(&file, &text, &names)?);
                    World::Replay(file)
                }
            };
            r.expect(";")?;
            for n in names {
                if worlds.iter().any(|(m, _)| *m == n) {
                    return Err(error(P027, at, format!("in `evals`: `{n}` is said twice how it is played")));
                }
                worlds.push((n, world.clone()));
            }
        } else if r.is_word("background") {
            r.i += 1;
            if !background.is_empty() {
                return r.bad("a block has one `background`");
            }
            background = r.steps()?;
        } else if r.is_word("context") {
            r.i += 1;
            let name = r.name()?;
            let ps = match r.is("(") {
                true => params(r.params()?, at)?,
                false => vec![],
            };
            if contexts.iter().any(|(n, _)| *n == name) {
                return Err(error(P027, at, format!("in `evals`: the context `{name}` is written twice")));
            }
            let steps = r.steps()?;
            contexts.push((name, Context { params: ps.into_iter().map(|(n, _)| n).collect(), steps }));
        } else if r.is_word("test") {
            r.i += 1;
            let name = r.name()?;
            let table = match r.is_word("for") {
                true => {
                    r.i += 1;
                    let ps = params(r.params()?, at)?;
                    if !r.is_word("in") {
                        return r.bad("expected `in [ … ]` after the parameters");
                    }
                    r.i += 1;
                    let mut lines = vec![];
                    for line in r.items("[", "]")? {
                        let values = match ps.len() {
                            1 => vec![line.clone()],
                            _ => {
                                let mut padded = line.clone();
                                padded.push((Tok::End, at));
                                Reader { t: &padded, i: 0 }.items("(", ")")?
                            }
                        };
                        if values.len() != ps.len() {
                            let message = format!("in `evals`: a line of `{name}` gives {} values for {} parameters", values.len(), ps.len());
                            return Err(error(P027, line.first().map_or(at, |t| t.1), message));
                        }
                        lines.push(values);
                    }
                    if lines.is_empty() {
                        return Err(error(P027, at, format!("in `evals`: `{name}` has a table with no line")));
                    }
                    Some((ps, lines))
                }
                false => None,
            };
            if tests.iter().any(|t| t.name == name) {
                return Err(error(P027, at, format!("in `evals`: the test `{name}` is written twice")));
            }
            tests.push(Test { name, at, table, steps: r.steps()? });
        } else {
            return r.bad("expected `background`, `context`, `test` or `}`");
        }
    }
    r.i += 1;
    if tests.is_empty() {
        return Err(error(P027, t[0].1, format!("in `evals`: `{block}` has no test")));
    }
    let mut out = vec![];
    for test in &tests {
        let mut steps = recorded.clone();
        steps.extend(background.iter().cloned());
        steps.extend(test.steps.iter().cloned());
        let steps = expand(&steps, &contexts, 0)?;
        out.extend(function(test, &steps)?);
    }
    Ok(Rewritten { block, tests: tests.iter().map(|t| t.name.clone()).collect(), worlds, tokens: out, taken: r.i })
}

/// A recording's givens: `Binary::run("a", "b") -> Ok(…);`, one per `;`,
/// each of a function of the environments the replay names.
fn recording(file: &str, text: &str, names: &[String]) -> Result<Vec<Step>> {
    let mut toks = crate::parse::lex(text)?;
    if toks.last().is_none_or(|t| t.0 != Tok::End) {
        let at = toks.last().map_or(Pos { line: 1, column: 1 }, |t| t.1);
        toks.push((Tok::End, at));
    }
    let mut r = Reader { t: &toks, i: 0 };
    let mut out = vec![];
    while !matches!(r.peek(), Tok::End) {
        let at = r.at();
        let given = r.until(&[";"])?;
        let env = match given.first() {
            Some((Tok::Word(w), _)) => w.clone(),
            _ => String::new(),
        };
        if !names.contains(&env) {
            let message = format!("in `evals`: the recording `{file}` gives a call of `{env}`, which the replay does not name (line {})", at.line);
            return Err(error(P027, at, message));
        }
        out.push(Step::Given(given));
        if r.is(";") {
            r.i += 1;
        }
    }
    if out.is_empty() {
        return Err(error(P027, Pos { line: 1, column: 1 }, format!("in `evals`: the recording `{file}` gives nothing")));
    }
    Ok(out)
}

/// The function a test is read as, with its rows.
fn function(test: &Test, steps: &[Step]) -> Result<Toks> {
    let at = test.at;
    // Givens, the last on a call winning.
    let mut givens: Vec<Toks> = vec![];
    let mut inputs: Vec<(String, Toks, Toks)> = vec![];
    let mut body: Toks = vec![];
    let mut thens: Vec<Toks> = vec![];
    let mut routes: Vec<Toks> = vec![];
    let mut whens = 0;
    for s in steps {
        match s {
            Step::Given(g) => {
                for one in split_givens(g) {
                    let k = key(&one);
                    givens.retain(|o| key(o) != k);
                    givens.push(one);
                }
            }
            Step::Input(x, ty, v) => {
                inputs.retain(|(y, _, _)| y != x);
                inputs.push((x.clone(), ty.clone(), v.clone()));
            }
            Step::Let(x, e) => {
                body.push(word("let", at));
                body.push(word(x, at));
                body.push(sym("=", at));
                body.extend(e.iter().cloned());
                body.push(sym(";", at));
            }
            Step::When(e) => {
                whens += 1;
                body.push(word("let", at));
                body.push(word(&format!("when_{whens}"), at));
                body.push(sym("=", at));
                body.extend(e.iter().cloned());
                body.push(sym(";", at));
            }
            Step::Then(e) => thens.push(e.clone()),
            Step::Route(e) => routes.push(e.clone()),
            Step::Include(..) => unreachable!("contexts are written out"),
        }
    }
    let (table_ps, lines) = match &test.table {
        Some((ps, lines)) => (ps.clone(), lines.clone()),
        None => (vec![], vec![vec![]]),
    };
    let mut f = vec![word("fn", at), word(&test.name, at), sym("(", at)];
    let takes: Vec<(String, Toks)> = table_ps.iter().cloned().chain(inputs.iter().map(|(x, t, _)| (x.clone(), t.clone()))).collect();
    for (k, (x, ty)) in takes.iter().enumerate() {
        if k > 0 {
            f.push(sym(",", at));
        }
        f.push(word(x, at));
        f.push(sym(":", at));
        f.extend(ty.iter().cloned());
    }
    f.extend([sym(")", at), sym("->", at), word("ok", at), sym(":", at)]);
    let truths = thens.len().max(1);
    if truths > 1 {
        f.push(sym("(", at));
    }
    for k in 0..truths {
        if k > 0 {
            f.push(sym(",", at));
        }
        f.push(word("bool", at));
    }
    if truths > 1 {
        f.push(sym(")", at));
    }
    f.push(sym("{", at));
    f.extend(body);
    if thens.is_empty() {
        f.push(word("true", at));
    } else {
        if truths > 1 {
            f.push(sym("(", at));
        }
        for (k, t) in thens.iter().enumerate() {
            if k > 0 {
                f.push(sym(",", at));
            }
            f.push(sym("(", at));
            f.extend(t.iter().cloned());
            f.push(sym(")", at));
        }
        if truths > 1 {
            f.push(sym(")", at));
        }
    }
    f.extend([sym("}", at), word("where", at), sym("{", at), word("examples", at), sym("{", at)]);
    for (n, line) in lines.iter().enumerate() {
        if n > 0 {
            f.push(sym(",", at));
        }
        // A table's parameters may be named in a given.
        let mut gs = givens.clone();
        for ((p, _), v) in table_ps.iter().zip(line) {
            gs = gs.iter().map(|g| replace(g, p, v)).collect();
        }
        if !gs.is_empty() {
            f.push(word("given", at));
            for (k, g) in gs.iter().enumerate() {
                if k > 0 {
                    f.push(sym(",", at));
                }
                f.extend(g.iter().cloned());
            }
        }
        f.push(word("when", at));
        f.push(sym("(", at));
        let values: Vec<&Toks> = line.iter().chain(inputs.iter().map(|(_, _, v)| v)).collect();
        for (k, v) in values.iter().enumerate() {
            if k > 0 {
                f.push(sym(",", at));
            }
            f.extend(v.iter().cloned());
        }
        f.push(sym(")", at));
        f.push(word("then", at));
        if truths > 1 {
            f.push(sym("(", at));
        }
        for k in 0..truths {
            if k > 0 {
                f.push(sym(",", at));
            }
            f.push(word("true", at));
        }
        if truths > 1 {
            f.push(sym(")", at));
        }
        for route in &routes {
            f.push(sym(",", at));
            f.extend(route.iter().cloned());
        }
    }
    f.extend([sym("}", at), sym("}", at)]);
    Ok(f)
}
