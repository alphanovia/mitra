//! `mitra.toml`: each layer's settings, a section each (the user's
//! choice, 2026-11-24 12:02). Nothing given goes unread: P015.

use mitra_store::settings::{read, Settings};

fn fails(text: &str) -> String {
    let e = read(text).unwrap_err();
    assert_eq!(e.code.to_string(), "P015");
    e.render("mitra.toml", text)
}

#[test]
fn an_empty_file_changes_nothing() {
    assert_eq!(read("").unwrap(), Settings::default());
    assert_eq!(read("# the root\n").unwrap(), Settings::default());
}

#[test]
fn each_section_sets_its_layer() {
    let s = read(
        "[parse]
depth = 50
[agree]
points = 100
splits = 2
length = 5
height = 2
[budget]
steps = 1_000
depth = 20
[explain]
rounds = 8
cases = 16
rests = 32
[numbers]
base_rate = 0.25
prior_weight = 4.0
firm = 0.6
strong = 0.7
[numbers.weights]
eval = 3.5
proof = 20.0
compiler = 5.0
[numbers.voices]
\"human:ana\" = 2.5
[blame]
diagnoses = 3
tries = 7
[toolchain.rust]
system = [\"cargo\", \"test\", \"--release\"]
build = [\"cargo\", \"build\", \"--lib\", \"--release\"]
checks = [[\"cargo\", \"clippy\"]]
stack = 0
",
    )
    .unwrap();
    assert_eq!(s.parse.depth, 50);
    assert_eq!(
        (s.agree.points, s.agree.splits, s.agree.length),
        (100, 2, 5)
    );
    assert_eq!(s.agree.height, 2);
    assert_eq!((s.agree.budget.steps, s.agree.budget.depth), (1000, 20));
    // One budget, agree's and explain's.
    assert_eq!(s.explain.budget, s.agree.budget);
    assert_eq!(s.explain.points, s.agree.points);
    assert_eq!(
        (s.explain.rounds, s.explain.cases, s.explain.rests),
        (8, 16, 32)
    );
    assert_eq!(
        (s.numbers.base_rate, s.numbers.prior_weight, s.numbers.firm, s.numbers.strong),
        (0.25, 4.0, 0.6, 0.7)
    );
    // The strengths are read with the project's numbers.
    assert_eq!(s.explain.numbers, s.numbers);
    assert_eq!(s.numbers.voices["human:ana"], 2.5);
    let w = &s.numbers.weights;
    assert_eq!((w.test, w.review, w.eval, w.proof, w.compiler), (1.0, 1.0, 3.5, 20.0, 5.0));
    assert_eq!((s.blame.diagnoses, s.blame.tries), (3, 7));
    let t = s.toolchain();
    assert_eq!(t.system, ["cargo", "test", "--release"]);
    assert_eq!(t.build, ["cargo", "build", "--lib", "--release"]);
    assert_eq!(t.checks, [["cargo", "clippy"]]);
    // What is not said is the language's default.
    assert_eq!(t.test, mitra_store::settings::Toolchain::of("rust").test);
    // The tests' stack: 256 MiB by default for Rust (ouivibe's 60), 0
    // asked here (the language's own).
    assert_eq!(t.stack, 0);
    assert_eq!(mitra_store::settings::Toolchain::of("rust").stack, 256 * 1024 * 1024);
}

/// `prove`: off unless a crate asks it, each crate for itself; its
/// command is the toolchain's.
#[test]
fn each_crate_says_whether_it_is_proved() {
    let s = read("").unwrap();
    assert!(!s.generate.prove);
    assert_eq!(s.toolchain().prove[..3], ["cargo", "verus", "focus"]);
    let s = read(
        "[generate]\nprove = true\n[generate.crates.web]\nmodel = \"web.mitra\"\nout = \"web\"\n[generate.crates.core]\nmodel = \"core.mitra\"\nout = \"core\"\nprove = true\n[toolchain.rust]\nprove = [\"verus\", \"src/lib.rs\"]\n",
    )
    .unwrap();
    assert!(s.generate.prove);
    let crates: Vec<(&str, bool)> = s.generate.crates.iter().map(|c| (c.key.as_str(), c.prove)).collect();
    assert!(crates.contains(&("web", false)) && crates.contains(&("core", true)), "{crates:?}");
    assert_eq!(s.toolchain().prove, ["verus", "src/lib.rs"]);
    let found = fails("[generate]\nprove = \"yes\"\n");
    assert!(found.starts_with("error[P015]: `generate.prove` is `true` or `false`, not `\"yes\"`"), "{found}");
}

/// Each command of a toolchain is a program and its arguments, texts in
/// a list; `checks` a list of them; the language one Mitra writes.
#[test]
fn a_toolchain_command_is_a_list_of_texts() {
    for wrong in [
        "system = \"cargo test\"",
        "build = []",
        "test = [\"cargo\", 1]",
        "checks = [\"cargo\", \"clippy\"]",
    ] {
        let found = fails(&format!("[toolchain.rust]\n{wrong}\n"));
        assert!(found.starts_with("error[P015]: `[toolchain.rust]` has `build`, `test`, `format`, `system` and `prove`"), "{wrong}: {found}");
    }
    let found = fails("[toolchain.rust]\ntest = [\"cargo\", \"test\"]\n");
    assert!(found.starts_with("error[P015]: `test` of `[toolchain.rust]` has no `{filter}`"), "{found}");
    let found = fails("[toolchain.rust]\nlint = []\n");
    assert!(found.starts_with("error[P015]: no setting `lint` in `[toolchain.rust]`"), "{found}");
    let found = fails("[project]\nlanguage = \"go\"\n");
    assert!(found.starts_with("error[P015]: `project.language` is the language the system is in, and Mitra writes only `\"rust\"` today"), "{found}");
}

#[test]
fn parse_depth_follows_the_budget_when_not_said() {
    let s = read("[budget]\ndepth = 30\n").unwrap();
    assert_eq!(s.parse.depth, 60);
    let s = read("[budget]\ndepth = 30\n[parse]\ndepth = 5\n").unwrap();
    assert_eq!(s.parse.depth, 5);
}

#[test]
fn what_mitra_does_not_take_is_p015_where_it_is() {
    assert_eq!(
        fails("[agree]\npoints = 64\npionts = 3\n"),
        "error[P015]: no setting `pionts` in `[agree]`: it has `points`, `splits`, `length`, `height` and `inlined`
 --> mitra.toml:3:1
  |
3 | pionts = 3
  | ^
"
    );
    let out = fails("[check]\npoints = 3\n");
    assert!(out.contains("no section `check`: mitra.toml has `model`, `parse`, `agree`, `budget`, `explain`, `numbers`, `blame`, `symbolic`, `generate`, `project`, `text`, `dependencies`, `checkers` and `toolchain`"), "{out}");
    assert!(out.contains("mitra.toml:1:2"), "{out}");
    let out = fails("points = 3\n");
    assert!(out.contains("no section `points`"), "{out}");
    let out = fails("agree = 3\n");
    assert!(out.contains("`agree` is a section: `[agree]`"), "{out}");
    let out = fails("[agree]\npoints = \n");
    assert!(out.contains("not TOML: "), "{out}");
    assert!(out.contains("mitra.toml:2:"), "{out}");
}

#[test]
fn a_value_is_of_its_kind_no_number_becomes_another() {
    for (text, says) in [
        (
            "[agree]\npoints = 0\n",
            "`agree.points` takes a whole number of 1 or more, not `0`",
        ),
        (
            "[agree]\nsplits = -1\n",
            "`agree.splits` takes a whole number of 0 or more, not `-1`",
        ),
        (
            "[agree]\nsplits = 2.0\n",
            "`agree.splits` takes a whole number of 0 or more, not `2.0`",
        ),
        ("[blame]\ntries = \"many\"\n", "not `\"many\"`"),
        (
            "[numbers]\nprior_weight = 2\n",
            "`numbers.prior_weight` takes a number above 0, with its point (`2.0`), not `2`",
        ),
        (
            "[numbers]\nprior_weight = 0.0\n",
            "`numbers.prior_weight` takes a number above 0",
        ),
        ("[numbers]\nprior_weight = inf\n", "not `inf`"),
        (
            "[numbers]\nbase_rate = 1.5\n",
            "`numbers.base_rate` takes a number from 0.0 to 1.0, not `1.5`",
        ),
        (
            "[numbers.voices]\n\"human:ana\" = 0.0\n",
            "`numbers.voices.\"human:ana\"` takes a number above 0",
        ),
        (
            "[numbers.voices]\n\"assumed:link\" = 4.0\n",
            "`numbers.voices.\"assumed:link\"` is what no one reviewed",
        ),
        (
            "[numbers]\nweights = 2.0\n",
            "`numbers.weights` is a section: `[numbers.weights]`",
        ),
        (
            "[numbers.weights]\nguess = 2.0\n",
            "`numbers.weights.guess` is no kind of evidence: `test`, `review`, `eval`, `proof` or `compiler`",
        ),
        (
            "[numbers]\nvoices = 2.0\n",
            "`numbers.voices` is a section: `[numbers.voices]`",
        ),
    ] {
        let out = fails(text);
        assert!(out.contains(says), "{text}: {out}");
    }
    // Underscores and other bases are TOML's own.
    assert_eq!(read("[blame]\ntries = 0x10\n").unwrap().blame.tries, 16);
}

#[test]
fn the_model_section_sets_its_arithmetic() {
    use mitra_lang::simulation::{Division, Overflow};
    let s = read("[model]\noverflow = \"wrap\"\ndivision = \"floor\"\n").unwrap();
    assert_eq!(s.arithmetic.overflow, Overflow::Wrap);
    assert_eq!(s.arithmetic.division, Division::Floor);
    assert_eq!(read("[model]\noverflow = \"clamp\"\n").unwrap().arithmetic.overflow, Overflow::Clamp);
    assert_eq!(Settings::default().arithmetic.overflow, Overflow::Fail);
    assert_eq!(Settings::default().arithmetic.division, Division::TowardZero);
    let e = fails("[model]\noverflow = \"saturate\"\n");
    assert!(e.contains("`model.overflow` takes `\"fail\"`, `\"wrap\"` or `\"clamp\"`, not `\"saturate\"`"), "{e}");
    let e = fails("[model]\ndivision = 2\n");
    assert!(e.contains("`model.division` takes `\"toward_zero\"` or `\"floor\"`, not `2`"), "{e}");
}

#[test]
fn symbolic_order_and_values_are_words() {
    use mitra_lang::symbolic::{Order, Values};
    let s = read("[symbolic]\norder = \"breadth\"\nvalues = \"samples\"\n").unwrap();
    assert_eq!(s.search.symbolic.order, Order::Breadth);
    assert_eq!(s.search.symbolic.values, Values::Samples);
    let e = fails("[symbolic]\norder = \"random\"\n");
    assert!(e.contains("`symbolic.order` takes `\"depth\"` or `\"breadth\"`, not `\"random\"`"), "{e}");
}

#[test]
fn generate_names_the_crate_and_its_library() {
    use mitra_store::settings::Library;
    let s = read("[generate]\nname = \"tools\"\nlibrary = \"staticlib\"\n").unwrap();
    assert_eq!(s.generate.name.as_deref(), Some("tools"));
    assert_eq!(s.generate.library, Library::Static);
    assert_eq!(Settings::default().generate.library.crate_type(), "rlib");
    assert!(fails("[generate]\nlibrary = \"dll\"\n").contains("`generate.library` takes `\"rlib\"`, `\"staticlib\"` or `\"cdylib\"`, not `\"dll\"`"));
    assert!(fails("[generate]\nname = \"1 tool\"\n").contains("`generate.name` is a crate's name"));
}

#[test]
fn the_unicode_version_is_the_decoders() {
    let (a, b, c) = mitra_lang::simulation::UNICODE;
    assert!(read(&format!("[text]\nunicode = \"{a}.{b}.{c}\"\n")).is_ok());
    assert!(fails("[text]\nunicode = \"9.0.0\"\n").contains("Mitra's grapheme decoder follows"));
}

#[test]
fn project_excludes_lines_as_gitignore_writes_them() {
    let s = read("[project]\nexclude = [\"experiments\", \"/old/*.mitra\"]\n").unwrap();
    assert_eq!(s.project.exclude, ["experiments", "/old/*.mitra"]);
    assert!(Settings::default().project.exclude.is_empty());
    assert!(fails("[project]\nexclude = \"experiments\"\n").contains("`project.exclude` is a list of texts"));
    assert!(fails("[project]\nexclude = [1]\n").contains("`project.exclude` is a list of texts"));
}

#[test]
fn dependencies_list_the_crates_the_code_may_use() {
    use mitra_store::settings::Usage;
    let s = read("[dependencies]\naxum = \"0.7\"\ntokio = { version = \"1\", use = \"mandatory\" }\nopenssl = { use = \"refused\" }\n").unwrap();
    let got: Vec<(&str, Option<&str>, Usage)> = s.dependencies.iter().map(|d| (d.name.as_str(), d.version.as_deref(), d.usage)).collect();
    assert_eq!(got, [("axum", Some("0.7"), Usage::Allowed), ("openssl", None, Usage::Refused), ("tokio", Some("1"), Usage::Mandatory)]);
    assert!(fails("[dependencies]\naxum = { use = \"maybe\" }\n").contains("`use` of `axum` is \"allowed\" (the default), \"mandatory\" or \"refused\""));
    assert!(fails("[dependencies]\ntokio = { use = \"mandatory\" }\n").contains("`tokio` is mandatory, and names no version"));
    assert!(fails("[dependencies]\naxum = { version = \"0.7\", features = [\"ws\"] }\n").contains("no key `features` for a dependency"));
    assert!(fails("[dependencies]\naxum = 7\n").contains("`axum` is a version"));
}

/// `[checkers.<name>]`: a command and the tied files it judges (gap 35).
#[test]
fn a_checker_is_a_command_and_its_files() {
    let s = mitra_store::settings::read("[checkers.compose]\ncommand = [\"sh\", \"c.sh\", \"{file}\"]\nfiles = [\"*.yaml\"]\n").unwrap();
    assert_eq!(s.checkers.len(), 1);
    assert_eq!(s.checkers[0].name, "compose");
    assert_eq!(s.checkers[0].command, ["sh", "c.sh", "{file}"]);
    assert_eq!(s.checkers[0].files, ["*.yaml"]);
    let out = fails("[checkers.compose]\ncommand = [\"sh\"]\n");
    assert!(out.contains("`[checkers.compose]` has `command`"), "{out}");
    let out = fails("[checkers.compose]\ncommand = [\"sh\"]\nfiles = [\"*\"]\nrun = 1\n");
    assert!(out.contains("no setting `run` in `[checkers.compose]`"), "{out}");
}
