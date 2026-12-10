use alloc::collections::{BTreeMap, BTreeSet};

use proc_macro2::Span;

use super::arch::{absolute, module_of, references};
use super::{Finding, Source};
use crate::config::LAYERS;

type Edges<'source> = BTreeMap<String, BTreeMap<String, (&'source Source, Span)>>;

pub(super) fn check(sources: &[Source], findings: &mut Vec<Finding>) {
    let production: Vec<(&Source, Vec<&str>, String)> = sources
        .iter()
        .filter_map(|source| {
            let module = module_of(&source.path)?;
            let name = node(&module).filter(|_| !module.contains(&"tests"))?;
            Some((source, module, name))
        })
        .collect();
    let modules: BTreeSet<&str> = production.iter().map(|(_, _, name)| name.as_str()).collect();
    let mut edges: Edges<'_> = BTreeMap::new();
    for (source, module, from) in &production {
        for (path, span) in references(source) {
            let Some(to) = absolute(module, &path).and_then(|segments| node(&segments)) else {
                continue;
            };
            if to != *from && modules.contains(to.as_str()) && layer(&to) == layer(from) {
                let _first =
                    edges.entry(from.clone()).or_default().entry(to).or_insert((*source, span));
            }
        }
    }
    report(&edges, findings);
}

fn layer(module: &str) -> &str {
    module.split("::").next().unwrap_or_default()
}

fn node(segments: &[&str]) -> Option<String> {
    let [top, module, ..] = segments else { return None };
    LAYERS.iter().any(|&(name, _)| name == *top).then(|| format!("{top}::{module}"))
}

fn reachable<'graph>(edges: &'graph Edges<'_>, start: &str) -> BTreeSet<&'graph str> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![start];
    while let Some(module) = stack.pop() {
        for next in edges.get(module).into_iter().flat_map(BTreeMap::keys) {
            if seen.insert(next.as_str()) {
                stack.push(next);
            }
        }
    }
    seen
}

fn report(edges: &Edges<'_>, findings: &mut Vec<Finding>) {
    let mut reported: BTreeSet<&str> = BTreeSet::new();
    for (start, targets) in edges {
        if reported.contains(start.as_str()) {
            continue;
        }
        let members: Vec<&str> = reachable(edges, start)
            .into_iter()
            .filter(|&other| reachable(edges, other).contains(start.as_str()))
            .collect();
        let Some(&(source, span)) =
            targets.iter().find(|&(to, _)| members.contains(&to.as_str())).map(|(_, place)| place)
        else {
            continue;
        };
        reported.extend(&members);
        let message =
            format!("the modules {} depend on each other in a cycle; break it", members.join(", "));
        findings.push(source.finding(span, message));
    }
}
