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
//! inlined = 10000
//! [budget]                # agree's and explain's
//! steps = 100000
//! depth = 1000
//! [explain]
//! rounds = 64
//! cases = 1024
//! rests = 1024
//! stores = ["evidence.mitra"]   # read when no `--store` is given
//! [numbers]
//! base_rate = 0.5
//! prior_weight = 2.0      # how many tests uncertainty weighs as
//! firm = 0.7              # above it, a number is firm
//! strong = 0.85           # above it, strong
//! [numbers.weights]       # what a piece of evidence weighs, by its kind
//! test = 1.0
//! review = 1.0
//! eval = 2.0
//! proof = 10.0
//! compiler = 10.0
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
//! [project]
//! exclude = ["experiments", "/old/*.mitra"]   # .mitra files not read, as .gitignore lines
//! language = "rust"       # the language the system is in, and generate writes
//! [toolchain.rust]        # the commands of that language; each key optional
//! build = ["cargo", "build", "--lib"]          # generate: compile
//! test = ["cargo", "test", "--lib", "--no-fail-fast", "{filter}"]   # generate: its tests
//! checks = [["cargo", "clippy", "--lib", "--tests", "--", "-D", "warnings"], ["cargo", "fmt", "--check"]]
//! format = ["rustfmt", "--edition", "2021"]    # formats the code Mitra writes (stdin to stdout)
//! system = ["cargo", "test", "--no-fail-fast", "--", "--show-output"]   # explain and blame, with no --report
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
    /// `[explain] stores`: the stores read when the command names none,
    /// each from the root (gap 40).
    pub stores: Vec<String>,
    pub numbers: mitra_lang::numbers::Settings,
    pub blame: mitra_lang::blame::Settings,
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
    /// `[toolchain.<language>]`: each language's commands, the project's
    /// language's among them (the user's, 2026-12-22).
    pub toolchains: Vec<Toolchain>,
}

impl Settings {
    /// The commands of the project's language: its `[toolchain.<lang>]`
    /// over the defaults.
    pub fn toolchain(&self) -> Toolchain {
        self.toolchains.iter().find(|t| t.language == self.project.language).cloned().unwrap_or_else(|| Toolchain::of(&self.project.language))
    }
}

/// The commands of a language (the user's, 2026-12-22): how `mitra
/// generate` compiles, tests, checks and formats the code it writes, and
/// how explain and blame run the system's tests. Each a program and its
/// arguments; compilation settings (`--release`, `--profile`,
/// `--features`) are written in them.
#[derive(Clone, Debug, PartialEq)]
pub struct Toolchain {
    pub language: String,
    pub build: Vec<String>,
    /// `{filter}` is where Mitra puts which tests to run.
    pub test: Vec<String>,
    /// Run after each build that passes; one that fails is said.
    pub checks: Vec<Vec<String>>,
    /// Reads code on its input, writes it formatted on its output.
    pub format: Vec<String>,
    pub system: Vec<String>,
    /// Proves the crate written (`[generate] prove`): Verus, whose report
    /// Mitra reads as JSON.
    pub prove: Vec<String>,
    /// The stack, in bytes, of each thread the tests of the code written
    /// run on (`RUST_MIN_STACK`); 0 leaves the language's own (gap 60).
    pub stack: u64,
}

impl Toolchain {
    /// Rust's defaults; another language has none.
    pub fn of(language: &str) -> Toolchain {
        let words = |w: &[&str]| w.iter().map(|w| w.to_string()).collect::<Vec<String>>();
        match language {
            "rust" => Toolchain {
                language: language.to_string(),
                build: words(&["cargo", "build", "--lib"]),
                test: words(&["cargo", "test", "--lib", "--no-fail-fast", "{filter}"]),
                checks: vec![words(&["cargo", "clippy", "--lib", "--tests", "--", "-D", "warnings"]), words(&["cargo", "fmt", "--check"])],
                format: words(&["rustfmt", "--edition", "2021"]),
                system: words(&["cargo", "test", "--no-fail-fast", "--", "--show-output"]),
                prove: words(&["cargo", "verus", "focus", "--", "--output-json", "--time-expanded"]),
                // Rust's 2 MiB is too little for a body test of a deep
                // record (ouivibe's 60): 256 MiB, as it ran with.
                stack: 256 * 1024 * 1024,
            },
            _ => Toolchain { language: language.to_string(), build: vec![], test: vec![], checks: vec![], format: vec![], system: vec![], prove: vec![], stack: 0 },
        }
    }

    /// The profile a command builds with: `release`, `--profile NAME`'s
    /// name, else `dev`.
    pub fn profile(command: &[String]) -> String {
        if command.iter().any(|w| w == "--release" || w == "-r") {
            return "release".to_string();
        }
        command.iter().position(|w| w == "--profile").and_then(|k| command.get(k + 1)).cloned().unwrap_or_else(|| "dev".to_string())
    }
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
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub exclude: Vec<String>,
    /// The language the system is in, and `mitra generate` writes:
    /// `rust`, the only one Mitra writes today.
    pub language: String,
}

impl Default for Project {
    fn default() -> Project {
        Project { exclude: vec![], language: "rust".to_string() }
    }
}

/// The crate `mitra generate --out` writes: its name (the project's
/// folder when none is given), and the kind of library its shared parts
/// are, as Cargo's `crate-type` names it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Generate {
    pub name: Option<String>,
    pub library: Library,
    /// `derives`: what every record and enum written derives besides
    /// Mitra's own (`serde::Serialize`), each a derive macro's path; one
    /// of another crate needs that crate in `[dependencies]` (gap 56).
    pub derives: Vec<String>,
    /// `observe`: whether the crate written has a feature `observe`, which
    /// gives every type written `mitra::Observe`, for the tests of the
    /// crates built on it to print rows (gap 66).
    pub observe: bool,
    /// `prove`: whether the claims Verus can read are written on the Rust
    /// compiled, and proved (`[toolchain.rust] prove`). Off by default.
    pub prove: bool,
    /// `[generate.crates.<key>]`: crates written beside the default one,
    /// each from its own model (gap 46).
    pub crates: Vec<Crate>,
    /// `[generate.attributes]`: Rust attributes on one type written
    /// (`"Pairing"`) or one field (`"Pairing::token_hash"`), each without
    /// its `#[…]`: `serde(skip_serializing)`, `derive(Default)` (gap 63).
    pub attributes: Vec<(String, Vec<String>)>,
    /// The crate of `[generate.crates]` this run writes (`--crate`), none
    /// for the default one: set by the command, not read here.
    pub key: Option<String>,
}

/// One crate of `[generate.crates]`: its model and folder, from the root,
/// its name (its key when none is given) and its library's kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Crate {
    pub key: String,
    pub model: String,
    pub out: String,
    pub name: Option<String>,
    pub library: Library,
    /// `prove`, for this crate alone: what `[generate]` says is not
    /// taken, as each crate chooses.
    pub prove: bool,
}

impl Generate {
    /// The work folder of the crate this run writes, from the root.
    pub fn work(&self) -> String {
        match &self.key {
            Some(k) => format!(".mitra/generate-{k}"),
            None => ".mitra/generate".to_string(),
        }
    }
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

/// The sections, and their keys.
const SECTIONS: &[(&str, &[&str])] = &[
    ("model", &["overflow", "division"]),
    ("parse", &["depth"]),
    ("agree", &["points", "splits", "length", "height", "inlined"]),
    ("budget", &["steps", "depth"]),
    ("explain", &["rounds", "cases", "rests", "runs", "asks", "e2e", "strength", "stores"]),
    (
        "numbers",
        &["base_rate", "prior_weight", "weights", "voices", "firm", "strong"],
    ),
    ("blame", &["diagnoses", "tries"]),
    ("symbolic", &["runs", "length", "shown", "depth", "spread", "reach", "order", "values"]),
    ("generate", &["name", "library", "derives", "observe", "prove", "crates", "attributes"]),
    ("project", &["exclude", "language"]),
    ("text", &["unicode"]),
    // Its keys are the crates' names.
    ("dependencies", &[]),
    // Its keys are the checkers' names.
    ("checkers", &[]),
    // Its keys are languages.
    ("toolchain", &[]),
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
        if *section_name == "toolchain" {
            for (key, value) in entries {
                s.toolchains.push(toolchain(key, value, &fail)?);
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
                ("agree", "inlined") => s.agree.inlined = count(1)?,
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
                ("explain", "stores") => {
                    s.stores = texts(value).ok_or_else(|| {
                        fail(value.span(), format!("`explain.stores` is a list of store files, each from the project's root: `[\"evidence.mitra\"]`, not `{}`", shown(value)))
                    })?;
                }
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
                ("numbers", "firm") => s.numbers.firm = weight(value, &at, true, &fail)?,
                ("numbers", "strong") => s.numbers.strong = weight(value, &at, true, &fail)?,
                ("numbers", "weights") => {
                    let DeValue::Table(kinds) = value.get_ref() else {
                        return Err(fail(
                            value.span(),
                            "`numbers.weights` is a section: `[numbers.weights]`, a kind of evidence and its weight on each line, `test = 1.0`".to_string(),
                        ));
                    };
                    for (kind, v) in kinds {
                        let at = format!("numbers.weights.{}", kind.get_ref());
                        let w = weight(v, &at, false, &fail)?;
                        let weights = &mut s.numbers.weights;
                        match kind.get_ref().as_ref() {
                            "test" => weights.test = w,
                            "review" => weights.review = w,
                            "eval" => weights.eval = w,
                            "proof" => weights.proof = w,
                            "compiler" => weights.compiler = w,
                            _ => return Err(fail(v.span(), format!("`{at}` is no kind of evidence: `test`, `review`, `eval`, `proof` or `compiler`"))),
                        }
                    }
                }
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
                        // Mitra's own word for what no one looked at.
                        if voice.get_ref().starts_with("assumed:") {
                            return Err(fail(v.span(), format!("`{at}` is what no one reviewed: it weighs nothing, and takes no weight; a review does")));
                        }
                        let w = weight(v, &at, false, &fail)?;
                        s.numbers.voices.insert(voice.get_ref().to_string(), w);
                    }
                }
                ("project", "language") => {
                    let given = match value.get_ref() {
                        DeValue::String(v) => Some(v.to_string()),
                        _ => None,
                    };
                    s.project.language = given.filter(|l| l == "rust").ok_or_else(|| {
                        fail(
                            value.span(),
                            format!("`project.language` is the language the system is in, and Mitra writes only `\"rust\"` today, not `{}`", shown(value)),
                        )
                    })?;
                }
                ("project", _) => {
                    s.project.exclude = texts(value).ok_or_else(|| {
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
                ("generate", "attributes") => {
                    let shape = "`[generate.attributes]` gives a type or a field written (`\"Pairing\"`, `\"Pairing::token_hash\"`) its Rust attributes, each without `#[…]`: `\"Pairing::token_hash\" = [\"serde(skip_serializing)\"]`".to_string();
                    let DeValue::Table(all) = value.get_ref() else { return Err(fail(value.span(), shape)) };
                    for (key, list) in all {
                        let attrs = match list.get_ref() {
                            DeValue::Array(items) => items
                                .iter()
                                .map(|a| match a.get_ref() {
                                    DeValue::String(a) if !a.trim().is_empty() && !a.trim_start().starts_with('#') => Some(a.trim().to_string()),
                                    _ => None,
                                })
                                .collect::<Option<Vec<String>>>(),
                            _ => None,
                        };
                        let attrs = attrs.ok_or_else(|| fail(list.span(), shape.clone()))?;
                        s.generate.attributes.push((key.get_ref().to_string(), attrs));
                    }
                }
                ("generate", "crates") => {
                    let shape = "`[generate.crates.<key>]` has `model` and `out`, paths from the root, and may have `name`, `library` and `prove`: `model = \"model/core.mitra\"`, `out = \"gen/rules\"`".to_string();
                    let DeValue::Table(all) = value.get_ref() else { return Err(fail(value.span(), shape)) };
                    // As written: one crate is built on those before it.
                    let mut all: Vec<_> = all.iter().collect();
                    all.sort_by_key(|(key, _)| key.span().start);
                    for (key, table) in all {
                        let DeValue::Table(entries) = table.get_ref() else { return Err(fail(table.span(), shape)) };
                        let mut c = Crate { key: key.get_ref().to_string(), model: String::new(), out: String::new(), name: None, library: Library::Rust, prove: false };
                        for (k, v) in entries {
                            let text = || match v.get_ref() {
                                DeValue::String(t) if !t.trim().is_empty() => Ok(t.to_string()),
                                _ => Err(fail(v.span(), shape.clone())),
                            };
                            match k.get_ref().as_ref() {
                                "model" => c.model = text()?,
                                "out" => c.out = text()?,
                                "name" => c.name = Some(text()?),
                                "library" => {
                                    let ways = [("rlib", Library::Rust), ("staticlib", Library::Static), ("cdylib", Library::Dynamic)];
                                    c.library = one_of(v, &format!("generate.crates.{}.library", c.key), &ways, &fail)?
                                }
                                "prove" => match v.get_ref() {
                                    DeValue::Boolean(b) => c.prove = *b,
                                    _ => return Err(fail(v.span(), format!("`generate.crates.{}.prove` is `true` or `false`, not `{}`", c.key, shown(v)))),
                                },
                                _ => return Err(fail(k.span(), format!("no key `{}` in `[generate.crates.{}]`: {shape}", k.get_ref(), c.key))),
                            }
                        }
                        if c.model.is_empty() || c.out.is_empty() {
                            return Err(fail(table.span(), format!("`[generate.crates.{}]` names no `model` or no `out`: {shape}", c.key)));
                        }
                        s.generate.crates.push(c);
                    }
                }
                ("generate", "derives") => {
                    let path = |p: &str| !p.is_empty() && p.split("::").all(|s| s.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
                    let paths = match value.get_ref() {
                        DeValue::Array(all) => all
                            .iter()
                            .map(|d| match d.get_ref() {
                                DeValue::String(d) if path(d) => Some(d.to_string()),
                                _ => None,
                            })
                            .collect::<Option<Vec<String>>>(),
                        _ => None,
                    };
                    s.generate.derives = paths.ok_or_else(|| {
                        fail(
                            value.span(),
                            format!(
                                "`generate.derives` lists the derive macros every record and enum written takes, each its path: `[\"serde::Serialize\", \"Hash\"]`, not `{}`",
                                shown(value)
                            ),
                        )
                    })?;
                }
                ("generate", key @ ("observe" | "prove")) => {
                    let on = if key == "observe" { &mut s.generate.observe } else { &mut s.generate.prove };
                    *on = match value.get_ref() {
                        DeValue::Boolean(b) => *b,
                        _ => return Err(fail(value.span(), format!("`generate.{key}` is `true` or `false`, not `{}`", shown(value)))),
                    };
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
    s.explain.numbers = s.numbers.clone();
    s.parse.depth = depth.unwrap_or(2 * s.agree.budget.depth);
    Ok(s)
}

/// One language of `[toolchain]`: `[toolchain.rust]`, each key a
/// command (`checks` a list of them) over the language's defaults.
fn toolchain(
    key: &Spanned<std::borrow::Cow<'_, str>>,
    value: &Spanned<DeValue<'_>>,
    fail: &impl Fn(Range<usize>, String) -> ParseError,
) -> Result<Toolchain> {
    let language = key.get_ref().to_string();
    let mut t = Toolchain::of(&language);
    let shape = format!(
        "`[toolchain.{language}]` has `build`, `test`, `format`, `system` and `prove`, each a program and its arguments, `checks`, a list of them, and `stack`, bytes: `build = [\"cargo\", \"build\", \"--lib\", \"--release\"]`, `checks = [[\"cargo\", \"clippy\"]]`"
    );
    let DeValue::Table(entries) = value.get_ref() else {
        return Err(fail(value.span(), shape));
    };
    let words = |v: &Spanned<DeValue<'_>>| match v.get_ref() {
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
    for (k, v) in entries {
        let command = || words(v).ok_or_else(|| fail(v.span(), shape.clone()));
        match k.get_ref().as_ref() {
            "build" => t.build = command()?,
            "test" => {
                t.test = command()?;
                if !t.test.iter().any(|w| w == "{filter}") {
                    return Err(fail(
                        v.span(),
                        format!("`test` of `[toolchain.{language}]` has no `{{filter}}`: it is where Mitra puts the tests to run, `[\"cargo\", \"test\", \"--lib\", \"{{filter}}\"]`"),
                    ));
                }
            }
            "format" => t.format = command()?,
            "system" => t.system = command()?,
            "prove" => t.prove = command()?,
            "stack" => {
                t.stack = match v.get_ref() {
                    DeValue::Integer(n) => n.to_string().parse::<u64>().map_err(|_| fail(v.span(), format!("`stack` of `[toolchain.{language}]` is a number of bytes, 0 or more: `268435456`")))?,
                    _ => return Err(fail(v.span(), format!("`stack` of `[toolchain.{language}]` is a number of bytes, 0 or more: `268435456`"))),
                }
            }
            "checks" => {
                t.checks = match v.get_ref() {
                    DeValue::Array(all) => all.iter().map(|c| words(c).ok_or_else(|| fail(c.span(), shape.clone()))).collect::<Result<Vec<_>>>()?,
                    _ => return Err(fail(v.span(), shape)),
                }
            }
            other => {
                return Err(fail(
                    k.span(),
                    format!("no setting `{other}` in `[toolchain.{language}]`: it has `build`, `test`, `checks`, `format`, `system`, `prove` and `stack`"),
                ))
            }
        }
    }
    Ok(t)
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

/// A list of texts, none of them empty.
fn texts(value: &Spanned<DeValue>) -> Option<Vec<String>> {
    let DeValue::Array(items) = value.get_ref() else { return None };
    let one = |i: &Spanned<DeValue>| match i.get_ref() {
        DeValue::String(t) if !t.trim().is_empty() => Some(t.to_string()),
        _ => None,
    };
    items.iter().map(one).collect()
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
