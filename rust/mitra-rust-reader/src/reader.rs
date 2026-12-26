//! Mitra's reader of Rust and cargo (`docs/design/reader.md`): the
//! only crate that knows a language of code. It reads ties and tests
//! from Rust code, what `cargo test` printed, and runs the tests.
//!
//! - `read_rust(file, source, model)`: each `// mitra: implements a::b`
//!   above a `fn`, `struct` or `enum` is a tie of `a::b` at the file,
//!   then the modules and `impl` around the item, then its name:
//!   `src/lib.rs/div`, `src/geo.rs/Point/flip`. Each `// mitra: measures
//!   a::f (6, 2) -> 3` above a `#[test]` says what that test measures.
//! - `read_cargo_test(report)`: each `test name ... ok | FAILED |
//!   ignored` line, from every test binary (unit, `tests/`, examples,
//!   benches, doc tests); `rows`, each `mitra: row` a test printed;
//!   `stopped`, each test binary that gave no result; `unread`, each
//!   test Mitra could not read.
//!   `rows` reads the calls `mitra::assert_eq!` printed too, of the tied
//!   functions; `unexplained`, each failed test the model does not explain.
//! - `measurements(tests, runs, by)`: a test that passed saw its row
//!   (`seen`), one that failed saw something else (not `seen`).
//!
//! The text of a store and of rows is `mitra_lang::store`, re-exported
//! here; nothing given is dropped quietly.

use mitra_lang::catalogue::{R001, R002, R003, R004, R005, R007, R009, R010, R014, R015, R019, R020};
use mitra_lang::location::Location;
use mitra_lang::model::{Model, Path, Tie};
use mitra_lang::parse::ParseError;
use mitra_lang::simulation::Value;
pub use mitra_lang::store::*;
use std::collections::{BTreeMap, BTreeSet};

// ---------------------------------------------------------------- Rust code

/// A row a test measures: `function` took `takes` and gave `gives`.
#[derive(Clone, Debug, PartialEq)]
pub struct TestPoint {
    /// The test, from its file's root: `tests::div_by_two`.
    pub test: String,
    pub file: String,
    pub line: usize,
    pub function: Path,
    pub takes: Vec<Value>,
    pub gives: Value,
}

/// What one Rust file says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RustReading {
    pub ties: Vec<Tie>,
    pub points: Vec<TestPoint>,
    pub findings: Vec<ReaderFinding>,
    /// The place of every `fn`, `struct`, `enum`, `trait`, `type`, `mod`,
    /// `impl`, `const` and `static` of the file, so that a tie the store
    /// writes is found there.
    pub places: Vec<Location>,
    /// The items of the file a model may describe: each `fn`, `struct`,
    /// `enum`, `trait` and `type`, none of a test or under `#[cfg(test)]`.
    /// A `const` or a `static` is a value: a place, not counted.
    pub items: Vec<CodeItem>,
    /// The places tied that are compiled for tests only: a test, or what
    /// is under `#[cfg(test)]`. No other crate can call them.
    pub of_tests: Vec<Location>,
}

/// An item of code a model may describe, for `mitra ties`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeItem {
    pub at: Location,
    /// `fn`, `struct`, `enum`, `trait` or `type`.
    pub kind: String,
    /// Written `pub`, in any form: `pub(crate)` too.
    pub public: bool,
    pub line: usize,
}

/// A `mitra:` comment waiting for the item under it.
type Pending = Comment;

/// The ties and test points of one Rust file. `file` is its path, as
/// the tie's location starts: `src/lib.rs`. `model` says which
/// functions there are, and the records values are made of.
///
/// Braces are counted line by line to know the modules and `impl`
/// around an item, on what is left of the code once its strings,
/// characters and comments are blank (`code_only`).
pub fn read_rust(file: &str, source: &str, model: &Model) -> RustReading {
    let mut reading = RustReading::default();
    // The modules and `impl` around, each with the depth inside it.
    let mut around: Vec<(String, i64)> = vec![];
    // The depth inside a `#[cfg(test)]` module, while in one.
    let mut tests_from: Option<i64> = None;
    let mut cfg_test = false;
    let mut depth: i64 = 0;
    let mut pending: Vec<(Pending, usize)> = vec![];
    // A `mod` or `impl` whose block opens on a later line.
    let mut opening: Option<(String, bool)> = None;
    let mut test = false;
    let mut attribute = 0i64;
    let base: Vec<String> = file
        .split('/')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    let (code, trailing) = code_only(source);
    for (line, said) in trailing {
        if let Some(said) = mitra_comment(&said) {
            let message = format!("`// mitra: {said}` follows code on its line, so it is above nothing: write it on a line of its own, above the item");
            let code = if said.starts_with("measures") { R003 } else { R002 };
            reading.findings.push(finding(code, file, line, message));
        }
    }
    for (i, text) in code.lines().enumerate() {
        let line = i + 1;
        let trimmed = text.trim();
        if let Some(said) = mitra_comment(trimmed) {
            match read_comment(said, model) {
                Ok(p) => pending.push((p, line)),
                Err(message) => reading.findings.push(finding(R001, file, line, message)),
            }
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        // An attribute on lines of its own (`#[derive(\n    Clone,\n)]`,
        // as rustfmt writes a long one): the rest of it, till it closes.
        let mut trimmed = trimmed;
        if attribute > 0 {
            (attribute, trimmed) = after_attribute(trimmed, attribute);
        }
        // An item may follow its attributes on their line: `#[test] fn a() {`.
        while attribute == 0 && trimmed.starts_with("#[") {
            let (open, rest) = after_attribute(trimmed, 0);
            let said = &trimmed[..trimmed.len() - rest.len()];
            test |= said.starts_with("#[test]") || said.trim_end().ends_with("::test]") || said.contains("::test(");
            cfg_test |= said.starts_with("#[cfg(test)]");
            (attribute, trimmed) = (open, rest);
        }
        if trimmed.is_empty() {
            continue;
        }
        let mut item = item(trimmed);
        // A type a macro declares (`enumeration! { Level, … }`): what the
        // `implements` above it names, by its last name.
        if item.is_none() && is_macro_call(trimmed) {
            if let Some(Pending::Implements(path)) = pending.iter().map(|(p, _)| p).find(|p| matches!(p, Pending::Implements(_))) {
                if let Some(last) = path.names.last() {
                    item = Some((Item::Type, last.clone()));
                }
            }
        }
        let mut names: Vec<String> = around.iter().map(|(n, _)| n.clone()).collect();
        let tied_before = reading.ties.len();
        let of_tests = test || cfg_test || tests_from.is_some();
        if let Some(name) = item.as_ref().map(|(_, n)| n.clone()).or_else(|| value(trimmed)) {
            let mut path = base.clone();
            path.extend(names.iter().cloned());
            path.push(name);
            let kind = kind(trimmed);
            let counted = ["fn", "struct", "enum", "trait", "type"].contains(&kind);
            if !test && !cfg_test && tests_from.is_none() && counted {
                reading.items.push(CodeItem {
                    at: Location { path: path.clone() },
                    kind: kind.to_string(),
                    public: trimmed.starts_with("pub"),
                    line,
                });
            }
            reading.places.push(Location { path });
        }
        match &item {
            Some((Item::Fn, name)) => {
                names.push(name.clone());
                for (p, at) in pending.drain(..) {
                    match p {
                        Pending::Implements(path) => {
                            implements(&mut reading, model, file, at, path, &base, &names)
                        }
                        Pending::Measures(function, takes, gives) if test => {
                            reading.points.push(TestPoint {
                                test: names.join("::"),
                                file: file.to_string(),
                                line: at,
                                function,
                                takes,
                                gives,
                            })
                        }
                        Pending::Measures(..) => {
                            let message =
                                format!("`measures` is above `fn {name}`, which is no `#[test]`");
                            reading.findings.push(finding(R003, file, at, message));
                        }
                    }
                }
            }
            Some((Item::Type, name)) => {
                names.push(name.clone());
                for (p, at) in pending.drain(..) {
                    match p {
                        Pending::Implements(path) => {
                            implements(&mut reading, model, file, at, path, &base, &names)
                        }
                        Pending::Measures(..) => {
                            let message = format!("`measures` is above `{name}`, which is no test");
                            reading.findings.push(finding(R003, file, at, message));
                        }
                    }
                }
            }
            Some((Item::Scope, _)) | None => {
                for (p, at) in pending.drain(..) {
                    let (code, what) = match p {
                        Pending::Implements(_) => (R002, "`implements`"),
                        Pending::Measures(..) => (R003, "`measures`"),
                    };
                    let message =
                        format!("{what} is above no `fn`, `struct` or `enum`: `{trimmed}`");
                    reading.findings.push(finding(code, file, at, message));
                }
            }
        }
        if of_tests {
            let places: Vec<Location> = reading.ties[tied_before..].iter().map(|t| t.at.clone()).collect();
            reading.of_tests.extend(places);
        }
        test = false;
        let opens = text.matches('{').count() as i64;
        let closes = text.matches('}').count() as i64;
        if let Some((Item::Scope, name)) = item {
            opening = Some((name, cfg_test));
        }
        if opening.is_some() && (text.contains('{') || text.contains(';')) {
            let (name, for_tests) = opening.take().unwrap();
            if opens > closes {
                around.push((name, depth + 1));
                if for_tests && tests_from.is_none() {
                    tests_from = Some(depth + 1);
                }
            }
        }
        cfg_test = false;
        depth += opens - closes;
        if tests_from.is_some_and(|d| depth < d) {
            tests_from = None;
        }
        while around.last().is_some_and(|(_, d)| depth < *d) {
            around.pop();
        }
    }
    for (p, at) in pending {
        let what = match p {
            Pending::Implements(_) => (R002, "`implements`"),
            Pending::Measures(..) => (R003, "`measures`"),
        };
        reading.findings.push(finding(
            what.0,
            file,
            at,
            format!("{} is above nothing", what.1),
        ));
    }
    reading
}

/// Rust code with every character of a string, a character or a comment
/// blank, line for line, so that a brace or a `// mitra:` in one is not
/// read as code. A comment that starts its line stays: it may be Mitra's.
/// Each that follows code is given with its line.
fn code_only(source: &str) -> (String, Vec<(usize, String)>) {
    let mut trailing = vec![];
    // The line of `chars[counted]`.
    let (mut line, mut counted) = (1, 0);
    let chars: Vec<char> = source.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let mut out = String::with_capacity(source.len());
    let blank = |out: &mut String, from: usize, to: usize| {
        out.extend(chars[from..to.min(chars.len())].iter().map(|c| if *c == '\n' { '\n' } else { ' ' }));
    };
    let mut i = 0;
    while i < chars.len() {
        let mut end = i;
        match chars[i] {
            '/' if at(i + 1) == '/' => {
                while end < chars.len() && chars[end] != '\n' {
                    end += 1;
                }
                if out.chars().rev().take_while(|c| *c != '\n').all(char::is_whitespace) {
                    out.extend(&chars[i..end]);
                    i = end;
                    continue;
                }
                line += chars[counted..i].iter().filter(|c| **c == '\n').count();
                counted = i;
                trailing.push((line, chars[i..end].iter().collect()));
            }
            '/' if at(i + 1) == '*' => {
                // A comment holds others.
                let mut inside = 0;
                while end < chars.len() {
                    match (chars[end], at(end + 1)) {
                        ('/', '*') => (inside, end) = (inside + 1, end + 2),
                        ('*', '/') => (inside, end) = (inside - 1, end + 2),
                        _ => end += 1,
                    }
                    if inside == 0 {
                        break;
                    }
                }
            }
            '"' => {
                end += 1;
                while end < chars.len() && chars[end] != '"' {
                    end += if chars[end] == '\\' { 2 } else { 1 };
                }
                end += 1;
            }
            // `r"…"`, `br#"…"#`: closed by a quote and as many `#`; `r#type` is a name.
            'r' if raw_hashes(&chars, i).is_some() => {
                let hashes = raw_hashes(&chars, i).unwrap();
                end += hashes + 2;
                while end < chars.len() && !(chars[end] == '"' && (1..=hashes).all(|k| at(end + k) == '#')) {
                    end += 1;
                }
                end += hashes + 1;
            }
            // `'{'`, `'\u{7f}'`: a character; `'a` is a lifetime.
            '\'' if at(i + 1) == '\\' => {
                end += 3;
                while end < chars.len() && chars[end] != '\'' {
                    end += 1;
                }
                end += 1;
            }
            '\'' if at(i + 2) == '\'' => end += 3,
            _ => {
                out.push(chars[i]);
                i += 1;
                continue;
            }
        }
        blank(&mut out, i, end);
        i = end;
    }
    (out, trailing)
}

/// What a comment says to Mitra: `implements a::b` of
/// `// mitra: implements a::b`, a doc comment's `///` too.
fn mitra_comment(comment: &str) -> Option<&str> {
    let said = comment.strip_prefix("//")?.trim_start_matches('/').trim_start();
    said.strip_prefix("mitra:").map(str::trim)
}

/// How many `#` the raw string starting at the `r` at `i` has, if one does.
fn raw_hashes(chars: &[char], i: usize) -> Option<usize> {
    // The `r` of a name (`var`), not of `r"`, `br"` or `cr"`.
    let named = |c: char| c.is_alphanumeric() || c == '_';
    let before = match i {
        0 => None,
        _ if ['b', 'c'].contains(&chars[i - 1]) => i.checked_sub(2).map(|k| chars[k]),
        _ => Some(chars[i - 1]),
    };
    if before.is_some_and(named) {
        return None;
    }
    let hashes = chars[i + 1..].iter().take_while(|c| **c == '#').count();
    (chars.get(i + 1 + hashes) == Some(&'"')).then_some(hashes)
}

/// Whether a line calls a macro at item level: `name! {`, `name!(`,
/// `path::name! [`.
fn is_macro_call(line: &str) -> bool {
    let Some(bang) = line.find('!') else { return false };
    let head = &line[..bang];
    !head.is_empty()
        && head.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':')
        && line[bang + 1..].trim_start().starts_with(['{', '(', '['])
}

/// A tie of `item`, when the model has it: a part, record or function.
fn implements(
    reading: &mut RustReading,
    model: &Model,
    file: &str,
    line: usize,
    item: Path,
    base: &[String],
    names: &[String],
) {
    let contract = matches!(&item.names[..], [name] if model.contracts.iter().any(|c| c.name == *name));
    let known = contract || model.parts.iter().any(|p| match &item.names[..] {
        [part] => *part == p.name,
        [part, name] => {
            *part == p.name
                && (p.records.iter().any(|r| r.name == *name)
                    || p.functions.iter().any(|f| f.name == *name))
        }
        _ => false,
    });
    match known {
        true => reading.ties.push(tie(item, base, names)),
        false => {
            let message = format!("`{item}` is no part, record or function of the model");
            reading.findings.push(finding(R002, file, line, message));
        }
    }
}

fn tie(item: Path, base: &[String], names: &[String]) -> Tie {
    let mut path = base.to_vec();
    path.extend(names.iter().cloned());
    Tie {
        item,
        at: Location { path },
    }
}

enum Item {
    Fn,
    Type,
    /// A `mod` or an `impl`: what is in it is named from it.
    Scope,
}

/// The item a line declares, and its name: `pub fn div(` is `Fn`,
/// `div`; `impl Point {` and `impl Shape for Point {` are `Scope`,
/// `Point`.
fn item(line: &str) -> Option<(Item, String)> {
    let words: Vec<&str> = line
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .collect();
    let modifiers = [
        "pub", "crate", "super", "self", "in", "async", "const", "unsafe", "extern", "C",
    ];
    let mut rest = words.iter().skip_while(|w| modifiers.contains(w));
    let keyword = *rest.next()?;
    let name = rest.next().map(|s| s.to_string());
    match keyword {
        "fn" => Some((Item::Fn, name?)),
        "struct" | "enum" | "trait" | "type" => Some((Item::Type, name?)),
        "mod" => Some((Item::Scope, name?)),
        "impl" => {
            // `impl<T> Shape for Point<T>`: the type after `for`, else the first.
            let after_impl = line[line.find("impl")? + 4..].trim_start();
            let after_impl = match after_impl.starts_with('<') {
                true => after_generics(after_impl)?.trim_start(),
                false => after_impl,
            };
            // `impl<F> Shape for F where F: for<'a> Fn(&'a T)`: the first ` for `.
            let target = match after_impl.split_once(" for ") {
                Some((_, t)) if !t.starts_with('<') => t,
                _ => after_impl,
            };
            // `&mut geo::Point<T>` is `Point`.
            let target = target.trim_start().trim_start_matches('&').trim_start_matches("mut ");
            let path: String = target
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':')
                .collect();
            let name = path.rsplit("::").next().unwrap_or_default().trim_end_matches(':').to_string();
            (!name.is_empty()).then_some((Item::Scope, name))
        }
        _ => None,
    }
}

/// What follows the `<…>` a text starts with, the `<…>` in it and the
/// `>` of an arrow (`F: Fn(T) -> U`) passed over.
fn after_generics(text: &str) -> Option<&str> {
    let (mut inside, mut before) = (0, ' ');
    for (i, c) in text.char_indices() {
        match c {
            '<' => inside += 1,
            '>' if before != '-' => inside -= 1,
            _ => {}
        }
        if inside == 0 {
            return Some(&text[i + 1..]);
        }
        before = c;
    }
    None
}

/// What an item line declares: `fn`, `struct`, `enum`, `trait`, `type`,
/// `mod`, `impl`, `const` or `static`.
fn kind(line: &str) -> &'static str {
    let words: Vec<&str> = line
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .collect();
    let skip = ["pub", "crate", "super", "self", "in", "async", "unsafe", "extern", "C"];
    let mut rest = words.iter().filter(|w| !skip.contains(w));
    match rest.next() {
        Some(&"const") => match rest.next() {
            Some(&"fn") => "fn",
            _ => "const",
        },
        Some(&"fn") => "fn",
        Some(&"struct") => "struct",
        Some(&"enum") => "enum",
        Some(&"trait") => "trait",
        Some(&"type") => "type",
        Some(&"mod") => "mod",
        Some(&"impl") => "impl",
        Some(&"static") => "static",
        _ => "fn",
    }
}

/// The name of a `const` or `static`: a place a store's tie may name,
/// though no comment ties it.
fn value(line: &str) -> Option<String> {
    let words: Vec<&str> = line
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .collect();
    let mut rest = words
        .iter()
        .skip_while(|w| ["pub", "crate", "super", "self", "in"].contains(w));
    match (rest.next(), rest.next()) {
        (Some(&"const" | &"static"), Some(name)) if *name != "fn" && *name != "mut" => {
            Some(name.to_string())
        }
        (Some(&"static"), Some(&"mut")) => rest.next().map(|n| n.to_string()),
        _ => None,
    }
}

// ---------------------------------------------------------------- cargo test

/// The test binary a `Running …` or `Doc-tests …` line begins, as
/// Mitra names it: its file, after its crate when the report says it.
/// `Running unittests src/lib.rs (target/debug/deps/geo-1a2b)` is
/// `geo/src/lib.rs`; `Running tests/model.rs (…)` is `tests/model.rs`
/// (an integration test's binary bears its own name, not its crate's);
/// `Doc-tests geo` is `geo/doc`.
fn binary_of(line: &str) -> Option<String> {
    let line = line.trim();
    if let Some(krate) = line.strip_prefix("Doc-tests ") {
        return Some(format!("{}/doc", krate.trim()));
    }
    let name = line.strip_prefix("Running ")?;
    let (unit, name) = match name.strip_prefix("unittests ") {
        Some(n) => (true, n),
        None => (false, name),
    };
    let (file, deps) = match name.split_once(" (") {
        Some((f, d)) => (f, Some(d.trim_end_matches(')'))),
        None => (name, None),
    };
    // Only a library's or binary's unit tests bear the crate's name; an
    // example's or bench's bear their own.
    let krate = deps
        .filter(|_| unit && file.starts_with("src/"))
        .and_then(|d| d.rsplit(['/', '\\']).next())
        .and_then(|d| d.rsplit_once('-').map(|(k, _)| k));
    Some(match krate {
        Some(k) => format!("{k}/{file}"),
        None => file.to_string(),
    })
}

/// Each `test name ... ok`, `... FAILED` and `... ignored` line of a
/// `cargo test` report, in order, from every binary it ran: unit tests
/// in `src/`, `tests/`, examples, benches and doc tests. A test line
/// it cannot read is in `unread` (R010), never dropped.
pub fn read_cargo_test(report: &str) -> Vec<TestRun> {
    read_test_lines(report).0
}

fn read_test_lines(report: &str) -> (Vec<TestRun>, Vec<(usize, String)>) {
    let (mut runs, mut unread) = (vec![], vec![]);
    let mut binary = String::new();
    for (i, line) in report.lines().enumerate() {
        if let Some(b) = binary_of(line) {
            binary = b;
            continue;
        }
        let Some(rest) = line.trim_end().strip_prefix("test ") else {
            continue;
        };
        // A slow test is said so, and its result comes on its own line.
        if rest.starts_with("result: ") || rest.contains(" has been running for over ") {
            continue;
        }
        let read = rest.rsplit_once(" ... ").and_then(|(name, result)| {
            let outcome = match result {
                "ok" => Outcome::Passed,
                "FAILED" => Outcome::Failed,
                r if r.starts_with("ignored") => Outcome::Ignored,
                _ => return None,
            };
            Some((name, outcome))
        });
        let Some((name, outcome)) = read else {
            unread.push((i + 1, line.trim().to_string()));
            continue;
        };
        // `name - should panic`: the test is `name`.
        let name = name.strip_suffix(" - should panic").unwrap_or(name);
        runs.push(TestRun {
            name: name.to_string(),
            outcome,
            binary: binary.clone(),
        });
    }
    (runs, unread)
}

/// Each test of a `cargo test` report that Mitra could not read (R010):
/// a `test` line with no `ok`, `FAILED` or `ignored` after ` ... `
/// (the test's own output came between, or a form Mitra doesn't know),
/// and each binary whose `test result:` counts more tests than the
/// lines read. Those tests measure nothing and see nothing.
pub fn unread(file: &str, report: &str) -> Vec<ReaderFinding> {
    let (_, lines) = read_test_lines(report);
    let mut found: Vec<ReaderFinding> = lines
        .iter()
        .map(|(line, text)| {
            let message = format!(
                "`{text}` is a test line Mitra cannot read: it gives no `ok`, `FAILED` or `ignored` after ` ... `"
            );
            finding(R010, file, *line, message)
        })
        .collect();
    let (mut binary, mut read) = (String::new(), 0usize);
    for (i, line) in report.lines().enumerate() {
        if let Some(b) = binary_of(line) {
            (binary, read) = (b, 0);
            continue;
        }
        let Some(rest) = line.trim().strip_prefix("test ") else {
            continue;
        };
        let Some(result) = rest.strip_prefix("result: ") else {
            if rest
                .rsplit_once(" ... ")
                .is_some_and(|(_, r)| r == "ok" || r == "FAILED" || r.starts_with("ignored"))
            {
                read += 1;
            }
            continue;
        };
        // `test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 2 filtered out; …`
        let counted: usize = result
            .split(';')
            .filter_map(|part| {
                let part = part
                    .trim()
                    .trim_start_matches(|c: char| !c.is_ascii_digit());
                let (n, what) = part.split_once(' ')?;
                ["passed", "failed", "ignored", "measured"]
                    .contains(&what.trim())
                    .then(|| n.parse::<usize>().ok())?
            })
            .sum();
        if counted > read {
            let message = format!(
                "the test binary `{binary}` ran {counted} tests and Mitra read {read}: the others measure nothing and see nothing"
            );
            found.push(finding(R010, file, i + 1, message));
        }
        read = 0;
    }
    found
}

/// The rows tests printed with `mitra::check_eq!` and `mitra::check!`,
/// `mitra: row geo::flip (p) -> q`, each a measurement by the test it
/// is under (`---- name stdout ----`, as `--show-output` prints it): of
/// what the system gave, seen, whether the test passed or not. The Rust
/// path is the model's function through its tie: the tie whose place
/// ends with most of the path, `geo::flip` at `src/geo.rs/flip`. A row
/// through no tie is R007; one the reader cannot read or place, R001.
///
/// What `mitra::given!` printed under the test since its last row,
/// `mitra: given Sun::light () -> 2.0`, is the world of its next row:
/// `measure given Sun::light() -> 2.0 when f(a) then got` (finding 16).
/// A given no row of its test follows is R014.
///
/// A test that uses `mitra::assert_eq!` or `mitra::assert!` prints each
/// call it asserts on, `mitra: call shop::cart::total (a) -> v`, whatever
/// it calls: one of a tied function is a row, by its whole path
/// (`called_function`). One of another function of the crates tested is
/// said once, all together (R007); one of the standard library or of a
/// dependency says nothing of the system, and neither ends a world. One
/// with a value that cannot be written is R019.
pub fn rows(
    model: &Model,
    ties: &[Tie],
    file: &str,
    report: &str,
) -> (Vec<Measurement>, Vec<ReaderFinding>) {
    let (mut found, mut findings) = (vec![], vec![]);
    let crates = crates_of(report);
    // The calls of functions tied to nothing: the first one's line, how many.
    let mut untied: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut unwritten: BTreeSet<(Path, String)> = BTreeSet::new();
    let mut test: Option<String> = None;
    // The givens since the test's last row: line, and `path(args) -> v`.
    let mut given: Vec<(usize, String)> = vec![];
    let unread = |given: &mut Vec<(usize, String)>, findings: &mut Vec<ReaderFinding>| {
        for (line, g) in given.drain(..) {
            let message = format!(
                "`{g}` is given and no row of its test follows: write the row its run gave with `mitra::check_eq!` after it"
            );
            findings.push(finding(R014, file, line, message));
        }
    };
    for (i, line) in report.lines().enumerate() {
        let line_no = i + 1;
        let trimmed = line.trim();
        if let Some(name) = trimmed
            .strip_prefix("---- ")
            .and_then(|r| r.strip_suffix(" stdout ----"))
        {
            unread(&mut given, &mut findings);
            test = Some(name.to_string());
            continue;
        }
        if ["successes:", "failures:"].contains(&trimmed) || trimmed.starts_with("test result: ") {
            unread(&mut given, &mut findings);
            test = None;
            continue;
        }
        if let Some(g) = trimmed.strip_prefix("mitra: given ") {
            match (&test, g.split_once(' ')) {
                (None, _) => {
                    let message = "a given under no test's output: run `cargo test -- --show-output`, not `--nocapture`, so each given is under its test".to_string();
                    findings.push(finding(R001, file, line_no, message));
                }
                (Some(_), Some((path, rest))) if rest.starts_with('(') => {
                    given.push((line_no, format!("{path}{rest}")));
                }
                (Some(_), _) => findings.push(finding(
                    R001,
                    file,
                    line_no,
                    format!("`{g}` is no given: `path (inputs) -> output`"),
                )),
            }
            continue;
        }
        if let Some((rust, of)) = trimmed.strip_prefix("mitra: unwritten ").and_then(|u| u.split_once(' ')) {
            match called_function(model, ties, &crates, rust) {
                Ok(Some(item)) => {
                    if unwritten.insert((item.clone(), of.to_string())) {
                        let message = format!(
                            "a call of `{item}` is not read: `{of}` has no `Observe`, which writes a value as Mitra does; write `#[cfg_attr(test, derive(mitra::Observe))]` above each type of yours in it"
                        );
                        findings.push(finding(R019, file, line_no, message));
                    }
                }
                Ok(None) => pass_by(&mut untied, &crates, rust, line_no),
                Err(message) => findings.push(finding(R007, file, line_no, message)),
            }
            continue;
        }
        let (row, called) = match (trimmed.strip_prefix("mitra: row "), trimmed.strip_prefix("mitra: call ")) {
            (Some(row), _) => (row, false),
            (_, Some(row)) => (row, true),
            _ => continue,
        };
        let read = row.split_once(' ');
        // A call is a row when it is of a tied function, and else no row
        // of its test: the world is the next one's.
        let mut callee = None;
        if let (true, Some((rust, _))) = (called, read) {
            match called_function(model, ties, &crates, rust) {
                Ok(Some(item)) => callee = Some(Ok(item)),
                Ok(None) => {
                    pass_by(&mut untied, &crates, rust, line_no);
                    continue;
                }
                Err(message) => callee = Some(Err(message)),
            }
        }
        // The world of this row, whether it reads or not: a row it cannot
        // place says so itself.
        let world: Vec<String> = given.drain(..).map(|(_, g)| g).collect();
        let Some(test) = &test else {
            let message = "a row under no test's output: run `cargo test -- --show-output`, not `--nocapture`, so each row is under its test".to_string();
            findings.push(finding(R001, file, line_no, message));
            continue;
        };
        let Some((rust, values)) = read else {
            findings.push(finding(
                R001,
                file,
                line_no,
                format!("`{row}` is no row: `path (inputs) -> output`"),
            ));
            continue;
        };
        let item = match callee.unwrap_or_else(|| tied_function(model, ties, rust)) {
            Ok(item) => item,
            Err(message) => {
                findings.push(finding(R007, file, line_no, message));
                continue;
            }
        };
        // The call the row measures, given by the world it is of too
        // (`Llm::inference` behind a fake): it is the row, not its world.
        let world: Vec<String> = world.into_iter().filter(|g| *g != format!("{rust}{values}")).collect();
        let text = match (world.is_empty(), split_row(values)) {
            (false, Some((inputs, output))) => format!(
                "measure given {} when {item}{inputs} then {output} by \"test:{test}\";",
                world.join(", ")
            ),
            _ => format!("measure {item} {values} by \"test:{test}\";"),
        };
        match read_printed(file, &text, model, ties) {
            Ok((ledger, more)) => {
                found.extend(ledger.measurements);
                findings.extend(
                    more.into_iter()
                        .map(|f| ReaderFinding { line: line_no, ..f }),
                );
            }
            Err(e) => {
                let message = format!("`{values}` is no row of Mitra values: {}", e.message);
                findings.push(finding(R001, file, line_no, message));
            }
        }
    }
    unread(&mut given, &mut findings);
    if let Some(first) = untied.values().map(|(line, _)| *line).min() {
        let shown: Vec<String> = untied.iter().map(|(f, (_, n))| match n {
            1 => format!("`{f}`"),
            n => format!("`{f}` ({n} times)"),
        }).collect();
        let message = format!(
            "tests call functions tied to nothing, so what they gave is not read: {}; tie those the model has (`// mitra: implements …` above each)",
            shown.join(", ")
        );
        findings.push(finding(R007, file, first, message));
    }
    (found, findings)
}

/// A call of a function tied to nothing, counted when it is of a crate the
/// tests are of. A closure or a variant (`{{closure}}`) is no function.
fn pass_by(untied: &mut BTreeMap<String, (usize, usize)>, crates: &BTreeSet<String>, rust: &str, line: usize) {
    if rust.split("::").next().is_some_and(|k| crates.contains(k)) && !rust.contains('{') {
        untied.entry(rust.to_string()).or_insert((line, 0)).1 += 1;
    }
}

/// The crates a report ran the tests of, as Rust names them: the crate of
/// each `src/`, and each file of `tests/`, `examples/` and `benches/`.
fn crates_of(report: &str) -> BTreeSet<String> {
    report
        .lines()
        .filter_map(binary_of)
        .filter_map(|b| match b.split_once("/src/") {
            Some((krate, _)) => Some(krate.replace('-', "_")),
            None => own_crate(&b),
        })
        .collect()
}

/// The crate a file of `tests/`, `examples/` or `benches/` is: its name,
/// or its folder's.
fn own_crate(binary: &str) -> Option<String> {
    let mut parts = binary.split('/');
    let kind = parts.next()?;
    let name = parts.next()?;
    ["tests", "examples", "benches"]
        .contains(&kind)
        .then(|| name.trim_end_matches(".rs").replace('-', "_"))
}

/// The model's function a call is of, by the whole path Rust resolved,
/// `shop::cart::total` or `shop::Cart::total`: the tie at that place. None
/// is tied there: `None`. A type may be named by the module it is
/// declared in while its `impl` is in another: then by the type and the
/// function alone, when one place has them.
fn called_function(model: &Model, ties: &[Tie], crates: &BTreeSet<String>, rust: &str) -> Result<Option<Path>, String> {
    let names: Vec<&str> = rust.split("::").collect();
    let [krate, inside @ ..] = &names[..] else {
        return Ok(None);
    };
    // Each function tied in Rust: its crate's folder, and its path there.
    let mut places: Vec<(Option<String>, Vec<String>, &Path)> = vec![];
    for t in ties {
        if function_at(model, &t.item).is_none_or(|(at, _)| at != t.item) {
            continue;
        }
        let Some(k) = t.at.path.iter().position(|p| p.ends_with(".rs")) else {
            continue;
        };
        let file = t.at.path[..=k].join("/");
        let (folder, binary, module) = place_of(&file);
        let own = match binary.as_str() {
            "src" => crates.contains(*krate) || folder.is_some_and(|f| f.replace('-', "_") == *krate && !["core", "alloc", "std"].contains(krate)),
            b => own_crate(b).as_deref() == Some(*krate),
        };
        if !own {
            continue;
        }
        let mut path: Vec<String> = module.split("::").filter(|m| !m.is_empty()).map(str::to_string).collect();
        path.extend(t.at.path[k + 1..].iter().cloned());
        places.push((folder.map(|f| f.replace('-', "_")), path, &t.item));
    }
    let is_type = |n: &str| n.starts_with(|c: char| c.is_uppercase());
    let mut at: Vec<&(Option<String>, Vec<String>, &Path)> = places.iter().filter(|(_, p, _)| p == inside).collect();
    if let ([.., of, name], true) = (inside, at.is_empty()) {
        if is_type(of) {
            at = places.iter().filter(|(_, p, _)| p.len() >= 2 && p[p.len() - 2] == **of && p[p.len() - 1] == **name).collect();
        }
    }
    // Two crates with a function at the same path: the one of its folder.
    if at.iter().any(|(f, _, _)| f.as_deref() == Some(*krate)) {
        at.retain(|(f, _, _)| f.as_deref() == Some(*krate));
    }
    let items: BTreeSet<&Path> = at.iter().map(|(_, _, item)| *item).collect();
    match items.len() {
        0 => Ok(None),
        1 => Ok(items.into_iter().next().cloned()),
        _ => {
            let items: Vec<String> = items.iter().map(|i| format!("`{i}`")).collect();
            Err(format!("the call's `{rust}` is tied to {}: Mitra cannot tell which", items.join(" and ")))
        }
    }
}

/// Each test that failed and that the model does not explain (R020):
/// nothing it measured contradicts the model, and most often it measured
/// nothing. `against` is each voice a contradiction rests on. At the
/// test's place in the code read, or in the report.
pub fn unexplained(
    file: &str,
    files: &[(String, String)],
    runs: &[TestRun],
    ledger: &Ledger,
    against: &BTreeSet<String>,
) -> Vec<ReaderFinding> {
    let mut found = vec![];
    for (i, run) in runs.iter().enumerate() {
        let voices = [format!("test:{}", run.name), format!("test:{}::{}", run.binary, run.name)];
        if run.outcome != Outcome::Failed || voices.iter().any(|v| against.contains(v)) {
            continue;
        }
        // Where it is written.
        let last = run.name.rsplit("::").next().unwrap_or(&run.name);
        let place = files.iter().find_map(|(f, text)| {
            let (_, _, module) = place_of(f);
            let own = match module.is_empty() {
                true => run.name.as_str(),
                false => run.name.strip_prefix(&format!("{module}::"))?,
            };
            let line = text.lines().position(|l| l.contains(&format!("fn {last}(")))?;
            runs_named(own, f, runs).contains(&i).then_some((f, line + 1, text))
        });
        let measured = ledger.measurements.iter().any(|m| voices.contains(&m.by));
        let uses = place.is_some_and(|(_, _, text)| text.lines().any(|l| l.contains("mitra::") && !l.trim_start().starts_with("//") && !l.contains("derive(")));
        let why = match (measured, uses) {
            (true, _) => "what it measured agrees with the model: what failed is something the model does not say, or a call the test does not record",
            (false, true) => "it measured nothing of a function tied to the model",
            (false, false) => "it measured nothing; write `use mitra::assert_eq;` in its module, and Mitra reads what the calls it asserts on gave",
        };
        let message = format!("the test `{}` failed, and nothing in the model explains it: {why}", run.name);
        let (at, line) = place.map_or((file, 0), |(f, l, _)| (f.as_str(), l));
        found.push(finding(R020, at, line, message));
    }
    found
}

/// `(a, b) -> got` as its inputs `(a, b)` and its output `got`: the
/// parenthesis that closes the first, outside texts and chars.
fn split_row(values: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (k, c) in values.char_indices() {
        match quote {
            Some(_) if escaped => escaped = false,
            Some(_) if c == '\\' => escaped = true,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                '"' | '\'' => quote = Some(c),
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        let (inputs, rest) = values.split_at(k + 1);
                        return Some((inputs, rest.trim_start().strip_prefix("->")?.trim_start()));
                    }
                }
                _ => {}
            },
        }
    }
    None
}

/// The model's function a Rust call path names through a tie on it:
/// the ties whose place ends with the longest end of the path, one.
fn tied_function(model: &Model, ties: &[Tie], rust: &str) -> Result<Path, String> {
    let names: Vec<&str> = rust.split("::").collect();
    let functions: Vec<&Tie> = ties
        .iter()
        .filter(|t| function_at(model, &t.item).is_some_and(|(at, _)| at == t.item))
        .collect();
    for k in (1..=names.len()).rev() {
        let end = &names[names.len() - k..];
        let mut at: Vec<&Tie> = functions
            .iter()
            .copied()
            // A file is its module: `expression::check` ends
            // `src/expression.rs/check`.
            .filter(|t| {
                t.at.path.len() >= k
                    && t.at.path[t.at.path.len() - k..]
                        .iter()
                        .zip(end)
                        .all(|(p, n)| p.strip_suffix(".rs").unwrap_or(p) == *n)
            })
            .collect();
        at.dedup_by(|a, b| a.item == b.item);
        match at[..] {
            [] => continue,
            [one] => return Ok(one.item.clone()),
            _ => {
                let items: Vec<String> = at.iter().map(|t| format!("`{}`", t.item)).collect();
                return Err(format!(
                    "the row's `{rust}` is tied to {}: name it whole in the call",
                    items.join(" and ")
                ));
            }
        }
    }
    Err(format!(
        "the row's `{rust}` is no function tied to the model: a measurement is always through a tie (`// mitra: implements …` above it)"
    ))
}

/// Each test binary of a `cargo test` report that began and gave no
/// result line: it stopped, crashed or aborted, and what it ran after
/// its last test line is not known (R009). By its `Running …` or
/// `Doc-tests …` line in `file`.
pub fn stopped(file: &str, report: &str) -> Vec<ReaderFinding> {
    let mut found = vec![];
    let mut running: Option<(usize, String)> = None;
    let mut stop = |running: &mut Option<(usize, String)>| {
        if let Some((line, name)) = running.take() {
            let message = format!(
                "the test binary `{name}` stopped before its result: its tests after the last one reported did not run, or ran unseen"
            );
            found.push(finding(R009, file, line, message));
        }
    };
    for (i, line) in report.lines().enumerate() {
        let line = line.trim();
        if let Some(name) = binary_of(line) {
            stop(&mut running);
            running = Some((i + 1, name));
        } else if line.starts_with("test result: ") {
            running = None;
        }
    }
    stop(&mut running);
    found
}

/// Where a test of `file` runs: its crate's folder (`mitra-lang` of
/// `crates/mitra-lang/src/numbers.rs`, when the file is in one), the
/// binary's file (`src` for any unit test binary, `tests/model.rs`,
/// `examples/x.rs`, `benches/x.rs`) and the test's module path from
/// that binary's root (`numbers` for `src/numbers.rs`).
fn place_of(file: &str) -> (Option<&str>, String, String) {
    let parts: Vec<&str> = file.split('/').collect();
    let at = parts.iter().rposition(|p| *p == "src").or_else(|| {
        parts
            .iter()
            .rposition(|p| ["tests", "examples", "benches"].contains(p))
    });
    let Some(at) = at else {
        return (None, String::new(), String::new());
    };
    let krate = at.checked_sub(1).map(|k| parts[k]);
    let inside: Vec<&str> = parts[at + 1..].to_vec();
    if parts[at] != "src" {
        // `tests/x.rs` is a binary; `tests/x/y.rs` a module of `tests/x/main.rs`.
        let binary = format!("{}/{}", parts[at], inside[0]);
        let module = inside[1..]
            .iter()
            .map(|m| m.trim_end_matches(".rs"))
            .filter(|m| *m != "mod" && *m != "main")
            .collect::<Vec<_>>()
            .join("::");
        return (krate, binary, module);
    }
    let mut module: Vec<&str> = inside.iter().map(|m| m.trim_end_matches(".rs")).collect();
    if module.first() == Some(&"bin") {
        module.drain(..2.min(module.len()));
    }
    module.retain(|m| *m != "mod");
    if module.len() == 1 && (module[0] == "lib" || module[0] == "main") {
        module.clear();
    }
    (krate, "src".to_string(), module.join("::"))
}

/// The runs that are `point`'s test. Its name ends the run's; where
/// several do, the one of its module, binary and crate, as far as the
/// report says them. More than one left is for the caller to say.
fn runs_of(point: &TestPoint, runs: &[TestRun]) -> Vec<usize> {
    runs_named(&point.test, &point.file, runs)
}

/// The runs of the test `test` written in `file`.
fn runs_named(test: &str, file: &str, runs: &[TestRun]) -> Vec<usize> {
    let mut matching: Vec<usize> = (0..runs.len())
        .filter(|&i| runs[i].name == test || runs[i].name.ends_with(&format!("::{}", test)))
        .collect();
    let (krate, binary, module) = place_of(file);
    let full = match module.as_str() {
        "" => test.to_string(),
        m => format!("{m}::{}", test),
    };
    let norm = |s: &str| s.replace('-', "_");
    let file_of = |b: &str| -> String {
        // `geo/src/lib.rs` and `src/lib.rs` are both in `src`.
        let b = b
            .split_once('/')
            .filter(|(k, _)| {
                !k.contains('.')
                    && *k != "src"
                    && *k != "tests"
                    && *k != "examples"
                    && *k != "benches"
            })
            .map_or(b, |(_, rest)| rest);
        b.to_string()
    };
    let narrow = |matching: &mut Vec<usize>, keep: &dyn Fn(&TestRun) -> bool| {
        let kept: Vec<usize> = matching
            .iter()
            .copied()
            .filter(|&i| keep(&runs[i]))
            .collect();
        if !kept.is_empty() {
            *matching = kept;
        }
    };
    if matching.len() > 1 {
        narrow(&mut matching, &|r| r.name == full);
    }
    if matching.len() > 1 && !binary.is_empty() {
        narrow(&mut matching, &|r| {
            let f = file_of(&r.binary);
            if binary == "src" {
                f.starts_with("src/")
            } else {
                f == binary
            }
        });
    }
    if let (true, Some(k)) = (matching.len() > 1, krate) {
        narrow(&mut matching, &|r| {
            r.binary
                .split_once('/')
                .is_some_and(|(c, _)| norm(c) == norm(k))
        });
    }
    matching
}

/// What the tests measured, from what ran. A test that passed saw its
/// row; one that failed saw something else at its inputs. `points` are
/// from `read_rust`; `ties` all the ties known, the model's and the
/// code's: a measurement is always through a tie.
pub fn measurements(
    model: &Model,
    ties: &[Tie],
    points: &[TestPoint],
    runs: &[TestRun],
) -> (Vec<Measurement>, Vec<ReaderFinding>) {
    let (mut found, mut findings) = (vec![], vec![]);
    let mut used = vec![false; runs.len()];
    for point in points {
        let matching = runs_of(point, runs);
        let run = match matching[..] {
            [i] => i,
            [] => {
                let message = format!("the test `{}` is not in the report", point.test);
                findings.push(finding(R005, &point.file, point.line, message));
                continue;
            }
            _ => {
                let names: Vec<&str> = matching.iter().map(|&i| runs[i].name.as_str()).collect();
                let message = format!("the test `{}` is any of {}", point.test, names.join(", "));
                findings.push(finding(R005, &point.file, point.line, message));
                continue;
            }
        };
        used[run] = true;
        let seen = match runs[run].outcome {
            Outcome::Passed => true,
            Outcome::Failed => false,
            Outcome::Ignored => {
                let message = format!(
                    "the test `{}` was ignored: it measured nothing",
                    runs[run].name
                );
                findings.push(finding(R005, &point.file, point.line, message));
                continue;
            }
        };
        // A name two binaries share is said with its binary's.
        let shared = runs.iter().filter(|r| r.name == runs[run].name).count() > 1;
        let by = match shared {
            true => format!("test:{}::{}", runs[run].binary, runs[run].name),
            false => format!("test:{}", runs[run].name),
        };
        match measured(
            model,
            ties,
            &point.function,
            &point.takes,
            &point.gives,
            seen,
            1,
            by,
        ) {
            Ok(m) => found.push(m),
            Err((code, message)) => findings.push(finding(code, &point.file, point.line, message)),
        }
    }
    for (run, used) in runs.iter().zip(used) {
        if !used && run.outcome != Outcome::Ignored {
            let message = format!("the test `{}` measures nothing the reader knows", run.name);
            findings.push(finding(R004, "cargo test", 0, message));
        }
    }
    (found, findings)
}

/// The ledger of a project, read whole: the ties of its Rust files, the
/// tests they measure, the results of `cargo test` (its name and text)
/// with the rows its tests printed, and the store.
/// `files` are each Rust file's path and text.
pub fn ledger(
    model: &Model,
    files: &[(String, String)],
    report: Option<(&str, &str)>,
    store: Option<(&str, &str)>,
) -> Result<(Vec<Tie>, Ledger, Vec<ReaderFinding>), ParseError> {
    let (mut ties, mut points, mut findings) = (model.ties.clone(), vec![], vec![]);
    // The store's ties, before what is read through them.
    let mut written = vec![];
    if let Some((file, source)) = store {
        let (own, more) = mitra_lang::store::store_ties(file, source, model)?;
        written = own.into_iter().filter(|(t, _)| !model.ties.contains(t)).collect();
        ties.extend(written.iter().map(|(t, _)| t.clone()));
        findings.extend(more);
    }
    let mut places = BTreeSet::new();
    for (file, source) in files {
        let reading = read_rust(file, source, model);
        places.extend(reading.places);
        ties.extend(reading.ties);
        points.extend(reading.points);
        findings.extend(reading.findings);
    }
    // A tie the store writes at a place of Rust code: there in the code read.
    if let Some((file, _)) = store {
        for (nowhere, said) in placed(file, &written, files, &places) {
            // Not read. No comment or model writes one there: no item is.
            // With no code at all, nothing shows it is wrong: it stands.
            if !files.is_empty() {
                ties.retain(|t| *t != nowhere);
            }
            findings.push(said);
        }
    }
    let mut ledger = Ledger::default();
    // Each tied record or enum, against its struct or enum.
    let (reviews, more) = crate::shape::shapes(model, &ties, files);
    ledger.reviews.extend(reviews);
    findings.extend(more);
    let runs = report.map(|(_, r)| read_cargo_test(r)).unwrap_or_default();
    if let Some((report_file, report)) = report {
        let (found, more) = measurements(model, &ties, &points, &runs);
        ledger.measurements.extend(found);
        findings.extend(more);
        let (found, more) = rows(model, &ties, report_file, report);
        // A test that printed a row measured: no R004 for it.
        let rowed: BTreeSet<String> = found
            .iter()
            .map(|m| {
                format!(
                    "the test `{}` measures nothing the reader knows",
                    m.by.trim_start_matches("test:")
                )
            })
            .collect();
        findings.retain(|f| !(f.code == R004 && rowed.contains(&f.message)));
        ledger.measurements.extend(found);
        findings.extend(more);
    }
    if let Some((file, source)) = store {
        let (read, mut more) = read_store_seeing(file, source, model, &ties, Some(&runs))?;
        // Its ties of nothing are said above, once.
        more.retain(|f| f.code != R015);
        // A test a review saw is used: no R004 for it (finding 42).
        let seen: BTreeSet<String> = read
            .reviews
            .iter()
            .flat_map(|r| r.seeing.iter())
            .filter_map(|s| s.strip_prefix("test:"))
            .map(|name| format!("the test `{name}` measures nothing the reader knows"))
            .collect();
        findings.retain(|f| !(f.code == R004 && seen.contains(&f.message)));
        ledger.measurements.extend(read.measurements);
        ledger.reviews.extend(read.reviews);
        ledger.rulings.extend(read.rulings);
        findings.extend(more);
    }
    Ok((ties, ledger, findings))
}

/// Each tie of `ties` at a place of a Rust file that the code read does
/// not hold, with the R015 that says so: a file not read, or no item of that name in it.
/// A place that is no Rust file (`lab/tower/stone`) is not code: an
/// actor checks it.
pub fn placed(
    store: &str,
    ties: &[(Tie, usize)],
    files: &[(String, String)],
    places: &BTreeSet<Location>,
) -> Vec<(Tie, ReaderFinding)> {
    let mut findings = vec![];
    for (tie, line) in ties {
        let Some(k) = tie.at.path.iter().position(|p| p.ends_with(".rs")) else {
            continue;
        };
        let file = tie.at.path[..=k].join("/");
        let at = tie.at.path.join("/");
        let message = match files.iter().any(|(f, _)| *f == file) {
            false => format!(
                "`{}` is tied to `{at}`, and `{file}` is in no code read (`--code`)",
                tie.item
            ),
            true if k + 1 < tie.at.path.len() && !places.contains(&tie.at) => format!(
                "`{}` is tied to `{at}`, and `{file}` has no item there",
                tie.item
            ),
            true => continue,
        };
        findings.push((tie.clone(), finding(R015, store, *line, message)));
    }
    findings
}

/// What a line has after the attribute it starts with, or ends when `open`
/// of its `[` and `(` are open from the lines before; else how many are.
fn after_attribute(line: &str, open: i64) -> (i64, &str) {
    let mut open = open;
    for (i, c) in line.char_indices() {
        match c {
            '[' | '(' => open += 1,
            ']' | ')' => {
                open -= 1;
                if open == 0 {
                    return (0, line[i + 1..].trim_start());
                }
            }
            _ => {}
        }
    }
    (open, "")
}
