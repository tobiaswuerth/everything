use syn::ItemMod;
use syn::visit::{self, Visit};

use super::{Finding, Source};

struct InlineModules<'check> {
    findings: &'check mut Vec<Finding>,
    source: &'check Source,
}

impl Visit<'_> for InlineModules<'_> {
    fn visit_item_mod(&mut self, i: &ItemMod) {
        if i.content.is_some() {
            let message =
                format!("the module {} is written inline; give it a file of its own", i.ident);
            self.findings.push(self.source.finding(i.ident.span(), message));
        }
        visit::visit_item_mod(self, i);
    }
}

pub(super) fn check(source: &Source, findings: &mut Vec<Finding>) {
    InlineModules { findings, source }.visit_file(&source.syntax);
}
