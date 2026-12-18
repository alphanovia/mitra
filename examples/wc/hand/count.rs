//! wc's opaque functions written by hand, for `mitra generate --code
//! examples/wc/hand`: tied, they are linked into the generated program
//! instead of generated. Only `mitra-std`'s types are used.

use mitra_std::BigInt;

// mitra: implements Wc::lines
pub fn lines(t: String) -> BigInt {
    let newlines = t.bytes().filter(|b| *b == b'\n').count();
    let last = !t.is_empty() && !t.ends_with('\n');
    BigInt::from(newlines + usize::from(last))
}

// mitra: implements Wc::shown
pub fn shown(n: BigInt) -> String {
    format!("{n}\n")
}
