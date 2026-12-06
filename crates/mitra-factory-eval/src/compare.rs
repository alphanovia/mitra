//! The comparison agent: two models, nothing else; each change judged
//! same, stronger, weaker or new, then a verdict.

use crate::{run_with, scratch, tail, walk};
use serde::Serialize;
use std::path::Path;

pub const PROMPT: &str = include_str!("compare.md");

/// What a Claude Code session started here must not inherit from a Claude
/// Code session the evaluation runs in.
const NESTED: [&str; 2] = ["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT"];

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Compared {
    /// stable, improved, worse or mixed; `unknown` when none was said.
    pub verdict: String,
    pub text: String,
    pub tokens: i64,
}

/// The verdict of the last `VERDICT:` line.
pub fn verdict(text: &str) -> Option<String> {
    let clean = |l: &str| l.trim().trim_matches(['*', '`', '#', ' ']).to_string();
    let line = text.lines().map(clean).rev().find(|l| l.starts_with("VERDICT:"))?;
    let v = line["VERDICT:".len()..].trim().trim_matches(['*', '`', '.', ' ']).to_lowercase();
    ["stable", "improved", "worse", "mixed"].contains(&v.as_str()).then_some(v)
}

/// Claude Code's command line: print mode, JSON out, no session kept, none
/// of the user's own setup, and only the tools that read.
pub fn claude_args() -> Vec<String> {
    let tools = ["Read", "Glob", "Grep"];
    let mut a: Vec<String> =
        ["-p", "--output-format", "json", "--no-session-persistence", "--safe-mode", "--strict-mcp-config", "--permission-mode", "dontAsk"]
            .iter()
            .map(|s| s.to_string())
            .collect();
    a.extend(["--tools".to_string(), tools.join(",")]);
    a.push("--allowedTools".to_string());
    a.extend(tools.iter().map(|s| s.to_string()));
    a
}

/// The `.mitra` files and mitra.toml of a model folder, copied.
fn model_copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for p in walk(from) {
        if p.ends_with(".mitra") || p.ends_with("mitra.toml") {
            let dest = to.join(&p);
            std::fs::create_dir_all(dest.parent().unwrap_or(to))?;
            std::fs::copy(from.join(&p), dest)?;
        }
    }
    Ok(())
}

/// The agent run on two models, in a folder that holds only them.
pub fn compare(old: &Path, new: &Path, claude: &str) -> Result<Compared, String> {
    let dir = scratch("compare");
    model_copy(old, &dir.join("requested")).map_err(|e| format!("cannot copy {}: {e}", old.display()))?;
    model_copy(new, &dir.join("output")).map_err(|e| format!("cannot copy {}: {e}", new.display()))?;
    let args = claude_args();
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = run_with(&dir, claude, &refs, &NESTED, Some(PROMPT));
    let _ = std::fs::remove_dir_all(&dir);
    let v: serde_json::Value =
        serde_json::from_str(ran.out.trim()).map_err(|e| format!("claude said nothing readable ({e}): {}", tail(&format!("{}{}", ran.out, ran.err), 20)))?;
    let text = v["result"].as_str().unwrap_or_default().to_string();
    if v["is_error"].as_bool().unwrap_or(true) {
        return Err(format!("claude failed: {text}"));
    }
    let n = |k: &str| v["usage"][k].as_i64().unwrap_or(0);
    Ok(Compared {
        verdict: verdict(&text).unwrap_or_else(|| "unknown".into()),
        text,
        tokens: n("input_tokens") + n("output_tokens") + n("cache_creation_input_tokens"),
    })
}
