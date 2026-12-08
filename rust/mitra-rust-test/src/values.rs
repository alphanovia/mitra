//! Values read as Mitra writes them: the inverse of `Observe`, for an
//! evaluation's entries in a file of Mitra values (one per line, blank
//! lines and `//` lines aside), which the model reads too.
//!
//! `mitra::entries::<Spotting>("labelled.values")` reads such a file into
//! the test's own type; derive `Parse` for it as for `Observe`
//! (`#[cfg_attr(test, derive(mitra::Observe, mitra::Parse))]`). A line
//! that is no value of the type stops the test, naming the file and line:
//! an evaluation never runs on fewer entries than its file holds.

/// A value as Mitra writes it, before it is read as a Rust type.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i128),
    Truth(bool),
    Char(char),
    Text(String),
    /// `[a, b]`.
    Seq(Vec<Value>),
    /// `(a, b)`, its labels when written: `(sum: 3, n: 2)`.
    Tuple(Vec<(Option<String>, Value)>),
    /// `Name { a: 1, b: true }`, the name as written, path and all.
    Record(String, Vec<(String, Value)>),
    /// `V`, `V(1, 2)`, `E::V(1)`: the variant's name, its path dropped.
    Variant(String, Vec<Value>),
}

impl Value {
    /// The name, the path before it dropped: `Gate::Message` is `Message`.
    fn last(name: &str) -> &str {
        name.rsplit("::").next().unwrap_or(name)
    }
    /// What it is, for messages.
    pub fn kind(&self) -> String {
        match self {
            Value::Int(_) => "a number".to_string(),
            Value::Truth(_) => "a truth".to_string(),
            Value::Char(_) => "a char".to_string(),
            Value::Text(_) => "a text".to_string(),
            Value::Seq(_) => "a sequence".to_string(),
            Value::Tuple(_) => "a tuple".to_string(),
            Value::Record(n, _) => format!("a record `{n}`"),
            Value::Variant(n, _) => format!("the variant `{n}`"),
        }
    }
    /// The fields of a record named `name` (its path aside).
    pub fn fields(&self, name: &str) -> Result<&[(String, Value)], String> {
        match self {
            Value::Record(n, fields) if Self::last(n) == name => Ok(fields),
            v => Err(format!("expected a record `{name}`, found {}", v.kind())),
        }
    }
    /// The field `field` of a record's fields.
    pub fn field<'v>(fields: &'v [(String, Value)], record: &str, field: &str) -> Result<&'v Value, String> {
        fields
            .iter()
            .find(|(n, _)| n == field)
            .map(|(_, v)| v)
            .ok_or_else(|| format!("the record `{record}` has no field `{field}`"))
    }
    /// The variant's name and values.
    pub fn variant(&self) -> Result<(&str, &[Value]), String> {
        match self {
            Value::Variant(n, vs) => Ok((Self::last(n), vs)),
            // `Name` alone reads as a unit record or a unit variant.
            Value::Record(n, fs) if fs.is_empty() => Ok((Self::last(n), &[])),
            v => Err(format!("expected a variant, found {}", v.kind())),
        }
    }
}

/// A Rust value read from a Mitra value: derive it with
/// `#[derive(mitra::Parse)]` for structs with named fields and enums.
pub trait Parse: Sized {
    fn parse(v: &Value) -> Result<Self, String>;
}

macro_rules! parse_int {
    ($($t:ty),*) => {$(
        impl Parse for $t {
            fn parse(v: &Value) -> Result<Self, String> {
                match v {
                    Value::Int(n) => <$t>::try_from(*n).map_err(|_| format!("{n} does not fit `{}`", stringify!($t))),
                    v => Err(format!("expected a number, found {}", v.kind())),
                }
            }
        }
    )*};
}
parse_int!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

impl Parse for bool {
    fn parse(v: &Value) -> Result<Self, String> {
        match v {
            Value::Truth(b) => Ok(*b),
            v => Err(format!("expected a truth, found {}", v.kind())),
        }
    }
}
impl Parse for char {
    fn parse(v: &Value) -> Result<Self, String> {
        match v {
            Value::Char(c) => Ok(*c),
            v => Err(format!("expected a char, found {}", v.kind())),
        }
    }
}
impl Parse for String {
    fn parse(v: &Value) -> Result<Self, String> {
        match v {
            Value::Text(s) => Ok(s.clone()),
            v => Err(format!("expected a text, found {}", v.kind())),
        }
    }
}
impl<T: Parse> Parse for Vec<T> {
    fn parse(v: &Value) -> Result<Self, String> {
        match v {
            Value::Seq(vs) => vs.iter().map(T::parse).collect(),
            v => Err(format!("expected a sequence, found {}", v.kind())),
        }
    }
}
impl<T: Parse> Parse for Box<T> {
    fn parse(v: &Value) -> Result<Self, String> {
        T::parse(v).map(Box::new)
    }
}
impl<T: Parse> Parse for Option<T> {
    fn parse(v: &Value) -> Result<Self, String> {
        match v.variant()? {
            ("None", []) => Ok(None),
            ("Some", [x]) => Ok(Some(T::parse(x)?)),
            (n, _) => Err(format!("expected `None` or `Some(…)`, found `{n}`")),
        }
    }
}
impl<T: Parse, E: Parse> Parse for Result<T, E> {
    fn parse(v: &Value) -> Result<Self, String> {
        match v.variant()? {
            ("Ok", [x]) => Ok(Ok(T::parse(x)?)),
            ("Err", [x]) => Ok(Err(E::parse(x)?)),
            (n, _) => Err(format!("expected `Ok(…)` or `Err(…)`, found `{n}`")),
        }
    }
}
macro_rules! parse_tuple {
    ($(($($a:ident $i:tt),*))*) => {$(
        impl<$($a: Parse),*> Parse for ($($a,)*) {
            fn parse(v: &Value) -> Result<Self, String> {
                const N: usize = [$($i),*].len();
                match v {
                    Value::Tuple(vs) if vs.len() == N => Ok(($($a::parse(&vs[$i].1)?,)*)),
                    v => Err(format!("expected a tuple of {}, found {}", N, v.kind())),
                }
            }
        }
    )*};
}
parse_tuple! {
    (A 0, B 1)
    (A 0, B 1, C 2)
    (A 0, B 1, C 2, D 3)
    (A 0, B 1, C 2, D 3, E 4)
}

/// One value, as Mitra writes it.
pub fn value(text: &str) -> Result<Value, String> {
    let mut r = Reader { s: text.as_bytes(), i: 0, text };
    let v = r.value()?;
    r.space();
    match r.i == r.s.len() {
        true => Ok(v),
        false => Err(format!("more after the value, at column {}", r.i + 1)),
    }
}

/// Each value of a file of Mitra values, one per line, as `T`. Blank
/// lines and lines starting `//` are skipped. A line that is not a `T`
/// stops the test, naming the file and the line.
#[track_caller]
pub fn entries<T: Parse>(path: &str) -> Vec<T> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("mitra: cannot read the entries {path}: {e}"));
    let mut out = vec![];
    for (k, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        match value(line).and_then(|v| T::parse(&v)) {
            Ok(t) => out.push(t),
            Err(e) => panic!("mitra: {path}:{}: {e}", k + 1),
        }
    }
    out
}

struct Reader<'t> {
    s: &'t [u8],
    i: usize,
    text: &'t str,
}

impl Reader<'_> {
    fn space(&mut self) {
        while self.i < self.s.len() && (self.s[self.i] as char).is_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.space();
        self.s.get(self.i).copied()
    }
    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            return true;
        }
        false
    }
    fn expect(&mut self, c: u8) -> Result<(), String> {
        match self.eat(c) {
            true => Ok(()),
            false => Err(format!("expected `{}` at column {}", c as char, self.i + 1)),
        }
    }
    fn name(&mut self) -> Option<String> {
        self.space();
        let start = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_') {
            self.i += 1;
        }
        (self.i > start).then(|| self.text[start..self.i].to_string())
    }
    /// A path: `a::b::C`.
    fn path(&mut self) -> Option<String> {
        let mut p = self.name()?;
        while self.s[self.i..].starts_with(b"::") {
            self.i += 2;
            p = format!("{p}::{}", self.name()?);
        }
        Some(p)
    }
    fn list(&mut self, close: u8) -> Result<Vec<(Option<String>, Value)>, String> {
        let mut out = vec![];
        if self.eat(close) {
            return Ok(out);
        }
        loop {
            // `label: value`, in a tuple.
            let save = self.i;
            let label = match self.name() {
                Some(n) if self.peek() == Some(b':') && !self.s[self.i..].starts_with(b"::") => {
                    self.i += 1;
                    Some(n)
                }
                _ => {
                    self.i = save;
                    None
                }
            };
            out.push((label, self.value()?));
            if self.eat(close) {
                return Ok(out);
            }
            self.expect(b',')?;
            if self.eat(close) {
                return Ok(out);
            }
        }
    }
    fn value(&mut self) -> Result<Value, String> {
        let at = self.i + 1;
        match self.peek() {
            None => Err("expected a value, found the end".to_string()),
            Some(b'-') | Some(b'0'..=b'9') => {
                let start = self.i;
                self.i += 1;
                while self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
                    self.i += 1;
                }
                self.text[start..self.i].parse().map(Value::Int).map_err(|e| format!("a number at column {at}: {e}"))
            }
            Some(b'"') => self.text_().map(Value::Text),
            Some(b'\'') => {
                let s = self.quoted(b'\'')?;
                let mut cs = s.chars();
                match (cs.next(), cs.next()) {
                    (Some(c), None) => Ok(Value::Char(c)),
                    _ => Err(format!("a char at column {at} holds one letter")),
                }
            }
            Some(b'[') => {
                self.i += 1;
                Ok(Value::Seq(self.list(b']')?.into_iter().map(|(_, v)| v).collect()))
            }
            Some(b'(') => {
                self.i += 1;
                let mut vs = self.list(b')')?;
                match vs.len() {
                    1 if vs[0].0.is_none() => Ok(vs.remove(0).1),
                    _ => Ok(Value::Tuple(vs)),
                }
            }
            Some(_) => {
                let p = self.path().ok_or_else(|| format!("expected a value at column {at}"))?;
                match p.as_str() {
                    "true" => return Ok(Value::Truth(true)),
                    "false" => return Ok(Value::Truth(false)),
                    _ => {}
                }
                if self.eat(b'{') {
                    let mut fields = vec![];
                    if !self.eat(b'}') {
                        loop {
                            let n = self.name().ok_or_else(|| format!("expected a field's name at column {}", self.i + 1))?;
                            self.expect(b':')?;
                            fields.push((n, self.value()?));
                            if self.eat(b'}') {
                                break;
                            }
                            self.expect(b',')?;
                            if self.eat(b'}') {
                                break;
                            }
                        }
                    }
                    return Ok(Value::Record(p, fields));
                }
                if self.peek() == Some(b'(') {
                    self.i += 1;
                    let vs = self.list(b')')?.into_iter().map(|(_, v)| v).collect();
                    return Ok(Value::Variant(p, vs));
                }
                Ok(Value::Variant(p, vec![]))
            }
        }
    }
    fn text_(&mut self) -> Result<String, String> {
        self.quoted(b'"')
    }
    fn quoted(&mut self, q: u8) -> Result<String, String> {
        self.expect(q)?;
        let mut out = String::new();
        let rest = &self.text[self.i..];
        let mut chars = rest.char_indices();
        while let Some((k, c)) = chars.next() {
            match c {
                c if c as u32 == q as u32 => {
                    self.i += k + 1;
                    return Ok(out);
                }
                '\\' => match chars.next() {
                    Some((_, 'n')) => out.push('\n'),
                    Some((_, 't')) => out.push('\t'),
                    Some((_, 'r')) => out.push('\r'),
                    Some((_, '0')) => out.push('\0'),
                    Some((_, c)) => out.push(c),
                    None => break,
                },
                c => out.push(c),
            }
        }
        Err("a quote is not closed".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_observe_writes() {
        let v = value(r#"Spotting { m: Gate::Message { text: "a \"b\"" }, truth: Verdict::Noise, n: -3, xs: [1, 2], t: (a: 1, b: true), c: 'x', o: Some(4) }"#).unwrap();
        let fields = v.fields("Spotting").unwrap();
        assert_eq!(Value::field(fields, "Spotting", "n").unwrap(), &Value::Int(-3));
        assert_eq!(Value::field(fields, "Spotting", "truth").unwrap().variant().unwrap().0, "Noise");
        assert_eq!(Option::<u8>::parse(Value::field(fields, "Spotting", "o").unwrap()).unwrap(), Some(4));
        assert_eq!(String::parse(Value::field(fields.first().map(|f| f.1.fields("Message").unwrap()).unwrap(), "Message", "text").unwrap()).unwrap(), "a \"b\"");
        assert!(value("[1, 2").is_err());
        assert!(value("1 2").is_err());
    }
}
