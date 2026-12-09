use super::index::widen;

#[cfg(test)]
mod tests;

const WORD_BITS: usize = 64;

#[derive(Clone, Debug, Default)]
pub(crate) struct Bits(Vec<u64>);

impl Bits {
    pub(crate) fn below(&self, end: usize) -> Self {
        let (word, mask) = position(end);
        let mut kept: Vec<u64> = self.0.iter().take(word).copied().collect();
        kept.extend(self.0.get(word).map(|&last| last & mask.wrapping_sub(1)));
        Self(kept)
    }

    pub(crate) fn contains(&self, slot: usize) -> bool {
        let (word, mask) = position(slot);
        self.0.get(word).is_some_and(|bits| bits & mask != 0)
    }

    pub(crate) fn count(&self) -> usize {
        self.0.iter().map(|bits| widen(bits.count_ones())).sum()
    }

    pub(crate) fn insert(&mut self, slot: usize) {
        let (word, mask) = position(slot);
        if self.0.len() <= word {
            self.0.resize(word.saturating_add(1), 0);
        }
        self.0.get_mut(word).into_iter().for_each(|bits| *bits |= mask);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.iter().all(|&bits| bits == 0)
    }

    pub(crate) fn ones(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().enumerate().filter(|&(_, &bits)| bits != 0).flat_map(|(word, &bits)| {
            let first = word.saturating_mul(WORD_BITS);
            (0..WORD_BITS)
                .filter(move |&bit| bits & position(bit).1 != 0)
                .map(move |bit| first.saturating_add(bit))
        })
    }

    pub(crate) fn remove(&mut self, slot: usize) {
        let (word, mask) = position(slot);
        self.0.get_mut(word).into_iter().for_each(|bits| *bits &= !mask);
    }
}

fn position(slot: usize) -> (usize, u64) {
    let bit = u32::try_from(slot.rem_euclid(WORD_BITS)).unwrap_or_default();
    (slot.div_euclid(WORD_BITS), 1_u64.wrapping_shl(bit))
}
