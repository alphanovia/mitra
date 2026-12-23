//! Your crate: a house, whose rules are the crate Mitra writes.

use gates::{Access, Door, Who};

/// A house and its doors.
pub struct House {
    pub doors: Vec<Door>,
}

impl House {
    /// Whether `who`, knocking at the door of this name, is let in.
    pub fn lets_in(&self, who: &Who, name: &str) -> bool {
        self.doors.iter().any(|d| d.name == name && Access::opens(who.clone(), d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The house the tests stand at: an open hall and a locked cellar.
    // mitra: implements House::knock
    fn knock(who: &Who, door: &str) -> bool {
        let door_of = |name: &str, locked| Door { name: name.to_string(), locked };
        House { doors: vec![door_of("hall", false), door_of("cellar", true)] }.lets_in(who, door)
    }

    /// Whether the house does what the row asks, seen by `mitra explain`.
    // mitra: implements Access::let_in
    fn let_in(who: Who, door: &str, want: bool) -> bool {
        mitra::given!(House::knock(who, door), knock(&who, door)) == want
    }

    #[test]
    fn the_house_lets_in_whom_the_rules_do() {
        let ada = || Who::Guest { name: "Ada".to_string(), nights: 2 };
        mitra::check!(let_in(Who::Owner, "cellar", true));
        mitra::check!(let_in(ada(), "hall", true));
        mitra::check!(let_in(ada(), "cellar", false));
        mitra::check!(let_in(Who::Stranger, "hall", false));
    }
}
