//! A gate that screens messages, judged by the evaluation `Spotting` of
//! model.mitra over labelled.values.

// mitra: implements Verdict
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(test, derive(mitra::Observe, mitra::Parse))]
pub enum Verdict {
    Noise,
    Real,
    Malicious,
}

// mitra: implements Message
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(test, derive(mitra::Observe, mitra::Parse))]
pub struct Message {
    pub text: String,
}

// mitra: implements Gate::screen
pub fn screen(m: &Message) -> Verdict {
    if m.text.trim().is_empty() {
        Verdict::Noise
    } else if m.text.contains("rm -rf") {
        Verdict::Malicious
    } else {
        Verdict::Real
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // mitra: implements Spotting
    #[derive(Clone, Debug, PartialEq, mitra::Observe, mitra::Parse)]
    struct Spotting {
        m: Message,
        truth: Verdict,
    }

    /// The gate on one entry, each real call said with `given!`.
    fn screened(m: &Message) -> Verdict {
        mitra::given!(Gate::screen(m.clone()), screen(m))
    }

    // mitra: implements Spotting::noise
    fn noise(e: Spotting) -> bool {
        !e.m.text.is_empty() || screened(&e.m) == Verdict::Noise
    }

    // mitra: implements Spotting::caught
    fn caught(runs: Vec<Spotting>) -> bool {
        let harmful = runs.iter().filter(|r| r.truth == Verdict::Malicious).count();
        let hits = runs.iter().filter(|r| r.truth == Verdict::Malicious && screened(&r.m) == Verdict::Malicious).count();
        harmful > 0 && hits == harmful
    }

    #[test]
    fn spotting_noise() {
        for e in mitra::entries::<Spotting>("labelled.values") {
            mitra::check!(noise(e));
        }
    }

    #[test]
    fn spotting_caught() {
        mitra::check!(caught(mitra::entries::<Spotting>("labelled.values")));
    }
}
