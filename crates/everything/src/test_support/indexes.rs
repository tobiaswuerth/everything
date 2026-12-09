use std::collections::HashMap;

use crate::domain::index::{EntryId, Index, IndexBuilder, MAX_NAME_BYTES, Meta, SEPARATOR};

pub(crate) fn flat_index<'name, I>(files: I) -> Index
where
    I: IntoIterator<Item = (&'name str, Meta)>,
{
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let root = builder.push(None, "R:", Meta::dir(0)).expect("root fits");
    for (name, meta) in files {
        let _id = builder.push(Some(root), name, meta).expect("fits");
    }
    builder.finish()
}

pub(crate) fn index_of(entries: &[(&str, Meta)]) -> Index {
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let mut ids: HashMap<&str, EntryId> = HashMap::new();
    for &(path, meta) in entries {
        let (parent, name) = path.rsplit_once(SEPARATOR).map_or((None, path), |(folder, name)| {
            (Some(*ids.get(folder).expect("parents are listed before their children")), name)
        });
        let id = builder.push(parent, name, meta).expect("fixture fits the index");
        assert!(ids.insert(path, id).is_none(), "fixture paths are unique: {path}");
    }
    builder.finish()
}

pub(crate) fn random_tree(shape: &[(usize, String)]) -> Index {
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let mut ids: Vec<EntryId> = Vec::new();
    for (choice, name) in shape {
        let parent = ids.get(*choice).copied();
        ids.push(builder.push(parent, name, Meta::dir(0)).expect("fits"));
    }
    builder.finish()
}

pub(crate) fn sorted_paths(index: &Index, ids: &[EntryId]) -> Vec<String> {
    let mut paths: Vec<String> = ids.iter().map(|&id| index.path(id)).collect();
    paths.sort();
    paths
}
