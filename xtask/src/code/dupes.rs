use alloc::collections::btree_map::Entry;
use alloc::collections::{BTreeMap, BTreeSet};

use proc_macro2::{Group, Ident, Literal, Span, TokenStream, TokenTree};
use quote::ToTokens as _;
use syn::spanned::Spanned as _;
use syn::token::Colon;
use syn::visit::{self, Visit};
use syn::visit_mut::{self, VisitMut};
use syn::{
    Block, ExprPath, FieldPat, FieldValue, ImplItemFn, Item, ItemFn, Macro, PatIdent, Signature,
    Stmt, TraitItemFn,
};

use super::{Finding, Source};
use crate::config::{DUPLICATE_WINDOW, MIN_DUPLICATE_STATEMENTS};

#[derive(Default)]
struct Bindings {
    names: BTreeSet<String>,
}

impl Visit<'_> for Bindings {
    fn visit_item(&mut self, _i: &Item) {}

    fn visit_pat_ident(&mut self, i: &PatIdent) {
        let name = i.ident.to_string();
        if !name.starts_with(char::is_uppercase) {
            let _new = self.names.insert(name);
        }
        visit::visit_pat_ident(self, i);
    }
}

#[derive(Default)]
struct Collector {
    entries: Vec<(String, Span)>,
}

impl Collector {
    fn function(&mut self, signature: &Signature, block: &Block) {
        let mut bindings = Bindings::default();
        signature.inputs.iter().for_each(|input| bindings.visit_fn_arg(input));
        bindings.visit_block(block);
        if block.stmts.len() >= MIN_DUPLICATE_STATEMENTS {
            let key = function_key(&bindings.names, signature, block);
            self.entries.push((format!("fn {key}"), signature.ident.span()));
        }
        let mut windows = Windows::default();
        windows.visit_block(block);
        for (first, window) in windows.found {
            let mut renamer = Renamer::new(&bindings.names);
            let key = window
                .iter()
                .map(|statement| {
                    let mut copy = statement.clone();
                    renamer.visit_stmt_mut(&mut copy);
                    copy.to_token_stream().to_string()
                })
                .collect::<Vec<_>>()
                .join(" ");
            self.entries.push((format!("block {key}"), first.span()));
        }
    }
}

impl Visit<'_> for Collector {
    fn visit_impl_item_fn(&mut self, i: &ImplItemFn) {
        self.function(&i.sig, &i.block);
        visit::visit_impl_item_fn(self, i);
    }

    fn visit_item_fn(&mut self, i: &ItemFn) {
        self.function(&i.sig, &i.block);
        visit::visit_item_fn(self, i);
    }

    fn visit_trait_item_fn(&mut self, i: &TraitItemFn) {
        if let Some(block) = i.default.as_ref() {
            self.function(&i.sig, block);
        }
        visit::visit_trait_item_fn(self, i);
    }
}

struct Renamer<'names> {
    bound: &'names BTreeSet<String>,
    placeholders: BTreeMap<String, usize>,
}

impl<'names> Renamer<'names> {
    const fn new(bound: &'names BTreeSet<String>) -> Self {
        Self { bound, placeholders: BTreeMap::new() }
    }

    fn rename(&mut self, name: &str) -> Option<String> {
        self.bound.contains(name).then(|| {
            let next = self.placeholders.len();
            format!("__local{}", self.placeholders.entry(name.to_owned()).or_insert(next))
        })
    }

    fn tokens(&mut self, stream: TokenStream) -> TokenStream {
        stream
            .into_iter()
            .map(|token| match token {
                TokenTree::Ident(ident) => match self.rename(&ident.to_string()) {
                    Some(name) => TokenTree::Ident(Ident::new(&name, ident.span())),
                    None => TokenTree::Ident(ident),
                },
                TokenTree::Group(group) => {
                    let mut copy = Group::new(group.delimiter(), self.tokens(group.stream()));
                    copy.set_span(group.span());
                    TokenTree::Group(copy)
                }
                TokenTree::Literal(literal) => {
                    let text = format_args(&literal.to_string(), &mut |name| self.rename(name));
                    TokenTree::Literal(text.parse::<Literal>().unwrap_or(literal))
                }
                TokenTree::Punct(_) => token,
            })
            .collect()
    }
}

impl VisitMut for Renamer<'_> {
    fn visit_expr_path_mut(&mut self, i: &mut ExprPath) {
        if i.path.leading_colon.is_none() && i.path.segments.len() == 1 {
            for segment in &mut i.path.segments {
                rename_ident(self, &mut segment.ident);
            }
        }
        visit_mut::visit_expr_path_mut(self, i);
    }

    fn visit_field_pat_mut(&mut self, i: &mut FieldPat) {
        i.colon_token = Some(Colon::default());
        visit_mut::visit_field_pat_mut(self, i);
    }

    fn visit_field_value_mut(&mut self, i: &mut FieldValue) {
        i.colon_token = Some(Colon::default());
        visit_mut::visit_field_value_mut(self, i);
    }

    fn visit_macro_mut(&mut self, i: &mut Macro) {
        i.tokens = self.tokens(i.tokens.clone());
    }

    fn visit_pat_ident_mut(&mut self, i: &mut PatIdent) {
        rename_ident(self, &mut i.ident);
        visit_mut::visit_pat_ident_mut(self, i);
    }
}

#[derive(Default)]
struct Windows<'ast> {
    found: Vec<(&'ast Stmt, &'ast [Stmt])>,
}

impl<'ast> Visit<'ast> for Windows<'ast> {
    fn visit_block(&mut self, i: &'ast Block) {
        self.found.extend(i.stmts.iter().zip(i.stmts.windows(DUPLICATE_WINDOW)));
        visit::visit_block(self, i);
    }

    fn visit_item(&mut self, _i: &'ast Item) {}
}

pub(super) fn check(sources: &[Source], findings: &mut Vec<Finding>) {
    let mut first_seen: BTreeMap<String, (&Source, Span)> = BTreeMap::new();
    for source in sources {
        let mut collector = Collector::default();
        collector.visit_file(&source.syntax);
        for (key, span) in collector.entries {
            match first_seen.entry(key) {
                Entry::Occupied(found) => {
                    let (first, first_span) = found.get();
                    let original = format!("{}:{}", first.path, first_span.start().line);
                    let message = format!("duplicates the code at {original}; extract it");
                    findings.push(source.finding(span, message));
                }
                Entry::Vacant(slot) => {
                    let _inserted = slot.insert((source, span));
                }
            }
        }
    }
}

fn function_key(bound: &BTreeSet<String>, signature: &Signature, block: &Block) -> TokenStream {
    let mut renamer = Renamer::new(bound);
    let (mut inputs, mut output, mut body) =
        (signature.inputs.clone(), signature.output.clone(), block.clone());
    inputs.iter_mut().for_each(|input| renamer.visit_fn_arg_mut(input));
    renamer.visit_return_type_mut(&mut output);
    renamer.visit_block_mut(&mut body);
    let mut tokens = TokenStream::new();
    inputs.to_tokens(&mut tokens);
    output.to_tokens(&mut tokens);
    body.to_tokens(&mut tokens);
    tokens
}

fn format_args(text: &str, rename: &mut dyn FnMut(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        out.push('{');
        if let Some(escaped) = after.strip_prefix('{') {
            out.push('{');
            rest = escaped;
            continue;
        }
        let end = after
            .find(|character: char| !(character.is_alphanumeric() || character == '_'))
            .unwrap_or(after.len());
        let (name, tail) = after.split_at(end);
        let renamed = if tail.starts_with(['}', ':']) { rename(name) } else { None };
        out.push_str(renamed.as_deref().unwrap_or(name));
        rest = tail;
    }
    out.push_str(rest);
    out
}

fn rename_ident(renamer: &mut Renamer<'_>, ident: &mut Ident) {
    if let Some(name) = renamer.rename(&ident.to_string()) {
        *ident = Ident::new(&name, ident.span());
    }
}
