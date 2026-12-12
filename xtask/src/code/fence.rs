use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens as _;

use super::{Finding, Source};
use crate::config::UNSAFE_FENCE;

const WORKSPACE_DENY: (&str, &str) = ("Cargo.toml", "unsafe_code = \"deny\"");

// Tokens, not the syntax tree, so that unsafe code inside macro bodies is found too.
pub(super) fn check(source: &Source, findings: &mut Vec<Finding>) {
    let inside = source
        .path
        .strip_prefix(UNSAFE_FENCE)
        .is_some_and(|rest| rest == ".rs" || rest.starts_with('/'));
    if !inside {
        walk(source.syntax.to_token_stream(), source, findings);
    }
}

fn walk(tokens: TokenStream, source: &Source, findings: &mut Vec<Finding>) {
    for token in tokens {
        match token {
            TokenTree::Group(group) => walk(group.stream(), source, findings),
            TokenTree::Ident(ident) if ident == "unsafe" => findings.push(
                source.finding(ident.span(), format!("unsafe code belongs in {UNSAFE_FENCE}")),
            ),
            TokenTree::Ident(ident) if ident == "unsafe_code" => findings.push(source.finding(
                ident.span(),
                format!("the unsafe_code lint may only be set in {UNSAFE_FENCE}"),
            )),
            TokenTree::Ident(_) | TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
    }
}

// A lint set in a manifest, in Cargo's configuration or in a workflow's flags reaches every crate;
// only the workspace's deny of unsafe_code may stand there.
pub(super) fn check_configs(configs: &[(String, String)], findings: &mut Vec<Finding>) {
    for (path, text) in configs {
        for (number, line) in text.lines().enumerate() {
            let setting = line.trim();
            let mentioned = setting.contains("unsafe_code") && !setting.starts_with('#');
            if mentioned && (path.as_str(), setting) != WORKSPACE_DENY {
                findings.push(Finding {
                    file: path.clone(),
                    line: number.saturating_add(1),
                    message: format!("the unsafe_code lint may only be set in {UNSAFE_FENCE}"),
                });
            }
        }
    }
}
