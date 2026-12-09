use alloc::collections::BTreeMap;

use proc_macro2::Span;
use quote::ToTokens as _;
use syn::spanned::Spanned as _;
use syn::visit::{self, Visit};
use syn::{
    Block, ExprBinary, ExprForLoop, ExprIf, ExprMatch, ExprTry, ExprWhile, FnArg, ImplItem,
    ImplItemFn, ItemFn, ItemImpl, Local, Signature, Stmt, TraitItemFn,
};

use super::{Finding, Source};
use crate::config::{
    MAX_COMPLEXITY, MAX_FILE_LINES, MAX_METHODS_PER_TYPE, MAX_PARAMETERS, MAX_STATEMENTS,
};

#[derive(Debug, Default)]
struct Counter {
    branches: usize,
    statements: usize,
}

impl Visit<'_> for Counter {
    fn visit_expr_binary(&mut self, i: &ExprBinary) {
        if matches!(i.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) {
            self.branches = self.branches.saturating_add(1);
        }
        visit::visit_expr_binary(self, i);
    }

    fn visit_expr_for_loop(&mut self, i: &ExprForLoop) {
        self.branches = self.branches.saturating_add(1);
        visit::visit_expr_for_loop(self, i);
    }

    fn visit_expr_if(&mut self, i: &ExprIf) {
        self.branches = self.branches.saturating_add(1);
        visit::visit_expr_if(self, i);
    }

    fn visit_expr_match(&mut self, i: &ExprMatch) {
        self.branches = self.branches.saturating_add(i.arms.len().saturating_sub(1));
        visit::visit_expr_match(self, i);
    }

    fn visit_expr_try(&mut self, i: &ExprTry) {
        self.branches = self.branches.saturating_add(1);
        visit::visit_expr_try(self, i);
    }

    fn visit_expr_while(&mut self, i: &ExprWhile) {
        self.branches = self.branches.saturating_add(1);
        visit::visit_expr_while(self, i);
    }

    fn visit_item_fn(&mut self, _i: &ItemFn) {}

    fn visit_local(&mut self, i: &Local) {
        if i.init.as_ref().is_some_and(|init| init.diverge.is_some()) {
            self.branches = self.branches.saturating_add(1);
        }
        visit::visit_local(self, i);
    }

    fn visit_stmt(&mut self, i: &Stmt) {
        self.statements = self.statements.saturating_add(1);
        visit::visit_stmt(self, i);
    }
}

struct FunctionVisitor<'source> {
    findings: &'source mut Vec<Finding>,
    source: &'source Source,
}

impl FunctionVisitor<'_> {
    fn measure(&mut self, signature: &Signature, block: &Block) {
        let parameters =
            signature.inputs.iter().filter(|input| matches!(input, FnArg::Typed(_))).count();
        let mut counter = Counter::default();
        counter.visit_block(block);
        let limits = [
            ("parameters", parameters, MAX_PARAMETERS),
            ("statements", counter.statements, MAX_STATEMENTS),
            ("cyclomatic complexity", counter.branches.saturating_add(1), MAX_COMPLEXITY),
        ];
        for (what, actual, maximum) in limits {
            if actual > maximum {
                let name = &signature.ident;
                let message = format!("{name} has {what} {actual}, the limit is {maximum}");
                self.findings.push(self.source.finding(name.span(), message));
            }
        }
    }
}

impl Visit<'_> for FunctionVisitor<'_> {
    fn visit_impl_item_fn(&mut self, i: &ImplItemFn) {
        self.measure(&i.sig, &i.block);
        visit::visit_impl_item_fn(self, i);
    }

    fn visit_item_fn(&mut self, i: &ItemFn) {
        self.measure(&i.sig, &i.block);
        visit::visit_item_fn(self, i);
    }

    fn visit_trait_item_fn(&mut self, i: &TraitItemFn) {
        if let Some(block) = i.default.as_ref() {
            self.measure(&i.sig, block);
        }
        visit::visit_trait_item_fn(self, i);
    }
}

#[derive(Default)]
struct ImplVisitor {
    methods: Vec<(String, Span, usize)>,
}

impl Visit<'_> for ImplVisitor {
    fn visit_item_impl(&mut self, i: &ItemImpl) {
        if i.trait_.is_none() {
            let count = i.items.iter().filter(|item| matches!(item, ImplItem::Fn(_))).count();
            self.methods.push((i.self_ty.to_token_stream().to_string(), i.self_ty.span(), count));
        }
        visit::visit_item_impl(self, i);
    }
}

pub(super) fn check(source: &Source, findings: &mut Vec<Finding>) {
    let lines = source.text.lines().count();
    if lines > MAX_FILE_LINES {
        findings.push(Finding {
            file: source.path.clone(),
            line: 1,
            message: format!("the module has {lines} lines, the limit is {MAX_FILE_LINES}"),
        });
    }
    FunctionVisitor { findings, source }.visit_file(&source.syntax);
}

pub(super) fn check_types(sources: &[Source], findings: &mut Vec<Finding>) {
    let mut totals: BTreeMap<(String, String), (usize, &Source, Span)> = BTreeMap::new();
    for source in sources {
        let crate_root = source.path.split("/src/").next().unwrap_or_default().to_owned();
        let mut visitor = ImplVisitor::default();
        visitor.visit_file(&source.syntax);
        for (name, span, count) in visitor.methods {
            let entry = totals.entry((crate_root.clone(), name)).or_insert((0, source, span));
            entry.0 = entry.0.saturating_add(count);
        }
    }
    for ((_, name), (count, source, span)) in totals {
        if count > MAX_METHODS_PER_TYPE {
            findings.push(source.finding(
                span,
                format!("{name} has {count} methods, the limit is {MAX_METHODS_PER_TYPE}"),
            ));
        }
    }
}
