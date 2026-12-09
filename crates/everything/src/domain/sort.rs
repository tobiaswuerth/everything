use rayon::iter::{IntoParallelIterator as _, ParallelIterator as _};
use rayon::slice::ParallelSliceMut as _;

use super::index::EntryId;

pub(crate) fn sorted_by_key<K, F>(ids: Vec<EntryId>, key: F) -> Vec<EntryId>
where
    K: Ord + Send,
    F: Fn(EntryId) -> K + Sync,
{
    let mut keyed: Vec<(K, EntryId)> = ids.into_par_iter().map(|id| (key(id), id)).collect();
    keyed.par_sort_unstable();
    keyed.into_par_iter().map(|(_, id)| id).collect()
}
