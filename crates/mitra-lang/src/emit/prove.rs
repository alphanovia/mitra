//! What `mitra generate` writes for Verus, a prover of Rust (`[generate]
//! prove = true`): each claim of a function compiled from its body as an
//! `ensures` on the Rust written (`#[verus_spec(…)]`), which Verus proves
//! for every input. The attributes are nothing to an ordinary build.
//!
//! A claim is written only where Verus's meaning of the text is the
//! model's: `integer` is its `int`, a sequence its `Seq`. Arithmetic on
//! machine integers is not (`+` is exact there, and may have no value in
//! the model). What a claim calls is written as a `spec fn`, from the
//! model's body. Anything else is left out, said with why: that claim is
//! tested, as it is without Verus.
//!
//! A function with a loop is left out: Verus asks what each turn keeps.

use super::*;

/// What is written for Verus, and what is not, with why.
#[derive(Default)]
pub(super) struct Written {
    /// Each function proved, by its path: the attribute above it, and
    /// what its body starts with.
    pub(super) functions: BTreeMap<String, (String, String)>,
    /// The types they read, by their name in the model: whether each is
    /// compared by its fields (Verus's `Structural`).
    pub(super) types: BTreeMap<String, bool>,
    /// The `spec fn`s and the facts Mitra states, a `verus!` block.
    pub(super) block: String,
    pub(super) proofs: Vec<Proof>,
    pub(super) left: Vec<(String, String, String)>,
}

/// Why a form is not written.
type Not<T> = Result<T, String>;

struct Prover<'a, 'b> {
    cx: &'b mut Cx<'a>,
    /// The functions that can stand under Verus, their Rust, or why not.
    bodies: BTreeMap<String, Not<(String, String)>>,
    /// The functions being read: one met again calls itself.
    open: Vec<String>,
    /// Each `spec fn`, by the path of its function: its text, or why not.
    specs: BTreeMap<String, Not<String>>,
    /// The Rust types of items whose lists' lengths a body narrows.
    lengths: BTreeSet<String>,
    types: BTreeMap<String, bool>,
    /// The Verus text of each name in scope.
    names: Vec<(String, String)>,
    /// How many names were made: each is new, so none hides another.
    made: usize,
    /// Inside a quantifier: a `let` is written in place, as Verus looks
    /// for `xs@[k]` there and not through a `let`.
    quantified: bool,
}

/// What to write for the functions of `plan` compiled from their body.
pub(super) fn written(cx: &mut Cx, plan: &Plan) -> Written {
    let mut p = Prover {
        cx,
        bodies: BTreeMap::new(),
        open: vec![],
        specs: BTreeMap::new(),
        lengths: BTreeSet::new(),
        types: BTreeMap::new(),
        names: vec![],
        made: 0,
        quantified: false,
    };
    let mut out = Written::default();
    let compiled: BTreeSet<&str> = plan.steps.iter().filter(|s| s.way == Way::Compile).map(|s| s.path.as_str()).collect();
    // The claims of each function, and those that can be asked.
    let mut asked: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for step in &plan.steps {
        if step.way == Way::Test {
            continue;
        }
        let Some((_, f)) = p.function(&step.path) else { continue };
        for claim in &f.claims {
            let it = match compiled.contains(step.path.as_str()) {
                true => p.body(&step.path).and_then(|(sig, _)| p.ensures(&f, &sig, &claim.holds)),
                false => Err("its code is not compiled from the model".to_string()),
            };
            match it {
                Ok(text) => asked.entry(step.path.clone()).or_default().push((claim.name.clone(), text)),
                Err(why) => out.left.push((step.path.clone(), claim.name.clone(), why)),
            }
        }
    }
    // What their bodies call is under Verus too, and says it gives what
    // its body in the model gives, when that can be said.
    let mut reached: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut next: Vec<String> = asked.keys().cloned().collect();
    while let Some(path) = next.pop() {
        if reached.contains_key(&path) {
            continue;
        }
        let calls: Vec<String> = p.function(&path).and_then(|(_, f)| f.body.as_ref().map(calls)).unwrap_or_default();
        next.extend(calls.iter().cloned());
        reached.insert(path, calls);
    }
    let called: BTreeSet<String> = reached.values().flatten().cloned().collect();
    for (path, calls) in reached {
        let (Some((_, f)), Ok((sig, _))) = (p.function(&path), p.body(&path)) else { continue };
        let gives = result_name(&f);
        let claims = asked.remove(&path).unwrap_or_default();
        let mut lines: Vec<String> = vec![];
        if called.contains(&path) && p.spec(&path).is_ok() {
            let args: Vec<String> = f.takes.iter().map(|(n, t)| input(&sig, n, t)).collect();
            let eq = if matches!(f.gives.1, Type::Seq(_)) { "=~=" } else { "==" };
            lines.push(format!("{gives} {eq} {}({}), // what its body gives", task_id(&path), args.join(", ")));
        }
        lines.extend(claims.iter().map(|(name, text)| format!("{}, // claim `{name}`", text.replace('\n', "\n        "))));
        let above = match lines.is_empty() {
            true => "    #[verus_spec]\n".to_string(),
            false => format!("    #[verus_spec({gives} => ensures\n{}    )]\n", lines.iter().map(|l| format!("        {l}\n")).collect::<String>()),
        };
        let first: String = p.narrowed(&f).into_iter().map(|(n, item)| format!("proof! {{ length_fits_{item}({n}); }} ")).collect();
        out.functions.insert(path.clone(), (above, first));
        let (part, _) = path.rsplit_once("::").unwrap_or(("", &path));
        out.proofs.push(Proof {
            rust: format!("{}::{}", p.cx.name(part), ident(strip_instance(&f.name))),
            path,
            claims: claims.into_iter().map(|(name, _)| name).collect(),
            calls,
        });
    }
    let mut block = String::new();
    for item in &p.lengths {
        let bytes = match item.as_str() {
            "bool" => 1,
            other => other[1..].parse::<u32>().unwrap_or(8) / 8,
        };
        block.push_str(&format!(
            "// Not proved, stated by Mitra: no list of Rust is longer than isize::MAX bytes.\npub axiom fn length_fits_{item}(xs: &[{item}])\n    ensures xs@.len() * {bytes} <= isize::MAX;\n\n"
        ));
    }
    for text in p.specs.values().flatten() {
        block.push_str(text);
        block.push('\n');
    }
    if !block.is_empty() {
        out.block = format!("// What the lines for Verus call: the bodies of the model, as Verus reads them.\nverus! {{\n\n{}\n\n}}\n", block.trim_end());
    }
    if !out.functions.is_empty() {
        out.types = p.types;
    }
    out
}

/// Where the arms of a `match` begin, follow each other and end, until
/// it is laid out.
const IN: char = '\u{E001}';
const NEXT: char = '\u{E002}';
const OUT: char = '\u{E003}';

/// `text` on one line, or, when that is long, an arm of a `match` a line:
/// no formatter lays out what is in an attribute or a macro.
fn laid(text: &str) -> String {
    let line = text.replace([IN, NEXT, OUT], " ");
    if line.chars().count() <= 100 {
        return line;
    }
    let mut depth = 0;
    let mut out = String::new();
    for c in text.chars() {
        match c {
            IN => depth += 1,
            OUT => depth -= 1,
            NEXT => {}
            c => {
                out.push(c);
                continue;
            }
        }
        out.push_str(&format!("\n{}", "    ".repeat(depth)));
    }
    out
}

/// The name of what a function gives, in its `ensures`.
fn result_name(f: &Function) -> String {
    ident(&f.gives.0)
}

/// An input as an `ensures` reads it: `&[T]` as its `Seq`, `&T` as the
/// value; named `_x` where the code written never reads it.
fn input(sig: &str, n: &str, t: &Type) -> String {
    if n == "self" {
        return "*self".to_string();
    }
    let name = ident(n);
    let name = match [format!("(_{name}: "), format!(" _{name}: ")].iter().any(|s| sig.contains(s)) {
        true => format!("_{name}"),
        false => name,
    };
    match t {
        Type::Seq(_) => format!("{name}@"),
        _ if sig.contains(&format!("{name}: &")) => format!("*{name}"),
        _ => name,
    }
}

/// The functions an expression calls.
fn calls(e: &Expression<Op>) -> Vec<String> {
    let Expression::Apply(op, args) = e else { return vec![] };
    let mut out: Vec<String> = args.iter().flat_map(|a| calls(&a.body)).collect();
    if let Op::Call(path, _) = op {
        out.push(path.clone());
    }
    out.sort();
    out.dedup();
    out
}

/// The names of lists whose length `e` narrows (`i64::narrow(xs.len())`).
fn narrowed_names(e: &Expression<Op>, inside: bool, out: &mut BTreeSet<String>) {
    let Expression::Apply(op, args) = e else { return };
    if let (true, Op::Len, Some(Expression::Name(n))) = (inside, op, args.first().map(|a| &a.body)) {
        out.insert(n.clone());
    }
    let inside = matches!(op, Op::As(Some(_)) | Op::Narrow(_)) || (inside && matches!(op, Op::Add));
    args.iter().for_each(|a| narrowed_names(&a.body, inside, out));
}

impl Prover<'_, '_> {
    /// The part and the function at `path`, as the model writes it.
    fn function(&self, path: &str) -> Option<(Part, Function)> {
        let (part, name) = path.rsplit_once("::")?;
        let model = self.cx.model;
        let p = model.parts.iter().find(|p| p.name == part)?;
        let f = p.functions.iter().find(|f| f.name == name)?;
        Some((p.clone(), model.generics.written(path).unwrap_or(f).clone()))
    }

    /// The Rust written for the function at `path`, its signature and
    /// code, when Verus can read it.
    fn body(&mut self, path: &str) -> Not<(String, String)> {
        if let Some(known) = self.bodies.get(path) {
            return known.clone();
        }
        if self.open.iter().any(|p| p == path) {
            return Err(format!("`{path}` calls itself: Verus asks what gets smaller at each call"));
        }
        self.open.push(path.to_string());
        let it = self.read_body(path);
        self.open.pop();
        self.bodies.insert(path.to_string(), it.clone());
        it
    }

    fn read_body(&mut self, path: &str) -> Not<(String, String)> {
        let (part, f) = self.function(path).ok_or_else(|| format!("`{path}` is no function of the model"))?;
        let body = f.body.as_ref().ok_or_else(|| format!("`{path}` has no body in the model: its code is not compiled"))?;
        if self.cx.overrides.contains(path) {
            return Err(format!("the code of `{path}` is written instead of compiled"));
        }
        if part.kind != Kind::Subject || std_part(&part) || self.cx.worldly.contains(path) {
            return Err(format!("`{path}` acts on the world, or is of an environment"));
        }
        if part.implements.iter().any(|i| i.functions.contains(&f.name)) {
            return Err(format!("`{path}` is asked by a contract: it is written in the impl of a trait"));
        }
        if !f.params.is_empty() || f.name.contains(['<', '#', '.']) {
            return Err(format!("`{path}` is generic"));
        }
        if self.cx.linked(&part.name).is_some() || self.cx.linked(path).is_some() {
            return Err(format!("`{path}` is of a part tied to your code"));
        }
        self.of_part(&part)?;
        f.takes.iter().try_for_each(|(_, t)| self.held(t))?;
        self.plain(&f.gives.1)?;
        self.runs(body)?;
        // Its Rust, as the library has it; nothing of this reading kept.
        let (refused, checks, labelled, at) =
            (self.cx.refused.len(), self.cx.checks.len(), self.cx.labelled.clone(), std::mem::replace(&mut self.cx.at, path.to_string()));
        let (sig, code) = super::function(self.cx, &f, path, Way::Compile, &mut vec![]);
        let written = self.cx.refused.len() == refused;
        self.cx.refused.truncate(refused);
        self.cx.checks.truncate(checks);
        self.cx.labelled = labelled;
        self.cx.at = at;
        if !written {
            return Err(format!("`{path}` holds a form Mitra does not write"));
        }
        // What Verus knows nothing of: big numbers, copies, closures.
        let unread = [
            ("BigInt", "computes on `integer`, a `BigInt`"),
            (".clone()", "copies a value"),
            (".to_owned()", "copies a value"),
            ("at(", "reads a list at an `integer`"),
            ("(|", "calls a closure"),
        ];
        for (text, what) in unread {
            let found = match text {
                "at(" => code.match_indices("at(").any(|(k, _)| !code[..k].ends_with(|c: char| c.is_alphanumeric() || c == '_')),
                text => code.contains(text),
            };
            if found {
                return Err(format!("the Rust of `{path}` {what}, which Verus does not read"));
            }
        }
        for (_, item) in self.narrowed(&f) {
            self.lengths.insert(item);
        }
        Ok((sig, code))
    }

    /// The lists `f` takes whose length its body narrows, each with the
    /// Rust type of its items, one that takes room (a list of an empty
    /// type can be longer).
    fn narrowed(&mut self, f: &Function) -> Vec<(String, String)> {
        let mut names = BTreeSet::new();
        f.body.iter().for_each(|b| narrowed_names(b, false, &mut names));
        let items = f.takes.iter().filter(|(n, _)| names.contains(n));
        items
            .filter_map(|(n, t)| match t {
                Type::Seq(item) if matches!(**item, Type::Truth | Type::Machine(_) | Type::Byte) => Some((ident(n), ty(self.cx, item))),
                _ => None,
            })
            .collect()
    }

    /// Whether the forms of a body are those Verus reads as Rust runs
    /// them, and what it calls is under Verus too.
    fn runs(&mut self, e: &Expression<Op>) -> Not<()> {
        let Expression::Apply(op, args) = e else { return Ok(()) };
        match op {
            Op::Truth(_) | Op::Int(_) | Op::Fixed(..) | Op::Not | Op::And | Op::Or | Op::Less | Op::AtMost | Op::Equal => {}
            Op::Add | Op::Sub | Op::Mul | Op::If | Op::Field(_) | Op::Let | Op::Len | Op::Index => {}
            Op::As(Some(_)) | Op::Narrow(_) => {}
            Op::Make(rec) => self.plain(&Type::Record(rec.clone()))?,
            Op::Variant(en, _) | Op::Match(en) => self.holds(&Type::Enum(en.clone()))?,
            Op::Call(path, _) => _ = self.body(path)?,
            Op::Fold | Op::Until => return Err("its body has a loop: Verus asks what each turn keeps".to_string()),
            op => return Err(format!("its body holds {}", form(op))),
        }
        args.iter().try_for_each(|a| self.runs(&a.body))
    }

    /// A type Verus reads whose values are `Copy` and compared with `==`.
    fn plain(&mut self, t: &Type) -> Not<()> {
        match self.cx.copied(t) {
            true => self.holds(t),
            false => Err(format!("a value of `{}` is no plain one (a truth, a machine integer, an enum or record of those)", crate::print::type_(t))),
        }
    }

    /// A type Verus reads: a plain one, or a record of them and of lists
    /// of them. The types of the crate it names are kept.
    fn holds(&mut self, t: &Type) -> Not<()> {
        match t {
            Type::Truth | Type::Machine(_) | Type::Byte => Ok(()),
            Type::Record(r) if r.name.is_empty() => match r.fields.iter().enumerate().all(|(k, (n, _))| *n == k.to_string()) {
                true => r.fields.iter().try_for_each(|(_, t)| self.holds(t)),
                false => Err("a labelled tuple".to_string()),
            },
            Type::Record(r) => {
                self.own(&r.name)?;
                r.fields.iter().try_for_each(|(_, t)| self.held(t))?;
                self.keep(&r.name)
            }
            Type::Enum(e) if e.name == "Option" || e.name == "Result" => e.args.iter().try_for_each(|t| self.plain(t)),
            Type::Enum(e) => {
                self.own(&e.name)?;
                e.variants.iter().flat_map(|(_, ts)| ts.iter()).try_for_each(|t| self.holds(t))?;
                self.keep(&e.name)
            }
            t => Err(format!("a value of `{}`, which Verus cannot compute with as Mitra writes it", crate::print::type_(t))),
        }
    }

    /// What a record holds: a list of plain values too.
    fn held(&mut self, t: &Type) -> Not<()> {
        match t {
            Type::Seq(item) => self.plain(item),
            t => self.holds(t),
        }
    }

    /// A type Verus reads, its fields too: written for it.
    fn keep(&mut self, name: &str) -> Not<()> {
        self.types.insert(name.to_string(), self.cx.copies.contains(name));
        Ok(())
    }

    /// The type a part is, when it is one: its methods are written on it.
    fn of_part(&mut self, part: &Part) -> Not<()> {
        let record = part.records.iter().find(|r| r.name == part.name);
        let variants = part.enums.iter().find(|e| e.name == part.name).map(|e| e.variants.clone());
        if record.is_none() && variants.is_none() {
            return Ok(());
        }
        self.own(&part.name)?;
        record.and_then(|r| r.fields.clone()).unwrap_or_default().iter().try_for_each(|(_, t)| self.held(t))?;
        variants.unwrap_or_default().iter().flat_map(|(_, ts)| ts.iter()).try_for_each(|t| self.holds(t))?;
        self.keep(&part.name)
    }

    /// A record or an enum the crate declares itself, no parameter, every
    /// field known.
    fn own(&self, name: &str) -> Not<()> {
        let not = || Err(format!("`{name}` is not a type the crate writes whole"));
        let Some(part) = self.cx.model.parts.iter().find(|p| p.records.iter().any(|r| r.name == name) || p.enums.iter().any(|e| e.name == name)) else {
            return not();
        };
        let tied = match name == part.name {
            true => part.name.clone(),
            false => Path::to(&[&part.name, crate::model::own(name)]).to_string(),
        };
        let whole = |r: &crate::model::Record| r.params.is_empty() && r.fields.as_ref().is_some_and(|fs| !fs.iter().any(|(n, _)| n == crate::model::REST));
        let known = part.records.iter().filter(|r| r.name == name).all(whole) && part.enums.iter().filter(|e| e.name == name).all(|e| e.params.is_empty());
        if std_part(part) || !known || self.cx.linked(&tied).is_some() {
            return not();
        }
        Ok(())
    }

    /// A claim of `f`, whose Rust has the signature `sig`.
    fn ensures(&mut self, f: &Function, sig: &str, holds: &Expression<Op>) -> Not<String> {
        let mut names: Vec<(String, String)> = f.takes.iter().map(|(n, t)| (n.clone(), input(sig, n, t))).collect();
        names.push((f.gives.0.clone(), result_name(f)));
        self.text(names, f.takes.iter().chain([&f.gives]), holds)
    }

    /// `e` in Verus, reading `names`, each of its type.
    fn text<'t>(&mut self, names: Vec<(String, String)>, types: impl Iterator<Item = &'t (String, Type)>, e: &Expression<Op>) -> Not<String> {
        let names = std::mem::replace(&mut self.names, names);
        let scope = std::mem::replace(&mut self.cx.scope, types.map(|(n, t)| (n.clone(), Some(t.clone()), false)).collect());
        let quantified = std::mem::replace(&mut self.quantified, false);
        let it = self.say(e);
        self.names = names;
        self.cx.scope = scope;
        self.quantified = quantified;
        it.map(|it| laid(&it.text))
    }

    /// The `spec fn` of the function at `path`: what its body in the
    /// model gives.
    fn spec(&mut self, path: &str) -> Not<()> {
        if let Some(known) = self.specs.get(path) {
            return known.as_ref().map(|_| ()).map_err(String::clone);
        }
        let mark = format!("spec {path}");
        if self.open.contains(&mark) {
            return Err(format!("`{path}` calls itself"));
        }
        self.open.push(mark);
        let it = self.read_spec(path);
        self.open.pop();
        let said = it.as_ref().map(|_| ()).map_err(String::clone);
        self.specs.insert(path.to_string(), it);
        said
    }

    fn read_spec(&mut self, path: &str) -> Not<String> {
        let (part, f) = self.function(path).ok_or_else(|| format!("it calls `{path}`, no function of the model"))?;
        let Some(body) = &f.body else { return Err(format!("it calls `{path}`, which has no body in the model")) };
        if part.kind != Kind::Subject || self.cx.worldly.contains(path) || !f.params.is_empty() || f.name.contains(['<', '#', '.']) {
            return Err(format!("it calls `{path}`, which is generic or acts on the world"));
        }
        let mut takes = vec![];
        let mut names = vec![];
        for (n, t) in &f.takes {
            let name = if n == "self" { "this".to_string() } else { ident(n) };
            takes.push(format!("{name}: {}", self.spec_type(t)?));
            names.push((n.clone(), name));
        }
        let gives = self.spec_type(&f.gives.1)?;
        let text = self.text(names, f.takes.iter(), body).map_err(|why| format!("it calls `{path}`: {why}"))?;
        let text = text.replace('\n', "\n    ");
        Ok(format!("#[allow(non_snake_case)] // `{path}`\npub open spec fn {}({}) -> {gives} {{\n    {text}\n}}\n", task_id(path), takes.join(", ")))
    }

    fn spec_type(&mut self, t: &Type) -> Not<String> {
        match t {
            Type::Int => Ok("int".to_string()),
            Type::Seq(item) => {
                self.plain(item)?;
                Ok(format!("vstd::seq::Seq<{}>", ty(self.cx, item)))
            }
            t => {
                self.holds(t)?;
                Ok(ty(self.cx, t))
            }
        }
    }

    /// The type of `e`, which is known wherever it matters or refused.
    fn typed(&mut self, e: &Expression<Op>) -> Not<Type> {
        type_of(self.cx, e).ok_or_else(|| "the type of a value in it is not known where it is written".to_string())
    }

    /// `body` with `names` bound, each to its text and type.
    fn under(&mut self, names: Vec<(String, String, Type)>, body: &Expression<Op>) -> Not<R> {
        let (mark, scope) = (self.names.len(), self.cx.scope.len());
        for (n, text, t) in names {
            self.names.push((n.clone(), text));
            self.cx.scope.push((n, Some(t), false));
        }
        let it = self.say(body);
        self.names.truncate(mark);
        self.cx.scope.truncate(scope);
        it
    }

    /// A name of its own for `n`.
    fn fresh(&mut self, n: &str) -> String {
        loop {
            self.made += 1;
            let made = format!("{}_{}", ident(n).trim_start_matches("r#"), self.made);
            if !self.names.iter().any(|(m, _)| *m == made) {
                return made;
            }
        }
    }

    /// `e` where Verus takes any number, beside `other`: a length as it
    /// is, a literal without its type (beside another, one keeps it).
    fn number(&mut self, e: &Expression<Op>, other: Option<&Expression<Op>>) -> Not<R> {
        let literal = |e: &Expression<Op>| matches!(e, Expression::Apply(Op::Int(_), _));
        let it = self.say(e)?;
        Ok(match e {
            Expression::Apply(Op::Int(n), _) if n.sign() != num_bigint::Sign::Minus && !other.is_some_and(literal) => r(n.to_string(), POST),
            Expression::Apply(Op::Len, _) => {
                let text = it.text.strip_prefix('(').and_then(|t| t.strip_suffix(" as int)")).unwrap_or(&it.text);
                r(text.to_string(), POST)
            }
            _ => it,
        })
    }

    /// `e` as Verus reads it in an `ensures`.
    fn say(&mut self, e: &Expression<Op>) -> Not<R> {
        let (op, args) = match e {
            Expression::Name(n) => {
                let text = self.names.iter().rev().find(|(m, _)| m == n).map(|(_, t)| t.clone()).ok_or_else(|| format!("it reads `{n}`, not known here"))?;
                let prec = if text.starts_with('*') { UNARY } else { POST };
                return Ok(r(text, prec));
            }
            Expression::Apply(op, args) => (op, args),
        };
        let two = |p: &mut Self, sign: &str, prec: u8, left: u8, right: u8| -> Not<R> {
            let [a, b] = &args[..] else { return Err("an operation missing an argument".to_string()) };
            let (a, b) = (p.number(&a.body, Some(&b.body))?.at(left), p.number(&b.body, Some(&a.body))?.at(right));
            Ok(r(format!("{} {sign} {}", a.text, b.text), prec))
        };
        let nth = |k: usize| args.get(k).map(|a| &a.body).ok_or_else(|| "an operation missing an argument".to_string());
        match op {
            Op::Truth(b) => Ok(r(b.to_string(), POST)),
            Op::Int(n) if n.sign() == num_bigint::Sign::Minus => Ok(r(format!("({n}int)"), POST)),
            Op::Int(n) => Ok(r(format!("{n}int"), POST)),
            Op::Fixed(m, n) if n.sign() == num_bigint::Sign::Minus => Ok(r(format!("(({n}int) as {})", machine(m)), POST)),
            Op::Fixed(m, n) => Ok(r(format!("{n}{}", machine(m)), POST)),
            Op::Not if matches!(args.first().map(|a| &a.body), Some(Expression::Apply(Op::Equal, two)) if two.len() == 2) => {
                let Some(Expression::Apply(_, two)) = args.first().map(|a| &a.body) else { return Err("an operation missing an argument".to_string()) };
                self.equal(&two[0].body, &two[1].body, true)
            }
            Op::Not => Ok(r(format!("!{}", self.say(nth(0)?)?.at(UNARY).text), UNARY)),
            Op::And => two(self, "&&", AND, AND, CMP),
            Op::Or => two(self, "||", OR, OR, AND),
            Op::Less => two(self, "<", CMP, ADD, ADD),
            Op::AtMost => two(self, "<=", CMP, ADD, ADD),
            Op::Add | Op::Sub | Op::Mul => {
                if self.typed(nth(0)?)? != Type::Int {
                    return Err("it computes on machine integers, which may have no value in the model and always has one for Verus: write it on `integer` (`x as integer`)".to_string());
                }
                match op {
                    Op::Add => two(self, "+", ADD, ADD, MUL),
                    Op::Sub => two(self, "-", ADD, ADD, MUL),
                    _ => two(self, "*", MUL, MUL, UNARY),
                }
            }
            Op::Equal => self.equal(nth(0)?, nth(1)?, false),
            Op::If => {
                let (c, yes, no) = (self.say(nth(0)?)?, self.say(nth(1)?)?, self.say(nth(2)?)?);
                Ok(r(format!("if {} {{ {} }} else {{ {} }}", if c.bare { format!("({})", c.text) } else { c.text }, yes.text, no.text), BLOCK))
            }
            Op::Make(rec) => {
                self.plain(&Type::Record(rec.clone()))?;
                let items = args.iter().map(|a| Ok(self.say(&a.body)?.text)).collect::<Not<Vec<String>>>()?;
                if rec.name.is_empty() {
                    return Ok(r(if items.len() == 1 { format!("({},)", items[0]) } else { format!("({})", items.join(", ")) }, POST));
                }
                let fields: Vec<String> = rec.fields.iter().zip(&items).map(|((n, _), i)| format!("{}: {i}", ident(n))).collect();
                Ok(R { text: format!("{} {{ {} }}", self.cx.name(&rec.name), fields.join(", ")), prec: POST, bare: true })
            }
            Op::Field(n) => {
                let of = nth(0)?;
                let Type::Record(rec) = self.typed(of)? else { return Err(format!("it reads `.{n}` of no record")) };
                let t =
                    rec.fields.iter().find(|(f, _)| f == n).map(|(_, t)| t.clone()).ok_or_else(|| format!("it reads `.{n}`, no field of `{}`", rec.name))?;
                // `self.x`, not `(*self).x`: a field is read through `&`.
                let it = self.say(of)?;
                let it = match it.text.strip_prefix('*') {
                    Some(name) => r(name.to_string(), POST),
                    None => it.at(POST),
                };
                // A list a record holds, as its `Seq`.
                let view = if matches!(t, Type::Seq(_)) { "@" } else { "" };
                Ok(R { text: format!("{}.{}{view}", it.text, ident(n)), prec: POST, bare: it.bare })
            }
            Op::Let => {
                let value = nth(0)?;
                let t = self.typed(value)?;
                let made = self.say(value)?.at(POST).text;
                let b = args.get(1).ok_or("a `let` with no body")?;
                let whole = match self.quantified {
                    true => made.clone(),
                    false => self.fresh("held"),
                };
                let names: Vec<(String, String, Type)> = match (&b.binds[..], &t) {
                    ([n], t) => vec![(n.clone(), whole.clone(), t.clone())],
                    (names, Type::Record(rec)) if rec.fields.len() == names.len() => {
                        names.iter().zip(rec.fields.iter()).map(|(n, (f, t))| (n.clone(), format!("{whole}.{}", ident(f)), t.clone())).collect()
                    }
                    _ => return Err("it takes a value apart whose parts are not known".to_string()),
                };
                let body = self.under(names, &b.body)?;
                Ok(match self.quantified {
                    true => body,
                    false => r(format!("{{ let {whole} = {made}; {} }}", body.text), BLOCK),
                })
            }
            Op::Call(path, _) => {
                self.spec(path)?;
                let items = args.iter().map(|a| Ok(self.say(&a.body)?.text)).collect::<Not<Vec<String>>>()?;
                Ok(r(format!("{}({})", task_id(path), items.join(", ")), POST))
            }
            Op::Variant(en, k) => {
                self.plain(&Type::Enum(en.clone()))?;
                let items = args.iter().map(|a| Ok(self.say(&a.body)?.text)).collect::<Not<Vec<String>>>()?;
                let (v, _) = &en.variants[*k];
                // An option says its type: nothing else may.
                let head = match en.name.as_str() {
                    "Option" | "Result" => {
                        let args: Vec<String> = en.args.iter().map(|t| ty(self.cx, t)).collect();
                        format!("{}::<{}>::{v}", en.name, args.join(", "))
                    }
                    _ => format!("{}::{v}", self.cx.name(&en.name)),
                };
                Ok(match (items.is_empty(), en.fields_of(*k)) {
                    (true, _) => r(head, POST),
                    (false, Some(fields)) => {
                        let fields: Vec<String> = fields.iter().zip(&items).map(|(n, i)| format!("{}: {i}", ident(n))).collect();
                        R { text: format!("{head} {{ {} }}", fields.join(", ")), prec: POST, bare: true }
                    }
                    (false, None) => r(format!("{head}({})", items.join(", ")), POST),
                })
            }
            Op::Match(en) => {
                self.holds(&Type::Enum(en.clone()))?;
                let on = self.say(nth(0)?)?;
                let on = if on.bare { format!("({})", on.text) } else { on.text };
                let mut arms = vec![];
                for ((k, (v, held)), arm) in en.variants.iter().enumerate().zip(args.iter().skip(1)) {
                    let names: Vec<(String, String, Type)> = arm.binds.iter().zip(held.iter()).map(|(n, t)| (n.clone(), self.fresh(n), t.clone())).collect();
                    let binds: Vec<String> = names.iter().map(|(n, made, _)| if mentions(&arm.body, n) { made.clone() } else { "_".to_string() }).collect();
                    let head = match en.name.as_str() {
                        "Option" | "Result" => v.clone(),
                        _ => format!("{}::{v}", self.cx.name(&en.name)),
                    };
                    let pattern = match (binds.is_empty(), en.fields_of(k)) {
                        (true, _) => head,
                        (false, Some(fields)) => {
                            format!("{head} {{ {} }}", fields.iter().zip(&binds).map(|(f, b)| format!("{}: {b}", ident(f))).collect::<Vec<_>>().join(", "))
                        }
                        (false, None) => format!("{head}({})", binds.join(", ")),
                    };
                    let body = self.under(names, &arm.body)?;
                    arms.push(format!("{pattern} => {}", if body.prec == BLOCK { format!("({})", body.text) } else { body.text }));
                }
                Ok(r(format!("match {on} {{{IN}{}{OUT}}}", arms.join(&format!(",{NEXT}"))), BLOCK))
            }
            Op::Len => {
                let of = nth(0)?;
                let Type::Seq(item) = self.typed(of)? else { return Err("it reads the length of a text".to_string()) };
                self.plain(&item)?;
                Ok(r(format!("({}.len() as int)", self.say(of)?.at(POST).text), POST))
            }
            Op::Index => {
                let of = nth(0)?;
                let Type::Seq(item) = self.typed(of)? else { return Err("it reads a byte of a text".to_string()) };
                self.plain(&item)?;
                Ok(r(format!("{}[{}]", self.say(of)?.at(POST).text, self.number(nth(1)?, None)?.text), POST))
            }
            // Every whole number a machine integer is, as Verus's `int`.
            Op::As(None) | Op::Widen(None) => Ok(r(format!("({} as int)", self.say(nth(0)?)?.at(POST).text), POST)),
            Op::Fold => self.every(args),
            op => Err(format!("it holds {}", form(op))),
        }
    }

    /// `a == b`, or `a != b`: two sequences by their items.
    fn equal(&mut self, a: &Expression<Op>, b: &Expression<Op>, negated: bool) -> Not<R> {
        let t = self.typed(a).or_else(|_| self.typed(b))?;
        match &t {
            Type::Int => {}
            Type::Seq(item) => self.plain(item)?,
            t => self.plain(t)?,
        }
        let (x, y) = (self.number(a, Some(b))?.at(ADD).text, self.number(b, Some(a))?.at(ADD).text);
        Ok(match (matches!(t, Type::Seq(_)), negated) {
            (false, false) => r(format!("{x} == {y}"), CMP),
            (false, true) => r(format!("{x} != {y}"), CMP),
            (true, false) => r(format!("{x} =~= {y}"), CMP),
            (true, true) => r(format!("!({x} =~= {y})"), UNARY),
        })
    }

    /// `xs.all { x -> p }`, `xs.any { x -> p }`: read from a fold as the
    /// model holds them.
    fn every(&mut self, args: &[Arg<Op>]) -> Not<R> {
        let not = || Err("it holds a loop that is no `all` or `any`".to_string());
        let [xs, start, step] = args else { return not() };
        let ([x, c], Expression::Apply(op @ (Op::And | Op::Or), two)) = (&step.binds[..], &step.body) else { return not() };
        let starts = matches!(&start.body, Expression::Apply(Op::Truth(b), _) if *b == matches!(op, Op::And));
        let [held, p] = &two[..] else { return not() };
        if !starts || held.body != Expression::Name(c.clone()) || mentions(&p.body, c) {
            return not();
        }
        if !mentions(&p.body, x) {
            return Err("its `all` or `any` never reads the item".to_string());
        }
        let Type::Seq(item) = self.typed(&xs.body)? else { return Err("it walks a text".to_string()) };
        self.plain(&item)?;
        let xs = self.say(&xs.body)?.at(POST).text;
        let k = self.fresh("k");
        let quantified = std::mem::replace(&mut self.quantified, true);
        let p = self.under(vec![(x.clone(), format!("{xs}[{k}]"), *item)], &p.body);
        self.quantified = quantified;
        // What Verus finds the items by, said: it guesses none when two fit.
        let at = format!("{xs}[{k}]");
        let p = p?.at(CMP).text.replacen(&at, &format!("(#[trigger] {at})"), 1);
        Ok(r(
            match op {
                Op::And => format!("(forall|{k}: int| 0 <= {k} < {xs}.len() ==> {p})"),
                _ => format!("(exists|{k}: int| 0 <= {k} < {xs}.len() && {p})"),
            },
            POST,
        ))
    }
}

/// A form of the model Verus is not given, in words.
fn form(op: &Op) -> &'static str {
    match op {
        Op::Real(_) => "a `rational`",
        Op::Div | Op::Rem => "a division",
        Op::Text(_) | Op::Char(_) | Op::StartsWith | Op::EndsWith | Op::Contains | Op::Decoded => "a text",
        Op::Seq(_) | Op::Join => "a list made",
        Op::Fold | Op::Until | Op::All => "a loop",
        Op::As(_) | Op::Narrow(_) | Op::Widen(_) => "an integer made another type",
        Op::Every(_) => "`all` over a type",
        Op::Calls(_) | Op::Route(_) | Op::Traced => "the calls a run makes",
        _ => "a form Mitra does not write for Verus yet",
    }
}
