// Verus trial 1: Belnap's four states, `State` of judgement.rs.
//
// The bodies are the crate's own, copied word for word
// (crates/mitra-lang/src/judgement.rs, `impl State`). Verus proves them
// against the claims of judgement.mitra, for every input.
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub enum State {
    Unknown,
    True,
    False,
    Conflict,
}

// What the model's `sides` says: told true, told false.
pub open spec fn sides_of(s: State) -> (bool, bool) {
    match s {
        State::Unknown => (false, false),
        State::True => (true, false),
        State::False => (false, true),
        State::Conflict => (true, true),
    }
}

impl State {
    // judgement::told::back
    pub fn told(told_true: bool, told_false: bool) -> (s: State)
        ensures sides_of(s) == (told_true, told_false),
    {
        match (told_true, told_false) {
            (false, false) => State::Unknown,
            (true, false) => State::True,
            (false, true) => State::False,
            (true, true) => State::Conflict,
        }
    }

    pub fn sides(self) -> (p: (bool, bool))
        ensures p == sides_of(self),
    {
        (
            matches!(self, State::True | State::Conflict),
            matches!(self, State::False | State::Conflict),
        )
    }

    pub fn and(self, other: State) -> (z: State)
        ensures
            // judgement::and::false_wins
            (sides_of(self).1 || sides_of(other).1) == sides_of(z).1,
            // judgement::and::true_needs_both
            !sides_of(z).0 || (sides_of(self).0 && sides_of(other).0),
    {
        let ((a, b), (c, d)) = (self.sides(), other.sides());
        State::told(a && c, b || d)
    }

    pub fn join(self, other: State) -> (z: State)
        ensures
            // judgement::join::keeps
            sides_of(self).0 ==> sides_of(z).0,
            sides_of(self).1 ==> sides_of(z).1,
            sides_of(other).0 ==> sides_of(z).0,
            sides_of(other).1 ==> sides_of(z).1,
    {
        let ((a, b), (c, d)) = (self.sides(), other.sides());
        State::told(a || c, b || d)
    }

    // `impl Not for State`
    pub fn not(self) -> (z: State)
        ensures
            // judgement::negate::swaps
            sides_of(z).0 == sides_of(self).1,
            sides_of(z).1 == sides_of(self).0,
    {
        let (t, f) = self.sides();
        State::told(f, t)
    }
}

fn main() {}

} // verus!
