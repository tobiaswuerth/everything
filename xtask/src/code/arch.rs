use proc_macro2::Span;
use syn::visit::{self, Visit};
use syn::{ExprMethodCall, ItemUse, Macro, Path, UseTree};

use super::tokens::paths_in;
use super::{Finding, Source};
use crate::config::{
    CLOCK_METHODS, CLOCK_READS, CONTAINED, CRATE_ROOTS, IO_PATHS, LAYERED_ROOT, LAYERS, PURE_LAYER,
};

#[derive(Default)]
struct PathVisitor {
    clock_calls: Vec<(String, Span)>,
    paths: Vec<(String, Span)>,
}

impl Visit<'_> for PathVisitor {
    fn visit_expr_method_call(&mut self, i: &ExprMethodCall) {
        let method = i.method.to_string();
        if i.args.is_empty() && CLOCK_METHODS.contains(&method.as_str()) {
            self.clock_calls.push((method, i.method.span()));
        }
        visit::visit_expr_method_call(self, i);
    }

    fn visit_item_use(&mut self, i: &ItemUse) {
        flatten(&i.tree, "", &mut self.paths);
    }

    fn visit_macro(&mut self, i: &Macro) {
        paths_in(i.tokens.clone(), &[], &mut self.paths);
        visit::visit_macro(self, i);
    }

    fn visit_path(&mut self, i: &Path) {
        let text = i
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect::<Vec<_>>()
            .join("::");
        let span = i.segments.first().map_or_else(Span::call_site, |segment| segment.ident.span());
        if i.segments.len() > 1 {
            self.paths.push((text, span));
        }
        visit::visit_path(self, i);
    }
}

pub(super) fn absolute<'path>(current: &[&'path str], path: &'path str) -> Option<Vec<&'path str>> {
    let mut segments = path.split("::").peekable();
    if segments.next_if_eq(&"crate").is_some() {
        return Some(segments.collect());
    }
    let mut module = current.to_vec();
    if !segments.peek().is_some_and(|&first| first == "super" || first == "self") {
        return None;
    }
    while let Some(step) = segments.next_if(|&step| step == "super" || step == "self") {
        if step == "super" {
            let _parent: &str = module.pop()?;
        }
    }
    module.extend(segments);
    Some(module)
}

pub(super) fn check(source: &Source, findings: &mut Vec<Finding>) {
    let visitor = visit_source(source);
    let module = module_of(&source.path).unwrap_or_default();
    let layer = layer_of(&module);
    for (path, span) in visitor.paths {
        if let Some(message) = violation(&source.path, &module, layer, &path) {
            findings.push(source.finding(span, message));
        }
    }
    if layer == Some(PURE_LAYER) {
        for (method, span) in visitor.clock_calls {
            let message =
                format!("the {PURE_LAYER} layer does no I/O, but reads the clock: {method}");
            findings.push(source.finding(span, message));
        }
    }
}

fn flatten(tree: &UseTree, prefix: &str, paths: &mut Vec<(String, Span)>) {
    let join = |name: String| if prefix.is_empty() { name } else { format!("{prefix}::{name}") };
    match tree {
        UseTree::Path(path) => flatten(&path.tree, &join(path.ident.to_string()), paths),
        UseTree::Name(name) if name.ident == "self" => {
            paths.push((prefix.to_owned(), name.ident.span()));
        }
        UseTree::Name(name) => paths.push((join(name.ident.to_string()), name.ident.span())),
        UseTree::Rename(rename) => {
            paths.push((join(rename.ident.to_string()), rename.ident.span()));
        }
        UseTree::Glob(glob) => paths.push((join("*".to_owned()), glob.star_token.span)),
        UseTree::Group(group) => {
            for item in &group.items {
                flatten(item, prefix, paths);
            }
        }
    }
}

fn layer_of(module: &[&str]) -> Option<&'static str> {
    let first = *module.first()?;
    LAYERS.iter().map(|&(name, _)| name).find(|&name| name == first)
}

pub(super) fn module_of(file: &str) -> Option<Vec<&str>> {
    let rest = file.strip_prefix(LAYERED_ROOT)?.strip_prefix('/')?;
    if CRATE_ROOTS.contains(&rest) {
        return Some(Vec::new());
    }
    Some(rest.trim_end_matches(".rs").split('/').collect())
}

fn reads_clock(path: &str) -> bool {
    CLOCK_READS.iter().any(|&read| {
        path == read || path.strip_suffix(read).is_some_and(|rest| rest.ends_with("::"))
    })
}

pub(super) fn references(source: &Source) -> Vec<(String, Span)> {
    visit_source(source).paths
}

fn starts_with(path: &str, prefix: &str) -> bool {
    path == prefix || path.strip_prefix(prefix).is_some_and(|rest| rest.starts_with("::"))
}

fn contained(file: &str, path: &str) -> Option<String> {
    let first = path.split("::").next().unwrap_or_default();
    let &(library, owner) = CONTAINED.iter().find(|&&(library, _)| library == first)?;
    let inside =
        file.strip_prefix(owner).is_some_and(|rest| rest == ".rs" || rest.starts_with('/'));
    (!inside).then(|| format!("{library} may only be used in {owner}"))
}

fn layered(module: &[&str], current: &str, path: &str) -> Option<String> {
    let io = IO_PATHS.iter().any(|&prefix| starts_with(path, prefix)) || reads_clock(path);
    if current == PURE_LAYER && io {
        return Some(format!("the {current} layer does no I/O, but uses {path}"));
    }
    let target = absolute(module, path)?.first().copied().unwrap_or_default();
    let allowed =
        LAYERS.iter().find(|&&(name, _)| name == current).map_or(&[][..], |&(_, allowed)| allowed);
    let is_layer = LAYERS.iter().any(|&(name, _)| name == target);
    (is_layer && !allowed.contains(&target))
        .then(|| format!("the {current} layer must not depend on {target}"))
}

fn violation(file: &str, module: &[&str], layer: Option<&str>, path: &str) -> Option<String> {
    contained(file, path).or_else(|| layered(module, layer?, path))
}

fn visit_source(source: &Source) -> PathVisitor {
    let mut visitor = PathVisitor::default();
    visitor.visit_file(&source.syntax);
    visitor
}
