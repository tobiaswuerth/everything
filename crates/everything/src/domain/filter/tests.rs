use super::{ExcludeRules, LIMITS, Limits};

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
fn every_list_within_the_limits_can_be_searched() {
    let dense = format!("x{}", "?".repeat(999));
    let stars = format!("x{}", "*?".repeat(499));
    let numbers: Vec<String> = (0..10_000_u32).map(|number| format!("{number:010}")).collect();
    let short: Vec<&str> = numbers.iter().map(String::as_str).collect();
    for list in [vec![dense.as_str(); 100], vec![stars.as_str(); 100], short] {
        drop(rules(&list, &list).expect("within the limits"));
    }
}

#[test]
fn a_list_too_complex_to_search_together_is_refused_in_a_few_words() {
    let dense = vec![format!("x{}", "?".repeat(999)); 160];
    let roomy = Limits { characters: 400_000, ..LIMITS };
    let error = ExcludeRules::limited(&dense, &[], roomy).expect_err("too complex").to_string();
    assert!(error.starts_with("the excluded names are too complex to search together"), "{error}");
    assert!(error.ends_with("; remove or shorten some"), "{error}");
    assert!(error.len() < 200, "the patterns are not repeated: {} characters", error.len());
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

#[test]
fn a_rule_also_matches_its_exact_text_even_where_it_reads_as_glob_syntax() {
    let paths = ["D:\\Photos\\[old]", "C:\\AppData\\{0A1B-2C3D}"];
    let rules = rules(&["[draft]", "{tmp}"], &paths).expect("valid");
    assert!(rules.excludes_name("[draft]") && rules.excludes_name("[DRAFT]"), "names, any case");
    assert!(rules.excludes_name("{tmp}"));
    assert!(rules.excludes_path("D:\\Photos\\[old]") && rules.excludes_path("d:\\photos\\[OLD]"));
    assert!(rules.excludes_path("C:\\AppData\\{0A1B-2C3D}"), "a folder named like a GUID");
    assert!(rules.excludes_name("d") && rules.excludes_path("D:\\Photos\\o"), "still globs");
    assert!(!rules.excludes_name("[draft] copy") && !rules.excludes_path("D:\\Photos\\[old]\\x"));
}

#[test]
fn a_name_without_a_pattern_character_is_not_compared_with_the_literal_names() {
    let rules = rules(&["[x]"], &[]).expect("valid");
    assert!(rules.excludes_name("[X]"), "the literal name, in any case");
    assert!(!rules.excludes_name("plain"));
}
