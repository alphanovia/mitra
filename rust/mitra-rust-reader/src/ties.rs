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
