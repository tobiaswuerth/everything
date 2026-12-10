use super::{findings, one};

const DUPLICATE: &str = "duplicates the code at xtask/src/a.rs:1; extract it";

#[test]
fn copies_with_renamed_parameters_and_locals_are_duplicates() {
    let first = "fn one(a: u8, b: Option<u8>) -> u8 {
        let c = b.map(|d| d + a);
        let e = match c { Some(f) if f > a => f, g => g.unwrap_or(a) };
        let (h, i) = (e, a);
        assert!(h > i, \"{h} {i}\");
        let S { left: j } = S { left: u8::max(h, i) };
        j
    }\n";
    let second = "fn two(x: u8, y: Option<u8>) -> u8 {
        let s = y.map(|t| t + x);
        let u = match s { Some(v) if v > x => v, w => w.unwrap_or(x) };
        let (p, q) = (u, x);
        assert!(p > q, \"{p} {q}\");
        let S { left: max } = S { left: u8::max(p, q) };
        max
    }\n";
    let found = findings(&[("xtask/src/a.rs", first), ("xtask/src/b.rs", second)]);
    assert_eq!(
        found,
        [
            format!("xtask/src/b.rs:1: {DUPLICATE}"),
            "xtask/src/b.rs:2: duplicates the code at xtask/src/a.rs:2; extract it".to_owned(),
        ]
    );
}

#[test]
fn statement_runs_with_renamed_locals_are_duplicates() {
    let run = |first: &str, second: &str| {
        format!(
            "let {first} = load();\nlet {second} = {first} + 1;\nsave({second});\nsave({first});\nlet {first} = {second} * 2;\nsave({first});\n"
        )
    };
    let text = format!(
        "fn first(k: u8) {{\n{}}}\nfn second(z: u8) {{\nlet _ = z;\n{}}}\n",
        run("m", "n"),
        run("r", "s")
    );
    let found = one("xtask/src/a.rs", &text);
    assert_eq!(found, ["xtask/src/a.rs:11: duplicates the code at xtask/src/a.rs:2; extract it"]);
}

#[test]
fn copies_that_differ_beyond_local_names_are_not_duplicates() {
    let body = |field: &str, constant: &str, call: &str| {
        format!(
            "(s: S) -> u8 {{ let S {{ {field} }} = s; let x = {field}; let z = x; match z {{ {constant} => 0, y => {call}(y) }} }}\n"
        )
    };
    let text = [
        format!("fn a{}", body("left", "None", "f")),
        format!("fn b{}", body("right", "None", "f")),
        format!("fn c{}", body("left", "EMPTY", "f")),
        format!("fn d{}", body("left", "None", "g")),
    ]
    .concat();
    assert_eq!(one("xtask/src/a.rs", &text), Vec::<String>::new());
}

#[test]
fn default_trait_methods_are_compared_too() {
    let body = "(a: u8) -> u8 { let b = a; let c = b; let d = c; d }";
    let found = findings(&[
        ("xtask/src/a.rs", &format!("fn one{body}\n")),
        ("xtask/src/b.rs", &format!("trait T {{\n    fn two{body}\n}}\n")),
    ]);
    assert_eq!(found, ["xtask/src/b.rs:2: duplicates the code at xtask/src/a.rs:1; extract it"]);
}

#[test]
fn macro_arguments_and_literal_braces_tell_copies_apart() {
    let text = [
        r#"fn a(h: u8) { let y = h; let z = y; assert!(z > 1, "{{h}} {h}"); save(z); }"#,
        r#"fn b(p: u8) { let y = p; let z = y; assert!(z > 1, "{{p}} {p}"); save(z); }"#,
        r#"fn c(h: u8) { let y = h; let z = y; assert!(z > 2, "{{h}} {h}"); save(z); }"#,
    ]
    .join("\n");
    assert_eq!(one("xtask/src/a.rs", &text), Vec::<String>::new());
}

fn renamed_pair(call: &str) -> Vec<String> {
    let function = |name: &str, local: &str| {
        let body = call.replace('#', local);
        format!("fn {name}({local}: u8) {{ let k = 1; let m = k; let n = m; {body}; }}\n")
    };
    findings(&[
        ("xtask/src/a.rs", &function("one", "a")),
        ("xtask/src/b.rs", &function("two", "b")),
    ])
}

#[test]
fn paths_that_only_look_like_locals_are_left_alone() {
    let expected = [format!("xtask/src/b.rs:1: {DUPLICATE}")];
    for call in ["a::f(#)", "<u8>::a(#)", "::a(#)"] {
        assert_eq!(renamed_pair(call), expected, "{call}");
    }
}

#[test]
fn braces_in_literals_that_are_no_placeholder_are_left_alone() {
    let expected = [format!("xtask/src/b.rs:1: {DUPLICATE}")];
    assert_eq!(renamed_pair(r#"m!("{a b}", #)"#), expected);
}
