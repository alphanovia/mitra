//! Mitra bodies an agent writes for the functions to generate (the
//! user's shape, 2026-12-19): a task may be answered by a body in Mitra
//! as well as by Rust. A body in Mitra is checked in the model, with
//! every check `generate` runs (its facts and claims, proved where Mitra
//! can), then compiled to Rust as any body is.
//!
//! The work model is a copy of the user's model with the bodies written
//! in: `ROOT/.mitra/generate/model/`. The user's own model is never
//! written to. A body the checks accept is kept in the crate written,
//! `DIR/model/ID.mitra`, and in `DIR/generate.lock`: deleting the work
//! folder loses none, and a body can be taken into the user's model by
//! copying its file.

use std::collections::BTreeMap;
use std::path::Path;

/// A body in Mitra, as written for one function.
#[derive(Clone, Debug)]
pub struct Body {
    pub path: String,
    pub id: String,
    /// The file as written: the function's signature and its body.
    pub text: String,
    /// Where the function is in the model: its file and the line of its
    /// `fn`.
    pub file: String,
    pub line: usize,
}

/// What came of a body in Mitra.
#[derive(Clone, Debug)]
pub enum Outcome {
    /// Every check holds: it is the function's code.
    Accepted { text: String },
    /// What failed, each said.
    Failed { errors: Vec<String> },
}

pub const STUB: &str = "_";

/// The signature of the function whose text is `fn_text` (from its
/// `fn`): up to its `where`, or its `;`, or its body's `{`.
pub fn signature(fn_text: &str) -> String {
    let at = fn_at(fn_text).unwrap_or(0);
    let text = &fn_text[at..];
    let end = sig_end(text).unwrap_or(text.len());
    text[..end].trim_end().to_string()
}

/// Where a function's signature ends in `text` (from its `fn`): at the
/// first `where`, `;` or `{` outside brackets.
fn sig_end(text: &str) -> Option<usize> {
    let mut depth = 0i32;
    let bytes = text.as_bytes();
    let mut k = 0;
    while k < bytes.len() {
        match bytes[k] {
            b'(' | b'[' | b'<' => depth += 1,
            b')' | b']' => depth -= 1,
            b'>' if k > 0 && bytes[k - 1] != b'-' => depth -= 1,
            b';' | b'{' if depth == 0 => return Some(k),
            b'w' if depth == 0 && text[k..].starts_with("where") && (k == 0 || bytes[k - 1].is_ascii_whitespace()) => return Some(k),
            _ => {}
        }
        k += 1;
    }
    None
}

/// The end of the block that opens at `open` (a `{`): the byte after its
/// `}`. Strings and comments are skipped.
fn block_end(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut chars = text[open..].char_indices().peekable();
    let mut quoted = false;
    while let Some((k, c)) = chars.next() {
        match c {
            '\\' if quoted => {
                chars.next();
            }
            '"' => quoted = !quoted,
            _ if quoted => {}
            '/' if chars.peek().map(|(_, c)| *c) == Some('/') => {
                for (_, c) in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + k + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// The body of a written file: its signature, and its block `{ … }`.
fn parts(written: &str) -> Option<(String, String)> {
    let lines: Vec<&str> = written.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
    let text = lines.join("\n");
    let at = fn_at(&text)?;
    let text = &text[at..];
    let end = sig_end(text)?;
    let open = text[end..].find('{')? + end;
    let close = block_end(text, open)?;
    Some((text[..end].trim_end().to_string(), text[open..close].to_string()))
}

/// Where the first `fn` of `text` is, a word on a line that is not a
/// comment: `// as the fn above does` above a function is not it
/// (ouivibe's 57).
fn fn_at(text: &str) -> Option<usize> {
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        if !line.trim_start().starts_with("//") {
            let found = line.match_indices("fn ").find(|(k, _)| *k == 0 || !line[..*k].ends_with(|c: char| c.is_alphanumeric() || c == '_'));
            if let Some((k, _)) = found {
                return Some(start + k);
            }
        }
        start += line.len();
    }
    None
}

/// Whether a written file still holds the stub (its body is `_`).
pub fn is_stub(written: &str) -> bool {
    parts(written).is_some_and(|(_, block)| block.trim_start_matches('{').trim_end_matches('}').trim() == STUB)
}

/// The `// why: …` a file gives, when it answers in the form the task
/// did not ask first.
pub fn why(written: &str) -> Option<String> {
    written.lines().find_map(|l| l.trim_start().strip_prefix("// why:").map(|w| w.trim().to_string())).filter(|w| !w.is_empty())
}

/// The stub of a function's body in Mitra.
pub fn stub(path: &str, id: &str, signature: &str, default: bool, reason: &str) -> String {
    let asked = match default {
        true => format!("// A body in Mitra is what this task asks first: {reason}.\n"),
        false => format!("// This task asks Rust first ({reason}): to answer in Mitra instead,\n// say why on a line `// why: …` here.\n"),
    };
    format!(
        "// `{path}` of the model, to generate: write its body in Mitra in place of\n\
         // `{STUB}`, and keep the signature. What it must do is in tasks/{id}.md; the\n\
         // `where` of the model (its facts and claims) is kept as it is.\n\
         {asked}\
         {signature} {{\n    {STUB}\n}}\n"
    )
}

/// `texts` (each model file by its name) with the body of `b` written
/// into the function at its line: the function's signature and its
/// `where` kept, the written block in between. The lines the body took,
/// to say what an error there is of. Err when the written file has no
/// body or another signature.
pub fn splice(texts: &mut BTreeMap<String, String>, b: &Body) -> Result<(usize, usize), String> {
    let Some(text) = texts.get(&b.file) else { return Err(format!("no file `{}` in the model", b.file)) };
    let Some((sig, block)) = parts(&b.text) else {
        return Err("no body: write the function's signature, then its body in `{ … }`".to_string());
    };
    let start: usize = text.lines().take(b.line.saturating_sub(1)).map(|l| l.len() + 1).sum();
    let from = start + fn_at(&text[start..]).ok_or("the function is not in the model's file")?;
    let rest = &text[from..];
    let end = sig_end(rest).ok_or("the function is not in the model's file")?;
    let model_sig = &rest[..end];
    let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line(model_sig) != one_line(&sig) {
        return Err(format!("the signature is not the model's; keep it as it is:\n    {}", one_line(model_sig)));
    }
    // What follows the signature in the model: `;`, or `where { … }`,
    // or a body (none: a function to generate has none).
    let after = &rest[end..];
    let tail = match after.trim_start().starts_with(';') {
        true => after.trim_start()[1..].to_string(),
        false => format!(" {}", after.trim_start()),
    };
    let new = format!("{}{} {}{}", &text[..from], model_sig.trim_end(), block, tail);
    let first = text[..from].lines().count() + usize::from(text[..from].ends_with('\n') || from == 0);
    let lines = block.lines().count();
    texts.insert(b.file.clone(), new);
    Ok((first.max(1), first.max(1) + lines))
}

/// Reads the bodies written for the functions `ids` (path, id, file,
/// line): from the work folder, else, kept from an earlier run, from
/// `DIR/model/` (copied back into the work folder). Stubs are not
/// bodies.
pub fn written(work: &Path, dir: &Path, functions: &[(String, String, String, usize)]) -> Vec<Body> {
    let mut out = vec![];
    for (path, id, file, line) in functions {
        let mine = work.join(format!("bodies/{id}.mitra"));
        let text = match std::fs::read_to_string(&mine) {
            Ok(text) => text,
            Err(_) => match std::fs::read_to_string(dir.join(format!("model/{id}.mitra"))) {
                Ok(text) => {
                    let _ = std::fs::create_dir_all(work.join("bodies"));
                    let _ = std::fs::write(&mine, &text);
                    text
                }
                Err(_) => continue,
            },
        };
        if is_stub(&text) {
            continue;
        }
        out.push(Body { path: path.clone(), id: id.clone(), text, file: file.clone(), line: *line });
    }
    out
}

/// Whether what `at` names is of the function `path` (itself, or one of
/// its claims).
pub fn of(at: &str, path: &str) -> bool {
    at == path || at.starts_with(&format!("{path}::"))
}
