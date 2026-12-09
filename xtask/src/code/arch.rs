use proc_macro2::Span;
use syn::visit::{self, Visit};
use syn::{ItemUse, Path, UseTree};

use super::{Finding, Source};
use crate::config::{CONTAINED, CRATE_ROOTS, IO_PATHS, LAYERED_ROOT, LAYERS, PURE_LAYER};

#[derive(Default)]
struct PathVisitor {
    paths: Vec<(String, Span)>,
}

impl Visit<'_> for PathVisitor {
    fn visit_item_use(&mut self, i: &ItemUse) {
        flatten(&i.tree, "", &mut self.paths);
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

pub(super) fn check(source: &Source, findings: &mut Vec<Finding>) {
    let mut visitor = PathVisitor::default();
    visitor.visit_file(&source.syntax);
    let layer = layer_of(&source.path);
    for (path, span) in visitor.paths {
        if let Some(message) = violation(&source.path, layer, &path) {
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

fn layer_of(file: &str) -> Option<&'static str> {
    let first = *module_of(file)?.first()?;
    LAYERS.iter().map(|&(name, _)| name).find(|&name| name == first)
}

fn module_of(file: &str) -> Option<Vec<&str>> {
    let rest = file.strip_prefix(LAYERED_ROOT)?.strip_prefix('/')?;
    if CRATE_ROOTS.contains(&rest) {
        return Some(Vec::new());
    }
    Some(rest.trim_end_matches(".rs").split('/').collect())
}

fn starts_with(path: &str, prefix: &str) -> bool {
    path == prefix || path.strip_prefix(prefix).is_some_and(|rest| rest.starts_with("::"))
}

fn target_of<'path>(file: &'path str, path: &'path str) -> Option<&'path str> {
    let mut segments = path.split("::").peekable();
    if segments.next_if_eq(&"crate").is_some() {
        return segments.next();
    }
    let mut module = module_of(file)?;
    let relative = segments.peek().is_some_and(|&first| first == "super" || first == "self");
    while let Some(step) = segments.next_if(|&step| step == "super" || step == "self") {
        if step == "super" {
            let _parent: &str = module.pop()?;
        }
    }
    relative.then(|| module.first().copied().or_else(|| segments.next()))?
}

fn violation(file: &str, layer: Option<&str>, path: &str) -> Option<String> {
    let first = path.split("::").next().unwrap_or_default();
    if let Some(&(library, owner)) = CONTAINED.iter().find(|&&(library, _)| library == first) {
        let owned =
            file.strip_prefix(owner).is_some_and(|rest| rest == ".rs" || rest.starts_with('/'));
        if !owned {
            return Some(format!("{library} may only be used in {owner}"));
        }
    }
    let current = layer?;
    if current == PURE_LAYER && IO_PATHS.iter().any(|&prefix| starts_with(path, prefix)) {
        return Some(format!("the {current} layer does no I/O, but uses {path}"));
    }
    let target = target_of(file, path)?;
    let allowed =
        LAYERS.iter().find(|&&(name, _)| name == current).map_or(&[][..], |&(_, allowed)| allowed);
    let is_layer = LAYERS.iter().any(|&(name, _)| name == target);
    (is_layer && !allowed.contains(&target))
        .then(|| format!("the {current} layer must not depend on {target}"))
}
