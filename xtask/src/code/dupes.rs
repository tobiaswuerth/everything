use alloc::collections::BTreeMap;

use proc_macro2::{Span, TokenStream};
use quote::ToTokens as _;
use syn::spanned::Spanned as _;
use syn::visit::{self, Visit};
use syn::{Block, ImplItemFn, ItemFn, Signature};

use super::{Finding, Source};
use crate::config::{DUPLICATE_WINDOW, MIN_DUPLICATE_STATEMENTS};

#[derive(Default)]
struct Collector {
    entries: Vec<(String, Span)>,
}

impl Collector {
    fn function(&mut self, signature: &Signature, block: &Block) {
        if block.stmts.len() >= MIN_DUPLICATE_STATEMENTS {
            let mut tokens = TokenStream::new();
            signature.inputs.to_tokens(&mut tokens);
            signature.output.to_tokens(&mut tokens);
            block.to_tokens(&mut tokens);
            self.entries.push((format!("fn {tokens}"), signature.ident.span()));
        }
    }
}

impl Visit<'_> for Collector {
    fn visit_block(&mut self, i: &Block) {
        for window in i.stmts.windows(DUPLICATE_WINDOW) {
            let key = window
                .iter()
                .map(|statement| statement.to_token_stream().to_string())
                .collect::<Vec<_>>()
                .join(" ");
            let Some(first) = window.first() else { continue };
            self.entries.push((format!("block {key}"), first.span()));
        }
        visit::visit_block(self, i);
    }

    fn visit_impl_item_fn(&mut self, i: &ImplItemFn) {
        self.function(&i.sig, &i.block);
        visit::visit_impl_item_fn(self, i);
    }

    fn visit_item_fn(&mut self, i: &ItemFn) {
        self.function(&i.sig, &i.block);
        visit::visit_item_fn(self, i);
    }
}

pub(super) fn check(sources: &[Source], findings: &mut Vec<Finding>) {
    let mut seen: BTreeMap<String, Vec<(&Source, Span)>> = BTreeMap::new();
    for source in sources {
        let mut collector = Collector::default();
        collector.visit_file(&source.syntax);
        for (key, span) in collector.entries {
            seen.entry(key).or_default().push((source, span));
        }
    }
    for places in seen.values() {
        let Some(((first, first_span), rest)) = places.split_first() else { continue };
        let original = format!("{}:{}", first.path, first_span.start().line);
        for (source, span) in rest {
            let message = format!("duplicates the code at {original}; extract it");
            findings.push(source.finding(*span, message));
        }
    }
}
