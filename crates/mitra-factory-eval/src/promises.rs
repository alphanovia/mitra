//! A model's promises, as written, and those lost between two models: the
//! same reading as the factory's (crates/mitra-factory/src/mitra.rs),
//! copied, so the evaluation depends on no factory code.

use std::collections::BTreeMap;
use std::path::Path;

/// Every claim, ensure and require of the `.mitra` files under a folder,
/// as written from its keyword to its `;`, comments out and whitespace
/// made single, counted.
pub fn promises(dir: &Path) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for p in crate::walk(dir).iter().filter(|p| p.ends_with(".mitra")) {
        let text = std::fs::read_to_string(dir.join(p)).unwrap_or_default();
        for s in statements(&text) {
            *out.entry(s).or_insert(0) += 1;
        }
    }
    out
}

/// The promises of `old` that `new` no longer states, or states fewer
/// times, in order.
pub fn lost(old: &BTreeMap<String, usize>, new: &BTreeMap<String, usize>) -> Vec<String> {
    let mut gone = vec![];
    for (p, n) in old {
        for _ in new.get(p).copied().unwrap_or(0)..*n {
            gone.push(p.clone());
        }
    }
    gone
}

/// The statements of one file that start with a promise's keyword.
pub fn statements(text: &str) -> Vec<String> {
    let (mut code, mut quoted) = (vec![], vec![]);
    let mut chars = text.chars().peekable();
    let mut string = false;
    while let Some(c) = chars.next() {
        if !string && c == '/' && chars.peek() == Some(&'/') {
            for c in chars.by_ref() {
                if c == '\n' {
                    break;
                }
            }
            code.push('\n');
            quoted.push(false);
            continue;
        }
        if string && c == '\\' {
            code.push(c);
            quoted.push(true);
            if let Some(n) = chars.next() {
                code.push(n);
                quoted.push(true);
            }
            continue;
        }
        if c == '"' {
            string = !string;
        }
        code.push(c);
        quoted.push(string || c == '"');
    }
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = vec![];
    let mut i = 0;
    while i < code.len() {
        let starts = !quoted[i] && (i == 0 || !word(code[i - 1]));
        let kw = ["claim", "ensure", "require"].iter().any(|k| {
            let k: Vec<char> = k.chars().collect();
            starts && code[i..].starts_with(&k) && code.get(i + k.len()).is_some_and(|c| c.is_whitespace())
        });
        if kw {
            let mut j = i;
            while j < code.len() && !(code[j] == ';' && !quoted[j]) {
                j += 1;
            }
            let s: String = code[i..j].iter().collect();
            out.push(s.split_whitespace().collect::<Vec<_>>().join(" "));
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}
