//! The ties of a project, both ways (`mitra ties`): which items of the
//! model are tied to the code, which items of the code are tied to the
//! model, and which ties point at nothing. Good alignment of code and
//! model is a high density of ties both ways.
//!
//! A part tied whole, to a file, a `mod` or an `impl`, ties what it
//! holds; an item of code inside a tied place is tied by it. Tests are
//! evidence, not what a model describes: a `#[test]`, and what is under
//! `#[cfg(test)]`, is not counted.

use crate::reader::{read_rust, CodeItem};
use mitra_lang::catalogue::{R001, R002, R015};
use mitra_lang::location::within;
use mitra_lang::model::{Model, Path, Tie};
use mitra_lang::parse::ParseError;
use mitra_lang::store::{store_ties, ReaderFinding};

/// An item of the model a tie may name: a record, enum or function. A
/// part is not counted on its own: tied whole, it ties what it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelItem {
    pub path: Path,
    /// `record`, `enum` or `function`.
    pub kind: &'static str,
    pub tied: bool,
}

/// What `mitra ties` shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TiesView {
    /// Every tie read, once: the code's comments, then the store's.
    pub ties: Vec<Tie>,
    pub from_code: usize,
    pub from_store: usize,
    pub model: Vec<ModelItem>,
    /// Each item of code counted, with whether a tie reaches it.
    pub code: Vec<(CodeItem, bool)>,
    /// Ties that point at nothing, and comments the reader cannot read:
    /// R001, R002 and R015.
    pub findings: Vec<ReaderFinding>,
    /// The places tied, compiled for tests only (`RustReading::of_tests`).
    pub of_tests: Vec<mitra_lang::location::Location>,
}

/// The ties of `model` in `files` and in the store, both ways. `all`
/// counts the code's private items too; else only those written `pub`.
pub fn ties(
    model: &Model,
    files: &[(String, String)],
    store: Option<(&str, &str)>,
    all: bool,
) -> Result<TiesView, ParseError> {
    let mut view = TiesView::default();
    let mut places = std::collections::BTreeSet::new();
    let mut items = vec![];
    for (file, source) in files {
        let reading = read_rust(file, source, model);
        for t in reading.ties {
            if !view.ties.contains(&t) {
                view.ties.push(t);
                view.from_code += 1;
            }
        }
        view.of_tests.extend(reading.of_tests);
        places.extend(reading.places);
        items.extend(reading.items.into_iter().filter(|i| all || i.public));
        view.findings.extend(
            reading
                .findings
                .into_iter()
                .filter(|f| f.code == R001 || f.code == R002),
        );
    }
    if let Some((file, source)) = store {
        let (written, more) = store_ties(file, source, model)?;
        view.findings.extend(more);
        let written: Vec<(Tie, usize)> = written
            .into_iter()
            .filter(|(t, _)| !view.ties.contains(t))
            .collect();
        view.findings
            .extend(crate::reader::placed(file, &written, files, &places));
        let bad: Vec<String> = view
            .findings
            .iter()
            .filter(|f| f.code == R015)
            .map(|f| f.message.clone())
            .collect();
        for (t, _) in written {
            let shown = format!("`{}` is tied to `{}`", t.item, t.at.path.join("/"));
            if !bad.iter().any(|m| m.starts_with(&shown)) {
                view.ties.push(t);
                view.from_store += 1;
            }
        }
    }
    view.model = model_items(model, &view.ties);
    view.code = items
        .into_iter()
        .map(|i| {
            let tied = view.ties.iter().any(|t| within(&i.at, &t.at));
            (i, tied)
        })
        .collect();
    Ok(view)
}

/// The records, enums and functions of the model, not of std nor made of
/// a generic one; each tied when a tie names it or a part around it.
fn model_items(model: &Model, ties: &[Tie]) -> Vec<ModelItem> {
    let tied_part = |part: &str| {
        ties.iter().any(|t| {
            t.item.names.len() == 1
                && (t.item.names[0] == part || part.starts_with(&format!("{}::", t.item.names[0])))
        })
    };
    let named = |p: &Path| ties.iter().any(|t| t.item == *p);
    let mut items = vec![];
    for part in &model.parts {
        if part.file.as_deref().is_some_and(|f| f.starts_with("std/")) {
            continue;
        }
        // A part holds what it ties: it is counted through them.
        let whole = tied_part(&part.name);
        let own = |n: &str| Path::to(&[&part.name, mitra_lang::model::own(n)]);
        for r in &part.records {
            let p = own(&r.name);
            items.push(ModelItem {
                tied: whole || named(&p),
                path: p,
                kind: "record",
            });
        }
        for e in &part.enums {
            let p = own(&e.name);
            items.push(ModelItem {
                tied: whole || named(&p),
                path: p,
                kind: "enum",
            });
        }
        for f in &part.functions {
            if mitra_lang::generic::is_instance(&f.name) {
                continue;
            }
            // A test of an evals block is evidence, as a `#[test]` is in
            // the code; a contract's method at a stand-in (`S.Stdio.write`)
            // is the bound, not an item.
            let stand_in = f.name.contains('.') && !mitra_lang::holes::is_hole(&f.name);
            if part.tests.contains(&f.name) || stand_in {
                continue;
            }
            let p = Path::to(&[&part.name, &f.name]);
            items.push(ModelItem {
                tied: whole || named(&p),
                path: p,
                kind: "function",
            });
        }
    }
    items
}

/// `140 of 210 items tied (67%)`.
fn density(tied: usize, of: usize) -> String {
    let share = match of {
        0 => "no item".to_string(),
        _ => format!("{}%", (tied * 100 + of / 2) / of),
    };
    format!("{tied} of {of} items tied ({share})")
}

/// The view as `mitra ties` prints it.
pub fn print(view: &TiesView, all: bool) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "ties: {} ({} from code comments, {} from the store)\n",
        view.ties.len(),
        view.from_code,
        view.from_store
    ));
    let model_tied = view.model.iter().filter(|i| i.tied).count();
    out.push_str(&format!(
        "model to code: {}\n",
        density(model_tied, view.model.len())
    ));
    let code_tied = view.code.iter().filter(|(_, t)| *t).count();
    let which = if all { "" } else { " (public items; --all for every item)" };
    out.push_str(&format!(
        "code to model: {}{which}\n",
        density(code_tied, view.code.len())
    ));
    let untied: Vec<&ModelItem> = view.model.iter().filter(|i| !i.tied).collect();
    if !untied.is_empty() {
        out.push_str(&format!("\nuntied in the model ({}), by part:\n", untied.len()));
        let mut parts: Vec<(String, Vec<String>)> = vec![];
        for i in untied {
            let part = i.path.names[0].clone();
            let shown = format!("{} {}", i.kind, i.path.names[1..].join("::"));
            match parts.iter_mut().find(|(p, _)| *p == part) {
                Some((_, v)) => v.push(shown),
                None => parts.push((part, vec![shown])),
            }
        }
        for (part, names) in parts {
            out.push_str(&format!("  {part}: {}\n", names.join(", ")));
        }
    }
    let untied: Vec<&CodeItem> = view.code.iter().filter(|(_, t)| !*t).map(|(i, _)| i).collect();
    if !untied.is_empty() {
        out.push_str(&format!("\nuntied in the code ({}), by file:\n", untied.len()));
        let mut files: Vec<(String, usize, Vec<String>)> = vec![];
        for i in &untied {
            let k = i.at.path.iter().position(|p| p.ends_with(".rs")).unwrap_or(0);
            let file = i.at.path[..=k].join("/");
            let name = format!("{} {}", i.kind, i.at.path[k + 1..].join("::"));
            match files.iter_mut().find(|(f, _, _)| *f == file) {
                Some((_, _, v)) => v.push(name),
                None => files.push((file, 0, vec![name])),
            }
        }
        for (file, n, _) in files.iter_mut() {
            *n = view
                .code
                .iter()
                .filter(|(i, _)| i.at.path.join("/").starts_with(&format!("{file}/")))
                .count();
        }
        for (file, n, names) in files {
            out.push_str(&format!(
                "  {file}: {} of {n} untied\n    {}\n",
                names.len(),
                names.join(", ")
            ));
        }
    }
    if !view.findings.is_empty() {
        out.push_str(&format!("\nties to nothing ({}):\n", view.findings.len()));
        for f in &view.findings {
            out.push_str(&format!("{f}\n"));
        }
    }
    out
}

/// A tie to add: where, and the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    /// The model's item: a part, tied whole, or one of its items.
    pub item: String,
    /// Each item of code it may be (one is to tie): file, line, `fn x`.
    pub at: Vec<(String, usize, String)>,
    /// How many untied items of the model the tie reaches.
    pub reaches: usize,
}

/// `PartName` for `part_name`, and the other way: the names a part, a
/// record or a function may have in Rust.
fn spelled(name: &str) -> Vec<String> {
    let snake: String = name
        .chars()
        .enumerate()
        .flat_map(|(k, c)| match c.is_uppercase() && k > 0 {
            true => vec!['_', c.to_ascii_lowercase()],
            false => vec![c.to_ascii_lowercase()],
        })
        .collect();
    let camel: String = name
        .split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect();
    let mut out = vec![name.to_string(), snake, camel];
    out.dedup();
    out
}

/// The ties the code lacks (`mitra ties --missing`): for each item of
/// the model no tie reaches, the items of the code of its name, where
/// `// mitra: implements PATH` is to be written. A part whose code is a
/// type of its name is tied whole, which reaches all it holds. Names
/// are matched only to show where to look: no tie is made by them.
pub fn missing(view: &TiesView) -> (Vec<Missing>, Vec<String>) {
    let untied: Vec<&ModelItem> = view.model.iter().filter(|i| !i.tied).collect();
    let free: Vec<&CodeItem> = view.code.iter().filter(|(_, t)| !*t).map(|(i, _)| i).collect();
    let place = |i: &CodeItem| {
        let k = i.at.path.iter().position(|p| p.ends_with(".rs")).unwrap_or(0);
        (i.at.path[..=k].join("/"), i.line, format!("{} {}", i.kind, i.at.path[k + 1..].join("::")))
    };
    let last = |i: &CodeItem| i.at.path.last().cloned().unwrap_or_default();
    let mut parts: Vec<String> = vec![];
    for i in &untied {
        let part = i.path.names[..i.path.names.len() - 1].join("::");
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    let (mut found, mut none) = (vec![], vec![]);
    for part in parts {
        let items: Vec<&&ModelItem> = untied.iter().filter(|i| i.path.names[..i.path.names.len() - 1].join("::") == part).collect();
        let short = part.rsplit("::").next().unwrap_or(&part).to_string();
        let names = spelled(&short);
        let types: Vec<&&CodeItem> = free.iter().filter(|i| ["struct", "enum", "trait"].contains(&i.kind.as_str()) && names.contains(&last(i))).collect();
        if !types.is_empty() {
            found.push(Missing { item: part.clone(), at: types.iter().map(|i| place(i)).collect(), reaches: items.len() });
            continue;
        }
        for i in items {
            let name = i.path.names.last().cloned().unwrap_or_default();
            let kinds: &[&str] = match i.kind {
                "function" => &["fn"],
                _ => &["struct", "enum", "type"],
            };
            let spellings = spelled(&name);
            let mut at: Vec<&&CodeItem> = free.iter().filter(|c| kinds.contains(&c.kind.as_str()) && spellings.contains(&last(c))).collect();
            // Several: those under a place of the part's name first.
            let near: Vec<&&CodeItem> =
                at.iter().copied().filter(|c| c.at.path.iter().any(|p| names.iter().any(|n| p == n || p.trim_end_matches(".rs") == n))).collect();
            if !near.is_empty() {
                at = near;
            }
            match at.is_empty() {
                true => none.push(format!("{}: no {} `{name}` in the code read", i.path, kinds.join(" or "))),
                false => found.push(Missing { item: i.path.to_string(), at: at.iter().map(|c| place(c)).collect(), reaches: 1 }),
            }
        }
    }
    (found, none)
}

/// `mitra ties --missing` as it prints.
pub fn print_missing(found: &[Missing], none: &[String]) -> String {
    let mut out = String::new();
    let reached: usize = found.iter().map(|m| m.reaches).sum();
    out.push_str(&format!("missing ties: {} to write, reaching {reached} untied items of the model\n", found.len()));
    for m in found {
        let what = match m.reaches {
            1 => String::new(),
            n => format!(" (the part whole: its {n} untied items)"),
        };
        match m.at.as_slice() {
            [(file, line, item)] => out.push_str(&format!("  {file}:{line}  {item}{what}\n    // mitra: implements {}\n", m.item)),
            many => {
                out.push_str(&format!("  `{}`{what}, above one of:\n", m.item));
                for (file, line, item) in many {
                    out.push_str(&format!("    {file}:{line}  {item}\n"));
                }
                out.push_str(&format!("    // mitra: implements {}\n", m.item));
            }
        }
    }
    if !none.is_empty() {
        out.push_str(&format!("\nno code of their name ({}): write it, or tie it by hand\n", none.len()));
        for n in none {
            out.push_str(&format!("  {n}\n"));
        }
    }
    out
}
