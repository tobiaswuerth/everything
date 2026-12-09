use super::ExcludeRules;

fn rules(names: &[&str], paths: &[&str]) -> Result<ExcludeRules, String> {
    let owned = |items: &[&str]| items.iter().map(|&item| item.to_owned()).collect::<Vec<_>>();
    ExcludeRules::new(&owned(names), &owned(paths)).map_err(|error| error.to_string())
}

#[test]
fn name_patterns_match_whole_names_ignoring_case() {
    let rules = rules(&[".venv", "*.TMP", "node_?odules"], &[]).expect("valid");
    assert!(rules.excludes_name(".venv"));
    assert!(rules.excludes_name(".VENV"));
    assert!(rules.excludes_name("build.tmp"));
    assert!(rules.excludes_name("node_modules"));
    assert!(!rules.excludes_name("my.venv.txt"));
    assert!(!rules.excludes_name("tmp"));
    assert!(!rules.has_path_rules());
}

#[test]
fn path_patterns_accept_either_separator_and_stay_within_folders() {
    let rules = rules(&[], &["C:\\Windows\\", "D:/data/*/cache", "**/.git"]).expect("valid");
    assert!(rules.has_path_rules());
    assert!(rules.excludes_path("C:\\Windows"));
    assert!(rules.excludes_path("c:\\windows"));
    assert!(!rules.excludes_path("C:\\Windows\\System32"));
    assert!(rules.excludes_path("D:\\data\\x\\cache"));
    assert!(!rules.excludes_path("D:\\data\\x\\y\\cache"));
    assert!(rules.excludes_path("E:\\src\\repo\\.git"));
}

#[test]
fn blank_patterns_are_ignored() {
    let rules = rules(&["", "  "], &[" "]).expect("valid");
    assert!(!rules.excludes_name(""));
    assert!(!rules.has_path_rules());
}

#[test]
fn invalid_patterns_are_reported_with_the_pattern() {
    let error = rules(&["[abc"], &[]).expect_err("unclosed class");
    assert!(error.starts_with("invalid pattern \"[abc\": "), "{error}");
    let path_error = rules(&[], &["C:\\{a"]).expect_err("unclosed alternation");
    assert!(path_error.starts_with("invalid pattern \"C:\\{a\": "), "{path_error}");
}

#[test]
fn patterns_too_large_to_compile_are_rejected() {
    let alternatives: Vec<String> = (0..400_000_u32).map(|value| format!("x{value}")).collect();
    let huge = format!("*{{{}}}*", alternatives.join(","));
    let error = rules(&[&huge], &[]).expect_err("too large");
    assert!(
        error.starts_with("invalid pattern \"*{x0,x1,"),
        "{}",
        error.get(..80).unwrap_or_default()
    );
}

#[test]
fn name_patterns_must_not_contain_separators() {
    let error = rules(&["a\\b"], &[]).expect_err("separator in a name");
    assert!(error.contains("add it to the excluded paths instead"), "{error}");
    drop(rules(&["a/b"], &[]).expect_err("separator in a name"));
}

#[test]
fn the_default_rules_exclude_nothing() {
    let rules = ExcludeRules::default();
    assert!(!rules.excludes_name(".venv") && !rules.excludes_path("C:\\Windows"));
    assert!(!rules.has_path_rules());
}
