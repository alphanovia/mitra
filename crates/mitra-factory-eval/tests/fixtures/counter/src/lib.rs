// The counter a scripted session writes, tied to tests/fixtures/model.
// `MITRA:` stands for the tag (the session's script writes `mitra:`), so
// no reader takes these ties for the evaluation's own.

// MITRA: implements Counter
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counter {
    pub count: i64,
    pub limit: i64,
}

impl Counter {
    // MITRA: implements Counter::inc
    pub fn inc(self) -> Counter {
        if self.count < self.limit { Counter { count: self.count + 1, ..self } } else { self }
    }

    // MITRA: implements Counter::reset
    pub fn reset(self) -> Counter {
        Counter { count: 0, ..self }
    }
}

impl std::fmt::Display for Counter {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}/{}", self.count, self.limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(count: i64, limit: i64) -> Counter {
        Counter { count, limit }
    }

    // MITRA: supports Counter::bounded
    #[test]
    fn counting_stops_at_the_limit() {
        assert_eq!(c(0, 2).inc().inc().inc(), c(2, 2));
    }

    // MITRA: supports Counter::printable
    #[test]
    fn prints_count_over_limit() {
        assert_eq!(c(1, 2).to_string(), "1/2");
    }
}
