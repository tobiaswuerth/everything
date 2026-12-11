use alloc::collections::{BTreeMap, BTreeSet};

use crate::domain::index::{EntryId, Index, IndexBuilder, Meta, NAMES_BUDGET};
use crate::domain::merge::{Fresh, Kind, Relisted};
use crate::domain::snapshot::Snapshot;

pub(crate) type Model = BTreeMap<Vec<String>, Meta>;
pub(crate) type Step = (u8, usize, String, u64);
type Listing = Vec<(String, bool, u64, i64)>;

type Paths = BTreeSet<Vec<String>>;

pub(crate) fn root() -> Vec<String> {
    vec!["R".to_owned()]
}

pub(crate) fn initial(names: &[String]) -> Model {
    let mut model: Model = BTreeMap::from([(root(), Meta::dir(0))]);
    for (position, name) in names.iter().enumerate() {
        let parent = pick(&folders(&model), position).clone();
        let path = [parent, vec![name.clone()]].concat();
        let meta = if position.rem_euclid(3) == 0 { Meta::file(1, 1) } else { Meta::dir(2) };
        let _kept: &mut Meta = model.entry(path).or_insert(meta);
    }
    model
}

pub(crate) fn build(model: &Model, top: &[String]) -> (Index, BTreeMap<Vec<String>, EntryId>) {
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let mut ids = BTreeMap::new();
    for (path, meta) in model.range(top.to_vec()..).take_while(|(path, _)| path.starts_with(top)) {
        let parent = path.split_last().and_then(|(_, folder)| ids.get(folder).copied());
        let name = path.last().expect("named");
        let pushed = builder.push(parent, name, *meta).expect("fits");
        let _previous = ids.insert(path.clone(), pushed);
    }
    (builder.finish(), ids)
}

pub(crate) fn changed(model: &mut Model, steps: &[Step]) -> (Paths, Paths) {
    let (mut folders, mut removed) = (Paths::new(), Paths::new());
    for step in steps {
        apply(model, (&mut folders, &mut removed), step);
    }
    (folders, removed)
}

pub(crate) fn listing(index: &Index) -> Listing {
    let mut all: Listing = index
        .ids()
        .map(|id| {
            let meta = index.meta(id);
            (index.path(id), meta.is_dir(), meta.size(), meta.modified())
        })
        .collect();
    all.sort();
    all
}

pub(crate) fn relists(snapshot: &Snapshot, after: &Model, folders: &Paths) -> Vec<Relisted> {
    let known = snapshot_ids(snapshot);
    let is_folder =
        |path: &Vec<String>| known.get(path).is_some_and(|&id| snapshot.meta(id).is_dir());
    folders
        .iter()
        .filter(|folder| is_folder(folder) && after.get(*folder).is_some_and(|meta| meta.is_dir()))
        .map(|folder| {
            let children = after
                .iter()
                .filter(|(path, _)| parent_of(path) == folder.as_slice())
                .map(|(path, meta)| {
                    let kind = if !meta.is_dir() {
                        Kind::File(known.get(path).copied())
                    } else if is_folder(path) {
                        Kind::Kept(known[path])
                    } else {
                        Kind::New(Box::new(build(after, path).0))
                    };
                    Fresh::new(path.last().expect("named"), *meta, kind)
                })
                .collect();
            Relisted::new(known[folder], after[folder], children)
        })
        .collect()
}

fn snapshot_ids(snapshot: &Snapshot) -> BTreeMap<Vec<String>, EntryId> {
    let added = snapshot.delta().added();
    let main = snapshot.main().index().ids();
    main.chain(added.index().ids().map(|local| added.unified(local)))
        .filter(|&id| snapshot.alive(id))
        .map(|id| (snapshot.path(id).split('\\').map(str::to_owned).collect(), id))
        .collect()
}

fn apply(model: &mut Model, changes: (&mut Paths, &mut Paths), step: &Step) {
    let (folders_changed, removed) = changes;
    let (kind, choice, name, size) = step;
    let folders = folders(model);
    let entries: Vec<Vec<String>> = model.keys().filter(|path| path.len() > 1).cloned().collect();
    let modified = i64::try_from(*size).expect("small");
    match kind {
        0 | 1 => {
            let folder = pick(&folders, *choice).clone();
            let path = [folder.clone(), vec![name.clone()]].concat();
            if model.contains_key(&path) {
                return;
            }
            touch(model, &folder, modified);
            let _changed: bool = folders_changed.insert(folder);
            if *kind == 0 {
                let _new: Option<Meta> = model.insert(path, Meta::file(*size, modified));
            } else {
                let _new: Option<Meta> = model.insert(path.clone(), Meta::dir(modified));
                let inner = [path.clone(), vec!["inner".to_owned()]].concat();
                let _inner: Option<Meta> = model.insert(inner, Meta::file(1, 1));
                let _listed: bool = folders_changed.insert(path);
            }
        }
        _ if entries.is_empty() => {}
        2 => {
            let gone = pick(&entries, *choice).clone();
            removed.extend(model.keys().filter(|path| path.starts_with(&gone)).cloned());
            model.retain(|path, _| !path.starts_with(&gone));
            touch(model, &parent_of(&gone), modified);
            let _changed: bool = folders_changed.insert(parent_of(&gone));
        }
        _ => {
            let target = pick(&entries, *choice).clone();
            if model[&target].is_dir() {
                return;
            }
            let _old: Option<Meta> = model.insert(target.clone(), Meta::file(*size, modified));
            touch(model, &parent_of(&target), modified);
            let _changed: bool = folders_changed.insert(parent_of(&target));
        }
    }
}

fn touch(model: &mut Model, folder: &[String], modified: i64) {
    let _old: Option<Meta> = model.insert(folder.to_vec(), Meta::dir(modified));
}

fn folders(model: &Model) -> Vec<Vec<String>> {
    model.iter().filter(|(_, meta)| meta.is_dir()).map(|(path, _)| path.clone()).collect()
}

fn parent_of(path: &[String]) -> Vec<String> {
    path.split_last().map_or_else(Vec::new, |(_, folder)| folder.to_vec())
}

fn pick<T>(items: &[T], choice: usize) -> &T
where
    T: Clone,
{
    &items[choice.rem_euclid(items.len())]
}
