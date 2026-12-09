use super::{findings, one, repeated};

#[test]
fn methods_of_trait_impls_count_towards_their_type() {
    let text = format!(
        "struct S;\nimpl S {{ {} }}\nimpl Clone for S {{ fn clone(&self) -> Self {{ S }} }}\nimpl Iterator for S {{ type Item = u8; fn next(&mut self) -> Option<u8> {{ None }} }}\n",
        repeated("fn a#(&self) {}", 9)
    );
    assert_eq!(
        one("xtask/src/a.rs", &text),
        ["xtask/src/a.rs:2: S has 11 methods, the limit is 10"]
    );
}

#[test]
fn impls_for_different_generic_arguments_count_towards_one_type() {
    let first = format!("struct S<T>(T);\nimpl<T> S<T> {{ {} }}\n", repeated("fn a#(&self) {}", 6));
    let second = format!(
        "impl S<u8> {{ {} }}\nimpl<T> Default for &S<T> {{ fn default() -> Self {{ todo() }} }}\nimpl Mark for [u8] {{ fn mark(&self) {{}} }}\n",
        repeated("fn b#(&self) {}", 4)
    );
    let found = findings(&[("xtask/src/a.rs", &first), ("xtask/src/b.rs", &second)]);
    assert_eq!(found, ["xtask/src/a.rs:2: S has 11 methods, the limit is 10"]);
}

#[test]
fn trait_definitions_are_held_to_the_method_limit() {
    let text = format!(
        "trait Wide {{ {} fn last(&self) {{}} }}\ntrait Narrow {{ {} }}\n",
        repeated("fn m#(&self);", 10),
        repeated("fn n#(&self);", 10)
    );
    assert_eq!(
        one("xtask/src/a.rs", &text),
        ["xtask/src/a.rs:1: Wide has 11 methods, the limit is 10"]
    );
}

#[test]
fn match_guards_add_complexity() {
    let text = format!(
        "fn guarded(x: u8, a: bool) -> u8 {{ match x {{ {} _ => 0 }} }}\n",
        repeated("# if a => #,", 5)
    );
    assert_eq!(
        one("xtask/src/a.rs", &text),
        ["xtask/src/a.rs:1: guarded has cyclomatic complexity 11, the limit is 10"]
    );
}
