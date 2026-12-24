//! Your code: what the program reads and tells, on the rules' own types.

use app_rules::{Judged, Level, Plan};

/// The plan someone posts.
// mitra: implements Web::posted
pub fn posted(target: i64) -> Plan {
    Plan { target, steps: vec![target], level: Level::High(target) }
}

/// Tells who posted it.
// mitra: implements Web::tell
pub fn tell(j: Judged) -> bool {
    println!("accepted: {}{}", j.ok, j.why);
    true
}
