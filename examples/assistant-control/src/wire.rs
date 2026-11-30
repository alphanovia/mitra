//! The one record format used on the network and in the journals:
//! `kind key=value key=value` on one line, values percent-encoded bytes.
//! Strict parse: no duplicate keys, bounded field count, keys `[a-z0-9_]`.

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rec {
    pub kind: String,
    pub fields: Vec<(String, Vec<u8>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireError(pub String);

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

fn plain(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'~' | b'/' | b':' | b'#')
}

pub fn enc(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if plain(b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn dec(s: &str) -> Result<Vec<u8>, WireError> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if i + 3 > b.len() {
                return Err(WireError("truncated escape".into()));
            }
            if !b[i + 1].is_ascii_hexdigit() || !b[i + 2].is_ascii_hexdigit() {
                return Err(WireError("bad escape".into()));
            }
            let h = std::str::from_utf8(&b[i + 1..i + 3]).map_err(|_| WireError("bad escape".into()))?;
            let v = u8::from_str_radix(h, 16).map_err(|_| WireError("bad escape".into()))?;
            out.push(v);
            i += 3;
        } else if plain(b[i]) {
            out.push(b[i]);
            i += 1;
        } else {
            return Err(WireError(format!("unescaped byte {}", b[i])));
        }
    }
    Ok(out)
}

fn valid_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 32 && k.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

impl Rec {
    pub fn new(kind: &str) -> Rec {
        Rec { kind: kind.to_string(), fields: Vec::new() }
    }
    /// Adds a field; replaces an existing one of the same key.
    pub fn with(mut self, k: &str, v: impl AsRef<[u8]>) -> Rec {
        self.set(k, v);
        self
    }
    pub fn set(&mut self, k: &str, v: impl AsRef<[u8]>) {
        debug_assert!(valid_key(k));
        if let Some(f) = self.fields.iter_mut().find(|f| f.0 == k) {
            f.1 = v.as_ref().to_vec();
        } else {
            self.fields.push((k.to_string(), v.as_ref().to_vec()));
        }
    }
    pub fn with_num(self, k: &str, v: u64) -> Rec {
        self.with(k, v.to_string())
    }
    pub fn get(&self, k: &str) -> Option<&[u8]> {
        self.fields.iter().find(|f| f.0 == k).map(|f| f.1.as_slice())
    }
    pub fn str(&self, k: &str) -> Option<&str> {
        self.get(k).and_then(|v| std::str::from_utf8(v).ok())
    }
    pub fn s(&self, k: &str) -> String {
        self.str(k).unwrap_or("").to_string()
    }
    pub fn num(&self, k: &str) -> Option<u64> {
        let s = self.str(k)?;
        if s.is_empty() || s.len() > 20 || !s.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        s.parse().ok()
    }
    pub fn to_line(&self) -> String {
        let mut out = enc(self.kind.as_bytes());
        for (k, v) in &self.fields {
            out.push(' ');
            out.push_str(k);
            out.push('=');
            out.push_str(&enc(v));
        }
        out
    }
    pub fn parse(line: &str, max_fields: usize) -> Result<Rec, WireError> {
        let line = line.strip_suffix('\n').unwrap_or(line);
        let line = line.strip_suffix('\r').unwrap_or(line);
        let mut parts = line.split(' ');
        let kind_raw = parts.next().ok_or_else(|| WireError("empty".into()))?;
        let kind = String::from_utf8(dec(kind_raw)?).map_err(|_| WireError("kind not utf8".into()))?;
        if !valid_key(&kind) {
            return Err(WireError("bad kind".into()));
        }
        let mut rec = Rec::new(&kind);
        for p in parts {
            if rec.fields.len() >= max_fields {
                return Err(WireError("too many fields".into()));
            }
            let (k, v) = p.split_once('=').ok_or_else(|| WireError("field without =".into()))?;
            if !valid_key(k) {
                return Err(WireError("bad key".into()));
            }
            if rec.get(k).is_some() {
                return Err(WireError(format!("duplicate key {}", k)));
            }
            rec.fields.push((k.to_string(), dec(v)?));
        }
        Ok(rec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_any_bytes() {
        let all: Vec<u8> = (0..=255u8).collect();
        let r = Rec::new("send").with("body", &all).with("t", "a b=c%\n");
        let line = r.to_line();
        assert!(!line.contains('\n'));
        assert_eq!(Rec::parse(&line, 8).unwrap(), r);
    }
    #[test]
    fn rejects_duplicates_and_junk() {
        assert!(Rec::parse("send token=a token=b", 8).is_err());
        assert!(Rec::parse("send token=a%2", 8).is_err());
        assert!(Rec::parse("send token=a%", 8).is_err());
        assert!(Rec::parse("send token=%zz", 8).is_err());
        assert!(Rec::parse("send token=%+F", 8).is_err());
        assert!(Rec::parse("send Token=a", 8).is_err());
        assert!(Rec::parse("send a=1 b=2 c=3", 2).is_err());
        assert!(Rec::parse("send a=\u{1b}", 2).is_err());
        assert!(Rec::parse("", 2).is_err());
    }
    #[test]
    fn num_is_strict() {
        let r = Rec::new("x").with("a", "+5").with("b", "007").with("c", "99999999999999999999999");
        assert_eq!(r.num("a"), None);
        assert_eq!(r.num("b"), Some(7));
        assert_eq!(r.num("c"), None);
    }
}
