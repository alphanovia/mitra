//! `mitra.toml`, at the project's root: each layer's settings, a section
//! each (the user's choice, 2026-11-24 12:02), by the names the code
//! gives them. An empty file marks the root and changes nothing.
//!
//! ```toml
//! [model]                 # what the model's arithmetic does
//! overflow = "fail"       # or "wrap", "clamp": a machine integer past its range
//! division = "toward_zero" # or "floor": where `/` on whole numbers rounds
//! [parse]
//! depth = 2000            # twice budget's depth when not said
//! [agree]
//! points = 64
//! splits = 4
//! length = 3
//! height = 3
//! [budget]                # agree's and explain's
//! steps = 100000
//! depth = 1000
//! [explain]
//! rounds = 64
//! cases = 1024
//! rests = 1024
//! [numbers]
//! base_rate = 0.5
//! prior_weight = 2.0
//! checker = 1000.0
//! link = 0.5              # a link no one reviewed
//! [numbers.voices]
//! "human:ana" = 2.0
//! [blame]
//! diagnoses = 10
//! tries = 100000
//! [symbolic]              # mitra mc and mitra search
//! runs = 512
//! length = 2              # sequences tried up to this length
//! shown = 3
//! depth = 3               # steps of mitra mc --step
//! spread = 0              # paths this many cases off the first run first
//! reach = 64              # mitra search tries ±4, ±8… up to ±2^reach
//! order = "depth"         # or "breadth": which path runs next
//! values = "near"         # or "samples": numbers a split compares with tried too
//! [test]                  # what explain and blame run with no --report
//! command = ["cargo", "test", "--no-fail-fast", "--", "--show-output"]
//! [project]               # .mitra files under the root not read, as .gitignore lines
//! exclude = ["experiments", "/old/*.mitra"]
//! [text]                  # the Unicode version `s.decoded()` reads letters by
//! unicode = "18.0.0"      # only the decoder's own is taken
//! [dependencies]          # what code `mitra generate` writes may use
//! axum = "0.7"            # allowed, within this version
//! tokio = { version = "1", use = "mandatory" }   # must be used
//! openssl = { use = "refused" }                  # never, at any depth
//! [checkers.deploy]       # a command that judges tied files that are no Rust
//! command = ["python3", "checks/deploy.py", "{file}", "{place}", "{item}"]
//! files = ["*.yaml", "*.yml"]   # which tied files, as .gitignore lines
//! ```
//!
//! Nothing given is left unread: a section, a key or a value Mitra does
//! not take is P015, where it is. A count is a whole number; a weight is
//! written with its point (`2.0`): no number becomes another.

use mitra_lang::catalogue::P015;
use mitra_lang::parse::{ParseError, Pos};
use std::ops::Range;
use toml::de::{DeTable, DeValue};
use toml::Spanned;

/// Every layer's settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub parse: mitra_lang::parse::Settings,
    pub agree: mitra_lang::agree::Settings,
    pub explain: mitra_lang::explain::Settings,
    pub numbers: mitra_lang::numbers::Settings,
    pub blame: mitra_lang::blame::Settings,
    pub test: Test,
    /// `mitra mc` and `mitra search` (dry run).
    pub search: mitra_lang::search::Settings,
    /// `[model]`: what the model's arithmetic does (dry run).
    pub arithmetic: mitra_lang::simulation::Arithmetic,
    /// `[generate]`: the crate `mitra generate --out` writes.
    pub generate: Generate,
    /// `[project]`: what of the root's files is not read.
    pub project: Project,
    /// `[dependencies]`: the crates generated code may use. One not
    /// listed is refused.
    pub dependencies: Vec<Dependency>,
    /// `[checkers.<name>]`: the commands that judge files that are no
    /// Rust, each tied file its `files` match (gap 35).
    pub checkers: Vec<Checker>,
}

/// A command that reads a file Mitra does not, tied to an item by the
/// store, and prints what it saw in rows (gap 35, 2026-12-19). `{file}`,
/// `{place}` and `{item}` in its words are the tie's file, the names
/// inside it, and the model's item.
#[derive(Clone, Debug, PartialEq)]
pub struct Checker {
    pub name: String,
    pub command: Vec<String>,
    /// The tied files it judges, as `.gitignore` lines.
    pub files: Vec<String>,
}

/// A crate of `[dependencies]` (the user's, 2026-12-19): allowed (the
/// default), mandatory (the code written must use it), or refused (not
/// in the build, at any depth). Allowed and mandatory name a version.
#[derive(Clone, Debug, PartialEq)]
pub struct Dependency {
    pub name: String,
    pub version: Option<String>,
    pub usage: Usage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    Allowed,
    Mandatory,
    Refused,
}

impl Usage {
    pub fn word(self) -> &'static str {
        match self {
            Usage::Allowed => "allowed",
            Usage::Mandatory => "mandatory",
            Usage::Refused => "refused",
        }
    }
}

/// The `.mitra` files under the root that are not read, each as a line
/// of `.gitignore` is: a name anywhere (`experiments`), or a path from
/// the root (`/old`, `copies/*.mitra`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    pub exclude: Vec<String>,
}

/// The crate `mitra generate --out` writes: its name (the project's
/// folder when none is given), and the kind of library its shared parts
/// are, as Cargo's `crate-type` names it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Generate {
    pub name: Option<String>,
    pub library: Library,
}

/// A Rust library (`rlib`, the default), a static one for other
/// languages to link (`staticlib`), or a dynamic one (`cdylib`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Library {
    #[default]
    Rust,
    Static,
    Dynamic,
}

impl Library {
    /// Cargo's word for it.
    pub fn crate_type(self) -> &'static str {
        match self {
            Library::Rust => "rlib",
            Library::Static => "staticlib",
            Library::Dynamic => "cdylib",
        }
    }
}

/// What `mitra explain` and `mitra blame` run at the root when no
/// report is given: the program, then its arguments. `--show-output` is
/// what prints the rows of the tests that pass.
#[derive(Clone, Debug, PartialEq)]
pub struct Test {
    pub command: Vec<String>,
}

impl Default for Test {
    fn default() -> Test {
        let command = ["cargo", "test", "--no-fail-fast", "--", "--show-output"];
        Test {
            command: command.iter().map(|a| a.to_string()).collect(),
        }
    }
}

/// The sections, and their keys.
const SECTIONS: &[(&str, &[&str])] = &[
    ("model", &["overflow", "division"]),
    ("parse", &["depth"]),
    ("agree", &["points", "splits", "length", "height"]),
    ("budget", &["steps", "depth"]),
    ("explain", &["rounds", "cases", "rests", "runs", "asks", "e2e", "strength"]),
    (
        "numbers",
        &["base_rate", "prior_weight", "checker", "link", "voices"],
    ),
    ("blame", &["diagnoses", "tries"]),
    ("symbolic", &["runs", "length", "shown", "depth", "spread", "reach", "order", "values"]),
    ("test", &["command"]),
    ("generate", &["name", "library"]),
    ("project", &["exclude"]),
    ("text", &["unicode"]),
    // Its keys are the crates' names.
    ("dependencies", &[]),
    // Its keys are the checkers' names.
    ("checkers", &[]),
];

type Result<T> = std::result::Result<T, ParseError>;

/// The settings `text`, a `mitra.toml`, gives.
pub fn read(text: &str) -> Result<Settings> {
    let at = |span: Range<usize>| pos(text, span.start);
    let fail = |span: Range<usize>, message: String| ParseError {
        code: P015,
        at: at(span),
        message,
    };
    let table = DeTable::parse(text).map_err(|e| {
        let message = e.message().trim_end().to_string();
        fail(e.span().unwrap_or(0..0), format!("not TOML: {message}"))
    })?;
    let mut s = Settings::default();
    let mut depth = None;
    for (name, section) in table.get_ref() {
        let keys = SECTIONS.iter().find(|(n, _)| *n == name.get_ref().as_ref());
        let Some((section_name, keys)) = keys else {
            let names: Vec<&str> = SECTIONS.iter().map(|(n, _)| *n).collect();
            return Err(fail(
                name.span(),
                format!(
                    "no section `{}`: mitra.toml has {}",
                    name.get_ref(),
                    list(&names)
                ),
            ));
        };
        let DeValue::Table(entries) = section.get_ref() else {
            return Err(fail(
                name.span(),
                format!("`{section_name}` is a section: `[{section_name}]`"),
            ));
        };
        if *section_name == "checkers" {
            for (key, value) in entries {
                s.checkers.push(checker(key, value, &fail)?);
            }
            continue;
        }
        if *section_name == "dependencies" {
            for (key, value) in entries {
                s.dependencies.push(dependency(key, value, &fail)?);
            }
            continue;
        }
        for (key, value) in entries {
            let key_name = key.get_ref().as_ref();
            if !keys.contains(&key_name) {
                return Err(fail(
                    key.span(),
                    format!(
                        "no setting `{key_name}` in `[{section_name}]`: it has {}",
                        list(keys)
                    ),
                ));
            }
            let at = format!("{section_name}.{key_name}");
            let count = |least: usize| whole(value, least, &at, &fail);
            match (*section_name, key_name) {
                ("parse", _) => depth = Some(count(0)?),
                ("model", "overflow") => {
                    use mitra_lang::simulation::Overflow;
                    let ways = [("fail", Overflow::Fail), ("wrap", Overflow::Wrap), ("clamp", Overflow::Clamp)];
                    s.arithmetic.overflow = one_of(value, &at, &ways, &fail)?
                }
                ("model", _) => {
                    use mitra_lang::simulation::Division;
                    let ways = [("toward_zero", Division::TowardZero), ("floor", Division::Floor)];
                    s.arithmetic.division = one_of(value, &at, &ways, &fail)?
                }
                ("agree", "points") => s.agree.points = count(1)?,
                ("agree", "splits") => s.agree.splits = count(0)?,
                ("agree", "length") => s.agree.length = count(0)?,
                ("agree", "height") => s.agree.height = count(0)?,
                ("symbolic", "runs") => s.search.symbolic.runs = count(1)?,
                ("symbolic", "length") => s.search.symbolic.samples.length = count(0)?,
                ("symbolic", "shown") => s.search.shown = count(1)?,
                ("symbolic", "depth") => s.search.steps = count(1)?,
                ("symbolic", "spread") => s.search.symbolic.spread = count(0)?,
                ("symbolic", "reach") => s.search.reach = count(2)?,
                ("symbolic", "order") => {
                    use mitra_lang::symbolic::Order;
                    let ways = [("depth", Order::Depth), ("breadth", Order::Breadth)];
                    s.search.symbolic.order = one_of(value, &at, &ways, &fail)?
                }
                ("symbolic", "values") => {
                    use mitra_lang::symbolic::Values;
                    let ways = [("near", Values::Near), ("samples", Values::Samples)];
                    s.search.symbolic.values = one_of(value, &at, &ways, &fail)?
                }
                ("budget", "steps") => s.agree.budget.steps = count(0)?,
                ("budget", _) => s.agree.budget.depth = count(0)?,
                ("explain", "rounds") => s.explain.rounds = count(0)?,
                ("explain", "cases") => s.explain.cases = count(0)?,
                ("explain", "rests") => s.explain.rests = count(0)?,
                ("explain", "asks") => s.explain.asks = count(0)?,
                ("explain", "e2e") => {
                    let ways = [("advice", false), ("blocking", true)];
                    s.explain.e2e_blocking = one_of(value, &at, &ways, &fail)?
                }
                ("explain", "strength") => {
                    let ways = [("advice", false), ("blocking", true)];
                    s.explain.strength_blocking = one_of(value, &at, &ways, &fail)?
                }
                ("explain", "runs") => {
                    s.explain.runs = match value.get_ref() {
                        DeValue::Boolean(b) => *b,
                        _ => {
                            return Err(fail(
                                value.span(),
                                format!("`{at}` is `true` or `false`, not `{}`", shown(value)),
                            ))
                        }
                    }
                }
                ("numbers", "base_rate") => s.numbers.base_rate = weight(value, &at, true, &fail)?,
                ("numbers", "prior_weight") => {
                    s.numbers.prior_weight = weight(value, &at, false, &fail)?
                }
                ("numbers", "checker") => s.numbers.checker = weight(value, &at, false, &fail)?,
                ("numbers", "link") => s.numbers.link = weight(value, &at, false, &fail)?,
                ("numbers", _) => {
                    let DeValue::Table(voices) = value.get_ref() else {
                        return Err(fail(
                            value.span(),
                            "`numbers.voices` is a section: `[numbers.voices]`, a voice and \
                             its weight on each line, `\"human:ana\" = 2.0`"
                                .to_string(),
                        ));
                    };
                    for (voice, v) in voices {
                        let at = format!("numbers.voices.\"{}\"", voice.get_ref());
                        let w = weight(v, &at, false, &fail)?;
                        s.numbers.voices.insert(voice.get_ref().to_string(), w);
                    }
                }
                ("test", _) => {
                    let words = match value.get_ref() {
                        DeValue::Array(words) => words
                            .iter()
                            .map(|w| match w.get_ref() {
                                DeValue::String(w) => Some(w.to_string()),
                                _ => None,
                            })
                            .collect::<Option<Vec<String>>>()
                            .filter(|w| !w.is_empty()),
                        _ => None,
                    };
                    s.test.command = words.ok_or_else(|| {
                        fail(
                            value.span(),
                            format!(
                                "`test.command` is the program and its arguments, texts in a list: `[\"cargo\", \"test\"]`, not `{}`",
                                shown(value)
                            ),
                        )
                    })?;
                }
                ("project", _) => {
                    let lines = match value.get_ref() {
                        DeValue::Array(lines) => lines
                            .iter()
                            .map(|l| match l.get_ref() {
                                DeValue::String(l) if !l.trim().is_empty() => Some(l.to_string()),
                                _ => None,
                            })
                            .collect::<Option<Vec<String>>>(),
                        _ => None,
                    };
                    s.project.exclude = lines.ok_or_else(|| {
                        fail(
                            value.span(),
                            format!(
                                "`project.exclude` is a list of texts, each a line as `.gitignore` writes it: `[\"experiments\", \"/old/*.mitra\"]`, not `{}`",
                                shown(value)
                            ),
                        )
                    })?;
                }
                // The Unicode version the model's texts are read by: the
                // grapheme decoder's, `s.decoded()`. Another is refused, as
                // Mitra reads letters by one version only.
                ("text", _) => {
                    let (a, b, c) = mitra_lang::simulation::UNICODE;
                    let ours = format!("{a}.{b}.{c}");
                    let given = match value.get_ref() {
                        DeValue::String(v) => Some(v.to_string()),
                        _ => None,
                    };
                    let same = given.as_deref().is_some_and(|v| ours == v || ours.strip_suffix(".0") == Some(v));
                    if !same {
                        return Err(fail(
                            value.span(),
                            format!(
                                "`text.unicode` names the Unicode version letters are read by, and Mitra's grapheme decoder follows {ours}: write `\"{ours}\"`, not `{}`",
                                shown(value)
                            ),
                        ));
                    }
                }
                ("generate", "library") => {
                    let ways = [("rlib", Library::Rust), ("staticlib", Library::Static), ("cdylib", Library::Dynamic)];
                    s.generate.library = one_of(value, &at, &ways, &fail)?
                }
                ("generate", _) => {
                    let name = match value.get_ref() {
                        DeValue::String(w) => Some(w.to_string()),
                        _ => None,
                    };
                    let fits = |n: &String| {
                        n.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                    };
                    s.generate.name = Some(name.filter(fits).ok_or_else(|| {
                        fail(
                            value.span(),
                            format!(
                                "`generate.name` is a crate's name, a text of letters, digits, `-` and `_` that starts with a letter: `\"wc\"`, not `{}`",
                                shown(value)
                            ),
                        )
                    })?);
                }
                ("blame", "diagnoses") => s.blame.diagnoses = count(0)?,
                _ => s.blame.tries = count(0)?,
            }
        }
    }
    s.explain.budget = s.agree.budget;
    s.agree.symbolic = s.search.clone();
    s.agree.symbolic.budget = s.agree.budget;
    s.explain.agree = s.agree.clone();
    s.explain.points = s.agree.points;
    s.parse.depth = depth.unwrap_or(2 * s.agree.budget.depth);
    Ok(s)
}

/// One checker of `[checkers]`: `[checkers.deploy]`, its `command` and
/// `files`, each a list of texts.
fn checker(
    key: &Spanned<std::borrow::Cow<'_, str>>,
    value: &Spanned<DeValue<'_>>,
    fail: &impl Fn(Range<usize>, String) -> ParseError,
) -> Result<Checker> {
    let name = key.get_ref().to_string();
    let shape = format!(
        "`[checkers.{name}]` has `command`, the program and its arguments, and `files`, the tied files it judges as `.gitignore` lines: `command = [\"python3\", \"check.py\", \"{{file}}\"]`, `files = [\"*.yaml\"]`"
    );
    let DeValue::Table(entries) = value.get_ref() else {
        return Err(fail(value.span(), shape));
    };
    let texts = |v: &Spanned<DeValue<'_>>| match v.get_ref() {
        DeValue::Array(words) => words
            .iter()
            .map(|w| match w.get_ref() {
                DeValue::String(w) if !w.trim().is_empty() => Some(w.to_string()),
                _ => None,
            })
            .collect::<Option<Vec<String>>>()
            .filter(|w| !w.is_empty()),
        _ => None,
    };
    let (mut command, mut files) = (None, None);
    for (k, v) in entries {
        match k.get_ref().as_ref() {
            "command" => command = Some(texts(v).ok_or_else(|| fail(v.span(), shape.clone()))?),
            "files" => files = Some(texts(v).ok_or_else(|| fail(v.span(), shape.clone()))?),
            other => {
                return Err(fail(
                    k.span(),
                    format!("no setting `{other}` in `[checkers.{name}]`: it has `command` and `files`"),
                ))
            }
        }
    }
    match (command, files) {
        (Some(command), Some(files)) => Ok(Checker { name, command, files }),
        _ => Err(fail(key.span(), shape)),
    }
}

/// One crate of `[dependencies]`: `name = "0.7"`, or `name = { version
/// = "0.7", use = "mandatory" }`.
fn dependency(
    key: &Spanned<std::borrow::Cow<'_, str>>,
    value: &Spanned<DeValue>,
    fail: &dyn Fn(Range<usize>, String) -> ParseError,
) -> Result<Dependency> {
    let name = key.get_ref().to_string();
    let mut d = Dependency { name: name.clone(), version: None, usage: Usage::Allowed };
    match value.get_ref() {
        DeValue::String(v) => d.version = Some(v.to_string()),
        DeValue::Table(t) => {
            for (k, v) in t {
                match (k.get_ref().as_ref(), v.get_ref()) {
                    ("version", DeValue::String(w)) => d.version = Some(w.to_string()),
                    ("use", DeValue::String(w)) => {
                        d.usage = match w.as_ref() {
                            "allowed" => Usage::Allowed,
                            "mandatory" => Usage::Mandatory,
                            "refused" => Usage::Refused,
                            _ => {
                                return Err(fail(
                                    v.span(),
                                    format!("`use` of `{name}` is \"allowed\" (the default), \"mandatory\" or \"refused\", not `{}`", shown(v)),
                                ))
                            }
                        }
                    }
                    (k2 @ ("version" | "use"), _) => {
                        return Err(fail(v.span(), format!("`{k2}` of `{name}` is a text, not `{}`", shown(v))))
                    }
                    (other, _) => {
                        return Err(fail(
                            k.span(),
                            format!("no key `{other}` for a dependency: it has `version` and `use` (features and the rest are the crate's Cargo.toml, a task of `mitra generate`)"),
                        ))
                    }
                }
            }
        }
        _ => {
            return Err(fail(
                value.span(),
                format!("`{name}` is a version, `{name} = \"1\"`, or a table, `{name} = {{ version = \"1\", use = \"mandatory\" }}`, not `{}`", shown(value)),
            ))
        }
    }
    if d.version.is_none() && d.usage != Usage::Refused {
        return Err(fail(key.span(), format!("`{name}` is {}, and names no version: `{name} = {{ version = \"1\", use = \"{}\" }}`", d.usage.word(), d.usage.word())));
    }
    Ok(d)
}

/// `a`, `b` and `c`.
fn list(names: &[&str]) -> String {
    let names: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    match names.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// One of these words, written as a text: `"wrap"`.
fn one_of<T: Copy>(
    value: &Spanned<DeValue>,
    at: &str,
    ways: &[(&str, T)],
    fail: &impl Fn(Range<usize>, String) -> ParseError,
) -> Result<T> {
    let word = match value.get_ref() {
        DeValue::String(w) => ways.iter().find(|(n, _)| *n == w.as_ref()),
        _ => None,
    };
    match word {
        Some((_, way)) => Ok(*way),
        None => {
            let names: Vec<String> = ways.iter().map(|(n, _)| format!("\"{n}\"")).collect();
            let names: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
            Err(fail(
                value.span(),
                format!("`{at}` takes {}, not `{}`", list(&names).replace(" and ", " or "), shown(value)),
            ))
        }
    }
}

/// A count: a whole number, at least `least`.
fn whole(
    value: &Spanned<DeValue>,
    least: usize,
    at: &str,
    fail: &impl Fn(Range<usize>, String) -> ParseError,
) -> Result<usize> {
    let n = match value.get_ref() {
        DeValue::Integer(i) => {
            let digits = i.as_str().replace('_', "");
            let digits = digits.trim_start_matches('+');
            let digits = digits
                .strip_prefix("0x")
                .or_else(|| digits.strip_prefix("0o"))
                .or_else(|| digits.strip_prefix("0b"))
                .unwrap_or(digits);
            usize::from_str_radix(digits, i.radix()).ok()
        }
        _ => None,
    };
    match n {
        Some(n) if n >= least => Ok(n),
        _ => Err(fail(
            value.span(),
            format!(
                "`{at}` takes a whole number of {least} or more, not `{}`",
                shown(value)
            ),
        )),
    }
}

/// A weight: a number written with its point, above 0 (`unit`: at
/// most 1, and 0 allowed).
fn weight(
    value: &Spanned<DeValue>,
    at: &str,
    unit: bool,
    fail: &impl Fn(Range<usize>, String) -> ParseError,
) -> Result<f64> {
    let w = match value.get_ref() {
        DeValue::Float(f) => f.as_str().replace('_', "").parse::<f64>().ok(),
        _ => None,
    };
    let fits = |w: f64| match unit {
        true => (0.0..=1.0).contains(&w),
        false => w.is_finite() && w > 0.0,
    };
    let takes = match unit {
        true => "a number from 0.0 to 1.0",
        false => "a number above 0, with its point (`2.0`)",
    };
    match w {
        Some(w) if fits(w) => Ok(w),
        _ => Err(fail(
            value.span(),
            format!("`{at}` takes {takes}, not `{}`", shown(value)),
        )),
    }
}

/// A value as written.
fn shown(value: &Spanned<DeValue>) -> String {
    match value.get_ref() {
        DeValue::Integer(i) => i.as_str().to_string(),
        DeValue::Float(f) => f.as_str().to_string(),
        DeValue::String(s) => format!("\"{s}\""),
        DeValue::Boolean(b) => b.to_string(),
        other => format!("a {}", other.type_str()),
    }
}

/// The line and column of byte `offset` of `text`, from 1, in characters.
fn pos(text: &str, offset: usize) -> Pos {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    Pos { line, column }
}
