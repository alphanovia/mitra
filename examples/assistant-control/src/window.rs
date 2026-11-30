//! Promise 9: every request to a model, with a reserve for the answer,
//! fits that model's window. History is added newest first while it fits;
//! old tool outputs inside the loop are shrunk before giving up.

use crate::types::*;

pub const DROPPED_OUTPUT: &str = "[older tool output left out to fit the window]";

#[derive(Debug)]
pub struct Fitted {
    pub req: ModelRequest,
    pub history_used: usize,
    pub outputs_dropped: usize,
}

#[allow(clippy::too_many_arguments)]
pub fn fit(
    rule: TokenRule,
    window: usize,
    reserve: usize,
    purpose: Purpose,
    system: &str,
    tools: Vec<ToolSpec>,
    history: &[Turn],
    tail: &[Turn],
    max_history: usize,
) -> Result<Fitted, String> {
    let mut req = ModelRequest { purpose, system: system.to_string(), tools, turns: tail.to_vec(), reserve };
    let budget = window.saturating_sub(reserve);
    let mut dropped = 0;
    let mut i = 0;
    while rule.request(&req) > budget {
        // shrink the oldest tool output not yet shrunk
        let mut changed = false;
        while i < req.turns.len() {
            if let Turn::ToolResult { text, .. } = &mut req.turns[i] {
                if text != DROPPED_OUTPUT {
                    *text = DROPPED_OUTPUT.to_string();
                    dropped += 1;
                    changed = true;
                    i += 1;
                    break;
                }
            }
            i += 1;
        }
        if !changed {
            return Err(format!(
                "the request needs {} tokens but the window holds {} with {} kept for the answer",
                rule.request(&req) + reserve,
                window,
                reserve
            ));
        }
    }
    let mut used = 0;
    let mut cost = rule.request(&req);
    let mut picked: Vec<Turn> = Vec::new();
    for t in history.iter().rev().take(max_history) {
        let c = rule.turn(t);
        if cost + c > budget {
            break;
        }
        cost += c;
        picked.push(t.clone());
        used += 1;
    }
    // never start the history with a reply whose question was cut
    while matches!(picked.last(), Some(Turn::Assistant { .. })) {
        picked.pop();
        used -= 1;
    }
    picked.reverse();
    picked.extend(req.turns);
    req.turns = picked;
    debug_assert!(rule.request(&req) + reserve <= window);
    Ok(Fitted { req, history_used: used, outputs_dropped: dropped })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn u(s: &str) -> Turn {
        Turn::User(s.into())
    }
    fn a(s: &str) -> Turn {
        Turn::Assistant { text: s.into(), calls: vec![] }
    }
    #[test]
    fn long_history_is_cut_newest_kept() {
        let rule = TokenRule::default();
        let mut hist = Vec::new();
        for i in 0..1000 {
            hist.push(u(&format!("question {i} {}", "x".repeat(50))));
            hist.push(a(&format!("answer {i} {}", "y".repeat(50))));
        }
        let f = fit(rule, 1000, 100, Purpose::Answer, "sys", vec![], &hist, &[u("now")], 10_000).unwrap();
        assert!(rule.request(&f.req) + 100 <= 1000);
        assert!(f.history_used > 0 && f.history_used < 2000);
        assert!(matches!(f.req.turns.first(), Some(Turn::User(_))));
        assert_eq!(f.req.turns.last(), Some(&u("now")));
        assert!(f.req.turns[f.req.turns.len() - 2].text().contains("answer 999"));
    }
    #[test]
    fn tool_outputs_shrink_then_give_up() {
        let rule = TokenRule::default();
        let tail = vec![
            u("q"),
            Turn::ToolResult { tool: "web".into(), text: "z".repeat(3000) },
            Turn::ToolResult { tool: "web".into(), text: "z".repeat(300) },
        ];
        let f = fit(rule, 600, 100, Purpose::Agent, "s", vec![], &[], &tail, 10).unwrap();
        assert_eq!(f.outputs_dropped, 1);
        assert!(fit(rule, 50, 40, Purpose::Agent, "s", vec![], &[], &[u(&"q".repeat(900))], 10).is_err());
    }
}
