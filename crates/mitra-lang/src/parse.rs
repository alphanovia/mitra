//! Text to model (`docs/design/syntax.md`): what `src/print.rs` writes, read
//! back. `parse(print(m))` is `m`, but for the order of its ties, which
//! the text writes in the block of what they tie.
//!
//! The text is read twice. The first time learns the records and the
//! names of each part, and nothing else. The second reads it again
//! knowing them: a record's type is its declared fields, a tuple's type
//! is the types of what it holds, and a short path `drop::falls`, in a
//! part, is the path from that part, `stone::drop::falls`.
//!
//! A problem in the text is a `ParseError`, with a code of the
//! catalogue (suit `P`) and where it is: line and column, as rustc
//! writes them. Only the first is given.

use unicode_segmentation::UnicodeSegmentation;
use crate::catalogue::{
    Code, P001, P002, P003, P004, P005, P006, P007, P008, P009, P010, P011, P012, P013, P014, P016,
    P017, P018, P019, P020, P021, P022, P023, P024, P025, P026, P029,
};
use crate::expression::{check as typed, Arg, Expression};
use crate::judgement::{self, Prop, Set};
use crate::location::Location;
use crate::model::{
    rest_type, Claim, Contract, Ensure, Fact, Function, Implements, Invariant, Kind, Law, Model,
    Part, Path, Record, Require, Rule, Signature, Source, Term, Tie, Use, REST,
};
use crate::simulation::{self, Op, Rational, Simulation, Type, Value};
use num_bigint::BigInt;
use std::collections::{BTreeMap, BTreeSet};

/// Where in the text: line and column, from 1. A column counts
/// characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub line: usize,
    pub column: usize,
}

/// Where a call is written, for the trace.
fn site_of(at: Pos) -> crate::simulation::Site {
    crate::simulation::Site { line: at.line as u32, column: at.column as u32 }
}

/// The text cannot be read as a model, at `at`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub code: Code,
    pub at: Pos,
    pub message: String,
}

/// `error[P003]: …`, then where, as rustc writes it without the text.
impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(
            f,
            "error[{}]: {}\n --> {}:{}",
            self.code, self.message, self.at.line, self.at.column
        )
    }
}

impl ParseError {
    /// As rustc writes it, with the line of `source` it is on and a
    /// caret under where: `file` names the text.
    ///
    /// ```text
    /// error[P003]: expected `;`, found `}`
    ///  --> fall.mitra:3:27
    ///   |
    /// 3 |     fn light() -> w: Real }
    ///   |                           ^
    /// ```
    pub fn render(&self, file: &str, source: &str) -> String {
        let line = source
            .lines()
            .nth(self.at.line.saturating_sub(1))
            .unwrap_or("");
        let number = self.at.line.to_string();
        let pad = " ".repeat(number.len());
        let caret = " ".repeat(self.at.column.saturating_sub(1));
        format!(
            "error[{}]: {}\n{pad}--> {file}:{}:{}\n{pad} |\n{number} | {line}\n{pad} | {caret}^\n",
            self.code, self.message, self.at.line, self.at.column
        )
    }
}

type Result<T> = std::result::Result<T, ParseError>;

pub(crate) fn error(code: Code, at: Pos, message: impl Into<String>) -> ParseError {
    ParseError {
        code,
        at,
        message: message.into(),
    }
}

/// A model from its text.
/// A `use std::…` reads Mitra's own standard model; a part no file
/// declares is left to `check` (`load` reads files).
pub fn parse(source: &str) -> Result<Model> {
    parse_with(source, &Settings::default())
}

/// `parse`, with these settings.
pub fn parse_with(source: &str, settings: &Settings) -> Result<Model> {
    files(source, None, settings).map_err(|l| l.error)
}

/// A proposition from its text, its paths whole (`stone::drop::falls`),
/// as a store of reviews writes it. `model` gives the records its
/// values are made of.
pub fn parse_prop(source: &str, model: &Model) -> Result<Prop> {
    let context = Context::of(model);
    let mut p = Parser::new(lex(source)?, Some(&context));
    let mut prop = p.prop()?;
    p.end()?;
    prop.define(&crate::model::defs_of(model));
    Ok(prop)
}

/// A row, `(6, 2) -> 3`: what a function takes, in order, and what it
/// gives. `model` gives the records its values are made of.
pub fn parse_row(source: &str, model: &Model) -> Result<(Vec<Value>, Value)> {
    let context = Context::of(model);
    let mut p = Parser::new(lex(source)?, Some(&context));
    let row = p.row()?;
    p.end()?;
    Ok(row)
}

// ---------------------------------------------------------------- words

/// The words the grammar uses. Most are keywords only where it uses
/// them, and names anywhere else (contextual, as in Swift and C#): a
/// field `by`, a parameter `from`, a function `record`.
pub const KEYWORDS: &[&str] = &[
    "subject",
    "environment",
    "record",
    "fn",
    "require",
    "ensure",
    "claim",
    "steps",
    "rule",
    "fact",
    "evals",
    "where",
    "at",
    "from",
    "by",
    "let",
    "in",
    "if",
    "else",
    "true",
    "false",
    "tie",
    "crate",
    "all",
    "any",
    "use",
    "impl",
    "for",
    "contract",
    "enum",
    "match",
    "type",
    "as",
];

/// The words that are never names, since an expression may begin with
/// them: `let`, `if`, `match`, a truth, a quantifier, a path from the
/// crate. A raw name writes one anyway, as Rust does: `r#match`.
pub const RESERVED: &[&str] = &[
    "let", "if", "else", "match", "true", "false", "all", "any", "crate",
];

/// The operations of a proof, by the word that writes them. Each is
/// an operation only when `(` or `[` follows it.
const PROOF_OPS: &[&str] = &[
    "join", "ponens", "tollens", "reductio", "instance", "witness", "cases", "intro", "point",
];

// ---------------------------------------------------------------- tokens

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tok {
    Word(String),
    /// A raw name, `r#by`: a name, whatever the word.
    Raw(String),
    Int(BigInt),
    Real(Rational),
    Str(String),
    /// `'a'`: one grapheme, as Swift's `Character` (the user's char,
    /// 2026-11-24): `'é'` written as e and an accent mark is one.
    Char(String),
    Sym(&'static str),
    End,
}

/// Longest first.
const SYMBOLS: &[&str] = &[
    "::", "->", "=>", "|-", "==", "!=", "<=", ">=", "&&", "||", "..", "{", "}", "(", ")", "[", "]",
    "++", ",", ";", ":", "=", "<", ">", "+", "-", "*", "/", "%", "!", ".", "|", "~", "#",
];

fn describe(t: &Tok) -> String {
    match t {
        Tok::Word(w) => format!("`{w}`"),
        Tok::Raw(w) => format!("`r#{w}`"),
        Tok::Int(n) => format!("`{n}`"),
        Tok::Real(_) => "a number".to_string(),
        Tok::Str(_) => "a string".to_string(),
        Tok::Char(c) => format!("`{}`", crate::print::char_literal(c)),
        Tok::Sym(s) => format!("`{s}`"),
        Tok::End => "the end of the text".to_string(),
    }
}

/// The escape after a `\\` in a string or a char, as Rust writes it:
/// `\\n`, `\\r`, `\\t`, `\\0`, `\\\\`, `\\'`, `\\"` and `\\u{1F600}`; the letter
/// and how many characters it took.
fn escape(after: &[char], at: Pos) -> Result<(char, usize)> {
    let nothing = "a `\\` that escapes nothing: `\\n`, `\\r`, `\\t`, `\\0`, `\\\\`, `\\'`, `\\\"` or `\\u{…}`";
    let letter = match after.first() {
        Some('n') => '\n',
        Some('r') => '\r',
        Some('t') => '\t',
        Some('0') => '\0',
        Some('\\') => '\\',
        Some('\'') => '\'',
        Some('"') => '"',
        Some('u') => {
            let close = after.iter().position(|c| *c == '}');
            let digits: String = match (after.get(1), close) {
                (Some('{'), Some(k)) => after[2..k].iter().filter(|c| **c != '_').collect(),
                _ => return Err(error(P001, at, "a `\\u` without its value: write `\\u{…}`, as `\\u{e9}`")),
            };
            let code = u32::from_str_radix(&digits, 16).ok().filter(|_| (1..=6).contains(&digits.len()));
            let Some(letter) = code.and_then(char::from_u32) else {
                let message = format!("`\\u{{{digits}}}` is no Unicode scalar value: one to six hexadecimal digits, at most 10FFFF, none from D800 to DFFF");
                return Err(error(P001, at, message));
            };
            let n = close.unwrap_or_default() + 1;
            return Ok((letter, n));
        }
        _ => return Err(error(P001, at, nothing)),
    };
    Ok((letter, 1))
}

pub(crate) fn lex(source: &str) -> Result<Vec<(Tok, Pos)>> {
    let chars: Vec<char> = source.chars().collect();
    let (mut i, mut line, mut column) = (0, 1, 1);
    let mut tokens: Vec<(Tok, Pos)> = Vec::new();
    // Moves on by `n` characters.
    let advance = |i: &mut usize, line: &mut usize, column: &mut usize, n: usize| {
        for _ in 0..n {
            if chars.get(*i) == Some(&'\n') {
                *line += 1;
                *column = 1;
            } else {
                *column += 1;
            }
            *i += 1;
        }
    };
    let digits = |from: usize| {
        let mut j = from;
        while chars.get(j).is_some_and(|c| c.is_ascii_digit()) {
            j += 1;
        }
        j
    };
    while i < chars.len() {
        let c = chars[i];
        let at = Pos { line, column };
        if c.is_whitespace() {
            advance(&mut i, &mut line, &mut column, 1);
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                advance(&mut i, &mut line, &mut column, 1);
            }
            continue;
        }
        // `r#by`: a raw name, as Rust writes one.
        let raw = c == 'r'
            && chars.get(i + 1) == Some(&'#')
            && chars
                .get(i + 2)
                .is_some_and(|c| c.is_alphabetic() || *c == '_');
        if raw {
            let mut j = i + 2;
            while chars
                .get(j)
                .is_some_and(|c| c.is_alphanumeric() || *c == '_')
            {
                j += 1;
            }
            let word: String = chars[i + 2..j].iter().collect();
            let n = j - i;
            advance(&mut i, &mut line, &mut column, n);
            tokens.push((Tok::Raw(word), at));
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let mut j = i;
            while chars
                .get(j)
                .is_some_and(|c| c.is_alphanumeric() || *c == '_')
            {
                j += 1;
            }
            let word: String = chars[i..j].iter().collect();
            {
                let n = j - i;
                advance(&mut i, &mut line, &mut column, n);
            }
            tokens.push((Tok::Word(word), at));
            continue;
        }
        if c.is_ascii_digit() {
            let j = digits(i);
            let whole: String = chars[i..j].iter().collect();
            let after_dot = matches!(tokens.last(), Some((Tok::Sym("."), _)));
            let next = |k: usize| chars.get(k).copied();
            let digit_at = |k: usize| next(k).is_some_and(|c| c.is_ascii_digit());
            if !after_dot && next(j) == Some('.') && digit_at(j + 1) {
                // A decimal: `9.81`.
                let k = digits(j + 1);
                let frac: String = chars[j + 1..k].iter().collect();
                let numer: BigInt = format!("{whole}{frac}").parse().unwrap_or_default();
                let denom = BigInt::from(10u32).pow(frac.len() as u32);
                let real = Rational::new(numer, denom).unwrap_or_else(|| Rational::integer(0));
                {
                    let n = k - i;
                    advance(&mut i, &mut line, &mut column, n);
                }
                tokens.push((Tok::Real(real), at));
            } else if !after_dot && next(j) == Some('/') && digit_at(j + 1) {
                // A fraction: `1/3`.
                let k = digits(j + 1);
                let numer: BigInt = whole.parse().unwrap_or_default();
                let denom: BigInt = chars[j + 1..k]
                    .iter()
                    .collect::<String>()
                    .parse()
                    .unwrap_or_default();
                let Some(real) = Rational::new(numer, denom) else {
                    return Err(error(P005, at, "a fraction with zero below"));
                };
                {
                    let n = k - i;
                    advance(&mut i, &mut line, &mut column, n);
                }
                tokens.push((Tok::Real(real), at));
            } else {
                {
                    let n = j - i;
                    advance(&mut i, &mut line, &mut column, n);
                }
                tokens.push((Tok::Int(whole.parse().unwrap_or_default()), at));
            }
            continue;
        }
        // `"abc"` and `'a'`, with Rust's escapes in both.
        if c == '"' || c == '\'' {
            let mut text = String::new();
            let mut j = i + 1;
            loop {
                match chars.get(j) {
                    None if c == '"' => return Err(error(P002, at, "a string that is not closed")),
                    None => return Err(error(P002, at, "a char that is not closed")),
                    Some(d) if *d == c => break,
                    Some('\\') => {
                        let here = Pos {
                            line,
                            column: column + (j - i),
                        };
                        let (escaped, n) = escape(&chars[j + 1..], here)?;
                        text.push(escaped);
                        j += 1 + n;
                    }
                    Some(c) => {
                        text.push(*c);
                        j += 1;
                    }
                }
            }
            {
                let n = j + 1 - i;
                advance(&mut i, &mut line, &mut column, n);
            }
            if c == '"' {
                tokens.push((Tok::Str(text), at));
                continue;
            }
            let graphemes = text.graphemes(true).count();
            if graphemes != 1 {
                let shown = crate::print::string(&text);
                let message = match graphemes {
                    0 => "a char that holds nothing: a char is one grapheme, as `'a'`".to_string(),
                    n => format!(
                        "a char holds one grapheme, and this holds {n}: write the text {shown}, or one grapheme"
                    ),
                };
                return Err(error(P029, at, message));
            }
            tokens.push((Tok::Char(text), at));
            continue;
        }
        let rest: String = chars[i..(i + 2).min(chars.len())].iter().collect();
        let Some(sym) = SYMBOLS.iter().find(|s| rest.starts_with(**s)) else {
            return Err(error(
                P001,
                at,
                format!("`{c}` starts nothing in the language"),
            ));
        };
        advance(&mut i, &mut line, &mut column, sym.chars().count());
        tokens.push((Tok::Sym(sym), at));
    }
    tokens.push((Tok::End, Pos { line, column }));
    Ok(tokens)
}

// ---------------------------------------------------------------- context

/// What the first reading learns: each record's type, the names of its
/// fields as declared (`None` when opaque), and the names of each part.
pub(crate) struct Context {
    records: BTreeMap<String, simulation::Record>,
    /// Each enum's type, its parameters open, and the parameters of each
    /// enum and record that has some.
    enums: BTreeMap<String, simulation::Enum>,
    params: BTreeMap<String, Vec<(String, simulation::Bound)>>,
    /// Each variant's name, and the enums that have one of that name.
    variants: BTreeMap<String, Vec<String>>,
    declared: BTreeMap<String, Option<Vec<String>>>,
    items: BTreeMap<String, BTreeSet<String>>,
    /// Who calls what: the functions of each part and contract, and each part's uses.
    pub(crate) calling: Calling,
    /// The model's functions, to type a call.
    simulation: Simulation,
    /// Each contract's functions, to type its claims' calls.
    contracts: BTreeMap<String, Simulation>,
    /// The functions of each contract, in its order: `impl C { … }` in a part.
    contract_functions: BTreeMap<String, Vec<String>>,
    /// Every part, by its whole path: `agree::Settings` inside `agree`.
    pub(crate) parts: BTreeSet<String>,
    /// The type parameters of each function that has some, by path.
    generics: BTreeMap<String, Vec<(String, simulation::Bound)>>,
    /// The parameters of each such function a contract bounds.
    generic_contracts: BTreeMap<String, Vec<(String, String)>>,
    /// Each contract's associated types.
    contract_types: BTreeMap<String, Vec<String>>,
    /// The associated types each part names, by part and contract.
    assoc: BTreeMap<(String, String), Vec<(String, Type)>>,
    /// Each contract that plain functions fulfil: its one function's type.
    fn_contracts: BTreeMap<String, crate::higher::FnContract>,
    /// The contracts each contract extends, at any depth.
    supers: BTreeMap<String, Vec<String>>,
}

impl Context {
    /// Whether contract `d` extends `c`: a type bounded by `d` is one `c` takes.
    pub(crate) fn extends(&self, d: &str, c: &str) -> bool {
        self.supers.get(d).is_some_and(|s| s.iter().any(|x| x == c))
    }
}

/// What a call written by a name alone, `light(h)`, names: the
/// functions of each part and contract, and each part's uses.
#[derive(Clone, Debug, Default)]
pub(crate) struct Calling {
    pub(crate) functions: BTreeMap<String, BTreeSet<String>>,
    pub(crate) uses: BTreeMap<String, Vec<Use>>,
    pub(crate) contracts: BTreeMap<String, BTreeSet<String>>,
    /// The methods, by path: functions taking `self` first.
    pub(crate) methods: BTreeSet<String>,
    /// Each name a part wrote alone and found through one of its uses:
    /// the part, the part the use reads, the name (A028).
    pub(crate) read: std::cell::RefCell<BTreeSet<(String, String, String)>>,
}

impl Calling {
    pub(crate) fn of(model: &Model) -> Calling {
        let mut calling = Calling::default();
        for part in &model.parts {
            let fns = calling.functions.entry(part.name.clone()).or_default();
            fns.extend(part.functions.iter().map(|f| f.name.clone()));
            calling.methods.extend(
                part.functions
                    .iter()
                    .filter(|f| f.takes.first().is_some_and(|(n, _)| n == "self"))
                    .map(|f| format!("{}::{}", part.name, f.name)),
            );
            let uses = calling.uses.entry(part.name.clone()).or_default();
            uses.extend(part.uses.iter().cloned());
        }
        for c in &model.contracts {
            let fns = calling.contracts.entry(c.name.clone()).or_default();
            fns.extend(c.functions.iter().map(|f| f.name.clone()));
        }
        calling
    }
    /// The function a call by `name` alone names, by its path: in a
    /// contract, its own; in a part, its own, else the one function of
    /// that name its uses read. `None` when none, or several.
    pub(crate) fn resolve(
        &self,
        part: Option<&str>,
        contract: Option<&str>,
        name: &str,
    ) -> Option<String> {
        if let Some(c) = contract {
            return self
                .contracts
                .get(c)
                .filter(|fs| fs.contains(name))
                .map(|_| format!("{c}::{name}"));
        }
        let part = part?;
        if self.functions.get(part).is_some_and(|fs| fs.contains(name)) {
            return Some(format!("{part}::{name}"));
        }
        let mut found: BTreeSet<String> = BTreeSet::new();
        let mut through = None;
        for u in self.uses.get(part).into_iter().flatten() {
            let from = u.part();
            if u.reads(from, name) && self.functions.get(from).is_some_and(|fs| fs.contains(name)) {
                found.insert(format!("{from}::{name}"));
                through = Some(from.to_string());
            }
        }
        match found.len() {
            1 => {
                if let Some(from) = through {
                    self.read.borrow_mut().insert((part.to_string(), from, name.to_string()));
                }
                found.pop_first()
            }
            _ => None,
        }
    }
}

impl Context {
    /// `e`, its variants written where a tree cut it (it holds itself
    /// there), its parameters given what `e` gives them.
    pub(crate) fn opened(&self, e: simulation::Enum) -> simulation::Enum {
        let Some(whole) = self.enums.get(&e.name).filter(|_| e.cut()) else {
            return e;
        };
        let given: BTreeMap<String, Type> = self
            .params
            .get(&e.name)
            .into_iter()
            .flatten()
            .map(|(n, _)| n.clone())
            .zip(e.args.iter().cloned())
            .collect();
        match Type::Enum(whole.clone()).given(&given) {
            Type::Enum(opened) => opened,
            _ => e,
        }
    }

    pub(crate) fn of(model: &Model) -> Context {
        let mut declared = BTreeMap::new();
        let mut fields = BTreeMap::new();
        let mut items: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut shapes = Shapes::default();
        let mut params = BTreeMap::new();
        let mut variants: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for part in &model.parts {
            let names = items.entry(part.name.clone()).or_default();
            for e in &part.enums {
                names.insert(e.name.clone());
                if !shapes.enums.contains_key(&e.name) && !fields.contains_key(&e.name) {
                    shapes.enums.insert(e.name.clone(), e.variants.clone());
                    shapes.enum_fields.insert(e.name.clone(), e.fields.clone());
                    params.insert(e.name.clone(), e.params.clone());
                    // A `Parts` enum's variants are its parts' names: found
                    // through its path or a `match` on it, never alone.
                    let parts = is_parts_part(model, part);
                    for (v, _) in e.variants.iter().filter(|_| !parts) {
                        variants.entry(v.clone()).or_default().push(e.name.clone());
                    }
                }
            }
            for r in &part.records {
                names.insert(r.name.clone());
                if !declared.contains_key(&r.name) && !shapes.enums.contains_key(&r.name) {
                    if !r.params.is_empty() {
                        params.insert(r.name.clone(), r.params.clone());
                    }
                    let names = r
                        .fields
                        .as_ref()
                        .map(|fs| fs.iter().map(|(n, _)| n.clone()).collect());
                    declared.insert(r.name.clone(), names);
                    fields.insert(r.name.clone(), r.fields.clone().unwrap_or_default());
                }
            }
            names.extend(part.functions.iter().map(|f| f.name.clone()));
            names.extend(part.requires.iter().map(|q| q.name.clone()));
            names.extend(part.ensures.iter().map(|e| e.name.clone()));
            names.extend(part.claims.iter().map(|c| c.name.clone()));
        }
        shapes.fields = fields;
        shapes.params = params.clone();
        let records = shapes
            .fields
            .keys()
            .map(|name| (name.clone(), record_of(name, &shapes, &[])))
            .collect();
        let enums = shapes
            .enums
            .keys()
            .map(|name| (name.clone(), enum_of(name, &shapes, &[])))
            .collect();
        // The signatures with each record and enum written out, so that
        // a call tells what its arguments are (`g(None)`).
        let followed = |calls: simulation::Calls| -> simulation::Calls {
            let callees = calls
                .iter()
                .map(|(path, c)| {
                    let mut c = c.clone();
                    for (_, t) in c.takes.iter_mut() {
                        *t = follow(t, &shapes, &[]);
                    }
                    c.gives = follow(&c.gives, &shapes, &[]);
                    (path.clone(), c)
                })
                .collect();
            simulation::Calls::with(callees).unwrap_or(calls)
        };
        let simulation = Simulation {
            calls: std::sync::Arc::new(followed(crate::model::signatures(model))),
        };
        let contracts: BTreeMap<String, Simulation> = model
            .contracts
            .iter()
            .map(|c| {
                let calls = std::sync::Arc::new(followed(crate::model::contract_calls_written(model, c)));
                (c.name.clone(), Simulation { calls })
            })
            .collect();
        let contract_functions = model
            .contracts
            .iter()
            .map(|c| {
                (
                    c.name.clone(),
                    c.functions.iter().map(|f| f.name.clone()).collect(),
                )
            })
            .collect();
        let parts = model.parts.iter().map(|p| p.name.clone()).collect();
        let generics = model
            .parts
            .iter()
            .flat_map(|p| {
                p.functions
                    .iter()
                    .filter(|f| !f.params.is_empty())
                    .map(move |f| (format!("{}::{}", p.name, f.name), f.params.clone()))
            })
            .collect();
        let generic_contracts = model
            .parts
            .iter()
            .flat_map(|p| {
                p.functions
                    .iter()
                    .filter(|f| !f.contracts.is_empty())
                    .map(move |f| (format!("{}::{}", p.name, f.name), f.contracts.clone()))
            })
            .collect();
        let contract_types = model.contracts.iter().map(|c| (c.name.clone(), c.types.clone())).collect();
        let assoc = model
            .parts
            .iter()
            .flat_map(|p| p.implements.iter().map(move |i| ((p.name.clone(), i.contract.clone()), i.assoc.clone())))
            .collect();
        Context {
            fn_contracts: crate::higher::fn_contracts(model),
            supers: model.contracts.iter().map(|c| (c.name.clone(), c.supers.clone())).collect(),
            generics,
            generic_contracts,
            contract_types,
            assoc,
            records,
            enums,
            params,
            variants,
            declared,
            items,
            calling: Calling::of(model),
            simulation,
            contracts,
            contract_functions,
            parts,
        }
    }
}

/// `part` added to `parts`: a part already there is reopened (an
/// extension, as Swift's): of the same kind, its items joined.
fn add_part(parts: &mut Vec<Part>, part: Part, at: Pos) -> Result<()> {
    let Some(was) = parts.iter_mut().find(|p| p.name == part.name) else {
        parts.push(part);
        return Ok(());
    };
    if was.kind != part.kind {
        let kind = |k: &Kind| match k {
            Kind::Subject => "a subject",
            Kind::Environment => "an environment",
        };
        let message = format!(
            "`{}` is {}, reopened here as {}: a part keeps its kind",
            part.name,
            kind(&was.kind),
            kind(&part.kind)
        );
        return Err(error(P012, at, message));
    }
    was.uses.extend(part.uses);
    was.records.extend(part.records);
    was.enums.extend(part.enums);
    was.functions.extend(part.functions);
    was.implements.extend(part.implements);
    was.requires.extend(part.requires);
    was.ensures.extend(part.ensures);
    was.claims.extend(part.claims);
    was.tests.extend(part.tests);
    was.worlds.extend(part.worlds);
    was.evals.extend(part.evals);
    for i in part.inner {
        if !was.inner.contains(&i) {
            was.inner.push(i);
        }
    }
    Ok(())
}

/// The records and enums being followed, outermost first: one met again
/// inside itself stops there, empty (check says M027). Cut at the first
/// repeat, not at a depth: `Node(Tree, Int, Tree)` doubles at each level.
type On<'a> = &'a [String];

/// What the first reading declares: each record's fields, each enum's
/// variants, and the parameters of each that has some, all as written.
#[derive(Default)]
struct Shapes {
    fields: BTreeMap<String, Vec<(String, Type)>>,
    enums: BTreeMap<String, Vec<(String, Vec<Type>)>>,
    /// The names each enum's variants give what they hold.
    enum_fields: BTreeMap<String, Vec<Vec<String>>>,
    params: BTreeMap<String, Vec<(String, simulation::Bound)>>,
}

impl Shapes {
    /// The parameters of `name`, open.
    fn open(&self, name: &str) -> Vec<Type> {
        self.params
            .get(name)
            .into_iter()
            .flatten()
            .map(|(n, b)| Type::Param {
                name: n.clone(),
                bound: *b,
            })
            .collect()
    }
}

/// The type of the record `name`, its fields' types followed, its
/// parameters open.
fn record_of(name: &str, shapes: &Shapes, on: On) -> simulation::Record {
    let inner = [on, &[name.to_string()]].concat();
    let fields = match shapes.fields.get(name) {
        Some(fs) if !on.iter().any(|n| n == name) => fs
            .iter()
            .map(|(n, t)| (n.clone(), follow(t, shapes, &inner)))
            .collect(),
        _ => vec![],
    };
    simulation::Record {
        name: name.to_string(),
        args: shapes.open(name),
        fields: fields.into(),
    }
}

/// The type of the enum `name`, what each variant holds followed, its
/// parameters open. One that holds itself stops there, with no variant.
fn enum_of(name: &str, shapes: &Shapes, on: On) -> simulation::Enum {
    let inner = [on, &[name.to_string()]].concat();
    let variants = match shapes.enums.get(name) {
        Some(vs) if !on.iter().any(|n| n == name) => vs
            .iter()
            .map(|(v, ts)| {
                (
                    v.clone(),
                    ts.iter().map(|t| follow(t, shapes, &inner)).collect(),
                )
            })
            .collect(),
        _ => vec![],
    };
    simulation::Enum {
        name: name.to_string(),
        args: shapes.open(name),
        variants: variants.into(),
        fields: shapes.enum_fields.get(name).cloned().unwrap_or_default().into(),
    }
}

/// `t`, each record and enum it names by name written out: the first
/// reading cannot tell one from the other, nor their fields.
fn follow(t: &Type, shapes: &Shapes, on: On) -> Type {
    let given = |name: &str, args: &[Type]| -> BTreeMap<String, Type> {
        let params = shapes.params.get(name).cloned().unwrap_or_default();
        params
            .iter()
            .map(|(n, _)| n.clone())
            .zip(args.iter().map(|a| follow(a, shapes, on)))
            .collect()
    };
    match t {
        Type::Record(r) if r.name.is_empty() => Type::Record(simulation::Record {
            name: String::new(),
            args: vec![],
            fields: r
                .fields
                .iter()
                .map(|(n, t)| (n.clone(), follow(t, shapes, on)))
                .collect(),
        }),
        Type::Record(simulation::Record { name, args, .. })
        | Type::Enum(simulation::Enum { name, args, .. }) => {
            let open = match shapes.enums.contains_key(name) {
                true => Type::Enum(enum_of(name, shapes, on)),
                false => Type::Record(record_of(name, shapes, on)),
            };
            open.given(&given(name, args))
        }
        Type::Seq(t) => Type::Seq(Box::new(follow(t, shapes, on))),
        other => other.clone(),
    }
}

/// A parameter a variant could not tell yet, `?T`: settled by where the
/// value goes (`Parser::settle`), else P009.
fn hole(name: &str) -> Type {
    Type::Param {
        name: format!("?{name}"),
        bound: simulation::Bound::Any,
    }
}

/// `t` names a parameter not told yet.
/// The type of `e` where its parameters may not be told yet: a variant
/// or a sequence as written, `Some([])`, or what a fold starting from one
/// carries.
fn shape(e: &E) -> Option<Type> {
    match e {
        Expression::Apply(Op::Variant(e, _), _) => Some(Type::Enum(e.clone())),
        Expression::Apply(Op::Seq(t), _) => Some(Type::Seq(Box::new(t.clone()))),
        Expression::Apply(Op::Fold, args) if args.len() == 3 => shape(&args[1].body),
        _ => None,
    }
}

fn holed(t: &Type) -> bool {
    match t {
        Type::Param { name, .. } => name.starts_with('?'),
        Type::Record(r) => r.args.iter().any(holed) || r.fields.iter().any(|(_, t)| holed(t)),
        Type::Enum(e) => e.args.iter().any(holed),
        Type::Seq(t) => holed(t),
        _ => false,
    }
}

/// Each parameter not told yet among `open`, as the type at its place in
/// `told`.
fn told_by(open: &[Type], told: &[Type]) -> BTreeMap<String, Type> {
    open.iter()
        .zip(told)
        .filter_map(|(a, b)| match a {
            Type::Param { name, .. } if name.starts_with('?') => Some((name.clone(), b.clone())),
            _ => None,
        })
        .collect()
}

/// A value of `v`'s variants and records, each parameter not told taken
/// from `want`, the type it goes to.
/// Whether `t`, written with whole literals, is `w` with a machine type
/// in their place.
fn machine_of(t: &Type, w: &Type) -> bool {
    match (t, w) {
        (Type::Int, Type::Machine(_)) => true,
        (Type::Seq(t), Type::Seq(w)) => machine_of(t, w),
        _ => false,
    }
}

/// `e`, an arithmetic of machine integers and whole literals, with each
/// literal of the machine type `m`.
/// Whether `e` is whole literals only, `1` or `2 * 3`.
fn whole_literal(e: &E) -> bool {
    match e {
        Expression::Apply(Op::Int(_), a) => a.is_empty(),
        Expression::Apply(Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem, a) => {
            a.len() == 2 && a.iter().all(|a| a.binds.is_empty() && whole_literal(&a.body))
        }
        _ => false,
    }
}

fn fixed_literals(e: E, m: simulation::Machine) -> E {
    match e {
        Expression::Apply(Op::Int(n), a) if a.is_empty() => Expression::Apply(Op::Fixed(m, n), vec![]),
        Expression::Apply(op @ (Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem), args) => Expression::Apply(
            op,
            args.into_iter().map(|a| Arg { binds: a.binds, body: fixed_literals(a.body, m) }).collect(),
        ),
        other => other,
    }
}

/// Whether arguments `told` by whole literals (`Option<integer>` of
/// `Some(4)`) are those `want`s, with a machine integer where the
/// literal stood (`Option<i64>`).
fn machine_args(told: &[Type], want: &[Type]) -> bool {
    told.len() == want.len() && told.iter().zip(want).all(|(t, w)| t == w || machine_of(t, w)) && told.iter().zip(want).any(|(t, w)| machine_of(t, w))
}

pub(crate) fn settle_value(v: Value, want: &Type) -> Value {
    match (v, want) {
        // `_`: any value of the type it goes to.
        (Value::Any(t), want) if holed(&t) => Value::Any(want.clone()),
        // `#a`: one value of the type it goes to.
        (Value::Named(t, n), want) if holed(&t) && named_as(&t, want) => {
            Value::Named(want.clone(), n)
        }
        // Inside an enum that holds itself, the inner one is written with
        // no variant (`enum_of`): its arguments tell the value's own
        // parameters.
        (Value::Variant(e, i, holds), Type::Enum(w))
            if w.name == e.name
                && w.variants.is_empty()
                && !e.variants.is_empty()
                && e.args.len() == w.args.len()
                && !holed(want) =>
        {
            let whole = Type::Enum(e.clone()).given(&told_by(&e.args, &w.args));
            settle_value(Value::Variant(e, i, holds), &whole)
        }
        (Value::Variant(e, i, holds), Type::Enum(w))
            if w.name == e.name && w.variants.len() == e.variants.len() =>
        {
            let ts = w
                .variants
                .get(i)
                .map(|(_, ts)| ts.clone())
                .unwrap_or_default();
            let holds = match ts.len() == holds.len() {
                true => holds
                    .into_iter()
                    .zip(&ts)
                    .map(|(v, t)| settle_value(v, t))
                    .collect(),
                false => holds,
            };
            match (holed(&Type::Enum(e.clone())) && !holed(want)) || machine_args(&e.args, &w.args) {
                true => Value::Variant(w.clone(), i, holds),
                false => Value::Variant(e, i, holds),
            }
        }
        // A record cut where a tree holds it: its arguments tell it.
        (Value::Record(r, vs), Type::Record(w))
            if w.name == r.name
                && w.fields.is_empty()
                && !r.fields.is_empty()
                && r.args.len() == w.args.len()
                && !holed(want) =>
        {
            let whole = Type::Record(r.clone()).given(&told_by(&r.args, &w.args));
            settle_value(Value::Record(r, vs), &whole)
        }
        (Value::Record(r, vs), Type::Record(w))
            if r.name == w.name && vs.len() == w.fields.len() =>
        {
            let vs = vs
                .into_iter()
                .zip(&w.fields)
                .map(|(v, (_, t))| settle_value(v, t))
                .collect();
            match (holed(&Type::Record(r.clone())) && !holed(want)) || machine_args(&r.args, &w.args) {
                true => Value::Record(w.clone(), vs),
                // A tuple printed with no labels, `(s, r)`, where one with
                // labels goes, `(store: S, reply: R)`: by place.
                false if r.name.is_empty() && r.fields.iter().zip(w.fields.iter()).any(|((a, _), (b, _))| a != b) => {
                    let fields = w.fields.iter().zip(r.fields.iter()).map(|((n, _), (_, t))| (n.clone(), t.clone())).collect();
                    Value::Record(simulation::Record { fields, ..r }, vs)
                }
                false => Value::Record(r, vs),
            }
        }
        // Known in part (`Tests { run: 3, .. }`): each field it knows, as
        // a whole record's.
        (Value::Partial(r, vs), Type::Record(w)) if r.name == w.name && vs.len() == w.fields.len() => {
            let vs = vs.into_iter().zip(&w.fields).map(|(v, (_, t))| v.map(|v| settle_value(v, t))).collect();
            Value::Partial(r, vs)
        }
        (Value::Seq(t, holds), Type::Seq(w)) => {
            let holds: Vec<Value> = holds.into_iter().map(|v| settle_value(v, w)).collect();
            // Whole literals of a machine type: the sequence is of it.
            let machine = machine_of(&t, w);
            match (holed(&t) && !holed(w)) || machine {
                true => Value::Seq((**w).clone(), holds),
                false => Value::Seq(t, holds),
            }
        }
        // A whole number written where a machine integer goes is one, when
        // in its range (dry run, choice P2).
        (Value::Int(n), Type::Machine(m)) if m.holds(&n) => Value::Fixed(*m, n),
        (v, _) => v,
    }
}

/// Whether `#a`, of the type `t` written before it (`T::#a`) or none,
/// goes where `want` is.
fn named_as(t: &Type, want: &Type) -> bool {
    let Type::Param { name, .. } = t else {
        return true;
    };
    match name.strip_prefix("?#") {
        Some("") | None => true,
        Some(written) => match want {
            Type::Param { name, .. } => name == written,
            Type::Record(r) => r.name == written,
            _ => false,
        },
    }
}

/// The first variant in `v` whose type is not told, by its name.
fn untold(v: &Value) -> Option<String> {
    match v {
        Value::Variant(e, i, holds) => match holed(&Type::Enum(e.clone())) {
            true => e.variants.get(*i).map(|(n, _)| n.clone()),
            false => holds.iter().find_map(untold),
        },
        Value::Record(r, _) if r.args.iter().any(holed) => Some(r.name.clone()),
        Value::Record(_, vs) => vs.iter().find_map(untold),
        Value::Partial(_, vs) => vs.iter().flatten().find_map(untold),
        Value::Named(t, n) if holed(t) => Some(format!("#{n}")),
        Value::Seq(t, vs) => vs
            .iter()
            .find_map(untold)
            .or_else(|| holed(t).then(|| "[]".to_string())),
        _ => None,
    }
}

/// The first call in `e` to a function with type parameters one of
/// which is not told: its path, and the parameter.
fn untold_generic(e: &E) -> Option<(String, String, simulation::Site)> {
    let Expression::Apply(op, args) = e else {
        return None;
    };
    if let Op::Generic(f, given, site) = op {
        if let Some((p, _)) = given.iter().find(|(_, t)| holed(t)) {
            return Some((f.clone(), p.clone(), *site));
        }
    }
    args.iter().find_map(|a| untold_generic(&a.body))
}

/// The first call in `e` to a function with a parameter a contract
/// bounds, given a type that does not fulfil it: the path, the
/// parameter, the contract, the type. A parameter of the caller's own
/// fulfils it when the caller bounds it by the same contract.
fn unbound(
    e: &E,
    context: &Context,
    own: &[(String, String)],
) -> Option<(String, String, String, Type, simulation::Site)> {
    let Expression::Apply(op, args) = e else {
        return None;
    };
    if let Op::Generic(f, given, site) = op {
        for (p, c) in context.generic_contracts.get(f).into_iter().flatten() {
            let Some((_, t)) = given.iter().find(|(q, _)| q == p) else {
                continue;
            };
            let fulfils = match t {
                Type::Record(simulation::Record { name, .. }) | Type::Enum(simulation::Enum { name, .. }) => {
                    context.assoc.contains_key(&(name.clone(), c.clone()))
                }
                Type::Param { name, .. } if name.starts_with('?') => true,
                Type::Param { name, .. } => own.iter().any(|(q, d)| q == name && (d == c || context.extends(d, c))),
                _ => false,
            };
            if !fulfils {
                return Some((f.clone(), p.clone(), c.clone(), t.clone(), *site));
            }
        }
    }
    args.iter().find_map(|a| unbound(&a.body, context, own))
}

/// The first call in `e` to a function with a parameter bounded by a
/// contract, at a part whose `impl` names an associated type other than
/// the one the call's arguments give it (finding 46 E9): the path, the
/// parameter, the part, the associated type, what the impl names, what
/// the call gives, and where.
#[allow(clippy::type_complexity)]
fn misassoc(
    e: &E,
    context: &Context,
) -> Option<(String, String, String, String, Type, Type, simulation::Site)> {
    let Expression::Apply(op, args) = e else {
        return None;
    };
    if let Op::Generic(f, given, site) = op {
        for (p, c) in context.generic_contracts.get(f).into_iter().flatten() {
            let Some((_, t)) = given.iter().find(|(q, _)| q == p) else {
                continue;
            };
            let (Type::Record(simulation::Record { name, .. }) | Type::Enum(simulation::Enum { name, .. })) = t
            else {
                continue;
            };
            for (x, named) in context.assoc.get(&(name.clone(), c.clone())).into_iter().flatten() {
                let whole = format!("{p}::{x}");
                if let Some((_, got)) = given.iter().find(|(q, _)| *q == whole) {
                    // As written: an impl's type may be read before its variants are.
                    if !holed(got) && crate::print::type_(got) != crate::print::type_(named) {
                        return Some((f.clone(), p.clone(), name.clone(), x.clone(), named.clone(), got.clone(), *site));
                    }
                }
            }
        }
    }
    args.iter().find_map(|a| misassoc(&a.body, context))
}

/// The first call in `e` to a function with type parameters giving one
/// a type its bound refuses: the path, the parameter and the type.
fn misbound(
    e: &E,
    generics: &BTreeMap<String, Vec<(String, simulation::Bound)>>,
) -> Option<(String, String, Type, simulation::Site)> {
    let Expression::Apply(op, args) = e else {
        return None;
    };
    if let Op::Generic(f, given, site) = op {
        let bounds = generics.get(f).cloned().unwrap_or_default();
        for ((p, t), (_, b)) in given.iter().zip(&bounds) {
            if !holed(t) && !b.admits(t) {
                return Some((f.clone(), p.clone(), t.clone(), *site));
            }
        }
    }
    args.iter().find_map(|a| misbound(&a.body, generics))
}

/// The first variant `e` makes whose type is not told, by its name.
fn untold_in(e: &E) -> Option<String> {
    let Expression::Apply(op, args) = e else {
        return None;
    };
    if let Op::Variant(en, i) = op {
        if holed(&Type::Enum(en.clone())) {
            return en.variants.get(*i).map(|(n, _)| n.clone());
        }
    }
    if let Op::Hole(t) = op {
        if holed(t) {
            return Some("_".to_string());
        }
    }
    if let Op::Generic(f, given, _) = op {
        if given.iter().any(|(_, t)| holed(t)) {
            return Some(f.rsplit("::").next().unwrap_or(f).to_string());
        }
    }
    // A record's own hole, not one only a field's variant has.
    if let Op::Make(r) = op {
        if r.args.iter().any(holed) {
            return Some(r.name.clone());
        }
    }
    let inside = args.iter().find_map(|a| untold_in(&a.body));
    // A sequence of a type nothing tells: `[]`, or `[None]`.
    match op {
        Op::Seq(t) if inside.is_none() && holed(t) => Some("[]".to_string()),
        _ => inside,
    }
}

/// What a variant holds, against what it was given: P007's message.
/// What an arm `V { x, y: b, .. }` binds, in the order variant `i` of
/// `e` holds its `fields`: each field's name, `_` for one `..` skips.
/// One place of a tuple pattern (gap 33): any value, perhaps bound to a
/// name; or a variant, by its place in its enum, with what it holds bound.
#[derive(Clone, Debug)]
enum Place {
    Any(Option<String>),
    Variant(usize, Vec<String>),
}

/// The arms of a tuple `match` as `match`es of one place each (gap 33):
/// the rows still open (`open`, in order), the places left. The first
/// row whose places are all `_` is taken, and marked `used`. Err names
/// a case no arm matches, as a pattern (`(Device, Webapp)`).
fn tuple_arms(
    places: &[E],
    enums: &[Option<simulation::Enum>],
    rows: &[(Pos, Vec<Place>, E)],
    open: &[usize],
    used: &mut [bool],
    chosen: &mut Vec<String>,
    taken: &mut BTreeSet<String>,
) -> std::result::Result<E, String> {
    let k = chosen.len();
    let missed = |chosen: &[String]| {
        let mut shown: Vec<String> = chosen.to_vec();
        shown.extend((chosen.len()..places.len()).map(|_| "_".to_string()));
        format!("`({})`", shown.join(", "))
    };
    let Some(&first) = open.first() else {
        return Err(missed(chosen));
    };
    // A name a place binds: `let n = place` around what the row gives.
    let bound = |row: usize, body: E, upto: usize| {
        (0..upto).rev().fold(body, |b, j| match &rows[row].1[j] {
            Place::Any(Some(n)) => Expression::Apply(
                Op::Let,
                vec![Arg { binds: vec![], body: places[j].clone() }, Arg { binds: vec![n.clone()], body: b }],
            ),
            _ => b,
        })
    };
    if k == places.len() {
        used[first] = true;
        return Ok(bound(first, rows[first].2.clone(), places.len()));
    }
    let Some(e) = enums[k].as_ref().filter(|_| open.iter().any(|r| matches!(rows[*r].1[k], Place::Variant(..)))) else {
        chosen.push("_".to_string());
        let tree = tuple_arms(places, enums, rows, open, used, chosen, taken);
        chosen.pop();
        return tree;
    };
    let mut arms = vec![Arg { binds: vec![], body: places[k].clone() }];
    for (i, (v, held)) in e.variants.iter().enumerate() {
        let here: Vec<usize> = open
            .iter()
            .copied()
            .filter(|r| match &rows[*r].1[k] {
                Place::Variant(j, _) => *j == i,
                Place::Any(_) => true,
            })
            .collect();
        // What the variant holds: bound to the names of its first row
        // that writes them, unless another row reads such a name of its
        // own; else to new names, each row binding its own after.
        // Each place: the first name a row writes there, else `_`.
        let mut binds: Vec<String> = vec!["_".to_string(); held.len()];
        for r in &here {
            if let Place::Variant(_, mine) = &rows[*r].1[k] {
                for (b, m) in binds.iter_mut().zip(mine) {
                    if b == "_" && m != "_" {
                        *b = m.clone();
                    }
                }
            }
        }
        // A row that reads such a name of its own (from around, or bound
        // to another place) would see the arm's: new names then.
        let clash = here.iter().any(|r| {
            let own: Vec<&String> = match &rows[*r].1[k] {
                Place::Variant(_, mine) => mine.iter().collect(),
                _ => vec![],
            };
            binds.iter().enumerate().any(|(j, b)| {
                b != "_" && own.get(j) != Some(&b) && crate::expression::free(&rows[*r].2).contains(b)
            })
        });
        if clash {
            for b in binds.iter_mut().filter(|b| *b != "_") {
                let mut j = 0;
                *b = loop {
                    let f = format!("{b}_{j}");
                    if taken.insert(f.clone()) {
                        break f;
                    }
                    j += 1;
                };
            }
        }
        // Rows whose names differ from the arm's: `let mine = arm's`
        // around that row's own body.
        let mut sub: Vec<(Pos, Vec<Place>, E)> = rows.to_vec();
        for r in &here {
            if let Place::Variant(_, mine) = &rows[*r].1[k] {
                for (m, a) in mine.iter().zip(&binds) {
                    if m != a && m != "_" {
                        let body = std::mem::replace(&mut sub[*r].2, Expression::Name(String::new()));
                        sub[*r].2 = Expression::Apply(
                            Op::Let,
                            vec![Arg { binds: vec![], body: Expression::Name(a.clone()) }, Arg { binds: vec![m.clone()], body }],
                        );
                    }
                }
            }
        }
        chosen.push(v.clone());
        let tree = tuple_arms(places, enums, &sub, &here, used, chosen, taken)?;
        chosen.pop();
        arms.push(Arg { binds, body: tree });
    }
    Ok(Expression::Apply(Op::Match(e.clone()), arms))
}

fn field_binds(
    e: &simulation::Enum,
    i: usize,
    fields: &[String],
    pairs: Vec<(String, String)>,
    rest: bool,
) -> std::result::Result<Vec<String>, String> {
    let v = &e.variants[i].0;
    for (k, (f, _)) in pairs.iter().enumerate() {
        if !fields.contains(f) {
            let names: Vec<String> = fields.iter().map(|f| format!("`{f}`")).collect();
            return Err(format!("`{v}` has no field `{f}`: it names {}", names.join(", ")));
        }
        if pairs[..k].iter().any(|(g, _)| g == f) {
            return Err(format!("`{f}` of `{v}` is bound twice"));
        }
    }
    let mut binds = vec![];
    for f in fields {
        match pairs.iter().find(|(g, _)| g == f) {
            Some((_, b)) => binds.push(b.clone()),
            None if rest => binds.push("_".to_string()),
            None => return Err(format!("`{v} {{ … }}` does not bind `{f}`: bind it, or write `..` for the fields not read")),
        }
    }
    Ok(binds)
}

fn holds_message(e: &simulation::Enum, i: usize, given: usize) -> String {
    let (v, ts) = &e.variants[i];
    if let Some(fields) = e.fields_of(i) {
        let shown: Vec<String> = fields.iter().zip(ts.iter()).map(|(f, t)| format!("{f}: {}", crate::print::type_(t))).collect();
        return format!("`{v}` of `{}` names what it holds: write `{v} {{ {} }}`", e.name, shown.join(", "));
    }
    let shown: Vec<String> = ts.iter().map(crate::print::type_).collect();
    match ts.is_empty() {
        true => format!("`{v}` of `{}` holds nothing: write `{v}`", e.name),
        false => format!(
            "`{v}` of `{}` holds {} value{}, `{v}({})`, and is given {given}",
            e.name,
            ts.len(),
            if ts.len() == 1 { "" } else { "s" },
            shown.join(", ")
        ),
    }
}

/// The type of a value: a record's is the one it carries.
pub(crate) fn type_of(v: &Value) -> Type {
    match v {
        Value::Fn(_) => Type::Fn(vec![], Box::new(Type::Param { name: "?".to_string(), bound: simulation::Bound::Any })),
        Value::Truth(_) => Type::Truth,
        Value::Int(_) => Type::Int,
        Value::Real(_) => Type::Real,
        Value::Record(r, _) | Value::Partial(r, _) => Type::Record(r.clone()),
        Value::Variant(e, _, _) => Type::Enum(e.clone()),
        Value::Seq(t, _) => Type::Seq(Box::new(t.clone())),
        Value::Text(_) => Type::Encoded(Box::new(Type::Char)),
        Value::Char(_) => Type::Char,
        Value::Byte(_) => Type::Byte,
        Value::Fixed(m, _) => Type::Machine(*m),
        Value::Unknown(_) => Type::Param {
            name: "?".to_string(),
            bound: simulation::Bound::Any,
        },
        Value::Any(t) => t.clone(),
        Value::Named(t, _) => t.clone(),
    }
}

// ---------------------------------------------------------------- parser

type E = Expression<Op>;
type J = Expression<judgement::Op>;

/// The names in scope of a simulation expression, the nearest last;
/// `None` when the type of what a `let` binds cannot be told.
type Env = Vec<(String, Option<Type>)>;

fn apply<O>(op: O, args: Vec<Expression<O>>) -> Expression<O> {
    let args = args.into_iter().map(|body| Arg {
        binds: vec![],
        body,
    });
    Expression::Apply(op, args.collect())
}

pub(crate) struct Parser<'c> {
    tokens: Vec<(Tok, Pos)>,
    i: usize,
    /// `None` on the first reading.
    context: Option<&'c Context>,
    /// Every part of the model by its whole path, when known before the
    /// context: on the second half of the first reading.
    known: Option<&'c BTreeSet<String>>,
    /// The part being read.
    part: Option<String>,
    ties: Vec<Tie>,
    /// In the condition of an `if`, as in Rust: `R { … }` must be in
    /// parentheses there.
    no_record: bool,
    /// The contract being read, and its type parameters.
    contract: Option<String>,
    /// The type parameters of the function being read a contract bounds.
    bounds: Vec<(String, String)>,
    params: Vec<(String, simulation::Bound)>,
    /// Each part a `use` reads, whether through `std::`, and where.
    reads: Vec<Read>,
    /// How deep the text nests here, and how deep it may (P011).
    depth: usize,
    budget: usize,
    /// Reading what the code printed (`mitra: row`): a record with `..`
    /// is printed whole, and read known in part.
    pub(crate) printed: bool,
    /// Reading a claim: `all x: T { p }` is written only there.
    quantified: bool,
    /// `steps from start;` read in a `where`, until its function takes it.
    steps_from: Option<(Vec<String>, Pos)>,
    /// The built-ins this text names a function of its own after
    /// (`fn within`, `use location::within`): there, the model's wins.
    shadowed: BTreeSet<String>,
}

/// The functions written as built-ins: `within(a, b, tolerance)` and
/// `until(start, done) { next }`.
const BUILT_INS: &[&str] = &["within", "until"];

/// The built-ins a text declares or uses a function of the same name.
fn shadowed(tokens: &[(Tok, Pos)]) -> BTreeSet<String> {
    let word = |k: usize| match tokens.get(k).map(|t| &t.0) {
        Some(Tok::Word(w) | Tok::Raw(w)) => Some(w.as_str()),
        _ => None,
    };
    let mut found = BTreeSet::new();
    for k in 0..tokens.len() {
        let Some(w) = word(k) else { continue };
        if !BUILT_INS.contains(&w) {
            continue;
        }
        let declared = word(k.wrapping_sub(1)) == Some("fn");
        let used = k >= 2
            && tokens[k - 1].0 == Tok::Sym("::")
            && (0..k)
                .rev()
                .take_while(|j| tokens[*j].0 != Tok::Sym(";"))
                .any(|j| word(j) == Some("use"));
        if declared || used {
            found.insert(w.to_string());
        }
    }
    found
}

impl<'c> Parser<'c> {
    pub(crate) fn new(tokens: Vec<(Tok, Pos)>, context: Option<&'c Context>) -> Parser<'c> {
        Parser {
            shadowed: shadowed(&tokens),
            tokens,
            i: 0,
            context,
            known: None,
            part: None,
            ties: vec![],
            no_record: false,
            contract: None,
            bounds: vec![],
            params: vec![],
            reads: vec![],
            depth: 0,
            budget: Settings::default().depth,
            printed: false,
            quantified: false,
            steps_from: None,
        }
    }

    /// This parser, knowing every part by its whole path.
    fn knowing(mut self, known: &'c BTreeSet<String>) -> Parser<'c> {
        self.known = Some(known);
        self
    }

    /// This parser, nesting at most `depth` levels.
    fn budget(mut self, depth: usize) -> Parser<'c> {
        self.budget = depth;
        self
    }

    /// `f`, one level deeper: past the budget, P011 instead, never a
    /// stack that overflows.
    fn deeper<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth >= self.budget {
            let message = format!(
                "the text nests deeper than {} levels here, the parser's depth budget (`parse::Settings::depth`)",
                self.budget
            );
            return Err(error(P011, self.pos(), message));
        }
        self.depth += 1;
        let r = f(self);
        self.depth -= 1;
        r
    }

    // ------------------------------------------------ tokens

    pub(crate) fn peek(&self) -> &Tok {
        &self.tokens[self.i.min(self.tokens.len() - 1)].0
    }
    fn peek_at(&self, k: usize) -> &Tok {
        &self.tokens[(self.i + k).min(self.tokens.len() - 1)].0
    }
    pub(crate) fn pos(&self) -> Pos {
        self.tokens[self.i.min(self.tokens.len() - 1)].1
    }
    pub(crate) fn bump(&mut self) -> Tok {
        let t = self.peek().clone();
        if self.i < self.tokens.len() - 1 {
            self.i += 1;
        }
        t
    }
    pub(crate) fn is(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Sym(x) if *x == s)
    }
    pub(crate) fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Tok::Word(x) if x == w)
    }
    pub(crate) fn eat(&mut self, s: &str) -> bool {
        let here = self.is(s);
        if here {
            self.bump();
        }
        here
    }
    pub(crate) fn eat_word(&mut self, w: &str) -> bool {
        let here = self.is_word(w);
        if here {
            self.bump();
        }
        here
    }
    pub(crate) fn expected<T>(&self, what: &str) -> Result<T> {
        let found = describe(self.peek());
        Err(error(
            P003,
            self.pos(),
            format!("expected {what}, found {found}"),
        ))
    }
    pub(crate) fn expect(&mut self, s: &str) -> Result<()> {
        match self.eat(s) {
            true => Ok(()),
            false => self.expected(&format!("`{s}`")),
        }
    }
    pub(crate) fn expect_word(&mut self, w: &str) -> Result<()> {
        match self.eat_word(w) {
            true => Ok(()),
            false => self.expected(&format!("`{w}`")),
        }
    }
    pub(crate) fn end(&mut self) -> Result<()> {
        match self.peek() {
            Tok::End => Ok(()),
            _ => self.expected("the end of the text"),
        }
    }
    /// A name: a word that is not reserved, or any word written raw,
    /// `r#by`.
    pub(crate) fn name(&mut self) -> Result<String> {
        match self.peek().clone() {
            Tok::Raw(w) => {
                self.bump();
                Ok(w)
            }
            Tok::Word(w) if !RESERVED.contains(&w.as_str()) => {
                self.bump();
                Ok(w)
            }
            Tok::Word(w) => {
                let at = self.pos();
                Err(error(
                    P003,
                    at,
                    format!("expected a name, found `{w}`: `{w}` is reserved, and a raw name writes it, `r#{w}`"),
                ))
            }
            _ => self.expected("a name"),
        }
    }
    pub(crate) fn string(&mut self) -> Result<String> {
        match self.peek().clone() {
            Tok::Str(s) => {
                self.bump();
                Ok(s)
            }
            _ => self.expected("a string"),
        }
    }
    /// `a, b, c` up to `close`, a comma after the last allowed.
    pub(crate) fn list<T>(
        &mut self,
        close: &str,
        mut item: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        let mut items = vec![];
        while !self.is(close) {
            items.push(item(self)?);
            if !self.eat(",") {
                break;
            }
        }
        self.expect(close)?;
        Ok(items)
    }

    // ------------------------------------------------ paths

    /// `a::b::c`, as written; `crate::` first says it is whole.
    pub(crate) fn raw_path(&mut self) -> Result<Vec<String>> {
        let at = self.pos();
        let mut names = vec![match self.eat_word("crate") {
            true => "crate".to_string(),
            false => self.name()?,
        }];
        // `f::<integer>`: the types after `::<` are the call's.
        while self.is("::") && !matches!(self.peek_at(1), Tok::Sym("<") | Tok::Sym("#")) {
            self.bump();
            names.push(self.name()?);
        }
        if names == ["crate"] {
            return self.expected("`::`");
        }
        self.whole(names, at)
    }
    /// Every part by its whole path, once it is known.
    fn known_parts(&self) -> Option<&BTreeSet<String>> {
        self.context.map(|c| &c.parts).or(self.known)
    }
    /// A path as written, its part named whole, as the first of its names
    /// (`agree::Settings`, then what is in it). A name alone is looked up
    /// in the part being read, then in each part around it, out to the
    /// model, as Swift's nested types are; found at two of them, P017:
    /// nothing hides anything. `crate::` first is read from the model.
    /// What names no part is left as written.
    fn whole(&self, mut names: Vec<String>, at: Pos) -> Result<Vec<String>> {
        let Some(known) = self.known_parts() else {
            return Ok(names);
        };
        // `crate::` first is read from the model, as written.
        if names[0] == "crate" {
            return Ok(names);
        }
        // An item of the part being read is its own: `resolve` reads it.
        let local = self
            .context
            .zip(self.part.as_ref())
            .is_some_and(|(c, part)| {
                c.items
                    .get(part)
                    .is_some_and(|items| items.contains(&names[0]))
            });
        if local {
            return Ok(names);
        }
        let mut scopes: Vec<String> = Vec::new();
        let mut scope = self.part.clone();
        while let Some(s) = scope {
            scope = s.rsplit_once("::").map(|(outer, _)| outer.to_string());
            scopes.push(s);
        }
        let mut found: Vec<String> = scopes
            .iter()
            .map(|s| format!("{s}::{}", names[0]))
            .chain([names[0].clone()])
            .filter(|full| known.contains(full))
            .collect();
        // A part its part uses whole, `use A::B;`, by its own name `B`.
        let used = self
            .context
            .zip(self.part.as_ref())
            .and_then(|(c, part)| c.calling.uses.get(part));
        for u in used.into_iter().flatten() {
            if let Use::Names {
                part, names: read, ..
            } = u
            {
                let whole = read.len() == 1 && read[0] == *part;
                if whole && crate::model::own(part) == names[0] && !found.contains(part) {
                    found.push(part.clone());
                    if let (Some(c), Some(me)) = (self.context, &self.part) {
                        c.calling.read.borrow_mut().insert((me.clone(), part.clone(), names[0].clone()));
                    }
                }
            }
        }
        let mut part = match found.as_slice() {
            [] => return Ok(names),
            [one] => one.clone(),
            several => {
                let all: Vec<String> = several.iter().map(|p| format!("`{p}`")).collect();
                let message = format!(
                    "`{}` names {}: nothing hides another; write the whole path",
                    names[0],
                    all.join(" and ")
                );
                return Err(error(P017, at, message));
            }
        };
        let mut rest = names.split_off(1).into_iter().peekable();
        while let Some(next) = rest.peek() {
            let inner = format!("{part}::{next}");
            if !known.contains(&inner) {
                break;
            }
            part = inner;
            rest.next();
        }
        Ok([vec![part], rest.collect()].concat())
    }
    /// A path as written, made whole: in a part, a path whose first
    /// name is one of the part's records, functions, requires or
    /// ensures goes from the part.
    fn resolve(&self, mut names: Vec<String>) -> Vec<String> {
        if names.first().is_some_and(|n| n == "crate") {
            names.remove(0);
            return names;
        }
        if let (Some(context), Some(part)) = (self.context, &self.part) {
            let local = context
                .items
                .get(part)
                .is_some_and(|items| items.contains(&names[0]));
            if local {
                names.insert(0, part.clone());
            }
        }
        names
    }
    fn path(&mut self) -> Result<Path> {
        let names = self.raw_path()?;
        Ok(Path {
            names: self.resolve(names),
        })
    }
    /// A path in a proof, a name a `let` binds left as it is.
    fn proof_name(&mut self, bound: &[String]) -> Result<String> {
        let names = self.raw_path()?;
        if names.len() == 1 && bound.contains(&names[0]) {
            return Ok(names[0].clone());
        }
        Ok(self.resolve(names).join("::"))
    }

    // ------------------------------------------------ the model

    pub(crate) fn model(self) -> Result<Model> {
        self.model_reads().map(|(m, _)| m)
    }

    /// The model, and each part its uses read, through `std::` or not,
    /// and where.
    fn model_reads(mut self) -> Result<(Model, Vec<Read>)> {
        let (mut parts, mut contracts) = (vec![], vec![]);
        loop {
            match self.peek() {
                Tok::End => break,
                Tok::Word(w) if w == "contract" => contracts.push(self.contract()?),
                Tok::Word(w) if w == "subject" || w == "environment" => {
                    for (part, at) in self.part_()? {
                        add_part(&mut parts, part, at)?;
                    }
                }
                Tok::Word(w) if w == "tie" => return Err(self.tie_in_model()),
                _ => {
                    return self
                        .expected("`subject`, `environment` or `contract`")
                }
            }
        }
        let model = Model {
            parts,
            contracts,
            ties: self.ties,
            arithmetic: Default::default(),
            generics: Default::default(),
        };
        Ok((model, self.reads))
    }

    /// `contract Monotone<T: Number> { fn f(x: T) -> y: T; claim rises(a: T, b: T): …; }`.
    fn contract(&mut self) -> Result<Contract> {
        self.expect_word("contract")?;
        let name = self.name()?;
        let params = self.params_()?;
        // `: Standard + Other`: the contracts it extends.
        let mut supers = vec![];
        if self.eat(":") {
            loop {
                supers.push(self.name()?);
                if !self.eat("+") {
                    break;
                }
            }
        }
        self.params = params.clone();
        self.contract = Some(name.clone());
        let result = self.contract_body(name, params).map(|c| Contract { supers, ..c });
        self.params = vec![];
        self.contract = None;
        result
    }
    /// `<T, U: Number>`, if there: the type parameters a declaration names.
    fn params_(&mut self) -> Result<Vec<(String, simulation::Bound)>> {
        if !self.eat("<") {
            return Ok(vec![]);
        }
        self.list(">", |p| {
            let n = p.name()?;
            let bound = match p.eat(":") {
                true => {
                    p.expect_word("Number")?;
                    simulation::Bound::Number
                }
                false => simulation::Bound::Any,
            };
            Ok((n, bound))
        })
    }

    /// `enum Option<T> { None, Some(T) }`: Rust's, each variant holding
    /// the values of the types it lists, in parentheses, or naming them
    /// in braces, `Move { x: integer, y: integer }`.
    fn enum_(&mut self, part: &Path) -> Result<crate::model::Enum> {
        self.expect_word("enum")?;
        let name = self.name()?;
        let params = self.params_()?;
        self.ties_of(&part.then(&name))?;
        let was = std::mem::replace(&mut self.params, params.clone());
        let variants = self.enum_body();
        self.params = was;
        let (variants, fields) = variants?.into_iter().map(|(v, ts, fs)| ((v, ts), fs)).unzip();
        Ok(crate::model::Enum {
            name,
            params,
            variants,
            fields,
        })
    }
    /// Each variant: its name, the types it holds, and their names when
    /// it names them (`Move { x: integer }`), else none.
    #[allow(clippy::type_complexity)]
    fn enum_body(&mut self) -> Result<Vec<(String, Vec<Type>, Vec<String>)>> {
        self.expect("{")?;
        self.list("}", |p| {
            let v = p.name()?;
            if p.is("{") {
                let at = p.pos();
                p.bump();
                let named = p.list("}", |p| {
                    let n = p.name()?;
                    p.expect(":")?;
                    Ok((n, p.type_()?))
                })?;
                if named.is_empty() {
                    let message = format!("`{v} {{}}` names nothing: write `{v}` for a variant that holds nothing");
                    return Err(error(P007, at, message));
                }
                if let Some(twice) = named.iter().enumerate().find_map(|(i, (n, _))| named[..i].iter().any(|(m, _)| m == n).then_some(n)) {
                    return Err(error(P007, at, format!("`{v}` names `{twice}` twice")));
                }
                let (fields, holds) = named.into_iter().unzip();
                return Ok((v, holds, fields));
            }
            let holds = match p.eat("(") {
                true => p.list(")", |p| p.type_())?,
                false => vec![],
            };
            Ok((v, holds, vec![]))
        })
    }

    fn contract_body(
        &mut self,
        name: String,
        params: Vec<(String, simulation::Bound)>,
    ) -> Result<Contract> {
        self.expect("{")?;
        let (mut functions, mut claims, mut types) = (vec![], vec![], vec![]);
        while !self.eat("}") {
            // `type Op;`: an associated type, named by each impl.
            if self.is_word("type") && matches!(self.peek_at(1), Tok::Word(_)) {
                self.bump();
                let t = self.name()?;
                self.expect(";")?;
                self.params.push((format!("Self::{t}"), simulation::Bound::Any));
                types.push(t);
                continue;
            }
            if self.eat_word("fn") {
                let f = self.name()?;
                let takes = self.takes()?;
                self.expect("->")?;
                let g = self.name()?;
                self.expect(":")?;
                let gives = (g, self.type_()?);
                self.expect(";")?;
                functions.push(Signature {
                    name: f,
                    takes,
                    gives,
                });
            } else if self.eat_word("claim") {
                let c = self.name()?;
                let over = self.takes()?;
                self.expect(":")?;
                let mut env: Env = over
                    .iter()
                    .map(|(n, t)| (n.clone(), Some(t.clone())))
                    .collect();
                let at = self.pos();
                self.quantified = true;
                let holds = self.expr(&mut env);
                self.quantified = false;
                let holds = self.settled(holds?, Some(&Type::Truth), &env, at)?;
                self.expect(";")?;
                claims.push(Law {
                    name: c,
                    over,
                    holds,
                });
            } else {
                return self.expected("`fn`, `claim` or `}`");
            }
        }
        // A contract with methods takes the part that fulfils it first,
        // `Self`: `impl Callable { … }` in a part gives it.
        let mut params = params;
        if functions
            .iter()
            .any(|f| f.takes.first().is_some_and(|(n, _)| n == "self"))
        {
            params.insert(0, ("Self".to_string(), simulation::Bound::Any));
        }
        Ok(Contract {
            name,
            params,
            types,
            functions,
            claims,
            supers: vec![],
        })
    }
    /// `(x: Real, y: Int)`.
    fn takes(&mut self) -> Result<Vec<(String, Type)>> {
        self.expect("(")?;
        self.list(")", |p| {
            let n = p.name()?;
            if n == "self" && !p.is(":") {
                return Ok((n, p.self_type()));
            }
            p.expect(":")?;
            Ok((n, p.type_()?))
        })
    }
    /// The type `self` names, written with no type: in a contract, the
    /// part that fulfils it, `Self`; in a part, the part's own record.
    fn self_type(&self) -> Type {
        match (&self.contract, &self.part) {
            (Some(_), _) => Type::Param {
                name: "Self".to_string(),
                bound: simulation::Bound::Any,
            },
            (None, Some(part)) => Type::Record(self.record_type(part)),
            (None, None) => Type::Truth,
        }
    }

    /// `use Store::get;`, `use Store::{get, put};`, `use Store::*;` or
    /// `use Reply;` (the whole part), each perhaps `from "memory/store"`:
    /// the file or folder, from the project's root, whose part it is.
    /// `use Assistant::Harness::run;` names a nested part by its path.
    fn use_(&mut self) -> Result<Use> {
        self.expect_word("use")?;
        let at = self.pos();
        let outer = self.name()?;
        let mut written = vec![outer.clone()];
        let mut names = None;
        let mut glob = false;
        while self.eat("::") {
            if self.eat("*") {
                glob = true;
                break;
            }
            if self.eat("{") {
                names = Some(self.list("}", |p| p.name())?);
                break;
            }
            written.push(self.name()?);
        }
        // The part, by its whole path; what follows it, one name it reads.
        let mut whole = self.whole(written.clone(), at)?;
        let part = match (self.known_parts(), names.is_some() || glob) {
            // On the first reading, the path as written: its last name is
            // a part when a list follows, or else what it reads.
            (None, true) => written.join("::"),
            (None, false) => {
                let last = written.pop().expect("one name");
                match written.is_empty() {
                    true => last,
                    false => {
                        names = Some(vec![last]);
                        written.join("::")
                    }
                }
            }
            (Some(_), _) => {
                let part = whole.remove(0);
                match (whole.as_slice(), names.is_some() || glob) {
                    ([], _) => part,
                    ([name], false) => {
                        names = Some(vec![name.clone()]);
                        part
                    }
                    _ => {
                        let message = format!("`{}` is no part inside `{part}`", whole[0]);
                        return Err(error(P003, at, message));
                    }
                }
            }
        };
        let from = match self.eat_word("from") {
            true => match self.bump() {
                Tok::Str(path) => Some(path),
                _ => {
                    self.i -= 1;
                    return self.expected("a path in quotes: `from \"memory/store\"`");
                }
            },
            false => None,
        };
        self.expect(";")?;
        self.reads.push((outer, from.clone(), at));
        Ok(match glob {
            true => Use::Glob { part, from },
            false => Use::Names {
                names: names.unwrap_or_else(|| vec![part.clone()]),
                part,
                from,
            },
        })
    }

    /// `impl Monotone<Real> for speed;`, `impl Pair<Real> for (f, g);`,
    /// and in a part `impl Measure { type Unit = integer; fn measure(…) … }`:
    /// the methods that fulfil the contract, written in its block. They
    /// are the part's functions, at the part's path; the block names
    /// them, for `check` (M020) and the printer.
    fn implements(&mut self, here: &Path) -> Result<(Implements, Vec<Function>)> {
        self.expect_word("impl")?;
        let contract = self.name()?;
        let mut types = vec![];
        if self.eat("<") {
            types = self.list(">", |p| p.type_())?;
        }
        // `impl Callable { … }` in a part: the part fulfils it with the
        // methods of the block; the part is `Self`.
        let mut assoc = vec![];
        let mut written = vec![];
        let body = self.is("{");
        if body {
            self.bump();
            while !self.eat("}") {
                if self.is_word("fn") {
                    written.push(self.function(here)?);
                    continue;
                }
                if !self.is_word("type") {
                    return self.expected("`type`, `fn` or `}` in an `impl` block");
                }
                self.bump();
                let n = self.name()?;
                self.expect("=")?;
                let t = self.type_()?;
                self.expect(";")?;
                assoc.push((n, t));
            }
        }
        if !body && self.part.is_some() && self.is(";") {
            return self.expected("`{` or `for`");
        }
        if body || self.eat(";") {
            if let Some(part) = self.part.clone() {
                types.insert(0, Type::Record(self.record_type(&part)));
            }
            let functions = self
                .context
                .and_then(|c| c.contract_functions.get(&contract))
                .cloned()
                .unwrap_or_default();
            let names = written.iter().map(|f| f.name.clone()).collect();
            let i = Implements { contract, types, functions, assoc, written: names };
            return Ok((i, written));
        }
        self.expect_word("for")?;
        let functions = match self.eat("(") {
            true => self.list(")", |p| p.name())?,
            false => vec![self.name()?],
        };
        self.expect(";")?;
        Ok((Implements { contract, types, functions, assoc, written: vec![] }, vec![]))
    }

    /// `at "a/b"` after a name was a tie: the model writes none (P026).
    fn ties_of(&mut self, item: &Path) -> Result<()> {
        if self.is_word("at") && matches!(self.peek_at(1), Tok::Str(_)) {
            let place = match self.peek_at(1) {
                Tok::Str(s) => s.clone(),
                _ => unreachable!(),
            };
            return Err(error(
                P026,
                self.pos(),
                format!("a tie is not written in the model: `{item} at \"{place}\"` goes in the store, `tie {item} at \"{place}\";`, or above the item in the code, `// mitra: implements {item}`"),
            ));
        }
        Ok(())
    }

    /// A model's `tie a::b at "…";`: the model writes none (P026).
    fn tie_in_model(&self) -> ParseError {
        error(
            P026,
            self.pos(),
            "a tie is not written in the model: `tie a::b at \"…\";` goes in the store, or above the item in the code, `// mitra: implements a::b`",
        )
    }

    /// `subject Harness { … }`, then each part nested in it, each with
    /// where it starts. `subject record Reply { … }` and `subject enum
    /// Step { … }` are a part holding only its data (the shorthand).
    /// `subject Assistant::Tool { … }` reopens `Tool`.
    fn part_(&mut self) -> Result<Vec<(Part, Pos)>> {
        let at = self.pos();
        let kind = match self.bump() {
            Tok::Word(w) if w == "subject" => Kind::Subject,
            _ => Kind::Environment,
        };
        let empty = |name: String| Part {
            name,
            kind,
            uses: vec![],
            records: vec![],
            enums: vec![],
            functions: vec![],
            implements: vec![],
            requires: vec![],
            ensures: vec![],
            claims: vec![],
            inner: vec![],
            file: None,
            idle_uses: vec![],
            tests: vec![],
            worlds: vec![],
            evals: vec![],
        };
        // Its whole path: inside a part, from that part (finding 13).
        let outer = self.part.clone();
        let within = |name: &str| match &outer {
            Some(outer) => format!("{outer}::{name}"),
            None => name.to_string(),
        };
        // The shorthand: the part is its data.
        if self.is_word("record") || self.is_word("enum") {
            let Tok::Word(name) = self.peek_at(1).clone() else {
                self.bump();
                return self.expected("a name");
            };
            let name = within(&name);
            let was = self.part.replace(name.clone());
            let here = Path::to(&[&name]);
            let mut part = empty(name);
            // Its record or enum is named by the part's whole path.
            let whole = part.name.clone();
            let read = match self.is_word("record") {
                true => self.record(&here).map(|mut r| {
                    r.name = whole;
                    part.records.push(r)
                }),
                false => self.enum_(&here).map(|mut e| {
                    e.name = whole;
                    part.enums.push(e)
                }),
            };
            self.part = was;
            read?;
            return Ok(vec![(part, at)]);
        }
        let mut name = self.name()?;
        while self.eat("::") {
            name = format!("{name}::{}", self.name()?);
        }
        let name = within(&name);
        let was = self.part.replace(name.clone());
        let here = Path::to(&[&name]);
        let read = self.part_body(empty(name), &here);
        self.part = was;
        let (part, mut nested) = read?;
        nested.insert(0, (part, at));
        Ok(nested)
    }
    fn part_body(&mut self, mut part: Part, here: &Path) -> Result<(Part, Vec<(Part, Pos)>)> {
        self.ties_of(here)?;
        self.expect("{")?;
        let mut nested = vec![];
        while !self.eat("}") {
            match self.peek() {
                Tok::Word(w) if w == "require" => part.requires.push(self.require()?),
                Tok::Word(w) if w == "ensure" => part.ensures.push(self.ensure()?),
                // `claim c: all x: T { … };`: a claim of the part, of no one
                // function (the user's quantifier, G).
                Tok::Word(w) if w == "claim" => {
                    self.bump();
                    let name = self.name()?;
                    self.expect(":")?;
                    let at = self.pos();
                    let env: Env = vec![];
                    self.quantified = true;
                    let holds = self.expr(&mut env.clone());
                    self.quantified = false;
                    let holds = self.settled(holds?, Some(&Type::Truth), &env, at)?;
                    self.expect(";")?;
                    part.claims.push(Claim { name, holds, induction: None, invariant: None });
                }
                // The part's own record: its name is the part's.
                Tok::Word(w) if w == "record" => {
                    let at = self.pos();
                    self.bump();
                    if part.records.iter().any(|r| r.name == part.name) {
                        let message =
                            format!("`{}` holds one record of its own, given twice", part.name);
                        return Err(error(P003, at, message));
                    }
                    self.ties_of(&here.then(crate::model::own(&part.name)))?;
                    part.records
                        .push(self.record_body(part.name.clone(), vec![])?);
                }
                Tok::Word(w) if w == "fn" => part.functions.push(self.function(here)?),
                // `evals name { … }`: each test read as a function of the
                // part, its scenario as its rows (crate::evals).
                Tok::Word(w) if w == "evals" => {
                    let r = crate::evals::rewrite(&self.tokens[self.i..])?;
                    let text = crate::print::written(&self.tokens[self.i..self.i + r.taken]);
                    part.evals.push(crate::model::Evals { name: r.block.clone(), tests: r.tests.clone(), text });
                    self.i += r.taken;
                    for l in &r.lowered {
                        let f = self.test_function(l, &r.block)?;
                        part.functions.push(f);
                    }
                    part.tests.extend(r.tests.iter().cloned());
                    for t in &r.tests {
                        for (env, w) in &r.worlds {
                            part.worlds.push((t.clone(), env.clone(), w.clone()));
                        }
                    }
                }
                Tok::Word(w) if w == "use" => part.uses.push(self.use_()?),
                Tok::Word(w) if w == "impl" => {
                    let (i, functions) = self.implements(here)?;
                    part.implements.push(i);
                    part.functions.extend(functions);
                }
                Tok::Word(w) if w == "subject" || w == "environment" => {
                    let inner = self.deeper(|p| p.part_())?;
                    if let Some((first, _)) = inner.first() {
                        if !part.inner.contains(&first.name) {
                            part.inner.push(first.name.clone());
                        }
                    }
                    nested.extend(inner);
                }
                _ => return self.expected(
                    "`use`, `require`, `ensure`, `claim`, `record`, `fn`, `impl`, a part, `evals` or `}`",
                ),
            }
        }
        Ok((part, nested))
    }

    /// `require light: sun::shines;` or `require air: "still air";`.
    fn require(&mut self) -> Result<Require> {
        self.expect_word("require")?;
        let name = self.name()?;
        self.expect(":")?;
        let from = match self.peek() {
            Tok::Str(_) => Source::Prose(self.string()?),
            _ => Source::Ensure(self.path()?),
        };
        self.expect(";")?;
        Ok(Require { name, from })
    }

    /// `ensure lands: "lands slowly" from (a, b) | (c);`.
    fn ensure(&mut self) -> Result<Ensure> {
        self.expect_word("ensure")?;
        let name = self.name()?;
        self.expect(":")?;
        let prose = self.string()?;
        let mut from = vec![];
        if self.eat_word("from") {
            loop {
                self.expect("(")?;
                from.push(self.list(")", |p| p.path())?);
                if !self.eat("|") {
                    break;
                }
            }
        }
        self.expect(";")?;
        Ok(Ensure { name, prose, from })
    }

    /// `record Photon;`, `record Drop { h: Real } where { … }`,
    /// `record Id(integer)`, holding its values in order (Rust's tuple
    /// struct), or `record Photon where { … }`.
    fn record(&mut self, part: &Path) -> Result<Record> {
        self.expect_word("record")?;
        let name = self.name()?;
        let params = self.params_()?;
        self.ties_of(&part.then(&name))?;
        let was = std::mem::replace(&mut self.params, params.clone());
        let record = self.record_body(name, params);
        self.params = was;
        record
    }
    fn record_body(
        &mut self,
        name: String,
        params: Vec<(String, simulation::Bound)>,
    ) -> Result<Record> {
        let mut record = Record {
            name: name.clone(),
            params,
            fields: None,
            claims: vec![],
            rules: vec![],
        };
        if self.eat(";") {
            return Ok(record);
        }
        if *self.peek() != Tok::Sym("{") && *self.peek() != Tok::Sym("(") && !self.is_word("where") {
            return self.expected("`{`, `(`, `;` or `where`");
        }
        // `record Id(integer, bool)`: its values in order, read `id.0`.
        if self.is("(") {
            let at = self.pos();
            self.bump();
            let types = self.list(")", |p| p.type_())?;
            if types.is_empty() {
                return Err(error(P003, at, "`record R()` holds nothing: write `record R;`"));
            }
            record.fields = Some(types.into_iter().enumerate().map(|(k, t)| (k.to_string(), t)).collect());
        } else if self.eat("{") {
            // `record { a: T, .. }`: it has fields the model does not
            // state, held in a last field `..` of no value written.
            let fields = self.list("}", |p| {
                if p.is("..") {
                    let at = p.pos();
                    p.expect("..")?;
                    if !p.is("}") {
                        return Err(error(
                            P003,
                            at,
                            "`..` comes last in a record: the fields the model does not state",
                        ));
                    }
                    return Ok((REST.to_string(), rest_type()));
                }
                let n = p.name()?;
                p.expect(":")?;
                Ok((n, p.type_()?))
            })?;
            record.fields = Some(fields);
        }
        if self.is_word("where") || record.fields.is_none() {
            let self_type = match self.context.and_then(|c| c.records.get(&name)) {
                Some(r) => Type::Record(r.clone()),
                None => Type::Record(simulation::Record {
                    name,
                    args: vec![],
                    fields: vec![].into(),
                }),
            };
            let env = vec![("self".to_string(), Some(self_type))];
            let (claims, rules, facts) = self.where_(&env)?;
            if let Some((_, at)) = self.steps_from.take() {
                return Err(error(P003, at, "a record is no step: `steps from` is written in a function's `where`"));
            }
            if let Some((_, at)) = facts.first() {
                return Err(error(
                    P003,
                    *at,
                    "a record has no facts: only a function does",
                ));
            }
            record.claims = claims;
            record.rules = rules;
        }
        Ok(record)
    }

    /// `fn speed(h: Real) -> v: Real at "…" { body } where { … }`, or
    /// with no body, or no where, or neither and then `;`.
    /// What `f` reads from `toks` alone, as if they were the text: each
    /// token keeps the place it was written at. All of them are read.
    fn on<T>(&mut self, mut toks: Vec<(Tok, Pos)>, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let end = toks.last().map_or(self.pos(), |t| t.1);
        toks.push((Tok::End, end));
        let tokens = std::mem::replace(&mut self.tokens, toks);
        let i = std::mem::replace(&mut self.i, 0);
        let read = f(self).and_then(|v| match self.peek() {
            Tok::End => Ok(v),
            _ => self.expected("the end of the step"),
        });
        self.tokens = tokens;
        self.i = i;
        read
    }

    /// A test of an `evals` block, as the function of the part it is read
    /// as (`crate::evals`): what it takes, one truth per `then`, its steps
    /// as the body, and a row per line of its table, each knowing it.
    fn test_function(&mut self, l: &crate::evals::Lowered, block: &str) -> Result<Function> {
        let mut takes = vec![];
        for (n, t) in &l.takes {
            takes.push((n.clone(), self.on(t.clone(), |p| p.type_())?));
        }
        let gives = ("ok".to_string(), self.on(l.gives.clone(), |p| p.type_())?);
        let mut env: Env = takes.iter().map(|(n, t)| (n.clone(), Some(t.clone()))).collect();
        let body = self.on(l.body.clone(), |p| {
            let at = p.pos();
            p.expect("{")?;
            let e = p.block(&mut env)?;
            p.settled(e, Some(&gives.1), &env, at)
        })?;
        let mut facts = vec![];
        for row in &l.rows {
            let given = match row.given.is_empty() {
                true => crate::model::Given::default(),
                false => {
                    let mut toks = vec![(Tok::Word("given".to_string()), l.at)];
                    toks.extend(row.given.iter().cloned());
                    self.on(toks, |p| p.givens())?
                }
            };
            let mut values = vec![];
            for (v, (_, t)) in row.takes.iter().zip(&takes) {
                let at = v.first().map_or(l.at, |x| x.1);
                let v = self.on(v.clone(), |p| p.value())?;
                values.push(self.settled_value(v, t, at)?);
            }
            let truth = self.on(row.gives.clone(), |p| p.value())?;
            let truth = self.settled_value(truth, &gives.1, l.at)?;
            let effects = match row.routes.is_empty() {
                true => Default::default(),
                false => self.on(row.routes.clone(), |p| p.then_list())?.1,
            };
            facts.push(Fact {
                takes: values,
                gives: Some(truth),
                given,
                effects,
                origin: Some(crate::model::Origin { block: block.to_string(), test: l.name.clone(), line: row.line }),
            });
        }
        Ok(Function {
            name: l.name.clone(),
            params: vec![],
            contracts: vec![],
            fn_inputs: vec![],
            takes,
            gives,
            body: Some(body),
            facts,
            claims: vec![],
            rules: vec![],
            ranges: Default::default(),
            steps: None,
        })
    }

    fn function(&mut self, part: &Path) -> Result<Function> {
        self.expect_word("fn")?;
        let name = self.name()?;
        // `fn first<T>(…)`: its parameters, read in its types beside the
        // part's own; `S: Standard`, a contract's, with its associated
        // types `S::Op`, ….
        let (params, contracts, bound_args) = self.fn_params()?;
        let mut scope = self.params.clone();
        scope.retain(|(n, _)| !params.iter().any(|(m, _)| m == n));
        scope.extend(params.iter().cloned());
        for (p, c) in &contracts {
            for t in self.context.and_then(|x| x.contract_types.get(c)).cloned().unwrap_or_default() {
                scope.push((format!("{p}::{t}"), simulation::Bound::Any));
            }
        }
        let was = std::mem::replace(&mut self.params, scope);
        let was_bounds = std::mem::replace(&mut self.bounds, contracts.clone());
        let result = self.function_after(part, name, params, contracts, bound_args);
        self.params = was;
        self.bounds = was_bounds;
        result
    }
    /// `<T, U: Number, S: Standard>`: a function's type parameters, and
    /// those a contract bounds.
    #[allow(clippy::type_complexity)]
    fn fn_params(&mut self) -> Result<(Vec<(String, simulation::Bound)>, Vec<(String, String)>, Vec<(String, String, Vec<Type>)>)> {
        let (mut params, mut contracts, mut args) = (vec![], vec![], vec![]);
        if !self.eat("<") {
            return Ok((params, contracts, args));
        }
        // Each parameter is known to the bounds after it: `<T, F:
        // Pred<T>>` reads `Pred<T>` at the function's own `T`.
        let was = self.params.clone();
        let all = self.list(">", |p| {
            let n = p.name()?;
            let bound = match p.eat(":") {
                true => {
                    let c = p.name()?;
                    // `F: Monotone<rational>`: a contract at its types.
                    let types = match p.eat("<") {
                        true => p.list(">", |p| p.type_())?,
                        false => vec![],
                    };
                    Some((c, types))
                }
                false => None,
            };
            let kind = match &bound {
                Some((c, _)) if c == "Number" => simulation::Bound::Number,
                _ => simulation::Bound::Any,
            };
            p.params.retain(|(m, _)| *m != n);
            p.params.push((n.clone(), kind));
            Ok((n, bound))
        });
        self.params = was;
        let all = all?;
        for (n, bound) in all {
            match bound {
                None => params.push((n, simulation::Bound::Any)),
                Some((c, _)) if c == "Number" => params.push((n, simulation::Bound::Number)),
                Some((c, types)) => {
                    params.push((n.clone(), simulation::Bound::Any));
                    contracts.push((n.clone(), c.clone()));
                    args.push((n, c, types));
                }
            }
        }
        Ok((params, contracts, args))
    }
    fn function_after(
        &mut self,
        part: &Path,
        name: String,
        mut params: Vec<(String, simulation::Bound)>,
        mut contracts: Vec<(String, String)>,
        bound_args: Vec<(String, String, Vec<Type>)>,
    ) -> Result<Function> {
        self.expect("(")?;
        let mut ranges = simulation::Ranged::default();
        let mut takes = self.list(")", |p| {
            let n = p.name()?;
            // A method: `self`, the part's own record, no type written.
            if n == "self" && !p.is(":") {
                return Ok((n, p.self_type()));
            }
            p.expect(":")?;
            // `f: fn(rational) -> rational`: an input that is a function.
            if p.is_word("fn") && *p.peek_at(1) == Tok::Sym("(") {
                return Ok((n, p.fn_type()?));
            }
            let (t, range) = p.type_or_range()?;
            if let Some(range) = range {
                ranges.takes.insert(n.clone(), range);
            }
            Ok((n, t))
        })?;
        // An input bound by a contract that plain functions fulfil is a
        // function of the contract's type (functions as values, B).
        let mut fn_inputs = vec![];
        for (n, t) in takes.iter_mut() {
            let Type::Param { name: p, .. } = t.clone() else { continue };
            let Some((_, c, types)) = bound_args.iter().find(|(q, _, _)| *q == p) else { continue };
            fn_inputs.push((n.clone(), c.clone(), types.clone()));
            if let Some(f) = self.context.and_then(|x| x.fn_contracts.get(c)) {
                *t = f.at(types);
                params.retain(|(q, _)| *q != p);
                contracts.retain(|(q, _)| *q != p);
            }
        }
        self.expect("->")?;
        let gives_name = self.name()?;
        self.expect(":")?;
        let (t, range) = self.type_or_range()?;
        ranges.gives = range.map(|r| (gives_name.clone(), r));
        let gives = (gives_name, t);
        self.ties_of(&part.then(&name))?;
        let mut env: Env = takes
            .iter()
            .map(|(n, t)| (n.clone(), Some(t.clone())))
            .collect();
        let mut body = None;
        if self.eat("{") {
            let at = self.pos();
            let e = self.block(&mut env)?;
            body = Some(self.settled(e, Some(&gives.1), &env, at)?);
        }
        env.push((gives.0.clone(), Some(gives.1.clone())));
        let mut function = Function {
            name,
            params,
            contracts,
            fn_inputs,
            takes,
            gives,
            body,
            facts: vec![],
            claims: vec![],
            rules: vec![],
            ranges,
            steps: None,
        };
        if self.is_word("where") {
            let (mut claims, rules, facts) = self.where_(&env)?;
            function.steps = self.steps_from.take().map(|(names, _)| self.call_path(names));
            // `by invariant n`: of what the function gives, `n` is the
            // length of what the body folds. Any other body: check says
            // why (M033).
            for c in &mut claims {
                let Some(Invariant { turns: Some(n) }) = &c.invariant else {
                    continue;
                };
                if let Some(Expression::Apply(Op::Fold, args)) = &function.body {
                    let length = apply(Op::Len, vec![args[0].body.clone()]);
                    let holds = std::mem::replace(&mut c.holds, Expression::Name(String::new()));
                    c.holds = Expression::Apply(
                        Op::Let,
                        vec![
                            Arg {
                                binds: vec![],
                                body: length,
                            },
                            Arg {
                                binds: vec![n.clone()],
                                body: holds,
                            },
                        ],
                    );
                }
            }
            function.claims = claims;
            function.rules = rules;
            let mut rows = vec![];
            for (e, at) in facts {
                let mut takes = vec![];
                for (v, (_, t)) in e.takes.into_iter().zip(&function.takes) {
                    takes.push(self.settled_value(v, t, at)?);
                }
                let gives = match e.gives {
                    Some(v) => Some(self.settled_value(v, &function.gives.1, at)?),
                    None => None,
                };
                rows.push(Fact {
                    takes,
                    gives,
                    given: e.given,
                    effects: e.effects,
                    origin: None,
                });
            }
            function.facts = rows;
        } else if function.body.is_none() {
            self.expect(";")?;
        }
        Ok(function)
    }

    /// `where { claim …; rule …; fact …; }`.
    #[allow(clippy::type_complexity)]
    fn where_(&mut self, env: &Env) -> Result<(Vec<Claim>, Vec<Rule>, Vec<(Fact, Pos)>)> {
        self.expect_word("where")?;
        self.expect("{")?;
        let (mut claims, mut rules, mut facts) = (vec![], vec![], vec![]);
        while !self.eat("}") {
            if self.eat_word("claim") {
                let name = self.name()?;
                self.expect(":")?;
                let at = self.pos();
                // `by invariant n` at its end: `n`, the turns, is a name of
                // the claim, a whole number.
                let mut env = env.clone();
                if let Some(n) = self.turns_ahead() {
                    env.push((n, Some(Type::Int)));
                }
                self.quantified = true;
                let holds = self.expr(&mut env.clone());
                self.quantified = false;
                let holds = self.settled(holds?, Some(&Type::Truth), &env, at)?;
                // `by induction t`: shown on each variant of the tree `t`.
                // `by invariant`: kept by each turn of the loop.
                let (mut induction, mut invariant) = (None, None);
                if self.eat_word("by") {
                    if self.eat_word("invariant") {
                        let turns = match self.is(";") {
                            true => None,
                            false => Some(self.name()?),
                        };
                        invariant = Some(Invariant { turns });
                    } else if self.eat_word("induction") {
                        induction = Some(self.name()?);
                    } else {
                        return self.expected("`induction t` or `invariant`");
                    }
                }
                self.expect(";")?;
                claims.push(Claim {
                    name,
                    holds,
                    induction,
                    invariant,
                });
            } else if self.is_word("steps") && matches!(self.peek_at(1), Tok::Word(w) if w == "from") {
                // `steps from start;`: the function is a step, run from
                // what `start` gives.
                let at = self.pos();
                self.bump();
                self.bump();
                let names = self.raw_path()?;
                self.expect(";")?;
                if self.steps_from.replace((names, at)).is_some() {
                    return Err(error(P003, at, "`steps from` is written once"));
                }
            } else if self.eat_word("rule") {
                rules.push(self.rule(env)?);
            } else if self.is_word("fact") {
                // `fact label: (6, 2) -> 3;` or `fact (6, 2) -> 3;`, a row
                // of its own: the label is the reader's (its name in
                // findings, later); the row is what `facts` holds.
                let at = self.pos();
                self.bump();
                if matches!(self.peek(), Tok::Word(w) if w != "given" && w != "when") && matches!(self.peek_at(1), Tok::Sym(":")) {
                    self.bump();
                    self.bump();
                }
                let row = self.example_row()?;
                self.expect(";")?;
                facts.push((row, at));
            } else {
                return self.expected("`claim`, `steps from`, `rule`, `fact` or `}`");
            }
        }
        Ok((claims, rules, facts))
    }

    /// The name `by invariant n` gives, when the claim from here ends so,
    /// before `;` and outside any bracket.
    fn turns_ahead(&self) -> Option<String> {
        let mut depth = 0usize;
        for k in 0.. {
            match self.peek_at(k) {
                Tok::Sym("(" | "[" | "{") => depth += 1,
                Tok::Sym(")" | "]" | "}") if depth == 0 => return None,
                Tok::Sym(")" | "]" | "}") => depth -= 1,
                Tok::Sym(";") if depth == 0 => return None,
                Tok::Word(w) if depth == 0 && w == "by" => {
                    return match (
                        self.peek_at(k + 1),
                        self.peek_at(k + 2),
                        self.peek_at(k + 3),
                    ) {
                        (Tok::Word(i), Tok::Word(n), Tok::Sym(";")) if i == "invariant" => {
                            Some(n.clone())
                        }
                        _ => None,
                    };
                }
                Tok::End => return None,
                _ => {}
            }
        }
        None
    }

    /// `slows: drop::falls, { v < 21.0 } |- drop::slow by …;`, after `rule`.
    fn rule(&mut self, env: &Env) -> Result<Rule> {
        let name = self.name()?;
        self.expect(":")?;
        let mut premises = vec![];
        while !self.is("|-") {
            premises.push(self.term(env)?);
            if !self.eat(",") {
                break;
            }
        }
        self.expect("|-")?;
        let conclusion = self.term(env)?;
        let (mut proof, mut short) = (None, None);
        if self.eat_word("by") {
            // `by tollens;`: the step alone, Mitra fills in the rest.
            let step = match self.peek() {
                Tok::Word(w) if *self.peek_at(1) == Tok::Sym(";") => crate::model::Step::of(w),
                _ => None,
            };
            match step {
                Some(step) => {
                    self.bump();
                    short = Some(step);
                }
                None => proof = Some(self.proof(&mut vec![])?),
            }
        }
        self.expect(";")?;
        Ok(Rule {
            name,
            premises,
            conclusion,
            proof,
            short,
        })
    }

    /// A path, or `{ expression }` written in place.
    fn term(&mut self, env: &Env) -> Result<Term> {
        if self.eat("{") {
            let at = self.pos();
            let holds = self.expr(&mut env.clone())?;
            let holds = self.settled(holds, Some(&Type::Truth), env, at)?;
            self.expect("}")?;
            return Ok(Term::Holds(holds));
        }
        // A proposition: `all …`, `any …`, `!p`, `correct(f, …)`, `(p)`.
        let prop = self.is_word("all")
            || self.is_word("any")
            || self.is("!")
            || self.is("(")
            || (self.is_word("correct") && *self.peek_at(1) == Tok::Sym("("));
        if prop {
            return Ok(Term::Prop(self.prop()?));
        }
        Ok(Term::At(self.path()?))
    }

    // ------------------------------------------------ types and values

    /// `bool`, `integer`, `rational`, `(A, B)`, `()`, or a record's name.
    /// A type, or a range of whole numbers, `0..=9`, both ends in: an
    /// `Int` that is checked. Rust's form of a range; as a type, Ada's.
    fn type_or_range(&mut self) -> Result<(Type, Option<simulation::Range>)> {
        let starts = matches!(self.peek(), Tok::Int(_))
            || (self.is("-") && matches!(self.peek_at(1), Tok::Int(_)));
        if !starts {
            return Ok((self.type_()?, None));
        }
        let end = |p: &mut Self| -> Result<BigInt> {
            let at = p.pos();
            match p.value()? {
                Value::Int(n) => Ok(n),
                _ => Err(error(P003, at, "a range type's ends are whole numbers")),
            }
        };
        let low = end(self)?;
        self.expect("..")?;
        if !self.eat("=") {
            return self.expected("`=`: a range type is written `0..=9`, both ends in");
        }
        let high = end(self)?;
        Ok((Type::Int, Some(simulation::Range { low, high })))
    }
    fn type_(&mut self) -> Result<Type> {
        self.deeper(|p| p.type_at())
    }
    /// `fn(rational, integer) -> bool`: what a function input takes and
    /// gives (functions as values, A).
    fn fn_type(&mut self) -> Result<Type> {
        self.expect_word("fn")?;
        self.expect("(")?;
        let takes = self.list(")", |p| p.type_())?;
        self.expect("->")?;
        let gives = self.type_()?;
        Ok(Type::Fn(takes, Box::new(gives)))
    }
    fn type_at(&mut self) -> Result<Type> {
        // A function is only an input: no record, sequence or result holds one.
        if self.is_word("fn") && *self.peek_at(1) == Tok::Sym("(") {
            let at = self.pos();
            return Err(error(
                P023,
                at,
                "a function type is written only for an input, `f: fn(rational) -> rational`: no record, sequence or result holds a function",
            ));
        }
        // `[T]`, a sequence: Rust's slice form (finding 3, step 2).
        if self.eat("[") {
            // `[~T]`, an encoded sequence (flagged, finding 3, step 3):
            // only text, `[~char]`, today.
            if self.eat("~") {
                let at = self.pos();
                let t = self.type_()?;
                if t != Type::Char {
                    let message = format!(
                        "only `[~char]` has an encoding today, not `[~{}]`",
                        crate::print::type_(&t)
                    );
                    return Err(error(P008, at, message));
                }
                self.expect("]")?;
                return Ok(Type::Encoded(Box::new(t)));
            }
            let t = self.type_()?;
            self.expect("]")?;
            return Ok(Type::Seq(Box::new(t)));
        }
        if self.eat("(") {
            let mut types = vec![];
            let mut labels = vec![];
            while !self.is(")") {
                // `(sum: integer, n: integer)`: a tuple with labels.
                if matches!(self.peek(), Tok::Word(_) | Tok::Raw(_))
                    && *self.peek_at(1) == Tok::Sym(":")
                {
                    labels.push(self.name()?);
                    self.bump();
                }
                types.push(self.type_()?);
                if !self.eat(",") {
                    break;
                }
            }
            self.expect(")")?;
            // `(T)` and `(T,)` are `T`: there is no tuple of one value
            // (Swift's rule, flagged: Rust has `(T,)`).
            if types.len() == 1 {
                return Ok(types.pop().unwrap_or(Type::Truth));
            }
            if !labels.is_empty() && labels.len() != types.len() {
                return self.expected("a label for each value, or none");
            }
            let tuple = simulation::tuple(types);
            return Ok(match tuple {
                Type::Record(mut r) if !labels.is_empty() => {
                    for ((name, _), label) in r.fields.iter_mut().zip(labels) {
                        *name = label;
                    }
                    Type::Record(r)
                }
                t => t,
            });
        }
        let at = self.pos();
        // `crate::Reading`: a part read from the top of the model.
        if self.is_word("crate") && *self.peek_at(1) == Tok::Sym("::") {
            let names = self.raw_path()?;
            let name: Vec<String> = names.into_iter().filter(|n| n != "crate").collect();
            return self.instance(&name.join("::"), vec![], at);
        }
        let name = self.name()?;
        // `S::Op`, `Self::Op`: an associated type of a parameter bound by
        // a contract, or of the part that fulfils the contract.
        if *self.peek() == Tok::Sym("::") {
            if let Tok::Word(x) = self.peek_at(1).clone() {
                let whole = format!("{name}::{x}");
                let owner = self.params.iter().any(|(p, _)| *p == name)
                    || (name == "Self" && self.contract.is_some());
                if owner || self.params.iter().any(|(p, _)| *p == whole) {
                    self.bump();
                    self.bump();
                    // One the contract does not declare is check's to refuse.
                    return Ok(Type::Param { name: whole, bound: simulation::Bound::Any });
                }
            }
        }
        if let Some((_, bound)) = self.params.iter().find(|(p, _)| *p == name) {
            return Ok(Type::Param {
                name,
                bound: *bound,
            });
        }
        // `Self` in a contract: the part that fulfils it, as `self` is.
        if name == "Self" && self.contract.is_some() {
            return Ok(self.self_type());
        }
        // A part by its path, `agree::Settings`, or by its name alone,
        // looked up from where it is written (finding 13).
        let mut names = vec![name];
        while self.eat("::") {
            names.push(self.name()?);
        }
        let name = self.whole(names, at)?.join("::");
        let args = match self.eat("<") {
            true => self.list(">", |p| p.type_())?,
            false => vec![],
        };
        Ok(match name.as_str() {
            "bool" | "integer" | "rational" | "char" | "byte" if !args.is_empty() => {
                return Err(error(P008, at, format!("`{name}` takes no type arguments")))
            }
            m if simulation::Machine::named(m).is_some() && args.is_empty() => {
                Type::Machine(simulation::Machine::named(m).expect("a machine type"))
            }
            "bool" => Type::Truth,
            "integer" => Type::Int,
            "rational" => Type::Real,
            "char" => Type::Char,
            "byte" => Type::Byte,
            _ => self.instance(&name, args, at)?,
        })
    }

    /// The record or enum `name`, its parameters given `args`: each one
    /// its bound admits, as many as it has (P008). On the first reading,
    /// a stand-in.
    fn instance(&self, name: &str, args: Vec<Type>, at: Pos) -> Result<Type> {
        let Some(context) = self.context else {
            return Ok(Type::Record(simulation::Record {
                name: name.to_string(),
                args,
                fields: vec![].into(),
            }));
        };
        let open = match context.enums.get(name) {
            Some(e) => Type::Enum(e.clone()),
            None => Type::Record(self.record_type(name)),
        };
        let params = context.params.get(name).cloned().unwrap_or_default();
        if params.len() != args.len()
            && (context.enums.contains_key(name) || context.records.contains_key(name))
        {
            let wanted: Vec<&str> = params.iter().map(|(n, _)| n.as_str()).collect();
            let message = match params.is_empty() {
                true => format!("`{name}` takes no type arguments"),
                false => format!(
                    "`{name}` takes {} type argument{}: `{name}<{}>`",
                    params.len(),
                    if params.len() == 1 { "" } else { "s" },
                    wanted.join(", ")
                ),
            };
            return Err(error(P008, at, message));
        }
        let mut given = BTreeMap::new();
        for ((n, bound), t) in params.iter().zip(args) {
            if !bound.admits(&t) {
                let message = format!(
                    "`{name}` takes `{n}: Number`, and `{}` is no number",
                    crate::print::type_(&t)
                );
                return Err(error(P008, at, message));
            }
            given.insert(n.clone(), t);
        }
        Ok(open.given(&given))
    }

    /// The enum and place of the variant `names` names, `Some` or
    /// `Option::Some`: `None` when it names none (P007 when it could name
    /// several).
    fn variant_named(
        &self,
        names: &[String],
        at: Pos,
    ) -> Result<Option<(simulation::Enum, usize)>> {
        let Some(context) = self.context else {
            return Ok(None);
        };
        // `Script::Halted`, as the derive writes it: the enum by its
        // whole path, or by its own name when one enum alone has it
        // (`cli::Script` declared, `Script::Halted` printed by the code).
        let qualified = match names {
            [.., v] if names.len() >= 2 => {
                let e = names[..names.len() - 1].iter().filter(|n| *n != "crate").cloned().collect::<Vec<_>>().join("::");
                match context.enums.contains_key(&e) {
                    true => Some((e, v)),
                    false => {
                        let mine: Vec<&String> = context.enums.keys().filter(|k| crate::model::own(k) == e.as_str() && context.enums[*k].variant(v).is_some()).collect();
                        // Else the code's enum has another name than the
                        // model's: the variant alone, when one enum has it.
                        match (&mine[..], context.variants.get(v).map(Vec::as_slice)) {
                            ([one], _) => Some(((*one).clone(), v)),
                            ([], Some([only])) if v.starts_with(char::is_uppercase) => Some((only.clone(), v)),
                            _ => None,
                        }
                    }
                }
            }
            _ => None,
        };
        let (enum_name, v) = match names {
            _ if qualified.is_some() => qualified.expect("some"),
            [v] => match context.variants.get(v).map(Vec::as_slice) {
                Some([e]) => (e.clone(), v),
                Some(several) if several.len() > 1 => {
                    let message = format!(
                        "`{v}` is a variant of {}: write which, `{}::{v}`",
                        several
                            .iter()
                            .map(|e| format!("`{e}`"))
                            .collect::<Vec<_>>()
                            .join(" and "),
                        several[0]
                    );
                    return Err(error(P007, at, message));
                }
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        let e = context.enums[&enum_name].clone();
        match e.variant(v) {
            Some(i) => Ok(Some((e, i))),
            None => {
                let message = format!("`{enum_name}` has no variant `{v}`");
                Err(error(P007, at, message))
            }
        }
    }

    /// The enum `open`, each parameter learnt from `holds`, the types of
    /// what variant `i` holds where told; one not told is a hole (`?T`).
    /// The enum the first arm of a `match` names, its parameters not told
    /// yet: what is read is told later, when settled. None unless one
    /// enum alone has a variant of that name.
    fn enum_of_arms(&self) -> Option<Type> {
        let context = self.context?;
        if *self.peek() != Tok::Sym("{") {
            return None;
        }
        let mut k = 1;
        let mut last = None;
        loop {
            match self.peek_at(k) {
                Tok::Word(w) => last = Some(w.clone()),
                Tok::Sym("::") => {}
                _ => break,
            }
            k += 1;
        }
        let [name] = context.variants.get(&last?)?.as_slice() else {
            return None;
        };
        let open = context.enums.get(name)?;
        let given: BTreeMap<String, Type> = open
            .args
            .iter()
            .filter_map(|a| match a {
                Type::Param { name, .. } => Some((name.clone(), hole(name))),
                _ => None,
            })
            .collect();
        Some(Type::Enum(open.clone()).given(&given))
    }

    /// The type of `e` as far as some branch of it tells it, holes in
    /// what it reads aside: `Some(before ++ [x])` is `Option<[integer]>`
    /// for an `x` of `integer`, whatever `before` is. For a loop whose
    /// start does not tell its type, `Some([])`.
    /// The type the name `x` is wanted at where `e`, wanted as `want`,
    /// uses it: an argument of a call, a field of a record or variant
    /// written, a side of `==` or `++`, what a block or a branch gives.
    /// The first such place with no hole (finding 46 E12).
    fn wanted_for(&self, x: &str, e: &E, want: Option<&Type>, env: &mut Env) -> Option<Type> {
        let want = want.filter(|w| !holed(w));
        let Expression::Apply(op, args) = e else {
            return match e {
                Expression::Name(n) if n == x => want.cloned(),
                _ => None,
            };
        };
        // Each argument with the type it is wanted at.
        let mut wants: Vec<Option<Type>> = vec![None; args.len()];
        match op {
            Op::Call(f, _) => {
                if let Some(callee) = self.context.and_then(|c| c.simulation.calls.get(f)) {
                    for (k, (_, t)) in callee.takes.iter().enumerate() {
                        if k < wants.len() {
                            wants[k] = Some(t.clone());
                        }
                    }
                }
            }
            Op::Make(r) => {
                let r = match want {
                    Some(Type::Record(w)) if w.name == r.name && w.fields.len() == r.fields.len() => w.clone(),
                    _ => r.clone(),
                };
                for (k, (_, t)) in r.fields.iter().enumerate() {
                    if k < wants.len() {
                        wants[k] = Some(t.clone());
                    }
                }
            }
            Op::Variant(en, i) => {
                let en = match want {
                    Some(Type::Enum(w)) if w.name == en.name && w.variants.len() == en.variants.len() => w.clone(),
                    _ => en.clone(),
                };
                let ts = en.variants.get(*i).map(|(_, ts)| ts.clone()).unwrap_or_default();
                for (k, t) in ts.into_iter().enumerate() {
                    if k < wants.len() {
                        wants[k] = Some(t);
                    }
                }
            }
            Op::Equal | Op::Join if args.len() == 2 => {
                let other = |k: usize| self.told_type(env, &args[k].body);
                wants[0] = other(1).or_else(|| (*op == Op::Join).then(|| want.cloned()).flatten());
                wants[1] = other(0).or_else(|| (*op == Op::Join).then(|| want.cloned()).flatten());
            }
            Op::If if args.len() == 3 => {
                wants[0] = Some(Type::Truth);
                wants[1] = want.cloned();
                wants[2] = want.cloned();
            }
            Op::Match(_) => {
                for w in wants.iter_mut().skip(1) {
                    *w = want.cloned();
                }
            }
            Op::Let if args.len() == 2 => wants[1] = want.cloned(),
            _ => {}
        }
        for (a, w) in args.iter().zip(wants) {
            // A name bound again here hides `x`.
            if a.binds.iter().any(|b| b == x) {
                continue;
            }
            let depth = env.len();
            env.extend(a.binds.iter().map(|b| (b.clone(), None)));
            let found = self.wanted_for(x, &a.body, w.as_ref(), env);
            env.truncate(depth);
            if found.is_some() {
                return found;
            }
        }
        None
    }

    /// The type of `e` with what is not told yet left as holes: a loop
    /// carries its start's, a tuple its items'.
    fn told_open(&self, env: &Env, e: &E) -> Option<Type> {
        match e {
            Expression::Apply(Op::Fold, args) if args.len() == 3 => self.told_open(env, &args[1].body),
            Expression::Apply(Op::Make(r), _) if r.name.is_empty() => Some(Type::Record(r.clone())),
            _ => self.told_type(env, e).or_else(|| shape(e)),
        }
    }
    fn told_type(&self, env: &Env, e: &E) -> Option<Type> {
        if let Some(t) = self.type_in(env, e).filter(|t| !holed(t)) {
            return Some(t);
        }
        let Expression::Apply(op, args) = e else {
            return None;
        };
        let within = |a: &Arg<Op>| {
            let mut env = env.clone();
            env.extend(a.binds.iter().map(|x| (x.clone(), None)));
            self.told_type(&env, &a.body)
        };
        // `a` where the names it binds have the types `ts`.
        let with = |a: &Arg<Op>, ts: &[Type]| {
            let mut env = env.clone();
            env.extend(a.binds.iter().cloned().zip(ts.iter().cloned().map(Some)));
            self.told_type(&env, &a.body)
        };
        match op {
            Op::Match(_) => {
                let read = args.first().and_then(|a| self.told_type(env, &a.body));
                args.iter().skip(1).enumerate().find_map(|(k, a)| match &read {
                    Some(Type::Enum(e)) => {
                        let ts = e.variants.get(k).map(|(_, ts)| ts.clone()).unwrap_or_default();
                        with(a, &ts)
                    }
                    _ => within(a),
                })
            }
            Op::If => args.iter().skip(1).find_map(within),
            // A loop gives what it carries, as its start says.
            Op::Fold => args.get(1).and_then(within),
            Op::Until => args.first().and_then(within),
            // A call gives what its function says, whatever its arguments.
            Op::Call(f, _) => {
                let gives = self.context?.simulation.calls.get(f)?.gives.clone();
                Some(gives).filter(|t| !holed(t) && !self.context.is_some_and(|c| c.generics.contains_key(f)))
            }
            Op::Generic(f, given, _) => {
                let gives = self.context?.simulation.calls.get(f)?.gives.clone();
                let map: BTreeMap<String, Type> = given.iter().cloned().collect();
                Some(gives.given(&map)).filter(|t| !holed(t))
            }
            Op::Let => {
                let value = args.first().and_then(|a| self.told_type(env, &a.body));
                args.get(1).and_then(|b| with(b, &value.into_iter().collect::<Vec<_>>()))
            }
            Op::Join => args.iter().find_map(within),
            // A tuple: each item told by itself, or by the tuple's type
            // where that has no hole (finding 39 R).
            Op::Make(r) if r.name.is_empty() => {
                let fields: Option<Vec<(String, Type)>> = r
                    .fields
                    .iter()
                    .zip(args)
                    .map(|((n, t), a)| {
                        let told = match holed(t) {
                            true => within(a),
                            false => Some(t.clone()),
                        };
                        told.map(|t| (n.clone(), t))
                    })
                    .collect();
                let told = Type::Record(simulation::Record { fields: fields?.into_iter().collect(), ..r.clone() });
                Some(told).filter(|t| !holed(t))
            }
            Op::Seq(_) => args.iter().find_map(within).map(|t| Type::Seq(Box::new(t))),
            Op::Variant(e, i) => {
                let open = self.context?.enums.get(&e.name)?;
                let holds: Vec<Option<Type>> = args.iter().map(within).collect();
                Some(Type::Enum(self.told(open, *i, &holds))).filter(|t| !holed(t))
            }
            _ => None,
        }
    }

    fn told(&self, open: &simulation::Enum, i: usize, holds: &[Option<Type>]) -> simulation::Enum {
        let mut learnt = BTreeMap::new();
        for (t, h) in open.variants[i].1.iter().zip(holds) {
            if let Some(h) = h.as_ref().filter(|h| !holed(h)) {
                let mut more = learnt.clone();
                if t.learn(h, &mut more) {
                    learnt = more;
                }
            }
        }
        for a in &open.args {
            if let Type::Param { name, .. } = a {
                learnt.entry(name.clone()).or_insert_with(|| hole(name));
            }
        }
        match Type::Enum(open.clone()).given(&learnt) {
            Type::Enum(e) => e,
            _ => open.clone(),
        }
    }

    /// The type of the record `name`, as declared; with no field when
    /// nothing declares it.
    /// The type `Tree::#a` names, `Tree`: a record of the model; else,
    /// as a type parameter, the one it goes to, if of that name.
    fn named_type(&self, names: &[String]) -> Type {
        let name = names.iter().filter(|n| *n != "crate").cloned().collect::<Vec<_>>().join("::");
        match self.context.is_some_and(|c| c.records.contains_key(&name)) {
            true => Type::Record(self.record_type(&name)),
            false => Type::Param { name: format!("?#{name}"), bound: simulation::Bound::Any },
        }
    }

    fn record_type(&self, name: &str) -> simulation::Record {
        match self.context.and_then(|c| c.records.get(name)) {
            Some(r) => r.clone(),
            None => simulation::Record {
                name: name.to_string(),
                args: vec![],
                fields: vec![].into(),
            },
        }
    }

    /// `(6, 2) -> 3`: what is taken, always in parentheses, and what is given.
    pub(crate) fn row(&mut self) -> Result<(Vec<Value>, Value)> {
        let takes = self.values()?;
        self.expect("->")?;
        Ok((takes, self.value()?))
    }
    /// A row of a function's facts: `(6, 2) -> 3`, or as BDD says it
    /// (finding 16), `given sun::light() -> 2.0 when (5.0) then 10.0`,
    /// `given` left out when the environment gave nothing.
    fn example_row(&mut self) -> Result<Fact> {
        let given = match self.is_word("given") {
            true => self.givens()?,
            false => crate::model::Given::default(),
        };
        if self.eat_word("when") {
            let takes = self.values()?;
            self.expect_word("then")?;
            let (gives, effects) = self.then_list()?;
            return Ok(Fact {
                takes,
                gives,
                given,
                effects,
                origin: None,
            });
        }
        if !given.0.is_empty() {
            return self.expected("`when`");
        }
        let (takes, gives) = self.row()?;
        Ok(Fact {
            takes,
            gives: Some(gives),
            given,
            effects: Default::default(),
            origin: None,
        })
    }

    /// After `then`: what it gives, then the calls the run makes, each to
    /// a function with no body, `then 0, Disk::write("a.txt", _)`; or the
    /// calls alone (BDD step 2). A call is told from a value by its name,
    /// lowercase as a function's, where a variant's is `CamelCase`.
    pub(crate) fn then_list(&mut self) -> Result<(Option<Value>, crate::model::Effects)> {
        let gives = match self.call_at(0) || self.route_at(0) {
            true => None,
            false => {
                let v = self.value()?;
                if !(self.is(",") && (self.call_at(1) || self.route_at(1))) {
                    return Ok((Some(v), Default::default()));
                }
                self.bump();
                Some(v)
            }
        };
        let mut calls = Vec::new();
        let mut routes = Vec::new();
        loop {
            if self.route_ahead() {
                routes.push(self.row_route()?);
            } else {
                let path = self.raw_path()?.join("::");
                self.expect("(")?;
                let args = self.list(")", |p| match p.eat_word("_") {
                    true => Ok(None),
                    false => p.value().map(Some),
                })?;
                calls.push((path, args));
            }
            if !(self.is(",") && (self.call_at(1) || self.route_at(1))) {
                break;
            }
            self.bump();
        }
        Ok((gives, crate::model::Effects(calls, routes)))
    }
    /// At `i` tokens on, the word a route form of a row begins with.
    fn route_at(&self, i: usize) -> bool {
        matches!(self.peek_at(i), Tok::Word(w) if w == "never" || w == "once" || w == "exactly")
            || (matches!(self.peek_at(i), Tok::Word(w) if w == "at")
                && matches!(self.peek_at(i + 1), Tok::Word(w) if w == "least" || w == "most"))
    }
    /// A route form of a row (choice P7): `never f(_)`, `at most 2 f(_)`,
    /// `g(x) only after f(x) -> v`, values written as in a row; no
    /// `always`, which needs an expression.
    fn row_route(&mut self) -> Result<crate::model::RowRoute> {
        use simulation::{Compare, Route, RouteKind};
        let at = self.pos();
        let mut values = Vec::new();
        let count = |p: &mut Self, values: &mut Vec<Value>| -> Result<()> {
            let at = p.pos();
            match p.value()? {
                v @ Value::Int(_) => {
                    values.push(v);
                    Ok(())
                }
                _ => Err(error(P003, at, "a route of a row counts with a whole number")),
            }
        };
        let kind = if self.eat_word("never") {
            values.push(Value::Int(BigInt::from(0)));
            Some(RouteKind::Count(Compare::Exactly))
        } else if self.eat_word("once") {
            values.push(Value::Int(BigInt::from(1)));
            Some(RouteKind::Count(Compare::Exactly))
        } else if self.eat_word("exactly") {
            count(self, &mut values)?;
            Some(RouteKind::Count(Compare::Exactly))
        } else if self.eat_word("at") {
            let c = match self.eat_word("least") {
                true => Compare::AtLeast,
                false => {
                    self.expect_word("most")?;
                    Compare::AtMost
                }
            };
            count(self, &mut values)?;
            Some(RouteKind::Count(c))
        } else if self.is_word("always") {
            return Err(error(P003, at, "`always` takes a condition, an expression: write it in a claim"));
        } else {
            None
        };
        let call = self.row_pattern(&mut values)?;
        let (kind, after) = match kind {
            Some(k) => (k, None),
            None => {
                self.expect_word("only")?;
                self.expect_word("after")?;
                (RouteKind::After, Some(self.row_pattern(&mut values)?))
            }
        };
        let route = Route { kind, call, after };
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        for p in std::iter::once(&route.call).chain(route.after.iter()) {
            for a in p.args.iter().chain(p.gives.iter()) {
                if let simulation::Pat::Bind(n) = a {
                    *seen.entry(n.clone()).or_default() += 1;
                }
            }
        }
        if let Some((n, _)) = seen.iter().find(|(_, k)| **k < 2) {
            let message = format!(
                "the route binds `{n}`, and nothing else reads it: write `_` for any value, or name it twice to say two values are one"
            );
            return Err(error(P018, at, message));
        }
        Ok(crate::model::RowRoute { route, values })
    }
    fn row_pattern(&mut self, values: &mut Vec<Value>) -> Result<simulation::CallPattern> {
        let f = self.raw_path()?.join("::");
        self.expect("(")?;
        let pat = |p: &mut Self, values: &mut Vec<Value>| -> Result<simulation::Pat> {
            if p.eat_word("_") {
                return Ok(simulation::Pat::Any);
            }
            if let Tok::Word(w) = p.peek().clone() {
                if w.starts_with(|c: char| c.is_lowercase()) && w != "true" && w != "false"
                    && !matches!(p.peek_at(1), Tok::Sym("(") | Tok::Sym("::") | Tok::Sym("{"))
                {
                    p.bump();
                    return Ok(simulation::Pat::Bind(w));
                }
            }
            values.push(p.value()?);
            Ok(simulation::Pat::Is(values.len() - 1))
        };
        let mut args = Vec::new();
        while !self.eat(")") {
            args.push(pat(self, values)?);
            if !self.eat(",") {
                self.expect(")")?;
                break;
            }
        }
        let gives = match self.eat("->") {
            true => Some(pat(self, values)?),
            false => None,
        };
        Ok(simulation::CallPattern { f, args, gives })
    }
    /// At `i` tokens on, a call: a path whose last name is lowercase, then
    /// `(`; `when` and `given` begin a row.
    fn call_at(&self, mut i: usize) -> bool {
        if matches!(self.peek_at(i), Tok::Word(w) if w == "when" || w == "given") {
            return false;
        }
        loop {
            match (self.peek_at(i), self.peek_at(i + 1)) {
                (Tok::Word(_) | Tok::Raw(_), Tok::Sym("::")) => i += 2,
                (Tok::Word(w), Tok::Sym("(")) => {
                    return w.starts_with(|c: char| c.is_lowercase() || c == '_')
                }
                _ => return false,
            }
        }
    }
    /// `(a, b, …)`: a list of values, in parentheses.
    pub(crate) fn values(&mut self) -> Result<Vec<Value>> {
        self.expect("(")?;
        self.list(")", |p| p.value())
    }

    /// `given sun::light() -> 2.0, db::get(1) -> "a"`: what the
    /// environment gave a run, in order, each function by its whole path
    /// (finding 16).
    pub(crate) fn world(&mut self) -> Result<judgement::World> {
        self.expect_word("given")?;
        let mut rows = Vec::new();
        loop {
            let path = self.raw_path()?.join("::");
            let args = self.values()?;
            self.expect("->")?;
            let v = self.value()?;
            rows.push((path, args, v));
            if !(self.is(",") && self.comma_row()) {
                break;
            }
            self.bump();
        }
        Ok(judgement::World(rows))
    }
    /// `given llm::inference(_, "hi") -> "hello", …`: what the environment
    /// gave, as a row says it, `_` any argument (finding 30).
    fn givens(&mut self) -> Result<crate::model::Given> {
        self.expect_word("given")?;
        let mut rows = Vec::new();
        loop {
            let path = self.raw_path()?.join("::");
            self.expect("(")?;
            let args = self.list(")", |p| match p.eat_word("_") {
                true => Ok(None),
                false => p.value().map(Some),
            })?;
            self.expect("->")?;
            let v = self.value()?;
            rows.push((path, args, v));
            if !(self.is(",") && self.comma_row()) {
                break;
            }
            self.bump();
        }
        Ok(crate::model::Given(rows))
    }
    /// After a `,`, another row of a world: a path, then `(`.
    fn comma_row(&self) -> bool {
        let mut i = 1;
        loop {
            match (self.peek_at(i), self.peek_at(i + 1)) {
                (Tok::Word(_) | Tok::Raw(_), Tok::Sym("::")) => i += 2,
                (Tok::Word(_) | Tok::Raw(_), Tok::Sym("(")) => return true,
                _ => return false,
            }
        }
    }

    /// `3`, `-0.5`, `1/3`, `true`, `(1, 2.0)`, `Drop { h: 1.0, v: 0.0 }`.
    pub(crate) fn value(&mut self) -> Result<Value> {
        self.deeper(|p| p.value_at())
    }
    fn value_at(&mut self) -> Result<Value> {
        let at = self.pos();
        if self.eat("-") {
            return match self.bump() {
                Tok::Int(n) => Ok(Value::Int(-n)),
                Tok::Real(r) => Ok(Value::Real(Rational::integer(0).minus(&r))),
                _ => Err(error(P003, at, "`-` is written only before a number")),
            };
        }
        match self.peek().clone() {
            Tok::Int(n) => {
                self.bump();
                Ok(Value::Int(n))
            }
            Tok::Real(r) => {
                self.bump();
                Ok(Value::Real(r))
            }
            Tok::Word(w) if w == "true" || w == "false" => {
                self.bump();
                Ok(Value::Truth(w == "true"))
            }
            Tok::Str(s) => {
                self.bump();
                Ok(Value::Text(s))
            }
            Tok::Char(c) => {
                self.bump();
                Ok(Value::Char(c))
            }
            // `[1, 2]`, `[]`: of the type of its first value whose type is
            // told, else settled by where it goes (P009).
            Tok::Sym("[") => {
                self.bump();
                let holds = self.list("]", |p| p.value())?;
                let t = holds
                    .iter()
                    .map(type_of)
                    .find(|t| !holed(t))
                    .unwrap_or_else(|| hole("T"));
                let holds = holds.into_iter().map(|v| settle_value(v, &t)).collect();
                Ok(Value::Seq(t, holds))
            }
            Tok::Sym("(") => {
                self.bump();
                let mut values = vec![];
                let mut labels = vec![];
                while !self.is(")") {
                    // `(sum: 3, n: 2)`: a tuple with labels.
                    if matches!(self.peek(), Tok::Word(_) | Tok::Raw(_))
                        && *self.peek_at(1) == Tok::Sym(":")
                    {
                        labels.push(self.name()?);
                        self.bump();
                    }
                    values.push(self.value()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect(")")?;
                // `(v)` and `(v,)` are `v`: no tuple of one value.
                if values.len() == 1 {
                    return Ok(values.pop().unwrap_or(Value::Truth(true)));
                }
                if !labels.is_empty() && labels.len() != values.len() {
                    return self.expected("a label for each value, or none");
                }
                let Type::Record(mut r) = simulation::tuple(values.iter().map(type_of).collect())
                else {
                    unreachable!("a tuple is a record")
                };
                if !labels.is_empty() {
                    for ((name, _), label) in r.fields.iter_mut().zip(labels) {
                        *name = label;
                    }
                }
                Ok(Value::Record(r, values))
            }
            // `_`: any value, not stated (the user's S8): its type is the
            // one it goes to.
            Tok::Word(w) if w == "_" => {
                self.bump();
                Ok(Value::Any(Type::Param { name: "?_".to_string(), bound: simulation::Bound::Any }))
            }
            // `#a`: one value known only by its name (distinct opaque
            // values, the user's A to D, 2026-12-04): its type is the
            // one it goes to.
            Tok::Sym("#") => {
                self.bump();
                let n = self.name()?;
                Ok(Value::Named(Type::Param { name: "?#".to_string(), bound: simulation::Bound::Any }, n))
            }
            Tok::Word(_) | Tok::Raw(_) => {
                let names = self.raw_path()?;
                // `Tree::#a`: the same, its type written.
                if self.is("::") && *self.peek_at(1) == Tok::Sym("#") {
                    self.bump();
                    self.bump();
                    let n = self.name()?;
                    return Ok(Value::Named(self.named_type(&names), n));
                }
                // `Prices::with_tax`: a function, in a row of one that takes one.
                if !self.is("{") && !self.is("(") {
                    let path = self.call_path(names.clone());
                    if self.fn_ref(&path).is_some() {
                        return Ok(Value::Fn(path));
                    }
                }
                // `Id(5)`: a record that holds its values in order.
                let whole = names.iter().filter(|n| *n != "crate").cloned().collect::<Vec<_>>().join("::");
                if self.is("(") || self.is("{") {
                    self.record_form(&whole, self.is("("), at)?;
                }
                if self.is("(") && self.positional_record(&whole) {
                    self.bump();
                    let values = self.list(")", |p| p.value())?;
                    let fields = values.into_iter().enumerate().map(|(k, v)| (k.to_string(), v)).collect();
                    let (record, values) = self.made(&whole, fields, |v| Some(type_of(v)), at)?;
                    return Ok(Value::Record(record, values));
                }
                if !self.is("{") {
                    // A variant: `None`, `Some(1)`, `Option::Some(1)`.
                    let holds = match self.eat("(") {
                        true => self.list(")", |p| p.value())?,
                        false => vec![],
                    };
                    if let Some((open, i)) = self.named_variant(&names, at)? {
                        let message = holds_message(&open, i, holds.len());
                        return Err(error(P007, at, message));
                    }
                    return self.variant_value(&names, holds, at);
                }
                // `Move { x: 1, y: 2 }`: a variant that names what it holds.
                if let Some((open, i)) = self.named_variant(&names, at)? {
                    let holds = self.named_holds(&open, i, |p| p.value())?;
                    return self.variant_value(&names, holds, at);
                }
                // A record by its part's whole path, `agree::Settings`.
                let name = names
                    .iter()
                    .filter(|n| *n != "crate")
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("::");
                self.expect("{")?;
                // Printed by the code, a record the model writes with `..`:
                // a field the model does not state is part of its `..`, its
                // value not read (it may be of a type the model never names).
                let unstated = self
                    .context
                    .and_then(|c| c.declared.get(&name).cloned().flatten())
                    .filter(|d| self.printed && d.last().is_some_and(|n| n == REST));
                // Its fields, and `..` last when the others are not known:
                // Rust's struct pattern.
                let (mut fields, mut rest) = (vec![], false);
                while !self.eat("}") {
                    if self.eat("..") {
                        rest = true;
                        self.expect("}")?;
                        break;
                    }
                    let n = self.name()?;
                    self.expect(":")?;
                    if unstated.as_ref().is_some_and(|d| !d.contains(&n)) {
                        self.skip_value();
                    } else {
                        fields.push((n, self.value()?));
                    }
                    if !self.eat(",") {
                        self.expect("}")?;
                        break;
                    }
                }
                // Printed by the code: a record with `..` is known in the
                // fields the model states; the struct's others are its `..`.
                let open = self
                    .context
                    .and_then(|c| c.declared.get(&name).cloned().flatten())
                    .filter(|d| d.last().is_some_and(|n| n == REST));
                if let (true, Some(declared)) = (self.printed && !rest, open) {
                    let stated = fields
                        .into_iter()
                        .filter(|(n, _)| declared.contains(n))
                        .collect();
                    return self.known_in_part(&name, stated, at);
                }
                if rest {
                    return self.known_in_part(&name, fields, at);
                }
                let (record, values) = self.made(&name, fields, |v| Some(type_of(v)), at)?;
                Ok(Value::Record(record, values))
            }
            _ => self.expected("a value"),
        }
    }

    /// Past a value, unread: up to the `,` or the closing bracket that
    /// ends it, brackets inside kept together.
    fn skip_value(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.peek() {
                Tok::End => return,
                Tok::Sym("," | "}" | ")" | "]") if depth == 0 => return,
                Tok::Sym("(" | "[" | "{") => depth += 1,
                Tok::Sym(")" | "]" | "}") => depth -= 1,
                _ => {}
            }
            self.bump();
        }
    }

    /// The variant `names` names, holding `holds`; on the first reading a
    /// stand-in.
    fn variant_value(&self, names: &[String], holds: Vec<Value>, at: Pos) -> Result<Value> {
        let shown = names.join("::");
        if self.context.is_none() {
            let e = simulation::Enum {
                name: String::new(),
                args: vec![],
                variants: vec![(shown, holds.iter().map(type_of).collect())].into(),
                fields: Default::default(),
            };
            return Ok(Value::Variant(e, 0, holds));
        }
        let Some((open, i)) = self.variant_named(names, at)? else {
            return Err(error(
                P007,
                at,
                format!("`{shown}` is no variant of an enum of the model, nor a value"),
            ));
        };
        let wanted = open.variants[i].1.len();
        if wanted != holds.len() {
            return Err(error(P007, at, holds_message(&open, i, holds.len())));
        }
        let types: Vec<Option<Type>> = holds.iter().map(|v| Some(type_of(v))).collect();
        let e = self.told(&open, i, &types);
        Ok(Value::Variant(e, i, holds))
    }

    /// P003 when the declared record `name` is written in the other
    /// form: `Point(1, 2)` of one that names its fields (`in_order`),
    /// `Id { … }` of one that holds them in order.
    fn record_form(&self, name: &str, in_order: bool, at: Pos) -> Result<()> {
        let Some(declared) = self.context.and_then(|c| c.declared.get(name).cloned().flatten()) else {
            return Ok(());
        };
        let positional = simulation::positional(declared.iter().map(String::as_str));
        match (in_order, positional) {
            (true, false) if !declared.is_empty() => {
                let fields: Vec<String> = declared.iter().filter(|n| *n != REST).map(|n| format!("{n}: …")).collect();
                let message = format!("`{name}` names its fields: write `{name} {{ {} }}`", fields.join(", "));
                Err(error(P003, at, message))
            }
            (false, true) => {
                let values = vec!["…"; declared.len()].join(", ");
                Err(error(P003, at, format!("`{name}` holds its values in order: write `{name}({values})`, read `.0`")))
            }
            _ => Ok(()),
        }
    }

    /// Whether `name` is a declared record that holds its values in
    /// order, `record Id(integer)`.
    fn positional_record(&self, name: &str) -> bool {
        self.context
            .and_then(|c| c.declared.get(name).cloned().flatten())
            .is_some_and(|d| simulation::positional(d.iter().map(String::as_str)))
    }

    /// The variant `names` names, if it names what it holds: `Move` of
    /// `enum Step { Move { x: integer }, Stop }`. A declared record of that
    /// name is the record.
    fn named_variant(&self, names: &[String], at: Pos) -> Result<Option<(simulation::Enum, usize)>> {
        let whole = names.iter().filter(|n| *n != "crate").cloned().collect::<Vec<_>>().join("::");
        if self.context.is_some_and(|c| c.declared.contains_key(&whole)) {
            return Ok(None);
        }
        Ok(self.variant_named(names, at)?.filter(|(e, i)| e.fields_of(*i).is_some()))
    }

    /// `{ x: a, y: b }` after a variant that names what it holds: each
    /// read by `item`, in the order the variant declares them, each
    /// named once (P007).
    fn named_holds<T>(
        &mut self,
        open: &simulation::Enum,
        i: usize,
        mut item: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        let at = self.pos();
        self.expect("{")?;
        let v = open.variants[i].0.clone();
        let declared: Vec<String> = open.fields_of(i).map(<[String]>::to_vec).unwrap_or_default();
        let mut given: Vec<(String, T)> = vec![];
        while !self.eat("}") {
            let here = self.pos();
            let n = self.name()?;
            if !declared.contains(&n) {
                let message = format!("`{v}` has no field `{n}`: it names {}", declared.iter().map(|f| format!("`{f}`")).collect::<Vec<_>>().join(", "));
                return Err(error(P007, here, message));
            }
            if given.iter().any(|(m, _)| *m == n) {
                return Err(error(P007, here, format!("`{n}` of `{v}` is given twice")));
            }
            self.expect(":")?;
            given.push((n, item(self)?));
            if !self.eat(",") {
                self.expect("}")?;
                break;
            }
        }
        let missing: Vec<String> = declared.iter().filter(|f| !given.iter().any(|(n, _)| n == *f)).map(|f| format!("`{f}`")).collect();
        if !missing.is_empty() {
            return Err(error(P007, at, format!("`{v}` is not given {}: a variant is given every field", missing.join(", "))));
        }
        let mut holds = vec![];
        for f in &declared {
            let k = given.iter().position(|(n, _)| n == f).expect("given");
            holds.push(given.remove(k).1);
        }
        Ok(holds)
    }

    /// `R { f: v, .. }`: the declared record `R`, known in its fields
    /// `fields`, the others not.
    fn known_in_part(&self, name: &str, fields: Vec<(String, Value)>, at: Pos) -> Result<Value> {
        let Some(context) = self.context else {
            // The first reading: a stand-in, read again with the records.
            let mut known: Vec<(String, Type)> = fields
                .iter()
                .map(|(n, _)| (n.clone(), Type::Truth))
                .collect();
            known.push(("..".to_string(), Type::Truth));
            let r = simulation::Record {
                name: name.to_string(),
                args: vec![],
                fields: known.into(),
            };
            let mut values: Vec<Option<Value>> = fields.into_iter().map(|(_, v)| Some(v)).collect();
            values.push(None);
            return Ok(Value::Partial(r, values));
        };
        let Some(declared) = context.declared.get(name).cloned().flatten() else {
            let message = format!(
                "`{name} {{ .. }}` is known in part: `{name}` must be a record of the model with its fields declared"
            );
            return Err(error(P004, at, message));
        };
        let mut by_name: BTreeMap<String, Value> = BTreeMap::new();
        for (n, v) in fields {
            if !declared.contains(&n) {
                return Err(error(P004, at, format!("`{name}` has no field `{n}`")));
            }
            if by_name.insert(n.clone(), v).is_some() {
                return Err(error(P004, at, format!("field `{n}` is given twice")));
            }
        }
        let values = declared.iter().map(|n| by_name.remove(n)).collect();
        Ok(Value::partial(self.record_type(name), values))
    }

    /// A record made with `fields`, as written. When they are its
    /// declared fields, in any order, it is the declared record, its
    /// fields in their declared order. Else it is a record of that name
    /// with the fields written: `check` says what is wrong with it.
    fn made<X>(
        &self,
        name: &str,
        fields: Vec<(String, X)>,
        type_of: impl Fn(&X) -> Option<Type>,
        at: Pos,
    ) -> Result<(simulation::Record, Vec<X>)> {
        let Some(context) = self.context else {
            let fields_ = fields
                .iter()
                .map(|(n, _)| (n.clone(), Type::Truth))
                .collect();
            let r = simulation::Record {
                name: name.to_string(),
                args: vec![],
                fields: fields_,
            };
            return Ok((r, fields.into_iter().map(|(_, x)| x).collect()));
        };
        if let Some(Some(declared)) = context.declared.get(name) {
            let written: BTreeSet<&String> = fields.iter().map(|(n, _)| n).collect();
            let wanted: BTreeSet<&String> = declared.iter().collect();
            if declared.last().is_some_and(|n| n == REST) && !written.contains(&REST.to_string()) {
                let shown: Vec<String> = fields.iter().map(|(n, _)| format!("{n}: …")).collect();
                let message = format!(
                    "`{name}` has `..`, fields the model does not state, so no whole value of it is written: write one known in part, `{name} {{ {}, .. }}`, in a row; a function that makes one has no body",
                    shown.join(", ")
                );
                return Err(error(P004, at, message));
            }
            if written == wanted && written.len() == fields.len() {
                let mut by_name: BTreeMap<String, X> = fields.into_iter().collect();
                let xs: Vec<X> = declared.iter().filter_map(|n| by_name.remove(n)).collect();
                let open = self.record_type(name);
                let Some(params) = context.params.get(name).filter(|p| !p.is_empty()) else {
                    return Ok((open, xs));
                };
                // Its parameters, learnt from what its fields are given.
                let mut learnt = BTreeMap::new();
                for ((_, t), x) in open.fields.iter().zip(&xs) {
                    if let Some(u) = type_of(x).filter(|u| !holed(u)) {
                        let mut more = learnt.clone();
                        if t.learn(&u, &mut more) {
                            learnt = more;
                        }
                    }
                }
                // One its fields do not tell is a hole, settled by where the
                // record goes (`Parser::settle`), else P009.
                for (p, _) in params {
                    learnt.entry(p.clone()).or_insert_with(|| hole(p));
                }
                return match Type::Record(open).given(&learnt) {
                    Type::Record(r) => Ok((r, xs)),
                    _ => unreachable!("a record stays a record"),
                };
            }
        }
        let mut types = vec![];
        for (n, x) in &fields {
            let Some(t) = type_of(x) else {
                let message =
                    format!("the type of field `{n}` of this `{name}` cannot be told here");
                return Err(error(P004, at, message));
            };
            types.push((n.clone(), t));
        }
        let r = simulation::Record {
            name: name.to_string(),
            args: vec![],
            fields: types.into(),
        };
        Ok((r, fields.into_iter().map(|(_, x)| x).collect()))
    }

    // ------------------------------------------------ simulation expressions

    /// The type of `e` in `env`: on the first reading, any.
    /// The type of `e` as far as its shape tells it where its parts do
    /// not all type here: a record made is of its record, whatever its
    /// fields hold (`B { items: [] }`, `Gate { n: 0 }` with `n` an
    /// `i64`); a call gives what its function gives (`g.earn(l, 1)`).
    fn shape_of(&self, env: &Env, e: &E) -> Option<Type> {
        self.type_in(env, e).or_else(|| match e {
            Expression::Apply(Op::Make(r), _) if !r.name.is_empty() => Some(Type::Record(r.clone())),
            Expression::Apply(Op::Call(path, _), _) => {
                let gives = self.context?.simulation.calls.get(path.as_str())?.gives.clone();
                (!crate::generic::holds_param(&gives)).then_some(gives)
            }
            _ => None,
        })
    }

    fn type_in(&self, env: &Env, e: &E) -> Option<Type> {
        self.context?;
        let mut inputs = BTreeMap::new();
        for (n, t) in env {
            match t {
                Some(t) => inputs.insert(n.clone(), t.clone()),
                None => inputs.remove(n),
            };
        }
        let context = self.context?;
        let standard = match &self.contract {
            Some(c) => context.contracts.get(c).cloned().unwrap_or_default(),
            None => context.simulation.clone(),
        };
        typed(&standard, &inputs, e)
    }
    /// The machine integer type of `k + 1` where `k` is one: whole
    /// numbers beside a machine integer are of its type (choice P2), in a
    /// tuple's item as in a result.
    fn machine_sum(&self, env: &Env, e: &E) -> Option<Type> {
        fn whole(e: &E) -> bool {
            match e {
                Expression::Apply(Op::Int(_), a) => a.is_empty(),
                Expression::Apply(Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem, a) => a.len() == 2 && a.iter().all(|a| a.binds.is_empty() && whole(&a.body)),
                _ => false,
            }
        }
        let Expression::Apply(Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem, args) = e else { return None };
        let [a, b] = &args[..] else { return None };
        let side = |x: &E| match self.type_in(env, x).or_else(|| self.machine_sum(env, x)) {
            Some(t @ Type::Machine(_)) => Some(t),
            _ => None,
        };
        match (side(&a.body), side(&b.body)) {
            (Some(t), None) if whole(&b.body) => Some(t),
            (None, Some(t)) if whole(&a.body) => Some(t),
            (Some(t), Some(u)) if t == u => Some(t),
            _ => None,
        }
    }

    /// `e`, its whole literals beside a machine integer written as that
    /// type, so that a tuple's item tells its type: `k + 1`, and
    /// `t == 105` or `!(t < 0) && t <= 9` with `t` an `i64` (gap 21: two
    /// `then` lines are a tuple of such).
    fn machine_literals(&self, env: &Env, e: E) -> E {
        if self.type_or_any(env, &e).is_some() {
            return e;
        }
        match e {
            Expression::Apply(Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem, _) => match self.machine_sum(env, &e) {
                Some(Type::Machine(m)) => fixed_literals(e, m),
                _ => e,
            },
            Expression::Apply(op @ (Op::Equal | Op::Less | Op::AtMost), args)
                if args.len() == 2 && args.iter().all(|a| a.binds.is_empty()) =>
            {
                let mut sides: Vec<E> = args.into_iter().map(|a| self.machine_literals(env, a.body)).collect();
                let machine = |x: &E| match self.type_in(env, x) {
                    Some(Type::Machine(m)) => Some(m),
                    _ => None,
                };
                match (machine(&sides[0]), machine(&sides[1])) {
                    (Some(m), None) if whole_literal(&sides[1]) => sides[1] = fixed_literals(sides[1].clone(), m),
                    (None, Some(m)) if whole_literal(&sides[0]) => sides[0] = fixed_literals(sides[0].clone(), m),
                    _ => {}
                }
                Expression::Apply(op, sides.into_iter().map(|body| Arg { binds: vec![], body }).collect())
            }
            // `later(5)` of a function that takes an `i64`: the `5` is one.
            Expression::Apply(Op::Call(f, site), args) if args.iter().all(|a| a.binds.is_empty()) => {
                let takes: Vec<Type> = self
                    .context
                    .and_then(|c| c.simulation.calls.get(&f).map(|callee| callee.takes.iter().map(|(_, t)| t.clone()).collect()))
                    .unwrap_or_default();
                let args = args
                    .into_iter()
                    .enumerate()
                    .map(|(k, a)| {
                        let body = self.machine_literals(env, a.body);
                        let body = match takes.get(k) {
                            Some(Type::Machine(m)) if whole_literal(&body) => fixed_literals(body, *m),
                            _ => body,
                        };
                        Arg { binds: vec![], body }
                    })
                    .collect();
                Expression::Apply(Op::Call(f, site), args)
            }
            Expression::Apply(op @ (Op::Not | Op::And | Op::Or), args) if args.iter().all(|a| a.binds.is_empty()) => Expression::Apply(
                op,
                args.into_iter().map(|a| Arg { binds: vec![], body: self.machine_literals(env, a.body) }).collect(),
            ),
            other => other,
        }
    }

    fn type_or_any(&self, env: &Env, e: &E) -> Option<Type> {
        match self.context {
            None => Some(Type::Truth),
            Some(_) => self.type_in(env, e),
        }
    }

    /// An expression. A `let` is written in a block, `{ let x = a; b }`,
    /// as in Rust.
    pub(crate) fn expr(&mut self, env: &mut Env) -> Result<E> {
        self.deeper(|p| p.expr_at(env))
    }
    fn expr_at(&mut self, env: &mut Env) -> Result<E> {
        if self.is_word("let") {
            return Err(error(
                P003,
                self.pos(),
                "a `let` is written in a block, as in Rust: `{ let x = a; b }` (`let x = a in b` is no longer read)",
            ));
        }
        self.or(env)
    }

    /// What follows `{` in a block, up to and with its `}`: `let x = a;`
    /// and `e;` before the last expression, as in Rust. `e;` drops what
    /// `e` gives, which must be `()` (P016): it is written for what it
    /// does, a call to the environment. A block ending in `;` gives `()`.
    /// Each is a `Let`: `e; r` binds `_`, which nothing reads.
    pub(crate) fn block(&mut self, env: &mut Env) -> Result<E> {
        self.deeper(|p| p.block_at(env))
    }
    fn block_at(&mut self, env: &mut Env) -> Result<E> {
        let let_ = |a: E, x: String, b: E| {
            Expression::Apply(
                Op::Let,
                vec![
                    Arg {
                        binds: vec![],
                        body: a,
                    },
                    Arg {
                        binds: vec![x],
                        body: b,
                    },
                ],
            )
        };
        let at = self.pos();
        if self.eat_word("let") {
            let x = self.name()?;
            self.expect("=")?;
            let a = self.inner(env)?;
            if self.is_word("in") {
                return Err(error(
                    P003,
                    self.pos(),
                    format!("`let {x} = … in …` is written in a block, as in Rust: `{{ let {x} = …; … }}`"),
                ));
            }
            self.expect(";")?;
            if self.is("}") {
                return self.expected("an expression after `let`, which gives the block's value");
            }
            // `let t = k + 1;` with `k` an `i64`: `t` is one too.
            let a = self.machine_literals(env, a);
            // A record made is of its record, whatever its fields hold
            // (`B { items: [] }`, an empty list's type untold).
            let t = self.shape_of(env, &a);
            env.push((x.clone(), t));
            let b = self.block(env);
            env.pop();
            return Ok(let_(a, x, b?));
        }
        let e = self.inner(env)?;
        if !self.eat(";") {
            self.expect("}")?;
            return Ok(e);
        }
        match self.type_in(env, &e) {
            Some(t) if t != simulation::tuple(vec![]) => {
                let message = format!(
                    "`;` drops what this gives, of type `{}`: only `()` is dropped, as a call made for what it does; name it with `let x = …;` to use it",
                    crate::print::type_(&t)
                );
                return Err(error(P016, at, message));
            }
            _ => {}
        }
        let rest = match self.eat("}") {
            true => self.tuple(vec![], env, at)?,
            false => {
                env.push(("_".to_string(), None));
                let rest = self.block(env);
                env.pop();
                rest?
            }
        };
        Ok(let_(e, "_".to_string(), rest))
    }
    fn or(&mut self, env: &mut Env) -> Result<E> {
        let mut e = self.and(env)?;
        while self.eat("||") {
            e = apply(Op::Or, vec![e, self.and(env)?]);
        }
        Ok(e)
    }
    fn and(&mut self, env: &mut Env) -> Result<E> {
        let mut e = self.compare(env)?;
        while self.eat("&&") {
            e = apply(Op::And, vec![e, self.compare(env)?]);
        }
        Ok(e)
    }
    /// One comparison at most, as in Rust: `a < b < c` is refused.
    fn compare(&mut self, env: &mut Env) -> Result<E> {
        let a = self.sum(env)?;
        let op = match self.peek() {
            Tok::Sym(s) if ["==", "!=", "<", "<=", ">", ">="].contains(s) => *s,
            _ => return Ok(a),
        };
        self.bump();
        let b = self.sum(env)?;
        Ok(match op {
            "==" => apply(Op::Equal, vec![a, b]),
            "!=" => apply(Op::Not, vec![apply(Op::Equal, vec![a, b])]),
            "<" => apply(Op::Less, vec![a, b]),
            "<=" => apply(Op::AtMost, vec![a, b]),
            ">" => apply(Op::Less, vec![b, a]),
            _ => apply(Op::AtMost, vec![b, a]),
        })
    }
    fn sum(&mut self, env: &mut Env) -> Result<E> {
        let mut e = self.product(env)?;
        loop {
            let op = match self.peek() {
                Tok::Sym("+") => Op::Add,
                Tok::Sym("-") => Op::Sub,
                Tok::Sym("++") => Op::Join,
                _ => return Ok(e),
            };
            self.bump();
            e = apply(op, vec![e, self.product(env)?]);
        }
    }
    fn product(&mut self, env: &mut Env) -> Result<E> {
        let mut e = self.cast(env)?;
        loop {
            let op = match self.peek() {
                Tok::Sym("*") => Op::Mul,
                Tok::Sym("/") => Op::Div,
                Tok::Sym("%") => Op::Rem,
                _ => return Ok(e),
            };
            self.bump();
            e = apply(op, vec![e, self.cast(env)?]);
        }
    }
    /// `x as i64`: an integer as another integer type, `integer` or a
    /// machine one, checked: no value past the type's range, never a
    /// wrap (the user's go, 2026-12-19, as Dafny's `as`). Between `*`
    /// and `-`, as in Rust: `a * b as i64` is `a * (b as i64)`.
    fn cast(&mut self, env: &mut Env) -> Result<E> {
        let mut e = self.unary(env)?;
        while self.is_word("as") {
            self.bump();
            let at = self.pos();
            let to = match self.bump() {
                Tok::Word(w) if w == "integer" => None,
                Tok::Word(w) if simulation::Machine::named(&w).is_some() => simulation::Machine::named(&w),
                other => {
                    let message = format!(
                        "`as` converts to an integer type, `integer` or `i8` to `u64`, and {} is none",
                        describe(&other)
                    );
                    return Err(error(P003, at, message));
                }
            };
            e = apply(Op::As(to), vec![e]);
        }
        Ok(e)
    }
    fn unary(&mut self, env: &mut Env) -> Result<E> {
        let at = self.pos();
        if self.eat("!") {
            return Ok(apply(Op::Not, vec![self.deeper(|p| p.unary(env))?]));
        }
        if self.eat("-") {
            // Only a number: there is no negation of an expression.
            return match self.bump() {
                Tok::Int(n) => self.postfix(apply(Op::Int(-n), vec![]), env),
                Tok::Real(r) => {
                    self.postfix(apply(Op::Real(Rational::integer(0).minus(&r)), vec![]), env)
                }
                _ => Err(error(
                    P003,
                    at,
                    "`-` is written only before a number: write `0 - x`",
                )),
            };
        }
        let e = self.primary(env)?;
        self.postfix(e, env)
    }
    /// `.x`, `.0`, `.len()`, `[i]`.
    fn postfix(&mut self, mut e: E, env: &mut Env) -> Result<E> {
        loop {
            if self.eat("[") {
                let i = self.inner(env)?;
                self.expect("]")?;
                e = apply(Op::Index, vec![e, i]);
                continue;
            }
            if !self.is(".") {
                break;
            }
            self.bump();
            if matches!(self.peek(), Tok::Word(w) if w == "len" || w == "decoded")
                && *self.peek_at(1) == Tok::Sym("(")
            {
                let op = match self.bump() {
                    Tok::Word(w) if w == "len" => Op::Len,
                    _ => Op::Decoded,
                };
                self.bump();
                self.expect(")")?;
                e = apply(op, vec![e]);
                continue;
            }
            // `xs.fold(sum: 0) { x -> sum + x }`, `xs.fold((sum: 0, n: 0))
            // { x -> (sum + x, n + 1) }`: a loop over `xs`.
            if matches!(self.peek(), Tok::Word(w) if w == "fold")
                && *self.peek_at(1) == Tok::Sym("(")
            {
                self.bump();
                self.bump();
                let (labels, start) = self.carried(env)?;
                self.expect(")")?;
                self.expect("{")?;
                let x = self.name()?;
                self.expect("->")?;
                let of = match self.type_in(env, &e) {
                    Some(Type::Seq(t)) => Some(*t),
                    _ => None,
                };
                let types = self.carried_types(env, &start, labels.len());
                let depth = env.len();
                env.push((x.clone(), of));
                env.extend(labels.iter().cloned().zip(types));
                let next = self.block(env);
                env.truncate(depth);
                let next = next?;
                let binds = [vec![x], labels].concat();
                e = Expression::Apply(
                    Op::Fold,
                    vec![
                        Arg {
                            binds: vec![],
                            body: e,
                        },
                        Arg {
                            binds: vec![],
                            body: start,
                        },
                        Arg { binds, body: next },
                    ],
                );
                continue;
            }
            // `xs.any { x -> p }`, `.all`, `.count`: a fold, written short
            // (dry run, choice P6).
            if matches!(self.peek(), Tok::Word(w) if w == "any" || w == "all" || w == "count")
                && *self.peek_at(1) == Tok::Sym("{")
            {
                let Tok::Word(kind) = self.bump() else { unreachable!("a word") };
                self.bump();
                let x = self.name()?;
                self.expect("->")?;
                let of = match self.type_in(env, &e) {
                    Some(Type::Seq(t)) => Some(*t),
                    _ => None,
                };
                let depth = env.len();
                env.push((x.clone(), of));
                let p = self.block(env);
                env.truncate(depth);
                let p = p?;
                let carried = format!("#{kind}");
                let held = Expression::Name(carried.clone());
                let (start, next) = match kind.as_str() {
                    "any" => (apply(Op::Truth(false), vec![]), apply(Op::Or, vec![held, p])),
                    "all" => (apply(Op::Truth(true), vec![]), apply(Op::And, vec![held, p])),
                    _ => (
                        apply(Op::Int(BigInt::from(0)), vec![]),
                        apply(
                            Op::If,
                            vec![p, apply(Op::Add, vec![held.clone(), apply(Op::Int(BigInt::from(1)), vec![])]), held],
                        ),
                    ),
                };
                e = Expression::Apply(
                    Op::Fold,
                    vec![
                        Arg { binds: vec![], body: e },
                        Arg { binds: vec![], body: start },
                        Arg { binds: vec![x, carried], body: next },
                    ],
                );
                continue;
            }
            let affix = match self.peek() {
                Tok::Word(w) if w == "starts_with" => Some(Op::StartsWith),
                Tok::Word(w) if w == "ends_with" => Some(Op::EndsWith),
                Tok::Word(w) if w == "contains" => Some(Op::Contains),
                _ => None,
            };
            if let Some(op) = affix.filter(|_| *self.peek_at(1) == Tok::Sym("(")) {
                self.bump();
                self.bump();
                let b = self.inner(env)?;
                self.expect(")")?;
                e = apply(op, vec![e, b]);
                continue;
            }
            // `t.call(x)`: a method, the function of `t`'s part that
            // takes `self` first.
            if let (Tok::Word(name), Tok::Sym("(")) = (self.peek().clone(), self.peek_at(1).clone())
            {
                let at = self.pos();
                self.bump();
                self.bump();
                let mut args = vec![e];
                args.extend(self.list(")", |p| p.inner(&mut env.clone()))?);
                let Some(context) = self.context else {
                    e = apply(Op::Call(format!("?::{name}"), site_of(at)), args);
                    continue;
                };
                let of = self.shape_of(env, &args[0].clone());
                let path = match &of {
                    Some(Type::Record(r)) => Some(format!("{}::{name}", r.name)),
                    // A value of a parameter a contract bounds: the
                    // contract's method (`s.gives(…)` with `S: Standard`).
                    Some(Type::Param { name: p, .. }) => self
                        .bounds
                        .iter()
                        .find(|(q, _)| q == p)
                        .map(|(q, c)| crate::generic::method_path(q, c, &name)),
                    _ => None,
                };
                let method = path.as_ref().filter(|p| {
                    context
                        .simulation
                        .calls
                        .get(p.as_str())
                        .is_some_and(|c| c.takes.first().is_some_and(|(n, _)| n == "self"))
                });
                let Some(path) = method else {
                    let what = match &of {
                        Some(t) => format!("`{}`", crate::print::type_(t)),
                        None => "a value whose type cannot be told here".to_string(),
                    };
                    let message = format!(
                        "`.{name}(…)` calls a method, and {what} has no method `{name}`: a method is a function of the value's part taking `self` first"
                    );
                    return Err(error(P013, at, message));
                };
                e = apply(Op::Call(path.clone(), site_of(at)), args);
                continue;
            }
            let field = match self.bump() {
                Tok::Word(w) => w,
                Tok::Int(n) => n.to_string(),
                _ => {
                    self.i -= 1;
                    return self.expected("a field");
                }
            };
            e = apply(Op::Field(field), vec![e]);
        }
        Ok(e)
    }
    fn primary(&mut self, env: &mut Env) -> Result<E> {
        let at = self.pos();
        match self.peek().clone() {
            // `"abc"`: a text, `[~char]` (finding 3, step 3).
            Tok::Str(s) => {
                self.bump();
                Ok(apply(Op::Text(s), vec![]))
            }
            // `'a'`: a char, one grapheme (the user's A, 2026-12-19).
            Tok::Char(c) => {
                self.bump();
                Ok(apply(Op::Char(c), vec![]))
            }
            Tok::Int(n) => {
                self.bump();
                Ok(apply(Op::Int(n), vec![]))
            }
            Tok::Real(r) => {
                self.bump();
                Ok(apply(Op::Real(r), vec![]))
            }
            Tok::Word(w) if w == "true" || w == "false" => {
                self.bump();
                Ok(apply(Op::Truth(w == "true"), vec![]))
            }
            Tok::Word(w) if w == "if" => {
                self.bump();
                let was = std::mem::replace(&mut self.no_record, true);
                let c = self.expr(env);
                self.no_record = was;
                let c = c?;
                self.expect("{")?;
                let a = self.block(env)?;
                self.expect_word("else")?;
                let b = match self.is_word("if") {
                    true => self.primary(env)?,
                    false => {
                        self.expect("{")?;
                        self.block(env)?
                    }
                };
                Ok(apply(Op::If, vec![c, a, b]))
            }
            Tok::Word(w) if w == "match" => {
                self.bump();
                self.match_(env, at)
            }
            // `until((h: s, got: g), done) { (h2, g2) }`, `until(r: g, r.stop)
            // { next(r) }`: a loop while `done` does not hold.
            Tok::Word(w)
                if w == "until" && *self.peek_at(1) == Tok::Sym("(") && !self.own(&w) =>
            {
                self.bump();
                self.bump();
                let (labels, start) = self.carried(env)?;
                self.expect(",")?;
                let types = self.carried_types(env, &start, labels.len());
                let depth = env.len();
                env.extend(labels.iter().cloned().zip(types));
                let read = (|| {
                    let done = self.inner(env)?;
                    self.expect(")")?;
                    self.expect("{")?;
                    let next = self.block(env)?;
                    Ok((done, next))
                })();
                env.truncate(depth);
                let (done, next) = read?;
                Ok(Expression::Apply(
                    Op::Until,
                    vec![
                        Arg {
                            binds: vec![],
                            body: start,
                        },
                        Arg {
                            binds: labels.clone(),
                            body: done,
                        },
                        Arg {
                            binds: labels,
                            body: next,
                        },
                    ],
                ))
            }
            // `calls(Tool::call)`: the calls the run made to a function.
            Tok::Word(w)
                if w == "calls" && *self.peek_at(1) == Tok::Sym("(") && !self.own(&w) =>
            {
                self.bump();
                self.bump();
                let names = self.raw_path()?;
                self.expect(")")?;
                Ok(apply(Op::Calls(self.call_path(names)), vec![]))
            }
            // `integer::from(x)`, `i64::from(x)`: a machine integer widened.
            Tok::Word(w)
                if (w == "integer" || simulation::Machine::named(&w).is_some())
                    && *self.peek_at(1) == Tok::Sym("::")
                    && matches!(self.peek_at(2), Tok::Word(f) if f == "from")
                    && *self.peek_at(3) == Tok::Sym("(") =>
            {
                for _ in 0..4 {
                    self.bump();
                }
                let x = self.inner(env)?;
                self.expect(")")?;
                Ok(apply(Op::Widen(simulation::Machine::named(&w)), vec![x]))
            }
            // `u8::narrow(x)`: an integer as a machine type, no value
            // past its range.
            Tok::Word(w)
                if simulation::Machine::named(&w).is_some()
                    && *self.peek_at(1) == Tok::Sym("::")
                    && matches!(self.peek_at(2), Tok::Word(f) if f == "narrow")
                    && *self.peek_at(3) == Tok::Sym("(") =>
            {
                for _ in 0..4 {
                    self.bump();
                }
                let x = self.inner(env)?;
                self.expect(")")?;
                let m = simulation::Machine::named(&w).ok_or_else(|| error(P003, at, "a machine type"))?;
                Ok(apply(Op::Narrow(m), vec![x]))
            }
            Tok::Word(w) if self.route_ahead() => {
                let _ = w;
                self.route(env, at)
            }
            Tok::Word(w)
                if w == "within" && *self.peek_at(1) == Tok::Sym("(") && !self.own(&w) =>
            {
                self.bump();
                self.bump();
                let args = self.list(")", |p| p.inner(&mut env.clone()))?;
                if args.len() != 3 {
                    return Err(error(P003, at, "`within(a, b, tolerance)` takes three"));
                }
                Ok(apply(Op::Within, args))
            }
            Tok::Word(w) if w == "let" => Err(error(
                P003,
                at,
                "a `let` is written in a block, as in Rust: `{ let x = a; b }` (`let x = a in b` is no longer read)",
            )),
            // `{ let x = a; b }`, `{ e; r }`: a block, as in Rust.
            Tok::Sym("{") => {
                self.bump();
                self.block(env)
            }
            // `[a, b]`, `[]`: of the type of its first value whose type is
            // told, else settled by where it goes (P009).
            Tok::Sym("[") => {
                self.bump();
                let holds = self.list("]", |p| p.inner(&mut env.clone()))?;
                let t = holds
                    .iter()
                    .find_map(|h| self.type_in(env, h).filter(|t| !holed(t)))
                    .unwrap_or_else(|| hole("T"));
                Ok(apply(Op::Seq(t), holds))
            }
            Tok::Sym("(") => {
                // `(sum: 0, n: 0)`: a tuple whose values have labels.
                if matches!(self.peek_at(1), Tok::Word(_) | Tok::Raw(_)) && *self.peek_at(2) == Tok::Sym(":") {
                    let (_, e) = self.carried(env)?;
                    return Ok(e);
                }
                self.bump();
                if self.eat(")") {
                    return self.tuple(vec![], env, at);
                }
                let first = self.inner(env)?;
                if self.eat("..") {
                    let hi = self.inner(env)?;
                    self.expect(")")?;
                    self.expect(".")?;
                    self.expect_word_any("all")?;
                    self.expect("(")?;
                    self.expect("|")?;
                    let x = self.name()?;
                    self.expect("|")?;
                    env.push((x.clone(), Some(Type::Int)));
                    let p = self.inner(env);
                    env.pop();
                    let p = p?;
                    self.expect(")")?;
                    let args = vec![
                        Arg {
                            binds: vec![],
                            body: first,
                        },
                        Arg {
                            binds: vec![],
                            body: hi,
                        },
                        Arg {
                            binds: vec![x],
                            body: p,
                        },
                    ];
                    return Ok(Expression::Apply(Op::All, args));
                }
                if self.eat(")") {
                    return Ok(first);
                }
                self.expect(",")?;
                let mut items = vec![first];
                while !self.is(")") {
                    items.push(self.inner(env)?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect(")")?;
                // `(x,)` is `x`: no tuple of one value.
                if items.len() == 1 {
                    return Ok(items.pop().expect("one"));
                }
                self.tuple(items, env, at)
            }
            ref t @ (Tok::Word(_) | Tok::Raw(_))
                if matches!(t, Tok::Word(w) if w == "crate")
                    || matches!(self.peek_at(1), Tok::Sym("::") | Tok::Sym("(")) =>
            {
                let names = self.raw_path()?;
                // `f(x)`: a call of an input that is a function; any other
                // input called is P024.
                if names.len() == 1 && self.is("(") {
                    if let Some((_, t)) = env.iter().rev().find(|(n, _)| *n == names[0]) {
                        return match t.clone() {
                            // A type parameter, before contracts are known: the
                            // reading with them says whether it is a function.
                            Some(t @ Type::Fn(..)) | Some(t @ Type::Param { .. }) if matches!(t, Type::Fn(..)) || self.context.is_none() => {
                                self.bump();
                                let args = self.list(")", |p| p.inner(&mut env.clone()))?;
                                Ok(apply(Op::CallInput(names[0].clone(), t), args))
                            }
                            t => {
                                let shown = t.map_or("a value".to_string(), |t| format!("`{}`", crate::print::type_(&t)));
                                Err(error(
                                    P024,
                                    at,
                                    format!("`{}` is {shown}, no function: only an input written `{}: fn(…) -> …` is called", names[0], names[0]),
                                ))
                            }
                        };
                    }
                }
                // `agree::Settings { … }`: a record by its part's path. Once
                // parts are known, the path is one name, the part's whole.
                let whole: Vec<String> = names.iter().filter(|n| *n != "crate").cloned().collect();
                let record = match self.known_parts() {
                    Some(_) => whole.len() == 1,
                    None => whole.last().is_some_and(|n| n.starts_with(char::is_uppercase)),
                };
                if self.is("{") && !self.no_record && record {
                    return self.record_literal(whole.join("::"), env, at);
                }
                let a_function = self.context.is_some_and(|c| {
                    c.calling.resolve(self.part.as_deref(), self.contract.as_deref(), &names[0]).is_some()
                });
                if self.is("(") && !a_function {
                    self.record_form(&whole.join("::"), true, at)?;
                }
                // `Id(5)`: a record that holds its values in order.
                if self.is("(") && self.positional_record(&whole.join("::")) {
                    self.bump();
                    let items = self.list(")", |p| p.inner(&mut env.clone()))?;
                    let fields = items.into_iter().enumerate().map(|(k, e)| (k.to_string(), e)).collect();
                    let (record, args) = self.made(&whole.join("::"), fields, |e| self.type_or_any(env, e), at)?;
                    return Ok(apply(Op::Make(record), args));
                }
                let function = self.context.is_some_and(|c| {
                    names.len() > 1
                        || c.calling
                            .resolve(self.part.as_deref(), self.contract.as_deref(), &names[0])
                            .is_some()
                }) && !(names.len() == 2
                    && self
                        .context
                        .is_some_and(|c| c.enums.contains_key(&names[0])));
                if !function {
                    if let Some((open, i)) = self.variant_named(&names, at)? {
                        if open.fields_of(i).is_some() {
                            if !self.is("{") || self.no_record {
                                return Err(error(P007, at, holds_message(&open, i, 0)));
                            }
                            let holds = self.named_holds(&open, i, |p| p.inner(&mut env.clone()))?;
                            return self.variant_expr(&open, i, holds, env, at);
                        }
                        let holds = match self.eat("(") {
                            true => self.list(")", |p| p.inner(&mut env.clone()))?,
                            false => vec![],
                        };
                        return self.variant_expr(&open, i, holds, env, at);
                    }
                }
                // `empty::<integer>()`: the function's type parameters,
                // written, as Rust's turbofish.
                let mut types = None;
                if self.is("::") && *self.peek_at(1) == Tok::Sym("<") {
                    self.bump();
                    self.bump();
                    types = Some((self.pos(), self.list(">", |p| p.type_())?));
                }
                if !self.is("(") && self.context.is_none() && types.is_none() {
                    // `Light::Red`: the first reading knows no enum yet.
                    return Ok(Expression::Name(names.join("::")));
                }
                // `Prices::with_tax` given where a function is taken.
                if !self.is("(") && types.is_none() {
                    if let Some(r) = self.fn_ref(&self.call_path(names.clone())) {
                        return Ok(r);
                    }
                }
                if !self.is("(") {
                    return self.expected("`(`: a path is a call here");
                }
                self.bump();
                let args = self.list(")", |p| p.inner(&mut env.clone()))?;
                let path = self.call_path(names);
                let Some((types_at, types)) = types else {
                    return Ok(apply(Op::Call(path, site_of(at)), args));
                };
                let Some(context) = self.context else {
                    return Ok(apply(Op::Call(path, site_of(at)), args));
                };
                let params = context.generics.get(&path).cloned().unwrap_or_default();
                if params.len() != types.len() {
                    let name = path.rsplit("::").next().unwrap_or(&path).to_string();
                    let message = match params.len() {
                        0 => format!("`{name}` has no type parameter: write `{name}(…)`"),
                        n => format!(
                            "`{name}` has {n} type parameter{}, `<{}>`, and is given {}",
                            if n == 1 { "" } else { "s" },
                            params.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>().join(", "),
                            types.len()
                        ),
                    };
                    return Err(error(P019, types_at, message));
                }
                let given = params.into_iter().map(|(p, _)| p).zip(types).collect();
                Ok(apply(Op::Generic(path, given, site_of(at)), args))
            }
            // `all x: T, y: U { p }`: for every value (the user's
            // quantifier, A to G), in a claim only (P025).
            Tok::Word(w) if w == "all" && matches!(self.peek_at(1), Tok::Word(_)) && *self.peek_at(2) == Tok::Sym(":") => {
                if !self.quantified {
                    return Err(error(
                        P025,
                        at,
                        "`all x: T { … }` is written only in a claim: a run cannot go through every value of a type",
                    ));
                }
                self.bump();
                let mut names = vec![];
                let mut types = vec![];
                loop {
                    names.push(self.name()?);
                    self.expect(":")?;
                    types.push(self.type_()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect("{")?;
                let mut inner = env.clone();
                inner.extend(names.iter().cloned().zip(types.iter().cloned().map(Some)));
                let p = self.inner(&mut inner)?;
                self.expect("}")?;
                Ok(apply_bound(Op::Every(types), names, p))
            }
            // `_`: a value not stated, of the type where it goes (a
            // partial body, the user's topic 2).
            Tok::Word(w) if w == "_" => {
                self.bump();
                Ok(apply(Op::Hole(hole("_")), vec![]))
            }
            Tok::Word(_) | Tok::Raw(_) => {
                let name = self.name()?;
                // `Move { x: 1 }`: a variant that names what it holds.
                if self.is("{") && !self.no_record && !env.iter().any(|(n, _)| *n == name) {
                    if let Some((open, i)) = self.named_variant(std::slice::from_ref(&name), at)? {
                        let holds = self.named_holds(&open, i, |p| p.inner(&mut env.clone()))?;
                        return self.variant_expr(&open, i, holds, env, at);
                    }
                }
                if self.is("{") && !self.no_record {
                    // A record by its part's name, looked up from here.
                    let name = self.whole(vec![name], at)?;
                    let name = name.into_iter().filter(|n| n != "crate").collect::<Vec<_>>();
                    return self.record_literal(name.join("::"), env, at);
                }
                // A unit variant, `None`, unless a name in scope is so named.
                let bound = env.iter().any(|(n, _)| *n == name);
                if !bound {
                    if let Some((open, i)) = self.variant_named(std::slice::from_ref(&name), at)? {
                        return self.variant_expr(&open, i, vec![], env, at);
                    }
                    // `with_tax` given where a function is taken.
                    if let Some(r) = self.fn_ref(&self.call_path(vec![name.clone()])) {
                        return Ok(r);
                    }
                }
                Ok(Expression::Name(name))
            }
            Tok::Sym("#") => Err(error(
                P003,
                self.pos(),
                "a named value, `#a`, is written only in a row: a body or a claim reads the values it is given",
            )),
            _ => self.expected("an expression"),
        }
    }
    /// `R { a: 1, ..r }`, after its name: a record, its fields, then
    /// perhaps `..r`, each other field read from `r`.
    fn record_literal(&mut self, name: String, env: &mut Env, at: Pos) -> Result<E> {
        self.record_form(&name, false, at)?;
        self.bump();
        // Fields, then perhaps `..r`: each other field read
        // from `r` (Rust's update form), a new value.
        let (mut fields, mut base) = (vec![], None);
        while !self.eat("}") {
            if self.eat("..") {
                base = Some(self.inner(&mut env.clone())?);
                self.expect("}")?;
                break;
            }
            let n = self.name()?;
            self.expect(":")?;
            fields.push((n, self.inner(&mut env.clone())?));
            if !self.eat(",") {
                self.expect("}")?;
                break;
            }
        }
        if let Some(base) = base {
            let declared: Vec<String> = match self.context.and_then(|c| c.records.get(&name)) {
                Some(r) => r.fields.iter().map(|(n, _)| n.clone()).collect(),
                None => vec![],
            };
            for f in declared {
                if !fields.iter().any(|(n, _)| *n == f) {
                    let read = apply(Op::Field(f.clone()), vec![base.clone()]);
                    fields.push((f, read));
                }
            }
        }
        let (record, args) = self.made(&name, fields, |e| self.type_or_any(env, e), at)?;
        Ok(apply(Op::Make(record), args))
    }
    /// The variant `i` of `open`, holding `holds`, its parameters learnt
    /// from what they give; one not told is settled by where it goes.
    fn variant_expr(
        &self,
        open: &simulation::Enum,
        i: usize,
        holds: Vec<E>,
        env: &Env,
        at: Pos,
    ) -> Result<E> {
        if open.variants[i].1.len() != holds.len() {
            return Err(error(P007, at, holds_message(open, i, holds.len())));
        }
        let types: Vec<Option<Type>> = holds.iter().map(|h| self.type_in(env, h)).collect();
        let e = self.told(open, i, &types);
        Ok(apply(Op::Variant(e, i), holds))
    }

    /// `{ x, y: b, .. }` in an arm: each field and the name it is bound
    /// to, and whether `..` skips the others.
    #[allow(clippy::type_complexity)]
    fn field_pattern(&mut self) -> Result<(Vec<(String, String)>, bool)> {
        self.expect("{")?;
        let (mut pairs, mut rest) = (vec![], false);
        while !self.eat("}") {
            if self.eat("..") {
                rest = true;
                self.expect("}")?;
                break;
            }
            let f = self.name()?;
            let b = match self.eat(":") {
                true => self.name()?,
                false => f.clone(),
            };
            pairs.push((f, b));
            if !self.eat(",") {
                self.expect("}")?;
                break;
            }
        }
        Ok((pairs, rest))
    }

    /// `match e { None => a, Some(x) => b }`, after `match`: one arm per
    /// variant of what `e` gives, in any order, or `_` for those left.
    fn match_(&mut self, env: &mut Env, at: Pos) -> Result<E> {
        let was = std::mem::replace(&mut self.no_record, true);
        let scrutinee = self.expr(env);
        self.no_record = was;
        let scrutinee = scrutinee?;
        // `match (a, b) { (X, Y) => … }`: tuple patterns (gap 33).
        if self.is("{") && *self.peek_at(1) == Tok::Sym("(") {
            return self.match_tuple(env, at, scrutinee);
        }
        let read = self
            .type_in(env, &scrutinee)
            .or_else(|| shape(&scrutinee))
            .or_else(|| self.enum_of_arms());
        let en = match (self.context, read) {
            (None, _) => None,
            // Its parameters may be told later, by where its values go:
            // `Some([])` carried by a fold.
            (Some(cx), Some(Type::Enum(e))) => Some(cx.opened(e)),
            (Some(_), Some(t)) => {
                let message = format!(
                    "`match` reads an enum, and this is `{}`",
                    crate::print::type_(&t)
                );
                return Err(error(P003, at, message));
            }
            (Some(_), None) => {
                return Err(error(
                    P004,
                    at,
                    "the type of what `match` reads cannot be told here",
                ))
            }
        };
        self.expect("{")?;
        // Each arm: where, the variant's place (`None` for `_`), the names
        // it binds and its body.
        let mut arms: Vec<(Pos, Option<usize>, Vec<String>, E)> = vec![];
        let mut written: Vec<(String, usize)> = vec![];
        while !self.eat("}") {
            let here = self.pos();
            let (place, binds) = match self.eat_word("_") {
                true => (None, vec![]),
                false => {
                    let names = self.raw_path()?;
                    // `Move { x, y: b, .. }`: the fields of a variant that
                    // names them, each bound to its name or the one after
                    // `:`, the others skipped by `..`, as in Rust.
                    let named = match self.is("{") {
                        true => Some(self.field_pattern()?),
                        false => None,
                    };
                    let binds = match self.eat("(") {
                        true => self.list(")", |p| p.name())?,
                        false => vec![],
                    };
                    match &en {
                        None => {
                            let binds = match named {
                                Some((pairs, _)) => pairs.into_iter().map(|(_, b)| b).collect(),
                                None => binds,
                            };
                            written.push((names.join("::"), binds.len()));
                            (Some(written.len() - 1), binds)
                        }
                        Some(e) => {
                            let v = names.last().map(|n| n.rsplit("::").next().unwrap_or(n).to_string()).unwrap_or_default();
                            let wrong_enum = !variant_path_fits(&e.name, &names);
                            let Some(i) = e.variant(&v).filter(|_| !wrong_enum)
                            else {
                                let message = format!(
                                    "`{}` is no variant of `{}`, which `match` reads here",
                                    names.join("::"),
                                    crate::print::type_(&Type::Enum(e.clone()))
                                );
                                return Err(error(P007, here, message));
                            };
                            let binds = match (e.fields_of(i), named) {
                                (Some(fields), Some((pairs, rest))) => {
                                    field_binds(e, i, fields, pairs, rest).map_err(|m| error(P007, here, m))?
                                }
                                (None, Some(_)) => {
                                    return Err(error(P007, here, holds_message(e, i, 0)));
                                }
                                (Some(_), None) => {
                                    return Err(error(P007, here, holds_message(e, i, binds.len())));
                                }
                                (None, None) => binds,
                            };
                            if e.variants[i].1.len() != binds.len() {
                                return Err(error(P007, here, holds_message(e, i, binds.len())));
                            }
                            (Some(i), binds)
                        }
                    }
                }
            };
            self.expect("=>")?;
            let types: Vec<Option<Type>> = match (&en, place) {
                (Some(e), Some(i)) => e.variants[i].1.iter().cloned().map(Some).collect(),
                _ => binds.iter().map(|_| None).collect(),
            };
            let depth = env.len();
            env.extend(binds.iter().cloned().zip(types));
            let body = self.inner(env);
            env.truncate(depth);
            arms.push((here, place, binds, body?));
            if !self.eat(",") {
                self.expect("}")?;
                break;
            }
        }
        let plain = |body: E| Arg {
            binds: vec![],
            body,
        };
        let Some(e) = en else {
            // The first reading: a stand-in, read again with the types.
            let e = simulation::Enum {
                name: String::new(),
                args: vec![],
                variants: written
                    .iter()
                    .map(|(n, k)| (n.clone(), vec![Type::Truth; *k]))
                    .collect(),
                fields: Default::default(),
            };
            let mut args = vec![plain(scrutinee)];
            args.extend(
                arms.into_iter()
                    .map(|(_, _, binds, body)| Arg { binds, body }),
            );
            return Ok(Expression::Apply(Op::Match(e), args));
        };
        let mut by_variant: Vec<Option<Arg<Op>>> = vec![None; e.variants.len()];
        let mut rest: Option<(Pos, E)> = None;
        for (here, place, binds, body) in arms {
            match place {
                Some(i) if by_variant[i].is_some() || rest.is_some() => {
                    let message = format!(
                        "`{}` is matched twice: the second arm is never taken",
                        e.variants[i].0
                    );
                    return Err(error(P006, here, message));
                }
                Some(i) => by_variant[i] = Some(Arg { binds, body }),
                None if rest.is_some() => {
                    return Err(error(
                        P006,
                        here,
                        "`_` is written twice: the second arm is never taken",
                    ));
                }
                None => rest = Some((here, body)),
            }
        }
        let missing: Vec<&str> = e
            .variants
            .iter()
            .zip(&by_variant)
            .filter(|(_, a)| a.is_none())
            .map(|((v, _), _)| v.as_str())
            .collect();
        match (&rest, missing.is_empty()) {
            (None, false) => {
                let message = format!(
                    "`match` misses {}: give each an arm, or `_ =>` for the rest",
                    missing
                        .iter()
                        .map(|v| format!("`{v}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                return Err(error(P006, at, message));
            }
            (Some((here, _)), true) => {
                return Err(error(
                    P006,
                    *here,
                    "`_` matches nothing: every variant has its arm",
                ));
            }
            _ => {}
        }
        let mut args = vec![plain(scrutinee)];
        for ((_, ts), arm) in e.variants.iter().zip(by_variant) {
            args.push(match (arm, &rest) {
                (Some(arm), _) => arm,
                (None, Some((_, body))) => Arg {
                    binds: vec!["_".to_string(); ts.len()],
                    body: body.clone(),
                },
                (None, None) => unreachable!("a missing variant is an error above"),
            });
        }
        Ok(Expression::Apply(Op::Match(e), args))
    }

    /// `match (from, to) { (Device, Webapp) => a, (Device, _) => b, _ => c }`:
    /// tuple patterns, as Rust (the user's yes on gap 33, 2026-12-19). Each
    /// place of a pattern is `_`, a name that binds the value there, or a
    /// variant of that place's enum with what it holds bound. Arms are
    /// tried in order, the first that matches taken. Read as `match`es of
    /// one enum each, nested, a place at a time: every case must have an
    /// arm (P006), and an arm no case reaches is refused (P006).
    fn match_tuple(&mut self, env: &mut Env, at: Pos, scrutinee: E) -> Result<E> {
        self.expect("{")?;
        // The places of the scrutinee: a tuple written out gives each;
        // a name or any other place is read through `.0`, `.1`, …
        let mut lets: Vec<(String, E)> = vec![];
        let mut taken: BTreeSet<String> = env.iter().map(|(n, _)| n.clone()).collect();
        let fresh = |base: &str, taken: &mut BTreeSet<String>| {
            let mut k = 0;
            loop {
                let n = format!("{base}{k}");
                if taken.insert(n.clone()) {
                    return n;
                }
                k += 1;
            }
        };
        let items: Vec<E> = match &scrutinee {
            Expression::Apply(Op::Make(r), items) if r.name.is_empty() => items.iter().map(|a| a.body.clone()).collect(),
            _ => {
                let width = match self.type_in(env, &scrutinee) {
                    Some(Type::Record(r)) if r.name.is_empty() => Some(r.fields.len()),
                    _ => None,
                };
                let whole = match &scrutinee {
                    Expression::Name(n) => n.clone(),
                    _ => {
                        let n = fresh("pair_", &mut taken);
                        lets.push((n.clone(), scrutinee.clone()));
                        n
                    }
                };
                // Its width is the first pattern's, when not known yet.
                let width = width.unwrap_or(0);
                (0..width).map(|i| apply(Op::Field(i.to_string()), vec![Expression::Name(whole.clone())])).collect()
            }
        };
        let mut places: Vec<E> = vec![];
        for item in items {
            match item {
                Expression::Name(_) => places.push(item),
                other => {
                    let n = fresh("place_", &mut taken);
                    lets.push((n.clone(), other));
                    places.push(Expression::Name(n));
                }
            }
        }
        let types: Vec<Option<Type>> = {
            let mut scope = env.clone();
            scope.extend(lets.iter().map(|(n, e)| (n.clone(), self.type_in(env, e))));
            places.iter().map(|p| self.type_in(&scope, p)).collect()
        };
        let enums: Vec<Option<simulation::Enum>> = types
            .iter()
            .map(|t| match (self.context, t) {
                (Some(cx), Some(Type::Enum(e))) => Some(cx.opened(e.clone())),
                _ => None,
            })
            .collect();
        // Each arm: where, its patterns, its body.
        let mut rows: Vec<(Pos, Vec<Place>, E)> = vec![];
        while !self.eat("}") {
            let here = self.pos();
            let pats = match self.eat_word("_") {
                true => vec![Place::Any(None); places.len()],
                false => {
                    self.expect("(")?;
                    let mut pats = vec![];
                    while !self.eat(")") {
                        let k = pats.len();
                        pats.push(self.place_pattern(enums.get(k).cloned().flatten(), here)?);
                        if !self.eat(",") {
                            self.expect(")")?;
                            break;
                        }
                    }
                    pats
                }
            };
            if self.context.is_some() && pats.len() != places.len() {
                let message = format!("this pattern has {} places, and what `match` reads has {}", pats.len(), places.len());
                return Err(error(P007, here, message));
            }
            self.expect("=>")?;
            let depth = env.len();
            let scope: Vec<(String, Option<Type>)> = lets.iter().map(|(n, e)| (n.clone(), self.type_in(env, e))).collect();
            env.extend(scope);
            for (k, p) in pats.iter().enumerate() {
                match p {
                    Place::Any(Some(n)) => env.push((n.clone(), types.get(k).cloned().flatten())),
                    Place::Any(None) => {}
                    Place::Variant(i, binds) => {
                        let held: Vec<Option<Type>> = match enums.get(k).cloned().flatten() {
                            Some(e) => e.variants[*i].1.iter().cloned().map(Some).collect(),
                            None => binds.iter().map(|_| None).collect(),
                        };
                        env.extend(binds.iter().cloned().zip(held));
                    }
                }
            }
            let body = self.inner(env);
            env.truncate(depth);
            rows.push((here, pats, body?));
            if !self.eat(",") {
                self.expect("}")?;
                break;
            }
        }
        let around = |body: E, lets: &[(String, E)]| {
            lets.iter().rev().fold(body, |b, (n, v)| {
                Expression::Apply(Op::Let, vec![Arg { binds: vec![], body: v.clone() }, Arg { binds: vec![n.clone()], body: b }])
            })
        };
        if self.context.is_none() {
            // The first reading: a stand-in, each arm's body with what
            // its patterns bind, read again with the types.
            let e = simulation::Enum { name: String::new(), args: vec![], variants: rows.iter().map(|_| (String::new(), vec![])).collect(), fields: Default::default() };
            let mut args = vec![Arg { binds: vec![], body: scrutinee }];
            for (_, pats, body) in rows {
                let binds = pats.iter().flat_map(|p| match p {
                    Place::Any(n) => n.iter().cloned().collect::<Vec<_>>(),
                    Place::Variant(_, b) => b.clone(),
                }).collect();
                args.push(Arg { binds, body });
            }
            return Ok(Expression::Apply(Op::Match(e), args));
        }
        for (k, e) in enums.iter().enumerate() {
            let named = rows.iter().any(|(_, p, _)| matches!(p[k], Place::Variant(..)));
            if named && e.is_none() {
                let shown = types[k].as_ref().map_or("not told".to_string(), crate::print::type_);
                return Err(error(P003, at, format!("place {k} of what `match` reads is `{shown}`: only an enum's variants are matched there")));
            }
        }
        let mut used = vec![false; rows.len()];
        let all: Vec<usize> = (0..rows.len()).collect();
        let tree = tuple_arms(&places, &enums, &rows, &all, &mut used, &mut vec![], &mut taken)
            .map_err(|missed| error(P006, at, format!("`match` misses {missed}: give it an arm, or `_ =>` for the rest")))?;
        if let Some(k) = used.iter().position(|u| !u) {
            return Err(error(P006, rows[k].0, "this arm is never taken: the arms above match all it matches"));
        }
        Ok(around(tree, &lets))
    }

    /// One place of a tuple pattern: `_`, a name, or a variant of `en`
    /// with what it holds bound (`Some(x)`, `Move { x, .. }`).
    fn place_pattern(&mut self, en: Option<simulation::Enum>, here: Pos) -> Result<Place> {
        if self.eat_word("_") {
            return Ok(Place::Any(None));
        }
        let names = self.raw_path()?;
        let named = match self.is("{") {
            true => Some(self.field_pattern()?),
            false => None,
        };
        let binds = match self.eat("(") {
            true => self.list(")", |p| p.name())?,
            false => vec![],
        };
        let Some(e) = en else {
            // The first reading, or a place that is no enum: a lone name
            // that holds nothing binds the value there.
            if names.len() == 1 && named.is_none() && binds.is_empty() && self.context.is_some() {
                return Ok(Place::Any(Some(names[0].clone())));
            }
            let binds = match named {
                Some((pairs, _)) => pairs.into_iter().map(|(_, b)| b).collect(),
                None => binds,
            };
            return Ok(Place::Variant(0, binds));
        };
        let v = names.last().map(|n| n.rsplit("::").next().unwrap_or(n).to_string()).unwrap_or_default();
        let wrong_enum = !variant_path_fits(&e.name, &names);
        let Some(i) = e.variant(&v).filter(|_| !wrong_enum) else {
            if names.len() == 1 && named.is_none() && binds.is_empty() && v.chars().next().is_some_and(|c| c.is_lowercase() || c == '_') {
                return Ok(Place::Any(Some(v)));
            }
            let message = format!("`{}` is no variant of `{}`, which this place reads", names.join("::"), crate::print::type_(&Type::Enum(e.clone())));
            return Err(error(P007, here, message));
        };
        let binds = match (e.fields_of(i), named) {
            (Some(fields), Some((pairs, rest))) => field_binds(&e, i, fields, pairs, rest).map_err(|m| error(P007, here, m))?,
            (None, Some(_)) => return Err(error(P007, here, holds_message(&e, i, 0))),
            (Some(_), None) => return Err(error(P007, here, holds_message(&e, i, binds.len()))),
            (None, None) => binds,
        };
        if e.variants[i].1.len() != binds.len() {
            return Err(error(P007, here, holds_message(&e, i, binds.len())));
        }
        Ok(Place::Variant(i, binds))
    }

    /// `e`, each variant whose parameters it could not tell given them by
    /// where it goes: `want`, the type wanted there, when known.
    fn settle(&self, e: E, want: Option<&Type>, env: &mut Env) -> E {
        let Some(context) = self.context else {
            return e;
        };
        let Expression::Apply(op, args) = e else {
            return e;
        };
        let typed = |p: &Self, env: &Env, e: &E| p.type_in(env, e).filter(|t| !holed(t));
        // Each argument settled by its own wanted type.
        let each =
            |p: &Self, args: Vec<Arg<Op>>, wants: &[Option<Type>], env: &mut Env| -> Vec<Arg<Op>> {
                args.into_iter()
                    .enumerate()
                    .map(|(k, a)| Arg {
                        binds: a.binds,
                        body: p.settle(a.body, wants.get(k).cloned().flatten().as_ref(), env),
                    })
                    .collect()
            };
        // Arguments of one type: each settled alone, then, only those a
        // hole is still in, by the others (settling all twice would take
        // time doubling with each level).
        let alike = |p: &Self, args: Vec<Arg<Op>>, env: &mut Env| -> Vec<Arg<Op>> {
            let args = each(p, args, &[], env);
            if args.iter().all(|a| untold_in(&a.body).is_none()) {
                return args;
            }
            let Some(t) = args.iter().find_map(|a| typed(p, env, &a.body)) else {
                return args;
            };
            args.into_iter()
                .map(|a| match untold_in(&a.body) {
                    Some(_) => Arg {
                        binds: a.binds,
                        body: p.settle(a.body, Some(&t), env),
                    },
                    None => a,
                })
                .collect()
        };
        let truth = Some(Type::Truth);
        // A whole number where a machine integer goes is one (choice P2);
        // so is a sum, product, … of whole numbers alone, `1 + 1`: as it
        // is in a result, so beside a machine integer in `<` (red team,
        // 2026-11-28: `a < 1 + 1` was refused, `a < 2` taken).
        fn whole_only(e: &E) -> bool {
            match e {
                Expression::Apply(Op::Int(_), a) => a.is_empty(),
                Expression::Apply(Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem, a) => {
                    a.len() == 2 && a.iter().all(|a| a.binds.is_empty() && whole_only(&a.body))
                }
                _ => false,
            }
        }
        let literal = |e: &Arg<Op>| e.binds.is_empty() && whole_only(&e.body);
        match (&op, want) {
            (Op::Int(n), Some(Type::Machine(m))) if args.is_empty() => {
                return Expression::Apply(Op::Fixed(*m, n.clone()), vec![]);
            }
            (Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem, Some(Type::Machine(_))) => {
                let args = each(self, args, &[want.cloned(), want.cloned()], env);
                return Expression::Apply(op, args);
            }
            _ => {}
        }
        match op {
            Op::Hole(t) => {
                let t = match want {
                    Some(w) if holed(&t) && !holed(w) => w.clone(),
                    _ => t,
                };
                Expression::Apply(Op::Hole(t), args)
            }
            Op::Route(r) => {
                let calls = context.simulation.calls.clone();
                let mut wants: Vec<Option<Type>> = vec![None; r.arity()];
                if matches!(r.kind, simulation::RouteKind::Count(_)) {
                    wants[0] = Some(Type::Int);
                }
                for p in std::iter::once(&r.call).chain(r.after.iter()) {
                    if let Some(callee) = calls.get(&p.f) {
                        let places = callee.takes.iter().map(|(_, t)| t.clone()).chain(std::iter::once(callee.gives.clone()));
                        let pats = p.args.iter().map(Some).chain(std::iter::once(p.gives.as_ref()));
                        for (pat, t) in pats.zip(places) {
                            if let Some(simulation::Pat::Is(k)) = pat {
                                if let Some(w) = wants.get_mut(*k) {
                                    *w = Some(t);
                                }
                            }
                        }
                    }
                }
                let mut settled = Vec::new();
                let types = r.binder_types(&calls).unwrap_or_default();
                for (k, a) in args.into_iter().enumerate() {
                    let depth = env.len();
                    for (j, n) in a.binds.iter().enumerate() {
                        env.push((n.clone(), types.get(j).cloned()));
                    }
                    let w = match a.binds.is_empty() {
                        true => wants.get(k).cloned().flatten(),
                        false => Some(Type::Truth),
                    };
                    let body = self.settle(a.body, w.as_ref(), env);
                    env.truncate(depth);
                    settled.push(Arg { binds: a.binds, body });
                }
                Expression::Apply(Op::Route(r), settled)
            }
            Op::Variant(en, i) => {
                let en = match want {
                    Some(Type::Enum(w))
                        if holed(&Type::Enum(en.clone()))
                            && !holed(want.expect("some"))
                            && w.name == en.name
                            && w.variants.len() == en.variants.len() =>
                    {
                        w.clone()
                    }
                    // The inner one of an enum that holds itself, written
                    // with no variant (`enum_of`): its arguments tell this
                    // one's parameters.
                    Some(Type::Enum(w))
                        if holed(&Type::Enum(en.clone()))
                            && !holed(want.expect("some"))
                            && w.name == en.name
                            && w.variants.is_empty()
                            && w.args.len() == en.args.len() =>
                    {
                        match Type::Enum(en.clone()).given(&told_by(&en.args, &w.args)) {
                            Type::Enum(e) => e,
                            _ => en,
                        }
                    }
                    _ => en,
                };
                let wants: Vec<Option<Type>> = en.variants[i].1.iter().cloned().map(Some).collect();
                let args = each(self, args, &wants, env);
                let en = match (holed(&Type::Enum(en.clone())), context.enums.get(&en.name)) {
                    (true, Some(open)) => {
                        let types: Vec<Option<Type>> =
                            args.iter().map(|a| typed(self, env, &a.body)).collect();
                        self.told(open, i, &types)
                    }
                    _ => en,
                };
                Expression::Apply(Op::Variant(en, i), args)
            }
            Op::If => {
                let mut it = args.into_iter();
                let (c, a, b) = match (it.next(), it.next(), it.next()) {
                    (Some(c), Some(a), Some(b)) => (c, a, b),
                    _ => return Expression::Apply(Op::If, vec![]),
                };
                let c = Arg {
                    binds: c.binds,
                    body: self.settle(c.body, truth.as_ref(), env),
                };
                let branches = match want {
                    Some(_) => each(self, vec![a, b], &[want.cloned(), want.cloned()], env),
                    None => alike(self, vec![a, b], env),
                };
                Expression::Apply(Op::If, [vec![c], branches].concat())
            }
            Op::Equal
            | Op::Less
            | Op::AtMost
            | Op::Add
            | Op::Sub
            | Op::Mul
            | Op::Div
            | Op::Rem
            | Op::Within
            | Op::StartsWith
            | Op::EndsWith
            | Op::Contains => {
                let args = alike(self, args, env);
                // A whole number beside a machine integer is one of its type.
                let machine = args.iter().find_map(|a| match typed(self, env, &a.body) {
                    Some(t @ Type::Machine(_)) => Some(t),
                    _ => None,
                });
                let args = match machine {
                    Some(t) if args.iter().any(literal) => args
                        .into_iter()
                        .map(|a| match literal(&a) {
                            true => Arg { binds: a.binds, body: self.settle(a.body, Some(&t), env) },
                            false => a,
                        })
                        .collect(),
                    _ => args,
                };
                Expression::Apply(op, args)
            }
            // `a ++ b`: both of the type wanted, else of one type.
            Op::Join => {
                let args = match want {
                    Some(_) => each(self, args, &[want.cloned(), want.cloned()], env),
                    None => alike(self, args, env),
                };
                Expression::Apply(op, args)
            }
            Op::Not | Op::And | Op::Or => {
                let args = each(self, args, &[truth.clone(), truth.clone()], env);
                Expression::Apply(op, args)
            }
            Op::Make(r) => {
                // A record whose parameters its fields did not tell takes
                // them from where it goes; else, from its fields settled.
                let r = match want {
                    // A tuple's holes are in its fields, a record's in its
                    // parameters.
                    Some(Type::Record(w))
                        if holed(&Type::Record(r.clone()))
                            && !holed(want.expect("some"))
                            && w.name == r.name
                            && w.fields.len() == r.fields.len() =>
                    {
                        w.clone()
                    }
                    _ => r,
                };
                let wants: Vec<Option<Type>> =
                    r.fields.iter().map(|(_, t)| Some(t.clone())).collect();
                let args = each(self, args, &wants, env);
                let r = match (r.args.iter().any(holed), context.records.get(&r.name)) {
                    (true, Some(open)) => {
                        let mut learnt = BTreeMap::new();
                        for ((_, t), a) in open.fields.iter().zip(&args) {
                            if let Some(u) = typed(self, env, &a.body) {
                                let mut more = learnt.clone();
                                if t.learn(&u, &mut more) {
                                    learnt = more;
                                }
                            }
                        }
                        let params = context.params.get(&r.name).cloned().unwrap_or_default();
                        for (p, _) in &params {
                            learnt.entry(p.clone()).or_insert_with(|| hole(p));
                        }
                        match Type::Record(open.clone()).given(&learnt) {
                            Type::Record(told) => told,
                            _ => r,
                        }
                    }
                    _ => r,
                };
                Expression::Apply(Op::Make(r), args)
            }
            // A call to a function with type parameters: each told by
            // the arguments, else by where the call goes, else written,
            // `f::<integer>(…)`; P009 when none tells it.
            Op::Call(f, site) if self.contract.is_none() && context.generics.contains_key(&f) => {
                let mut given: Vec<(String, Type)> =
                    context.generics[&f].iter().map(|(p, _)| (p.clone(), hole(p))).collect();
                // The associated types of each parameter a contract bounds.
                for (p, c) in context.generic_contracts.get(&f).into_iter().flatten() {
                    for x in context.contract_types.get(c).into_iter().flatten() {
                        let n = format!("{p}::{x}");
                        given.push((n.clone(), hole(&n)));
                    }
                }
                self.settle_generic(f, given, site, args, want, env)
            }
            Op::Generic(f, given, site) => self.settle_generic(f, given, site, args, want, env),
            Op::Call(f, site) => {
                let calls = match &self.contract {
                    Some(c) => context.contracts.get(c).map(|s| s.calls.clone()),
                    None => Some(context.simulation.calls.clone()),
                };
                let wants: Vec<Option<Type>> = calls
                    .and_then(|calls| {
                        calls
                            .get(&f)
                            .map(|c| c.takes.iter().map(|(_, t)| Some(t.clone())).collect())
                    })
                    .unwrap_or_default();
                let args = each(self, args, &wants, env);
                Expression::Apply(Op::Call(f, site), args)
            }
            Op::Let => {
                let mut it = args.into_iter();
                let (Some(a), Some(b)) = (it.next(), it.next()) else {
                    return Expression::Apply(Op::Let, vec![]);
                };
                let mut a = Arg {
                    binds: a.binds,
                    body: self.settle(a.body, None, env),
                };
                // A value not told yet, `let ns = zs.fold(ns: []) { … }`:
                // told by where its name is used below (finding 46 E12).
                if untold_in(&a.body).is_some() || typed(self, env, &a.body).is_none() {
                    if let [x] = b.binds.as_slice() {
                        let depth = env.len();
                        env.push((x.clone(), None));
                        let used = self.wanted_for(x, &b.body, want, env);
                        env.truncate(depth);
                        if let Some(w) = used {
                            a.body = self.settle(a.body, Some(&w), env);
                        }
                    }
                }
                let t = typed(self, env, &a.body);
                let depth = env.len();
                env.extend(b.binds.iter().cloned().map(|x| (x, t.clone())));
                let body = self.settle(b.body, want, env);
                env.truncate(depth);
                Expression::Apply(
                    Op::Let,
                    vec![
                        a,
                        Arg {
                            binds: b.binds,
                            body,
                        },
                    ],
                )
            }
            // `all x: T { p }`: each name of its type in `p`.
            Op::Every(ts) => {
                let mut it = args.into_iter();
                let Some(p) = it.next() else {
                    return Expression::Apply(Op::Every(ts), vec![]);
                };
                let depth = env.len();
                env.extend(p.binds.iter().cloned().zip(ts.iter().cloned().map(Some)));
                let body = self.settle(p.body, truth.as_ref(), env);
                env.truncate(depth);
                Expression::Apply(Op::Every(ts), vec![Arg { binds: p.binds, body }])
            }
            Op::All => {
                let mut it = args.into_iter();
                let (Some(lo), Some(hi), Some(p)) = (it.next(), it.next(), it.next()) else {
                    return Expression::Apply(Op::All, vec![]);
                };
                let int = Some(Type::Int);
                let lo = Arg {
                    binds: lo.binds,
                    body: self.settle(lo.body, int.as_ref(), env),
                };
                let hi = Arg {
                    binds: hi.binds,
                    body: self.settle(hi.body, int.as_ref(), env),
                };
                let depth = env.len();
                env.extend(p.binds.iter().cloned().map(|x| (x, int.clone())));
                let body = self.settle(p.body, truth.as_ref(), env);
                env.truncate(depth);
                Expression::Apply(
                    Op::All,
                    vec![
                        lo,
                        hi,
                        Arg {
                            binds: p.binds,
                            body,
                        },
                    ],
                )
            }
            Op::Match(en) => {
                let mut it = args.into_iter();
                let Some(scrutinee) = it.next() else {
                    return Expression::Apply(Op::Match(en), vec![]);
                };
                let whole = Type::Enum(en.clone());
                let scrutinee = Arg {
                    binds: scrutinee.binds,
                    body: self.settle(scrutinee.body, Some(&whole).filter(|t| !holed(t)), env),
                };
                // An enum read before its parameters were told, `Some([])`
                // carried by a loop: told now by what is read.
                let en = match (holed(&whole), self.told_type(env, &scrutinee.body), self.context) {
                    (true, Some(Type::Enum(t)), Some(cx)) if t.name == en.name => cx.opened(t),
                    _ => en,
                };
                let arm = |p: &Self,
                           k: usize,
                           a: Arg<Op>,
                           want: Option<&Type>,
                           env: &mut Env|
                 -> Arg<Op> {
                    let ts = en
                        .variants
                        .get(k)
                        .map(|(_, ts)| ts.clone())
                        .unwrap_or_default();
                    let depth = env.len();
                    env.extend(a.binds.iter().cloned().zip(ts.into_iter().map(Some)));
                    let body = p.settle(a.body, want, env);
                    env.truncate(depth);
                    Arg {
                        binds: a.binds,
                        body,
                    }
                };
                let mut arms: Vec<Arg<Op>> = it
                    .enumerate()
                    .map(|(k, a)| arm(self, k, a, want, env))
                    .collect();
                if want.is_none() {
                    // The type one arm gives, for the others.
                    let mut known = None;
                    for (k, a) in arms.iter().enumerate() {
                        let ts = en
                            .variants
                            .get(k)
                            .map(|(_, ts)| ts.clone())
                            .unwrap_or_default();
                        let depth = env.len();
                        env.extend(a.binds.iter().cloned().zip(ts.into_iter().map(Some)));
                        known = known.or_else(|| typed(self, env, &a.body));
                        env.truncate(depth);
                    }
                    if let Some(t) = known {
                        arms = arms
                            .into_iter()
                            .enumerate()
                            .map(|(k, a)| arm(self, k, a, Some(&t), env))
                            .collect();
                    }
                }
                Expression::Apply(Op::Match(en), [vec![scrutinee], arms].concat())
            }
            Op::Seq(t) => {
                // Its type from where it goes when its values did not tell
                // it; then each value settled by it.
                let t = match want {
                    Some(Type::Seq(w)) if holed(&t) && !holed(w) => (**w).clone(),
                    _ => t,
                };
                let n = args.len();
                let args = match holed(&t) {
                    false => each(self, args, &vec![Some(t.clone()); n], env),
                    true => alike(self, args, env),
                };
                let t = match holed(&t) {
                    true => args
                        .iter()
                        .find_map(|a| typed(self, env, &a.body))
                        .unwrap_or(t),
                    false => t,
                };
                Expression::Apply(Op::Seq(t), args)
            }
            Op::Index => {
                let wants = [
                    want.map(|w| Type::Seq(Box::new(w.clone()))),
                    Some(Type::Int),
                ];
                let args = each(self, args, &wants, env);
                Expression::Apply(op, args)
            }
            // A loop: what it starts from, then its blocks, with the
            // names they bind typed.
            // `t.1` where a `[]` of the tuple `t` has no type yet: the
            // field is of the type wanted (finding 39 R).
            Op::Field(name) if args.len() == 1 && want.is_some_and(|w| !holed(w)) => {
                let inner = &args[0].body;
                let open = self.type_in(env, inner).or_else(|| self.told_open(env, inner));
                let place = |r: &simulation::Record| r.field(&name).map(|(i, t)| (i, holed(t)));
                let wanted = match open {
                    Some(Type::Record(r)) if r.name.is_empty() && place(&r).is_some_and(|(_, h)| h) => {
                        let at = place(&r).expect("a field").0;
                        let fields: simulation::Shared<(String, Type)> = r
                            .fields
                            .iter()
                            .enumerate()
                            .map(|(i, (n, t))| match i == at {
                                true => (n.clone(), want.cloned().expect("some")),
                                false => (n.clone(), t.clone()),
                            })
                            .collect();
                        Some(Type::Record(simulation::Record { fields, ..r }))
                    }
                    _ => None,
                };
                let args = each(self, args, &[wanted], env);
                Expression::Apply(Op::Field(name), args)
            }
            Op::Fold | Op::Until => {
                let first = match op {
                    Op::Fold => 2,
                    _ => 1,
                };
                let mut args = args;
                let blocks = args.split_off(first.min(args.len()));
                let args = each(self, args, &[None, want.cloned()], env);
                let before: Vec<Type> = args
                    .iter()
                    .map(|a| typed(self, env, &a.body).or_else(|| self.told_open(env, &a.body)).unwrap_or_else(|| hole("T")))
                    .collect();
                let mut settled = args;
                for (k, b) in blocks.into_iter().enumerate() {
                    use crate::expression::Standard as _;
                    let types = simulation::Simulation::default().binds(&op, first + k, &before);
                    let depth = env.len();
                    for (k, x) in b.binds.iter().enumerate() {
                        env.push((x.clone(), types.get(k).cloned()));
                    }
                    // A turn gives what the loop carries: its `None`s and
                    // `[]`s are told by it.
                    let carried = |i: usize| before.get(i).filter(|t| !holed(t)).cloned();
                    let wanted = match (&op, k) {
                        (Op::Until, 0) => truth.clone(),
                        (Op::Until, 1) => carried(0),
                        (Op::Fold, 0) => carried(1),
                        _ => None,
                    };
                    let body = self.settle(b.body, wanted.as_ref(), env);
                    // A start not told, `Some([])`, is told by what a turn
                    // gives: then the loop is settled again from it.
                    let turn = match (&op, k, wanted.is_none()) {
                        (Op::Fold, 0, true) => self.told_type(env, &body),
                        _ => None,
                    };
                    env.truncate(depth);
                    // A turn's tuple tells a start with labels, `(n: 0,
                    // seen: [])`, by place.
                    let turn = match (turn, before.get(1)) {
                        (Some(Type::Record(t)), Some(Type::Record(s)))
                            if t.name.is_empty() && s.name.is_empty() && t.fields.len() == s.fields.len() =>
                        {
                            let fields = s.fields.iter().zip(t.fields.iter()).map(|((n, _), (_, u))| (n.clone(), u.clone())).collect();
                            Some(Type::Record(simulation::Record { fields, ..t }))
                        }
                        (turn, _) => turn,
                    };
                    if let Some(t) = turn.filter(|t| before.get(1).is_some_and(|s| t.told_as(s))) {
                        let start = settled.pop().map(|a| a.body);
                        let xs = settled.pop().map(|a| a.body);
                        if let (Some(xs), Some(start)) = (xs, start) {
                            let again = Expression::Apply(
                                Op::Fold,
                                vec![
                                    Arg { binds: vec![], body: xs },
                                    Arg { binds: vec![], body: self.settle(start, Some(&t), env) },
                                    Arg { binds: b.binds, body },
                                ],
                            );
                            return self.settle(again, want, env);
                        }
                    }
                    settled.push(Arg {
                        binds: b.binds,
                        body,
                    });
                }
                Expression::Apply(op, settled)
            }
            op => {
                let args = each(self, args, &[], env);
                Expression::Apply(op, args)
            }
        }
    }

    /// `e` settled for `want`, P009 at `at` when a variant's type is still
    /// not told.
    /// `settle` of a call to the function at `f`, which has type
    /// parameters: `given`, each told so far (by `::<…>`) or a hole.
    fn settle_generic(
        &self,
        f: String,
        given: Vec<(String, Type)>,
        site: simulation::Site,
        args: Vec<Arg<Op>>,
        want: Option<&Type>,
        env: &mut Env,
    ) -> E {
        let Some(callee) = self.context.and_then(|c| c.simulation.calls.get(&f)).cloned() else {
            return Expression::Apply(Op::Generic(f, given, site), args);
        };
        let holes: BTreeMap<String, Type> = given.iter().cloned().collect();
        let settle_args = |p: &Self, args: Vec<Arg<Op>>, map: &BTreeMap<String, Type>, env: &mut Env, only_untold: bool| -> Vec<Arg<Op>> {
            args.into_iter()
                .enumerate()
                .map(|(k, a)| {
                    if only_untold && untold_in(&a.body).is_none() {
                        return a;
                    }
                    let want = callee.takes.get(k).map(|(_, t)| t.given(map));
                    Arg { binds: a.binds, body: p.settle(a.body, want.as_ref(), env) }
                })
                .collect()
        };
        let args = settle_args(self, args, &holes, env, false);
        // What the arguments tell, then where the call goes.
        let mut learnt: BTreeMap<String, Type> =
            given.iter().filter(|(_, t)| !holed(t)).cloned().collect();
        for ((_, t), a) in callee.takes.iter().zip(&args) {
            if let Some(u) = self.type_in(env, &a.body).filter(|u| !holed(u)) {
                let mut more = learnt.clone();
                if t.learn(&u, &mut more) {
                    learnt = more;
                }
            }
        }
        if let Some(w) = want.filter(|w| !holed(w)) {
            let mut more = learnt.clone();
            if callee.gives.learn(w, &mut more) {
                learnt = more;
            }
        }
        // A parameter a contract bounds tells its associated types: the
        // part's `impl` names them, or the caller's own parameter has them.
        if let Some(context) = self.context {
            for (p, c) in context.generic_contracts.get(&f).into_iter().flatten() {
                let xs = context.contract_types.get(c).cloned().unwrap_or_default();
                match learnt.get(p).cloned() {
                    Some(Type::Record(simulation::Record { name, .. }))
                    | Some(Type::Enum(simulation::Enum { name, .. })) => {
                        if let Some(named) = context.assoc.get(&(name.clone(), c.clone())) {
                            for (x, t) in named {
                                learnt.entry(format!("{p}::{x}")).or_insert_with(|| t.clone());
                            }
                        }
                    }
                    Some(Type::Param { name, .. }) => {
                        for x in &xs {
                            learnt.entry(format!("{p}::{x}")).or_insert_with(|| Type::Param {
                                name: format!("{name}::{x}"),
                                bound: simulation::Bound::Any,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        let given: Vec<(String, Type)> = given
            .into_iter()
            .map(|(p, t)| {
                let told = learnt.get(&p).cloned().unwrap_or(t);
                (p, told)
            })
            .collect();
        let map: BTreeMap<String, Type> = given.iter().cloned().collect();
        let args = settle_args(self, args, &map, env, true);
        Expression::Apply(Op::Generic(f, given, site), args)
    }

    fn settled(&self, e: E, want: Option<&Type>, env: &Env, at: Pos) -> Result<E> {
        let e = self.settle(e, want, &mut env.clone());
        if let Some(context) = self.context {
            let inputs: BTreeSet<String> = env
                .iter()
                .filter(|(_, t)| matches!(t, Some(Type::Fn(..))))
                .map(|(n, _)| n.clone())
                .collect();
            if let Some((code, message)) = misused(&e, &inputs, context, false) {
                return Err(error(code, at, message));
            }
            if let Some((f, p, c, t, site)) = unbound(&e, context, &self.bounds) {
                let name = f.rsplit("::").next().unwrap_or(&f).to_string();
                let at = match site.line {
                    0 => at,
                    line => Pos { line: line as usize, column: site.column as usize },
                };
                let shown = crate::print::type_(&t);
                let message = match t {
                    Type::Record(_) | Type::Enum(_) => format!(
                        "`{name}` takes `{p}: {c}`, and `{shown}` has no `impl {c}`"
                    ),
                    _ => format!("`{name}` takes `{p}: {c}`, a part that says `impl {c}`, and `{p}` is `{shown}` here"),
                };
                return Err(error(P020, at, message));
            }
            if let Some((f, p, part, x, named, got, site)) = misassoc(&e, context) {
                let name = f.rsplit("::").next().unwrap_or(&f).to_string();
                let at = match site.line {
                    0 => at,
                    line => Pos { line: line as usize, column: site.column as usize },
                };
                let part = part.rsplit("::").next().unwrap_or(&part).to_string();
                return Err(error(
                    P021,
                    at,
                    format!(
                        "`{name}` reads `{p}` as `{part}`, whose impl names `type {x} = {}`, and the arguments here give `{p}::{x}` as `{}`",
                        crate::print::type_(&named),
                        crate::print::type_(&got)
                    ),
                ));
            }
            if let Some((f, p, t, site)) = misbound(&e, &context.generics) {
                let name = f.rsplit("::").next().unwrap_or(&f).to_string();
                let at = match site.line {
                    0 => at,
                    line => Pos { line: line as usize, column: site.column as usize },
                };
                return Err(error(
                    P020,
                    at,
                    format!(
                        "`{name}` takes `{p}: Number`, a number type, and `{p}` is `{}` here: Mitra converts nothing",
                        crate::print::type_(&t)
                    ),
                ));
            }
        }
        if let Some((f, p, site)) = untold_generic(&e).filter(|_| self.context.is_some()) {
            let name = f.rsplit("::").next().unwrap_or(&f).to_string();
            let at = match site.line {
                0 => at,
                line => Pos { line: line as usize, column: site.column as usize },
            };
            return Err(error(
                P009,
                at,
                format!("what `{p}` of `{name}` is cannot be told here: nothing it is given, nor where it goes, says it; write it, `{name}::<integer>(…)`"),
            ));
        }
        match untold_in(&e).filter(|_| self.context.is_some()) {
            Some(v) => Err(error(
                P009,
                at,
                format!("the type of `{v}` cannot be told here: use it where a value of its type is wanted, as a function's result, a field, an argument, or beside `==`"),
            )),
            None => Ok(e),
        }
    }
    /// `v` settled for `want`, P009 at `at` when a variant's type is
    /// still not told.
    fn settled_value(&self, v: Value, want: &Type, at: Pos) -> Result<Value> {
        let v = settle_value(v, want);
        // A value of another kind than `want` is check's to refuse, with
        // the types (M015): its own type is not what is missing.
        let shaped = matches!(
            (&v, want),
            (Value::Seq(..), Type::Seq(_))
                | (Value::Variant(..), Type::Enum(_))
                | (Value::Record(..) | Value::Partial(..), Type::Record(_))
        );
        match untold(&v).filter(|_| self.context.is_some() && shaped) {
            Some(n) => Err(error(
                P009,
                at,
                format!(
                    "the type of `{n}` cannot be told here: nothing says which `{}` it is",
                    crate::print::type_(want)
                ),
            )),
            None => Ok(v),
        }
    }

    /// The path of the function a call names: whole when written with
    /// `::`, else the one a name alone names (`Calling::resolve`), else
    /// as written, which `check` finds names nothing.
    /// `name` is a function of the model's, written by a name alone
    /// here: it comes before a built-in of the same name.
    /// Whether a route form begins here: `never`, `once`, `exactly n`,
    /// `at least n`, `at most n`, `always`, each before a call; or a
    /// call, then `only after`.
    fn route_ahead(&self) -> bool {
        let word = |k: usize, w: &str| matches!(self.peek_at(k), Tok::Word(x) if x == w);
        let call_at = |k: usize| matches!(self.peek_at(k), Tok::Word(_) | Tok::Raw(_))
            && matches!(self.peek_at(k + 1), Tok::Sym("::") | Tok::Sym("("));
        if (word(0, "never") || word(0, "once") || word(0, "always")) && call_at(1) {
            return true;
        }
        if word(0, "exactly") && !matches!(self.peek_at(1), Tok::Sym(_)) {
            return true;
        }
        if word(0, "at") && (word(1, "least") || word(1, "most")) {
            return true;
        }
        // A call, its arguments, perhaps `-> v`, then `only after`.
        if !call_at(0) {
            return false;
        }
        let mut k = 0;
        while matches!(self.peek_at(k + 1), Tok::Sym("::")) {
            k += 2;
        }
        if *self.peek_at(k + 1) != Tok::Sym("(") {
            return false;
        }
        let mut depth = 0usize;
        let mut i = k + 1;
        loop {
            match self.peek_at(i) {
                Tok::Sym("(") | Tok::Sym("[") | Tok::Sym("{") => depth += 1,
                Tok::Sym(")") | Tok::Sym("]") | Tok::Sym("}") => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
                Tok::End => return false,
                _ => {}
            }
            i += 1;
        }
        i += 1;
        if *self.peek_at(i) == Tok::Sym("->") {
            let mut depth = 0usize;
            i += 1;
            loop {
                match self.peek_at(i) {
                    Tok::Sym("(") | Tok::Sym("[") | Tok::Sym("{") => depth += 1,
                    Tok::Sym(")") | Tok::Sym("]") | Tok::Sym("}") if depth == 0 => return false,
                    Tok::Sym(")") | Tok::Sym("]") | Tok::Sym("}") => depth -= 1,
                    Tok::Sym(",") | Tok::Sym(";") if depth == 0 => return false,
                    Tok::Word(w) if depth == 0 && w == "only" => break,
                    Tok::End => return false,
                    _ => {}
                }
                i += 1;
            }
        }
        matches!(self.peek_at(i), Tok::Word(w) if w == "only")
            && matches!(self.peek_at(i + 1), Tok::Word(w) if w == "after")
    }

    /// A route form, `route_ahead` having seen one (dry run, choice P4).
    fn route(&mut self, env: &mut Env, at: Pos) -> Result<E> {
        use simulation::{Compare, Route, RouteKind};
        let mut count = None;
        let kind = if self.eat_word("never") {
            count = Some(apply(Op::Int(BigInt::from(0)), vec![]));
            Some(RouteKind::Count(Compare::Exactly))
        } else if self.eat_word("once") {
            count = Some(apply(Op::Int(BigInt::from(1)), vec![]));
            Some(RouteKind::Count(Compare::Exactly))
        } else if self.eat_word("exactly") {
            count = Some(self.deeper(|p| p.unary(env))?);
            Some(RouteKind::Count(Compare::Exactly))
        } else if self.eat_word("at") {
            let compare = match self.eat_word("least") {
                true => Compare::AtLeast,
                false => {
                    self.expect_word("most")?;
                    Compare::AtMost
                }
            };
            count = Some(self.deeper(|p| p.unary(env))?);
            Some(RouteKind::Count(compare))
        } else if self.eat_word("always") {
            Some(RouteKind::Always)
        } else {
            None
        };
        let mut values = Vec::new();
        let call = self.call_pattern(env, &mut values)?;
        let (kind, after) = match kind {
            Some(k) => (k, None),
            None => {
                self.expect_word("only")?;
                self.expect_word("after")?;
                let first = self.call_pattern(env, &mut values)?;
                (RouteKind::After, Some(first))
            }
        };
        let offset = count.is_some() as usize;
        let shift = |p: simulation::CallPattern| simulation::CallPattern {
            f: p.f,
            args: p.args.into_iter().map(|a| match a {
                simulation::Pat::Is(k) => simulation::Pat::Is(k + offset),
                a => a,
            }).collect(),
            gives: p.gives.map(|a| match a {
                simulation::Pat::Is(k) => simulation::Pat::Is(k + offset),
                a => a,
            }),
        };
        let route = Route {
            kind,
            call: shift(call),
            after: after.map(shift),
        };
        // A name that binds and is read nowhere is `_` (choice P5).
        let binders = route.binders();
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        for p in std::iter::once(&route.call).chain(route.after.iter()) {
            for a in p.args.iter().chain(p.gives.iter()) {
                if let simulation::Pat::Bind(n) = a {
                    *seen.entry(n.clone()).or_default() += 1;
                }
            }
        }
        let mut args: Vec<Arg<Op>> = count.into_iter().map(|c| Arg { binds: vec![], body: c }).collect();
        args.extend(values.into_iter().map(|v| Arg { binds: vec![], body: v }));
        if matches!(route.kind, RouteKind::Always) {
            if !self.eat(":") {
                return Err(error(
                    P003,
                    self.pos(),
                    "`always f(…)` says what holds of each call after `:`: `always Disk::write(_, t): t != \"\"`",
                ));
            }
            let types = self.context.and_then(|c| route.binder_types(&c.simulation.calls));
            let depth = env.len();
            for (k, n) in binders.iter().enumerate() {
                env.push((n.clone(), types.as_ref().and_then(|t| t.get(k).cloned())));
            }
            let cond = self.expr(env);
            env.truncate(depth);
            let cond = cond?;
            let free = crate::expression::free(&cond);
            for n in &binders {
                if free.contains(n) {
                    *seen.entry(n.clone()).or_default() += 1;
                }
            }
            args.push(Arg { binds: binders.clone(), body: cond });
        }
        if let Some((n, _)) = seen.iter().find(|(_, k)| **k < 2) {
            let message = format!(
                "the route binds `{n}`, and nothing else reads it: write `_` for any value, or name it twice to say two values are one"
            );
            return Err(error(P018, at, message));
        }
        Ok(Expression::Apply(Op::Route(Box::new(route)), args))
    }

    /// `Tool::call(t, _) -> Ok(_)`: a function by its path, then a
    /// pattern for each input, and perhaps one for what it gave. A value
    /// compared with is pushed to `values`, its place said.
    fn call_pattern(&mut self, env: &mut Env, values: &mut Vec<E>) -> Result<simulation::CallPattern> {
        let names = self.raw_path()?;
        let f = self.call_path(names);
        self.expect("(")?;
        let args = self.list(")", |p| p.pat(env, values, &[",", ")"]))?;
        let gives = match self.eat("->") {
            true => Some(self.pat(env, values, &[])?),
            false => None,
        };
        Ok(simulation::CallPattern { f, args, gives })
    }

    /// `_`; a name in scope nowhere, which binds; or a value to compare
    /// with, an expression.
    fn pat(&mut self, env: &mut Env, values: &mut Vec<E>, ends: &[&str]) -> Result<simulation::Pat> {
        if self.eat_word("_") {
            return Ok(simulation::Pat::Any);
        }
        if let Tok::Word(w) = self.peek().clone() {
            let next = self.peek_at(1).clone();
            let ends_here = match &next {
                Tok::Sym(s) if ends.is_empty() => !matches!(*s, "(" | "::" | "." | "{" | "[" | "+" | "-" | "*" | "/" | "%" | "==" | "!=" | "<" | ">" | "<=" | ">=" | "&&" | "||" | "++"),
                Tok::Sym(s) => ends.contains(s),
                Tok::Word(x) => ends.is_empty() && (x == "only" || x == "when" || x == "then"),
                _ => ends.is_empty(),
            };
            let bound = env.iter().any(|(n, _)| *n == w);
            let lower = w.starts_with(|c: char| c.is_lowercase());
            let reserved = matches!(w.as_str(), "true" | "false");
            if ends_here && lower && !bound && !reserved {
                self.bump();
                return Ok(simulation::Pat::Bind(w));
            }
        }
        let e = self.inner(env)?;
        values.push(e);
        Ok(simulation::Pat::Is(values.len() - 1))
    }

    fn own(&self, name: &str) -> bool {
        self.shadowed.contains(name)
            || self.context.is_some_and(|c| {
                c.calling
                    .resolve(self.part.as_deref(), self.contract.as_deref(), name)
                    .is_some()
            })
    }
    /// The function at `path` as a value given where a function is taken:
    /// one with no type parameter, of the model.
    fn fn_ref(&self, path: &str) -> Option<E> {
        let context = self.context?;
        if context.generics.contains_key(path) {
            return None;
        }
        let f = context.simulation.calls.get(path)?;
        let t = Type::Fn(f.takes.iter().map(|(_, t)| t.clone()).collect(), Box::new(f.gives.clone()));
        Some(apply(Op::FnRef(path.to_string(), t), vec![]))
    }
    fn call_path(&self, mut names: Vec<String>) -> String {
        if names[0] == "crate" {
            names.remove(0);
            return names.join("::");
        }
        if names.len() > 1 {
            return names.join("::");
        }
        let resolved = self.context.and_then(|c| {
            c.calling
                .resolve(self.part.as_deref(), self.contract.as_deref(), &names[0])
        });
        resolved.unwrap_or_else(|| names[0].clone())
    }
    /// An expression inside brackets of its own, where `R { … }` may be
    /// written again.
    fn inner(&mut self, env: &mut Env) -> Result<E> {
        let was = std::mem::replace(&mut self.no_record, false);
        let e = self.expr(env);
        self.no_record = was;
        e
    }
    /// `all` after `.`: a word that is a keyword elsewhere.
    fn expect_word_any(&mut self, w: &str) -> Result<()> {
        self.expect_word(w)
    }
    fn tuple(&self, items: Vec<E>, env: &Env, at: Pos) -> Result<E> {
        let mut types = vec![];
        // `k + 1` with `k` a machine integer: the `1` is one too, written so
        // now, so that what reads the tuple's type tells it.
        let items: Vec<E> = items.into_iter().map(|e| self.machine_literals(env, e)).collect();
        for (i, e) in items.iter().enumerate() {
            // `[]` or `None`, whose type where the tuple goes tells
            // (finding 39 R): its shape, settled later.
            match self.type_or_any(env, e).or_else(|| self.told_type(env, e)).or_else(|| shape(e)) {
                Some(t) => types.push(t),
                None => {
                    let message = format!(
                        "the type of item {i} of this tuple cannot be told: it does not check here"
                    );
                    return Err(error(P004, at, message));
                }
            }
        }
        let Type::Record(r) = simulation::tuple(types) else {
            unreachable!("a tuple is a record")
        };
        Ok(apply(Op::Make(r), items))
    }

    /// What a loop carries: `sum: 0`, one value, its label; or `(sum: 0,
    /// n: 0)`, a tuple whose values have labels (`(sum: 0)` is `sum: 0`:
    /// no tuple of one value).
    fn carried(&mut self, env: &mut Env) -> Result<(Vec<String>, E)> {
        let at = self.pos();
        if !self.eat("(") {
            let label = self.name()?;
            self.expect(":")?;
            return Ok((vec![label], self.inner(env)?));
        }
        let mut items = vec![];
        while !self.eat(")") {
            let label = self.name()?;
            self.expect(":")?;
            items.push((label, self.inner(env)?));
            if !self.eat(",") {
                self.expect(")")?;
                break;
            }
        }
        if items.is_empty() {
            return self.expected("a label: `(sum: 0, n: 0)`");
        }
        let labels: Vec<String> = items.iter().map(|(l, _)| l.clone()).collect();
        let values: Vec<E> = items.into_iter().map(|(_, e)| e).collect();
        if labels.len() == 1 {
            return Ok((labels, values.into_iter().next().expect("one")));
        }
        if let Some(twice) = labels
            .iter()
            .enumerate()
            .find_map(|(i, l)| labels[..i].contains(l).then_some(l))
        {
            return Err(error(
                P003,
                at,
                format!("the label `{twice}` is given twice"),
            ));
        }
        let Expression::Apply(Op::Make(mut r), values) = self.tuple(values, env, at)? else {
            unreachable!("a tuple is made")
        };
        for ((name, _), label) in r.fields.iter_mut().zip(&labels) {
            *name = label.clone();
        }
        Ok((labels, Expression::Apply(Op::Make(r), values)))
    }
    /// The types of the names a loop's labels bind: on the first reading,
    /// none known.
    fn carried_types(&self, env: &Env, start: &E, labels: usize) -> Vec<Option<Type>> {
        // `(n: 0, seen: [])`: each label of the type its value has, told
        // or not yet (finding 39 R).
        if let Expression::Apply(Op::Make(r), _) = start {
            if labels > 1 && r.name.is_empty() && r.fields.len() == labels && holed(&Type::Record(r.clone())) {
                return r.fields.iter().map(|(_, t)| Some(t.clone())).collect();
            }
        }
        match self.type_in(env, start) {
            Some(t) => {
                let ts = simulation::carried(&t);
                match ts.len() == labels {
                    true => ts.into_iter().map(Some).collect(),
                    false => vec![Some(t)],
                }
            }
            // `Some([])`: its type not told yet, but its shape is, so the
            // block can `match` it; settling tells the rest.
            None if labels == 1 => vec![shape(start)],
            None => vec![None; labels],
        }
    }

    // ------------------------------------------------ proofs

    /// A judgement expression: `{ let x = a; b }`, `!a`,
    /// `ponens(r, p, q)`, a premise by its path.
    pub(crate) fn proof(&mut self, bound: &mut Vec<String>) -> Result<J> {
        if self.is_word("let") {
            return Err(error(
                P003,
                self.pos(),
                "a `let` is written in a block, as in Rust: `{ let x = a; b }` (`let x = a in b` is no longer read)",
            ));
        }
        // `state(…)` and `&&` on states are judgement's own, not text
        // (finding 27): no proof could give an opinion through them.
        self.proof_unary(bound)
    }
    /// What follows `{` in a proof's block: `let x = a;` each, then the
    /// proof, then `}`.
    fn proof_block(&mut self, bound: &mut Vec<String>) -> Result<J> {
        if !self.eat_word("let") {
            let e = self.proof(bound)?;
            self.expect("}")?;
            return Ok(e);
        }
        let x = self.name()?;
        self.expect("=")?;
        let a = self.deeper(|p| p.proof(bound))?;
        if self.is_word("in") {
            return Err(error(
                P003,
                self.pos(),
                format!(
                    "`let {x} = … in …` is written in a block, as in Rust: `{{ let {x} = …; … }}`"
                ),
            ));
        }
        self.expect(";")?;
        bound.push(x.clone());
        let b = self.deeper(|p| p.proof_block(bound));
        bound.pop();
        let args = vec![
            Arg {
                binds: vec![],
                body: a,
            },
            Arg {
                binds: vec![x],
                body: b?,
            },
        ];
        Ok(Expression::Apply(judgement::Op::Let, args))
    }
    fn proof_unary(&mut self, bound: &mut Vec<String>) -> Result<J> {
        if self.eat("!") {
            return Ok(apply(
                judgement::Op::Not,
                vec![self.deeper(|p| p.proof_unary(bound))?],
            ));
        }
        let at = self.pos();
        match self.peek().clone() {
            Tok::Sym("(") => {
                self.bump();
                let e = self.proof(bound)?;
                self.expect(")")?;
                Ok(e)
            }
            Tok::Sym("{") => {
                self.bump();
                self.deeper(|p| p.proof_block(bound))
            }
            // A premise written in place is read by its place: `0`, `1`, ….
            Tok::Int(n) => {
                self.bump();
                Ok(Expression::Name(n.to_string()))
            }
            Tok::Word(w)
                if PROOF_OPS.contains(&w.as_str())
                    && matches!(self.peek_at(1), Tok::Sym("(") | Tok::Sym("[")) =>
            {
                self.bump();
                self.proof_op(&w, bound, at)
            }
            Tok::Word(_) | Tok::Raw(_) => Ok(Expression::Name(self.proof_name(bound)?)),
            _ => self.expected("a proof"),
        }
    }
    fn proof_op(&mut self, w: &str, bound: &mut Vec<String>, at: Pos) -> Result<J> {
        use judgement::Op as O;
        // `point(6, 2)`: a point, its values in order.
        if w == "point" {
            let at = self.values()?;
            return Ok(match self.is_word("given") {
                true => apply(O::Given(at, self.world()?), vec![]),
                false => apply(O::Point(at), vec![]),
            });
        }
        let params = self.eat("[");
        // `intro[q](|x| p)`: the argument binds the point.
        if (w, params) == ("intro", true) {
            let q = self.prop()?;
            self.expect("]")?;
            self.expect("(")?;
            self.expect("|")?;
            let x = self.name()?;
            self.expect("|")?;
            bound.push(x.clone());
            let body = self.proof(bound);
            bound.pop();
            let body = body?;
            self.expect(")")?;
            let args = vec![Arg {
                binds: vec![x],
                body,
            }];
            return Ok(Expression::Apply(O::Intro { q }, args));
        }
        let op = match (w, params) {
            ("join", false) => Some(O::Join),
            ("ponens", false) => None,
            ("ponens", true) => {
                let t = self.prop()?;
                let post = match self.eat(",") {
                    true => self.number()?,
                    false => 0,
                };
                Some(O::Ponens { t, post })
            }
            ("tollens", true) => {
                let t = self.prop()?;
                self.expect(",")?;
                let post = self.number()?;
                self.expect(",")?;
                let blame = self.number()?;
                Some(O::Tollens { t, post, blame })
            }
            ("reductio", true) => Some(O::Reductio { of: self.prop()? }),
            ("instance" | "witness", true) => {
                let q = self.prop()?;
                Some(match w {
                    "instance" => O::Instance { q },
                    _ => O::Witness { q },
                })
            }
            ("cases", true) => Some(O::Cases { q: self.prop()? }),
            (_, false) => {
                return Err(error(
                    P003,
                    at,
                    format!("`{w}` takes what it is about in `[…]`: `{w}[…](…)`"),
                ));
            }
            (_, true) => {
                return Err(error(P003, at, format!("`{w}` takes no `[…]`")));
            }
        };
        if params {
            self.expect("]")?;
        }
        self.expect("(")?;
        let args = self.list(")", |p| p.proof(bound))?;
        let op = match op {
            Some(op) => op,
            // `ponens(r, p, q)`: the rule is what is first, by its name.
            None => match args.first() {
                Some(Expression::Name(r)) => O::Ponens {
                    t: Prop::Named(r.clone()),
                    post: 0,
                },
                _ => {
                    let message = "`ponens(…)` names its rule first; else write `ponens[rule](…)`";
                    return Err(error(P003, at, message));
                }
            },
        };
        Ok(apply(op, args))
    }
    pub(crate) fn number(&mut self) -> Result<usize> {
        match self.peek().clone() {
            Tok::Int(n) => {
                self.bump();
                n.to_string()
                    .parse()
                    .or_else(|_| self.expected("a small number"))
            }
            _ => self.expected("a number"),
        }
    }

    // ------------------------------------------------ propositions

    /// `all x in (a: 0..10) where b != 0: p`, `any …`, `!p`,
    /// `{p, q} s {r}`, `correct(f, (6, 2))`, `correct(f, x)`, a path.
    pub(crate) fn prop(&mut self) -> Result<Prop> {
        self.deeper(|p| p.prop_at())
    }
    fn prop_at(&mut self) -> Result<Prop> {
        if self.is_word("all") || self.is_word("any") {
            let all = self.is_word("all");
            self.bump();
            let name = self.name()?;
            self.expect_word("in")?;
            let over = self.set()?;
            self.expect(":")?;
            let body = Box::new(self.prop()?);
            return Ok(match all {
                true => Prop::All { name, over, body },
                false => Prop::Any { name, over, body },
            });
        }
        if self.eat("!") {
            return Ok(Prop::Not(Box::new(self.prop_atom()?)));
        }
        self.prop_atom()
    }
    fn prop_atom(&mut self) -> Result<Prop> {
        if self.eat("(") {
            let p = self.prop()?;
            self.expect(")")?;
            return Ok(p);
        }
        if self.eat("!") {
            return Ok(Prop::Not(Box::new(self.prop_atom()?)));
        }
        if self.eat("{") {
            let pre = self.list("}", |p| p.prop())?;
            let subject = self.proof_name(&[])?;
            self.expect("{")?;
            let post = self.list("}", |p| p.prop())?;
            return Ok(Prop::Implies { pre, subject, post });
        }
        if self.is_word("correct") && *self.peek_at(1) == Tok::Sym("(") {
            self.bump();
            self.bump();
            let function = self.proof_name(&[])?;
            self.expect(",")?;
            let at = match self.is("(") {
                true => {
                    let point = self.values()?;
                    match self.is_word("given") {
                        true => judgement::Term::Given {
                            point,
                            world: self.world()?,
                        },
                        false => judgement::Term::Point(point),
                    }
                }
                false => {
                    // `x in (a: 0..10)`: the point an intro binds, any of the set.
                    let name = self.name()?;
                    match self.eat_word("in") {
                        true => judgement::Term::Arbitrary {
                            name,
                            over: self.set()?,
                        },
                        false => judgement::Term::Var(name),
                    }
                }
            };
            self.expect(")")?;
            return Ok(Prop::Correct { function, at });
        }
        if self.is_word("all") || self.is_word("any") {
            return self.prop();
        }
        Ok(Prop::Named(self.proof_name(&[])?))
    }
    /// `(a: 0..10, b: 0..10) where b != 0`: `hi` left out, as in Rust.
    fn set(&mut self) -> Result<Set> {
        self.expect("(")?;
        let ranges = self.list(")", |p| {
            let n = p.name()?;
            p.expect(":")?;
            let lo = p.value()?;
            p.expect("..")?;
            let hi = p.value()?;
            Ok((n, lo, hi))
        })?;
        let such = match self.eat_word("where") {
            true => {
                let mut env: Env = ranges
                    .iter()
                    .map(|(n, lo, _)| (n.clone(), Some(type_of(lo))))
                    .collect();
                Some(self.inner(&mut env)?)
            }
            false => None,
        };
        Ok(Set {
            ranges,
            such,
            defs: Default::default(),
        })
    }
}

/// `"lab/tower/stone"`: each name between `/`. `""` is no name.
pub fn location(text: &str) -> Location {
    let path = match text.is_empty() {
        true => vec![],
        false => text.split('/').map(str::to_string).collect(),
    };
    Location { path }
}

// ---------------------------------------------------------------- files

/// Mitra's own standard model, shipped in the binary: each part by name.
/// Nothing in it is built into the language (finding 3).
pub const STD: &[(&str, &str)] = &[
    (
        "std/option.mitra",
        include_str!("../../../std/option.mitra"),
    ),
    (
        "std/result.mitra",
        include_str!("../../../std/result.mitra"),
    ),
    (
        "std/convert.mitra",
        include_str!("../../../std/convert.mitra"),
    ),
    ("std/io.mitra", include_str!("../../../std/io.mitra")),
    (
        "std/process.mitra",
        include_str!("../../../std/process.mitra"),
    ),
];

/// What the parser may do: how deep a text may nest, in levels of
/// expressions, types, values and propositions inside each other. Past
/// it, P011, not a stack that overflows: a level takes a few KiB of
/// stack, more in a debug build (the CLI reads on a thread of 256 MiB).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub depth: usize,
}

impl Default for Settings {
    /// Twice as deep as the core computes through calls
    /// (`simulation::Budget::depth`, 1,000): a body of 1,000 levels and
    /// what holds it parse.
    fn default() -> Settings {
        Settings {
            depth: 2 * crate::simulation::Budget::default().depth,
        }
    }
}

/// A part a `use` reads, the path its `from` names, and where.
type Read = (String, Option<String>, Pos);

/// The `.mitra` files of a project, each by its path from the project's
/// root (`memory/store.mitra`), with its text. Mitra's standard model is
/// one more folder of it, `std`, shipped in the binary.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    pub files: Vec<(String, String)>,
    /// Its data files (`.values`), by path from the root: what a
    /// `replay … from "…"` of an `evals` block reads.
    pub data: Vec<(String, String)>,
    /// The model's own path, from the root, when it is in the project:
    /// `from` may name it too.
    pub model: Option<String>,
}

/// A file still to read: its path (`None` for the model's own) and text.
type ToRead = (Option<String>, String);

/// A parse error in one of the files of a model: which, and its text,
/// to render it (`ParseError::render`).
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub file: String,
    pub source: String,
    pub error: ParseError,
}

/// A model from its text and the files of its project: each part a `use`
/// names that no file read so far declares is read from the files of the
/// project that declare it, all of them, in one folder: a folder is a name
/// space. `from "memory/store"` keeps the files and folders whose path
/// ends with it, by whole names. A part no file declares is P010; one
/// declared in two folders, with no `from` to tell them apart, P014.
pub fn load(
    source: &str,
    project: &Project,
    settings: &Settings,
) -> std::result::Result<Model, Loaded> {
    DATA.with(|d| *d.borrow_mut() = project.data.clone());
    let model = files(source, Some(project), settings);
    DATA.with(|d| d.borrow_mut().clear());
    model
}

thread_local! {
    /// The data files of the project being loaded (`Project::data`).
    static DATA: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The data file of the project `path` names, by its path from the root
/// or the end of it, whole names: its path and text. `None` when no file
/// or several fit, or when no project is being loaded.
pub(crate) fn data_file(path: &str) -> std::result::Result<(String, String), String> {
    DATA.with(|d| {
        let d = d.borrow();
        let want = path.trim_start_matches("./");
        let fit: Vec<_> = d.iter().filter(|(p, _)| p == want || p.ends_with(&format!("/{want}"))).collect();
        match fit.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err(format!("no data file `{want}` in the project (a `.values` file under the root)")),
            _ => Err(format!("`{want}` names several data files of the project: write more of its path")),
        }
    })
}

/// The names of a path from the root, without `.mitra`: `memory/store`
/// is `["memory", "store"]`.
fn names_of(path: &str) -> Vec<&str> {
    path.trim_end_matches(".mitra")
        .split('/')
        .filter(|n| !n.is_empty())
        .collect()
}

/// `from` names this file, or its folder: their names end with its own.
fn named_by(path: &str, from: &str) -> bool {
    let file = names_of(path);
    let want = names_of(from);
    let folder = &file[..file.len().saturating_sub(1)];
    !want.is_empty() && (file.ends_with(&want) || folder.ends_with(&want))
}

/// `, line N` where `tokens` declare the part `name`, or nothing.
fn declared_in_line(tokens: &[(Tok, Pos)], name: &str) -> String {
    tokens
        .windows(2)
        .find(|w| matches!((&w[0].0, &w[1].0), (Tok::Word(k), Tok::Word(n))
            if n == name && ["subject", "environment", "record", "enum", "part"].contains(&k.as_str())))
        .map_or(String::new(), |w| format!(", line {}", w[1].1.line))
}

/// The folder of a path from the root.
fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(f, _)| f)
}

/// The parts, records, enums and contracts `model`, read once, names
/// but does not declare, by the first name of each path: in a type, a
/// call written whole, a record made, a variant or a match, a row,
/// a `given`, an ensure's or a require's `from`, an `impl` or a bound.
fn named_parts(model: &Model) -> BTreeSet<String> {
    fn first(path: &str) -> String {
        path.split("::").next().unwrap_or(path).to_string()
    }
    fn of_type(t: &Type, out: &mut BTreeSet<String>) {
        match t {
            Type::Record(r) => {
                out.insert(first(&r.name));
                r.args.iter().for_each(|t| of_type(t, out));
                r.fields.iter().for_each(|(_, t)| of_type(t, out));
            }
            Type::Enum(e) => {
                out.insert(first(&e.name));
                e.args.iter().for_each(|t| of_type(t, out));
            }
            Type::Seq(t) | Type::Encoded(t) => of_type(t, out),
            Type::Fn(ts, g) => {
                ts.iter().for_each(|t| of_type(t, out));
                of_type(g, out);
            }
            _ => {}
        }
    }
    fn of_value(v: &Value, out: &mut BTreeSet<String>) {
        match v {
            Value::Record(r, vs) => {
                out.insert(first(&r.name));
                vs.iter().for_each(|v| of_value(v, out));
            }
            Value::Partial(r, vs) => {
                out.insert(first(&r.name));
                vs.iter().flatten().for_each(|v| of_value(v, out));
            }
            Value::Variant(e, _, vs) => {
                out.insert(first(&e.name));
                vs.iter().for_each(|v| of_value(v, out));
            }
            Value::Seq(t, vs) => {
                of_type(t, out);
                vs.iter().for_each(|v| of_value(v, out));
            }
            _ => {}
        }
    }
    fn of_expr(e: &E, out: &mut BTreeSet<String>) {
        let Expression::Apply(op, args) = e else { return };
        match op {
            Op::Call(f, _) | Op::Generic(f, _, _) if f.contains("::") => _ = out.insert(first(f)),
            Op::Make(r) => _ = out.insert(first(&r.name)),
            Op::Variant(en, _) | Op::Match(en) => _ = out.insert(first(&en.name)),
            Op::Seq(t) | Op::Hole(t) => of_type(t, out),
            Op::Every(ts) => ts.iter().for_each(|t| of_type(t, out)),
            _ => {}
        }
        args.iter().for_each(|a| of_expr(&a.body, out));
    }
    let mut out = BTreeSet::new();
    let given = |g: &crate::model::Given, out: &mut BTreeSet<String>| {
        for (f, args, v) in &g.0 {
            out.insert(first(f));
            args.iter().flatten().for_each(|v| of_value(v, out));
            of_value(v, out);
        }
    };
    for part in &model.parts {
        for r in &part.records {
            r.fields.iter().flatten().for_each(|(_, t)| of_type(t, &mut out));
        }
        for e in &part.enums {
            e.variants.iter().flat_map(|(_, ts)| ts).for_each(|t| of_type(t, &mut out));
        }
        for f in &part.functions {
            f.takes.iter().for_each(|(_, t)| of_type(t, &mut out));
            of_type(&f.gives.1, &mut out);
            f.contracts.iter().for_each(|(_, c)| _ = out.insert(first(c)));
            if let Some(b) = &f.body {
                of_expr(b, &mut out);
            }
            f.claims.iter().for_each(|c| of_expr(&c.holds, &mut out));
            for x in &f.facts {
                x.takes.iter().for_each(|v| of_value(v, &mut out));
                x.gives.iter().for_each(|v| of_value(v, &mut out));
                given(&x.given, &mut out);
                x.effects.0.iter().for_each(|(f, _)| _ = out.insert(first(f)));
            }
        }
        part.claims.iter().for_each(|c| of_expr(&c.holds, &mut out));
        for i in &part.implements {
            out.insert(first(&i.contract));
        }
        for e in &part.ensures {
            e.from.iter().flatten().for_each(|p| _ = out.insert(first(&p.to_string())));
        }
        for r in &part.requires {
            if let crate::model::Source::Ensure(p) = &r.from {
                out.insert(first(&p.to_string()));
            }
        }
    }
    for c in &model.contracts {
        c.supers.iter().for_each(|s| _ = out.insert(first(s)));
        for f in &c.functions {
            f.takes.iter().for_each(|(_, t)| of_type(t, &mut out));
            of_type(&f.gives.1, &mut out);
        }
        c.claims.iter().for_each(|l| of_expr(&l.holds, &mut out));
    }
    for t in &model.ties {
        out.insert(first(&t.item.to_string()));
    }
    // What it declares, nested parts too, is its own.
    for part in &model.parts {
        out.remove(&part.name);
        out.remove(&first(&part.name));
    }
    for c in &model.contracts {
        out.remove(&c.name);
    }
    out.retain(|n| !n.is_empty() && n != "Self");
    out
}

/// Whether `first`, one file read alone, declares the part or contract
/// `name`, by its whole name.
fn declares_part(first: &Model, name: &str) -> bool {
    first.parts.iter().any(|p| p.name == name) || first.contracts.iter().any(|c| c.name == name)
}

/// The parts a text declares, nested ones too, by its words alone:
/// `subject` or `environment`, then `record` or `enum` for a data
/// part, then its name. Only a file that declares a part a `use` names
/// is read whole, so a draft that does not parse, or a store, stays out
/// of a model that does not use it.
fn declared_in(text: &str) -> Result<BTreeSet<String>> {
    let tokens = lex(text)?;
    let word = |i: usize| match tokens.get(i) {
        Some((Tok::Word(w), _)) => Some(w.as_str()),
        _ => None,
    };
    let mut names = BTreeSet::new();
    for i in 0..tokens.len() {
        // A contract is read as a part is: by its name.
        if word(i) == Some("contract") {
            if let Some(name) = word(i + 1) {
                names.insert(name.to_string());
            }
            continue;
        }
        if !matches!(word(i), Some("subject" | "environment")) {
            continue;
        }
        let at = match word(i + 1) {
            Some("record" | "enum") => i + 2,
            _ => i + 1,
        };
        if let Some(name) = word(at) {
            names.insert(name.to_string());
        }
    }
    Ok(names)
}

/// `load`, with the files of a project, or none (`parse`): then only
/// Mitra's standard model is read, and a part no file declares is left
/// to `check`.
/// The name of the enum Mitra writes in each part that holds parts: one
/// variant per inner part, by its own name (the user's A on gap 34,
/// 2026-12-19): `Containers::Parts::Webapp`. Kept in step with the parts.
pub const PARTS: &str = "Parts";

/// Each part's `Parts` enum (gap 34): a part of its own inside it,
/// `Containers::Parts`, as `subject enum Parts { … }` would be, one
/// variant per inner part in the order written, holding nothing. Not in
/// the part's `inner`, nor written back by `print`.
fn parts_enums(model: &mut Model) {
    let made: Vec<String> = model.parts.iter().filter(|p| is_parts_part(model, p)).map(|p| p.name.clone()).collect();
    model.parts.retain(|p| !made.contains(&p.name));
    let mut added = vec![];
    let data = |name: &String| {
        model.parts.iter().any(|p| {
            p.name == *name
                && p.functions.is_empty()
                && p.inner.is_empty()
                && p.records.len() + p.enums.len() == 1
                && (p.records.iter().any(|r| r.name == p.name) || p.enums.iter().any(|e| e.name == p.name))
        })
    };
    for part in &model.parts {
        let inner: Vec<&String> = part.inner.iter().filter(|i| !data(i)).collect();
        if inner.is_empty() {
            continue;
        }
        let name = format!("{}::{PARTS}", part.name);
        // A part of that name the model writes is its own: Mitra writes none.
        if part.inner.contains(&name) {
            continue;
        }
        let variants: Vec<(String, Vec<Type>)> =
            inner.iter().map(|p| (p.rsplit("::").next().unwrap_or(p).to_string(), vec![])).collect();
        added.push(Part {
            name: name.clone(),
            kind: part.kind,
            uses: vec![],
            records: vec![],
            enums: vec![crate::model::Enum { name, params: vec![], fields: vec![vec![]; variants.len()], variants }],
            functions: vec![],
            implements: vec![],
            requires: vec![],
            ensures: vec![],
            claims: vec![],
            inner: vec![],
            file: part.file.clone(),
            idle_uses: vec![],
            tests: vec![],
            worlds: vec![],
            evals: vec![],
        });
    }
    model.parts.extend(added);
}

/// Whether `p` is the `Parts` part Mitra wrote of its outer part's inner
/// parts (gap 34).
pub fn is_parts_part(model: &Model, p: &Part) -> bool {
    let Some(outer) = p.name.strip_suffix(&format!("::{PARTS}")) else { return false };
    let Some(outer) = model.parts.iter().find(|o| o.name == outer) else { return false };
    let [e] = &p.enums[..] else { return false };
    let data = |name: &String| {
        model.parts.iter().any(|q| {
            q.name == *name
                && q.functions.is_empty()
                && q.inner.is_empty()
                && q.records.len() + q.enums.len() == 1
                && (q.records.iter().any(|r| r.name == q.name) || q.enums.iter().any(|e| e.name == q.name))
        })
    };
    let inner: Vec<&String> = outer.inner.iter().filter(|i| !data(i)).collect();
    !outer.inner.contains(&p.name)
        && p.records.is_empty()
        && p.functions.is_empty()
        && e.variants.len() == inner.len()
        && e.variants.iter().zip(inner).all(|((v, held), i)| held.is_empty() && i.rsplit("::").next() == Some(v.as_str()))
}

/// Whether a pattern's path may name a variant of the enum `en`: the
/// variant alone or after its enum's name; for a `Parts` enum (gap 34),
/// any path that ends in the part, `Edge`, `Containers::Edge`,
/// `Parts::Edge`, as a part's name is read whole.
fn variant_path_fits(en: &str, names: &[String]) -> bool {
    if en == PARTS || en.ends_with(&format!("::{PARTS}")) {
        return true;
    }
    names.len() == 1 || (names.len() == 2 && names[0] == en)
}

fn files(
    source: &str,
    project: Option<&Project>,
    settings: &Settings,
) -> std::result::Result<Model, Loaded> {
    // Each file: its path (`None` for the model itself), its text, its
    // tokens and its first reading.
    struct File {
        name: Option<String>,
        source: String,
        tokens: Vec<(Tok, Pos)>,
        first: Model,
        // Each `use P from "f";` it writes: the part, the files, where.
        from: Vec<(String, String, Pos)>,
    }
    let failed = |name: &Option<String>, source: &str, error: ParseError| Loaded {
        file: name.clone().unwrap_or_default(),
        source: source.to_string(),
        error,
    };
    let mut index: Vec<(String, String)> = STD
        .iter()
        .map(|(p, t)| (p.to_string(), t.to_string()))
        .collect();
    let model_path = project.and_then(|p| p.model.clone());
    if let Some(project) = project {
        let others = project
            .files
            .iter()
            .filter(|(p, _)| Some(p) != model_path.as_ref());
        index.extend(others.cloned());
    }
    // What each file of the index declares, read once, when first needed.
    let mut declares: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // Each part some file read names, so is read with no `use`.
    let mut named: BTreeSet<String> = BTreeSet::new();
    let mut done: Vec<File> = Vec::new();
    let mut todo: Vec<ToRead> = vec![(None, source.to_string())];
    while let Some((name, text)) = todo.pop() {
        let tokens = lex(&text).map_err(|e| failed(&name, &text, e))?;
        let (first, reads) = Parser::new(tokens.clone(), None)
            .budget(settings.depth)
            .model_reads()
            .map_err(|e| failed(&name, &text, e))?;
        // Each part, record, enum or contract it names, read as a `use`
        // with no `from` would: the whole project is known without one
        // (the user's go on `use`, C, 2026-12-01). Not one it declares.
        let written: BTreeSet<String> = reads.iter().map(|(p, _, _)| p.clone()).collect();
        let mut reads = reads;
        named.extend(named_parts(&first));
        for n in named_parts(&first) {
            let at = tokens
                .iter()
                .find(|(t, _)| matches!(t, Tok::Word(w) if *w == n))
                .map_or(Pos { line: 1, column: 1 }, |(_, p)| *p);
            if !reads.iter().any(|(p, _, _)| *p == n) {
                reads.push((n, None, at));
            }
        }
        let from_uses = reads
            .iter()
            .filter(|(p, f, _)| f.is_some() && written.contains(p))
            .map(|(p, f, at)| (p.clone(), f.clone().unwrap_or_default(), *at))
            .collect();
        done.push(File {
            name: name.clone(),
            source: text.clone(),
            tokens,
            first,
            from: from_uses,
        });
        for (part, from, at) in reads {
            let ok = |path: &Option<String>| match (&from, path.as_ref().or(model_path.as_ref())) {
                (None, _) => true,
                (Some(f), Some(p)) => named_by(p, f),
                (Some(_), None) => false,
            };
            // A part nested in one read already may be named alone, from
            // inside: `whole` looks it up.
            let nested = format!("::{part}");
            let declared = done.iter().any(|f| {
                ok(&f.name)
                    && (f.first
                        .parts
                        .iter()
                        .any(|p| p.name == part || p.name.ends_with(&nested))
                        || f.first.contracts.iter().any(|c| c.name == part))
            });
            let queued = todo
                .iter()
                .any(|(n, t)| ok(n) && declared_in(t).is_ok_and(|d| d.contains(&part)));
            // A part read already may span files of its folder that nothing
            // named so far: one read for a record it holds (`Budget`) is
            // not the whole of a part another file goes on with.
            let own = done.last().is_some_and(|f| declares_part(&f.first, &part));
            let folder: Option<String> = match own {
                true => None,
                false => done
                    .iter()
                    .filter(|f| ok(&f.name) && declares_part(&f.first, &part))
                    .find_map(|f| f.name.as_deref().map(|n| folder_of(n).to_string()))
                    // Or one still to read, for another thing it declares.
                    .or_else(|| {
                        let mut waiting = todo.iter().filter(|(n, t)| ok(n) && declared_in(t).is_ok_and(|d| d.contains(&part)));
                        waiting.find_map(|(n, _)| n.as_deref().map(|n| folder_of(n).to_string()))
                    }),
            };
            if (declared || queued) && folder.is_none() {
                continue;
            }
            // The files that declare it, of the folders `from` keeps: a
            // folder where a file it names declares the part, read whole.
            let mut found: Vec<(String, String)> = vec![];
            for (path, t) in &index {
                if done
                    .iter()
                    .any(|f| f.name.as_deref() == Some(path.as_str()))
                {
                    continue;
                }
                if !t.contains(part.as_str()) {
                    continue;
                }
                if folder.as_ref().is_some_and(|f| folder_of(path) != f) {
                    continue;
                }
                if !declares.contains_key(path) {
                    let d = declared_in(t).map_err(|e| failed(&Some(path.clone()), t, e))?;
                    declares.insert(path.clone(), d);
                }
                if declares[path].contains(&part) {
                    found.push((path.clone(), t.clone()));
                }
            }
            if from.is_some() && folder.is_none() {
                let kept: BTreeSet<String> = found
                    .iter()
                    .filter(|(p, _)| ok(&Some(p.clone())))
                    .map(|(p, _)| folder_of(p).to_string())
                    .collect();
                found.retain(|(p, _)| kept.contains(folder_of(p)));
            }
            let folders: BTreeSet<&str> = found.iter().map(|(p, _)| folder_of(p)).collect();
            let wanted = match &from {
                Some(f) => format!("`{part}` from \"{f}\""),
                None => format!("`{part}`"),
            };
            match folders.len() {
                // A name no file declares, read but not written in a
                // `use`: not a part, or one `check` says is missing.
                0 if folder.is_some() || project.is_none() || !written.contains(&part) => continue,
                0 => {
                    let message = match &from {
                        Some(f) => format!("no part {wanted}: no file or folder of the project whose path ends with \"{f}\" declares it"),
                        None => format!("no part {wanted}: no file of the project declares it"),
                    };
                    return Err(failed(&name, &text, error(P010, at, message)));
                }
                1 => {
                    for (path, t) in found {
                        if !todo
                            .iter()
                            .any(|(n, _)| n.as_deref() == Some(path.as_str()))
                        {
                            todo.push((Some(path), t));
                        }
                    }
                }
                _ => {
                    let mut paths: Vec<String> = found.iter().map(|(p, _)| p.clone()).collect();
                    // Std's files, shipped and on disk in Mitra's own repo: once.
                    paths.dedup();
                    let first = paths[0].trim_end_matches(".mitra");
                    let message = format!(
                        "{wanted} is declared in {} folders: {}; name the one you mean: `use {part} from \"{first}\";`",
                        folders.len(),
                        paths.join(", ")
                    );
                    return Err(failed(&name, &text, error(P014, at, message)));
                }
            }
        }
    }
    // A `use P from "f";` where a file `f` does not name declares a part
    // `P` too, the model's own among them: two parts of one name, and
    // nothing hides another (finding 37, Rust's E0255).
    let path_of = |n: &Option<String>| n.clone().or(model_path.clone()).unwrap_or_default();
    for f in &done {
        for (part, from, at) in &f.from {
            let holds = |g: &&File| g.first.parts.iter().any(|p| p.name == *part);
            // The other files of a folder it names are the same part.
            let kept: BTreeSet<String> = done
                .iter()
                .filter(holds)
                .map(|g| path_of(&g.name))
                .filter(|p| named_by(p, from))
                .map(|p| folder_of(&p).to_string())
                .collect();
            // A file with no path known (no project) is not told apart.
            let other = done
                .iter()
                .filter(holds)
                .find(|g| (g.name.is_some() || model_path.is_some()) && !kept.contains(folder_of(&path_of(&g.name))));
            if let Some(g) = other {
                let place = match g.name.is_none() {
                    true => match &model_path {
                        Some(p) => format!("this model, {p}"),
                        None => "this model".to_string(),
                    },
                    false => path_of(&g.name),
                };
                let line = declared_in_line(&g.tokens, part);
                let message = format!(
                    "`use {part} from \"{from}\"` names a second part `{part}`: one is declared in {place}{line}; nothing hides another\n  = help: rename the local part, or drop the `use`"
                );
                return Err(failed(&f.name, &f.source, error(P017, *at, message)));
            }
        }
    }
    // The first reading again, knowing every part by its whole path: a
    // name alone is then read as the part it names (finding 13).
    let known: BTreeSet<String> = done
        .iter()
        .flat_map(|f| f.first.parts.iter().map(|p| p.name.clone()))
        .collect();
    for f in &mut done {
        f.first = Parser::new(f.tokens.clone(), None)
            .knowing(&known)
            .budget(settings.depth)
            .model()
            .map_err(|e| failed(&f.name, &f.source, e))?;
    }
    // One reading of them all, then each file read again with it.
    let mut all = Model {
        parts: vec![],
        contracts: vec![],
        ties: vec![],
        arithmetic: Default::default(),
        generics: Default::default(),
    };
    // Where a file declares a part: for P012 on a piece of it.
    let declared_at = |tokens: &[(Tok, Pos)], name: &str| {
        tokens
            .windows(2)
            .find(|w| matches!((&w[0].0, &w[1].0), (Tok::Word(k), Tok::Word(n)) if (k == "subject" || k == "environment") && n == name))
            .map_or(Pos { line: 1, column: 1 }, |w| w[0].1)
    };
    // A part reopened in another file is one part, its pieces merged.
    for f in &done {
        for p in &f.first.parts {
            add_part(&mut all.parts, p.clone(), declared_at(&f.tokens, &p.name))
                .map_err(|e| failed(&f.name, &f.source, e))?;
        }
        all.contracts.extend(f.first.contracts.iter().cloned());
        all.ties.extend(f.first.ties.iter().cloned());
    }
    let mut all = all;
    parts_enums(&mut all);
    crate::model::settle_supers(&mut all);
    crate::higher::settle_fn_inputs(&mut all);
    let context = Context::of(&all);
    let mut model = all;
    model.parts.clear();
    model.contracts.clear();
    model.ties.clear();
    let sources: BTreeMap<String, String> = done
        .iter()
        .map(|f| (f.name.clone().unwrap_or_default(), f.source.clone()))
        .collect();
    for f in done {
        let read = Parser::new(f.tokens.clone(), Some(&context))
            .budget(settings.depth)
            .model()
            .map_err(|e| failed(&f.name, &f.source, e))?;
        for mut p in read.parts {
            p.file = f.name.clone();
            let at = declared_at(&f.tokens, &p.name);
            add_part(&mut model.parts, p, at).map_err(|e| failed(&f.name, &f.source, e))?;
        }
        model.contracts.extend(read.contracts);
        model.ties.extend(read.ties);
    }
    parts_enums(&mut model);
    // Each use that changes nothing (A028): no name written alone is
    // found through it, and its `from`, if any, chooses nothing, as one
    // folder alone declares the part.
    let read = context.calling.read.borrow().clone();
    let folders = |name: &str| -> usize {
        let top = name.split("::").next().unwrap_or(name);
        index
            .iter()
            .filter(|(_, t)| t.contains(top) && declared_in(t).is_ok_and(|d| d.contains(top)))
            .map(|(p, _)| folder_of(p).to_string())
            .collect::<BTreeSet<String>>()
            .len()
    };
    for part in &mut model.parts {
        let mut idle = vec![];
        for u in &part.uses {
            let of = u.part();
            // A part no file names is read only for its `use`: the use
            // brings it into the model.
            let top = of.split("::").next().unwrap_or(of);
            let brings = !named.contains(top);
            let chooses = brings || (u.from().is_some() && folders(of) > 1);
            let found = |n: &str| read.contains(&(part.name.clone(), of.to_string(), n.to_string()));
            let any = read.iter().any(|(p, o, _)| *p == part.name && o == of);
            let from = u.from().map_or(String::new(), |f| format!(" from \"{f}\""));
            match u {
                Use::Names { names, .. } if names.len() == 1 && names[0] == of => {
                    if !any && !chooses {
                        idle.push(format!("`use {of}{from};` changes nothing: `{of}` is found without it, and nothing of it is written alone"));
                    }
                }
                Use::Glob { .. } => {
                    if !any && !chooses {
                        idle.push(format!("`use {of}::*{from};` changes nothing: no function of `{of}` is written alone"));
                    }
                }
                Use::Names { names, .. } => {
                    let unread: Vec<&String> = names.iter().filter(|n| !found(n)).collect();
                    if unread.len() == names.len() && !chooses {
                        let all = names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
                        idle.push(format!("`use {of}::…{from};` changes nothing: {all} is never written alone; write `{of}::{}` whole, or drop the use", names[0]));
                    } else {
                        for n in unread {
                            idle.push(format!("`{of}::{n}` in a `use` changes nothing: `{n}` is never written alone here"));
                        }
                    }
                }
            }
        }
        part.idle_uses = idle;
    }
    crate::model::settle_supers(&mut model);
    crate::holes::settle_holes(&mut model);
    // Type parameters first: a generic function that takes a function,
    // `count<T>(xs: [T], p: fn(T) -> bool)`, is made at its types, and
    // each made one, whose function inputs name no parameter left, is
    // then made at the functions it is given.
    crate::generic::instances(&mut model);
    if let Err(r) = crate::higher::instances(&mut model) {
        let at = Pos { line: r.site.line.max(1) as usize, column: r.site.column.max(1) as usize };
        let source = sources.get(&r.file).cloned().unwrap_or_default();
        let name = Some(r.file.clone()).filter(|n| !n.is_empty());
        return Err(failed(&name, &source, error(P020, at, r.message)));
    }
    crate::model::settle_blocks(&mut model);
    crate::model::settle_worlds(&mut model);
    crate::model::settle_played(&mut model);
    crate::model::define_sets(&mut model, crate::simulation::Budget::default());
    Ok(model)
}

/// A function used other than called or passed on: compared (P022), or
/// held, given back or bound to a name (P023). `inputs` are the inputs
/// of this function that are functions, unshadowed; `passed` says `e` is
/// given where a function is taken.
fn misused(e: &E, inputs: &BTreeSet<String>, context: &Context, passed: bool) -> Option<(Code, String)> {
    let named = |e: &E| match e {
        Expression::Name(n) if inputs.contains(n) => Some(format!("`{n}`")),
        Expression::Apply(Op::FnRef(p, _), _) => Some(format!("`{}`", p.rsplit("::").next().unwrap_or(p))),
        _ => None,
    };
    if !passed {
        if let Some(n) = named(e) {
            return Some((
                P023,
                format!("{n} is a function: it is only called, `f(x)`, or given where a function is taken, `twice(f, x)`; no name, record, sequence or result holds one"),
            ));
        }
    }
    let Expression::Apply(op, args) = e else { return None };
    if matches!(op, Op::Equal) && args.iter().any(|a| named(&a.body).is_some()) {
        let n = args.iter().find_map(|a| named(&a.body)).unwrap_or_default();
        return Some((
            P022,
            format!("{n} is a function, and functions are not compared: two functions are the same when they give the same at every input, which no run shows"),
        ));
    }
    let takes: Option<Vec<Type>> = match op {
        Op::Call(f, _) | Op::Generic(f, _, _) => context.simulation.calls.get(f).map(|g| g.takes.iter().map(|(_, t)| t.clone()).collect()),
        Op::CallInput(_, Type::Fn(takes, _)) => Some(takes.clone()),
        _ => None,
    };
    for (i, a) in args.iter().enumerate() {
        let here = matches!(takes.as_ref().and_then(|t| t.get(i)), Some(Type::Fn(..)));
        let mut inner = inputs.clone();
        for b in &a.binds {
            inner.remove(b);
        }
        if let Some(found) = misused(&a.body, &inner, context, here) {
            return Some(found);
        }
    }
    None
}

/// `op` on one argument binding `names` in `body`.
fn apply_bound(op: Op, names: Vec<String>, body: E) -> E {
    Expression::Apply(op, vec![Arg { binds: names, body }])
}
