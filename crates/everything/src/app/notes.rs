use alloc::collections::BTreeMap;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Topic {
    Live,
    Load,
    Save,
    Scan,
    Settings,
    Watch,
}

// The messages shown to the user, each owned by the topic that reported it: a topic replaces or
// clears only its own, so a problem stays shown until whatever reported it knows it is over.
#[derive(Debug)]
pub(crate) struct Notes<T>(BTreeMap<T, Vec<String>>);

impl<T> Default for Notes<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T> Notes<T>
where
    T: Copy + Ord,
{
    pub(crate) fn clear(&mut self, topic: T) {
        let _gone: Option<Vec<String>> = self.0.remove(&topic);
    }

    pub(crate) fn lines(&self) -> impl Iterator<Item = &str> {
        self.0.values().flatten().map(String::as_str)
    }

    pub(crate) fn put(&mut self, topic: T, line: String) {
        self.set(topic, Some(line));
    }

    pub(crate) fn set<I>(&mut self, topic: T, lines: I)
    where
        I: IntoIterator<Item = String>,
    {
        let shown: Vec<String> = lines.into_iter().collect();
        if shown.is_empty() {
            self.clear(topic);
        } else {
            let _replaced: Option<Vec<String>> = self.0.insert(topic, shown);
        }
    }
}
