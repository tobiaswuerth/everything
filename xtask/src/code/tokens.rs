use proc_macro2::{Delimiter, Group, Ident, Span, TokenStream, TokenTree};

struct Scan<'out> {
    current: Vec<String>,
    paths: &'out mut Vec<(String, Span)>,
    prefix: Vec<String>,
    start: Span,
}

impl Scan<'_> {
    fn finish(&mut self) {
        if self.current.len() > self.prefix.len() && self.current.len() > 1 {
            self.paths.push((self.current.join("::"), self.start));
        }
        self.current.clone_from(&self.prefix);
    }

    fn group(&mut self, group: &Group, joined: bool) {
        if joined && group.delimiter() == Delimiter::Brace {
            paths_in(group.stream(), &self.current, self.paths);
            self.current.clone_from(&self.prefix);
        } else {
            self.finish();
            paths_in(group.stream(), &[], self.paths);
        }
    }

    fn ident(&mut self, ident: &Ident, joined: bool) {
        if !joined {
            self.finish();
        }
        if self.current.len() == self.prefix.len() {
            self.start = ident.span();
        }
        self.current.push(ident.to_string());
    }
}

pub(super) fn paths_in(tokens: TokenStream, prefix: &[String], paths: &mut Vec<(String, Span)>) {
    let mut scan =
        Scan { current: prefix.to_vec(), paths, prefix: prefix.to_vec(), start: Span::call_site() };
    let (mut colon, mut joined) = (false, false);
    for token in tokens {
        let is_colon = matches!(&token, TokenTree::Punct(punct) if punct.as_char() == ':');
        match token {
            TokenTree::Ident(ident) => scan.ident(&ident, joined),
            TokenTree::Group(group) => scan.group(&group, joined),
            TokenTree::Punct(_) | TokenTree::Literal(_) if !is_colon => scan.finish(),
            TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
        joined = is_colon && colon;
        colon = is_colon && !joined;
    }
    scan.finish();
}
