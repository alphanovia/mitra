//! Every limit of the system, in one place (no magic numbers elsewhere).
//! `Settings` are the operator's limits; `TUNABLES` are what a user may
//! change by voice.

#[derive(Clone, Debug)]
pub struct Settings {
    /// Largest text message accepted, in bytes.
    pub max_message_bytes: usize,
    /// Largest voice message accepted, in bytes.
    pub max_voice_bytes: usize,
    /// Messages a device may have waiting (received, not yet taken up).
    pub max_pending_per_device: usize,
    /// Sends a device may make per `rate_window_ms`.
    pub sends_per_window: usize,
    pub rate_window_ms: u64,
    /// Context windows of the two models, in tokens.
    pub frontier_window: usize,
    pub ours_window: usize,
    /// Tokens kept free in every request for the model's answer.
    pub answer_reserve: usize,
    /// Bytes per token used by the conservative token estimate.
    pub bytes_per_token: usize,
    /// Fixed token overhead counted per turn of a request.
    pub tokens_per_turn: usize,
    /// Most inference steps of one agent loop.
    pub max_agent_steps: usize,
    /// Most tool calls honoured per inference step.
    pub max_calls_per_step: usize,
    pub max_tool_input_bytes: usize,
    /// Tool output is cut to this many bytes before anyone reads it.
    pub max_tool_output_bytes: usize,
    /// Most earlier turns offered to a model as history.
    pub history_max_turns: usize,
    /// Longest a long poll may wait.
    pub max_poll_ms: u64,
    /// Most events returned by one poll.
    pub max_events_per_poll: usize,
    /// How long an approval waits for the owner's yes.
    pub approval_ttl_ms: u64,
    /// Runs of a tool by a person before an input never seen is "unusual".
    pub habit_min_runs: usize,
    /// Network limits.
    pub max_line_bytes: usize,
    pub max_connections: usize,
    pub max_connections_per_ip: usize,
    pub io_timeout_ms: u64,
    pub max_fields_per_line: usize,
    /// Pairing.
    pub pair_code_ttl_ms: u64,
    pub max_pending_pairs: usize,
    pub pair_code_digits: u32,
    pub token_bytes: usize,
    /// Calls for help a paired device may make per window (they skip the
    /// ordinary send limits).
    pub help_per_window: usize,
    /// Help calls accepted per window from callers with no valid token.
    pub unauth_help_per_window: usize,
    /// Explain log page size cap.
    pub log_page_max: usize,
    /// Worker threads of the server binary.
    pub workers: usize,
    /// Characters of a tool result echoed to the user in an outcome line.
    pub outcome_preview_chars: usize,
    /// Characters kept when the "length" tunable is "short".
    pub short_reply_chars: usize,
    /// CLI: default and largest retry count.
    pub cli_default_retries: u32,
    pub cli_max_retries: u32,
    /// CLI: how long it waits for a reply in total.
    pub cli_reply_wait_ms: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            max_message_bytes: 4000,
            max_voice_bytes: 16000,
            max_pending_per_device: 20,
            sends_per_window: 30,
            rate_window_ms: 60_000,
            frontier_window: 8000,
            ours_window: 2400,
            answer_reserve: 300,
            bytes_per_token: 3,
            tokens_per_turn: 4,
            max_agent_steps: 6,
            max_calls_per_step: 4,
            max_tool_input_bytes: 400,
            max_tool_output_bytes: 4000,
            history_max_turns: 40,
            max_poll_ms: 30_000,
            max_events_per_poll: 100,
            approval_ttl_ms: 10 * 60_000,
            habit_min_runs: 3,
            max_line_bytes: 96 * 1024,
            max_connections: 64,
            max_connections_per_ip: 16,
            io_timeout_ms: 10_000,
            max_fields_per_line: 32,
            pair_code_ttl_ms: 10 * 60_000,
            max_pending_pairs: 16,
            pair_code_digits: 6,
            token_bytes: 24,
            unauth_help_per_window: 5,
            help_per_window: 10,
            log_page_max: 500,
            workers: 4,
            outcome_preview_chars: 120,
            short_reply_chars: 160,
            cli_default_retries: 3,
            cli_max_retries: 10,
            cli_reply_wait_ms: 120_000,
        }
    }
}

/// Upper bound of the fixed system text the harness puts in a request to
/// our model, in tokens. Checked by a unit test against the real prompts.
pub const OURS_SYSTEM_BUDGET: usize = 120;

impl Settings {
    /// Settings must make every request we can build fit its window.
    pub fn validate(&self) -> Result<(), String> {
        let msg_tokens = self.max_message_bytes.div_ceil(self.bytes_per_token) + 1 + self.tokens_per_turn;
        // A judge request: system + the message (+ a short call description for on-ask).
        let call_tokens = (self.max_tool_input_bytes + 64).div_ceil(self.bytes_per_token) + 1 + self.tokens_per_turn;
        let need = OURS_SYSTEM_BUDGET + msg_tokens + call_tokens + self.answer_reserve;
        if need > self.ours_window {
            return Err(format!("ours_window {} too small for one message ({} needed)", self.ours_window, need));
        }
        let out_tokens = self.max_tool_output_bytes.div_ceil(self.bytes_per_token) + 1 + self.tokens_per_turn;
        if OURS_SYSTEM_BUDGET + out_tokens + self.answer_reserve > self.ours_window {
            return Err("ours_window too small to screen one tool output".into());
        }
        if need + 400 > self.frontier_window {
            return Err("frontier_window too small for one message and the tool list".into());
        }
        if self.max_agent_steps == 0 || self.max_calls_per_step == 0 {
            return Err("agent loop limits must be at least 1".into());
        }
        if self.max_voice_bytes > self.max_line_bytes / 3 || self.max_message_bytes > self.max_line_bytes / 3 {
            return Err("max_line_bytes must hold a percent-encoded message".into());
        }
        Ok(())
    }
}

/// A user-changeable setting.
pub struct Tunable {
    pub name: &'static str,
    pub default: &'static str,
    pub allowed: &'static [&'static str],
    pub about: &'static str,
}

pub const TUNABLES: &[Tunable] = &[
    Tunable {
        name: "speak",
        default: "auto",
        allowed: &["auto", "always", "never"],
        about: "whether replies are spoken (auto: when you spoke)",
    },
    Tunable {
        name: "length",
        default: "full",
        allowed: &["full", "short"],
        about: "how long replies are",
    },
    Tunable {
        name: "retries",
        default: "3",
        allowed: &["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10"],
        about: "how many times the CLI retries a send",
    },
];

pub fn tunable(name: &str) -> Option<&'static Tunable> {
    TUNABLES.iter().find(|t| t.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_are_valid() {
        Settings::default().validate().unwrap();
    }
    #[test]
    fn tiny_window_is_rejected() {
        let s = Settings { ours_window: 500, ..Settings::default() };
        assert!(s.validate().is_err());
    }
    #[test]
    fn retries_tunable_matches_cli_max() {
        let s = Settings::default();
        let t = tunable("retries").unwrap();
        assert_eq!(t.allowed.len() as u32, s.cli_max_retries + 1);
        assert!(t.allowed.contains(&t.default));
    }
}
