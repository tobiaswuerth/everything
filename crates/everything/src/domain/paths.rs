use rayon::iter::{IntoParallelRefIterator as _, ParallelIterator as _};

use super::index::{EntryId, SEPARATOR};

#[cfg(test)]
mod tests;

const HIT: u32 = u32::MAX;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PathTerm {
    fallback: Vec<u32>,
    needle: Vec<u8>,
}

impl PathTerm {
    pub(crate) fn accepts(&self, states: &[u32], parent: Option<EntryId>, name: &[u8]) -> bool {
        let start =
            parent.map_or(0, |folder| states.get(folder.slot()).copied().unwrap_or_default());
        start == HIT || self.run(start, name) == HIT
    }

    pub(crate) fn folder_states<'levels, 'names, L, P, N>(
        &self,
        levels: L,
        slots: usize,
        parent: P,
        name: N,
    ) -> Vec<u32>
    where
        L: IntoIterator<Item = &'levels [EntryId]>,
        P: Fn(EntryId) -> Option<EntryId> + Sync,
        N: Fn(EntryId) -> &'names [u8] + Sync,
    {
        let mut states = vec![0; slots];
        let separator = [u8::try_from(SEPARATOR).unwrap_or(b'\\')];
        for level in levels {
            let computed: Vec<u32> = level
                .par_iter()
                .map(|&folder| {
                    let start = parent(folder)
                        .map_or(0, |above| states.get(above.slot()).copied().unwrap_or_default());
                    if start == HIT {
                        HIT
                    } else {
                        self.run(self.run(start, name(folder)), &separator)
                    }
                })
                .collect();
            for (folder, state) in level.iter().zip(computed) {
                states.get_mut(folder.slot()).into_iter().for_each(|slot| *slot = state);
            }
        }
        states
    }

    pub(crate) fn new(needle: &[u8]) -> Self {
        let mut fallback = vec![0_u32; needle.len()];
        let mut matched = 0_u32;
        for (position, &byte) in needle.iter().enumerate().skip(1) {
            matched = step(&fallback, needle, matched, byte);
            fallback.get_mut(position).into_iter().for_each(|slot| *slot = matched);
        }
        Self { fallback, needle: needle.to_vec() }
    }

    fn run(&self, start: u32, text: &[u8]) -> u32 {
        let length = u32::try_from(self.needle.len()).unwrap_or(HIT);
        let mut state = start;
        for &byte in text {
            if state == HIT || state == length {
                return HIT;
            }
            state = step(&self.fallback, &self.needle, state, byte);
        }
        if state == length { HIT } else { state }
    }
}

fn step(fallback: &[u32], needle: &[u8], start: u32, byte: u8) -> u32 {
    let mut state = start;
    loop {
        let slot = usize::try_from(state).unwrap_or(usize::MAX);
        if needle.get(slot) == Some(&byte) {
            return state.saturating_add(1);
        }
        if state == 0 {
            return 0;
        }
        state = fallback.get(slot.saturating_sub(1)).copied().unwrap_or_default();
    }
}
