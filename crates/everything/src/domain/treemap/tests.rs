use proptest::prelude::*;

use super::{Tile, split};

const fn right(tile: Tile) -> u32 {
    tile.left().saturating_add(tile.width())
}

const fn bottom(tile: Tile) -> u32 {
    tile.top().saturating_add(tile.height())
}

fn overlap(first: Tile, second: Tile) -> bool {
    first.left() < right(second)
        && second.left() < right(first)
        && first.top() < bottom(second)
        && second.top() < bottom(first)
}

#[test]
fn one_weight_takes_the_whole_tile_and_none_takes_nothing() {
    let whole = Tile::new(3, 4, 100, 50);
    assert_eq!(split(&[7], whole), [whole]);
    assert_eq!(split(&[], whole), Vec::<Tile>::new());
}

#[test]
fn two_weights_cut_the_longer_side_in_their_proportion() {
    let wide = Tile::new(0, 0, 100, 50);
    assert_eq!(split(&[3, 1], wide), [Tile::new(0, 0, 75, 50), Tile::new(75, 0, 25, 50)]);
    let tall = Tile::new(10, 20, 40, 80);
    assert_eq!(split(&[1, 1], tall), [Tile::new(10, 20, 40, 40), Tile::new(10, 60, 40, 40)]);
}

#[test]
fn four_equal_weights_make_four_equal_squares() {
    let found = split(&[25, 25, 25, 25], Tile::new(0, 0, 100, 100));
    assert_eq!(
        found.iter().map(|tile| (tile.width(), tile.height())).collect::<Vec<_>>(),
        [(50, 50); 4]
    );
}

#[test]
fn a_tie_between_two_cuts_cuts_earlier() {
    let found = split(&[1, 1, 1], Tile::new(0, 0, 30, 30));
    assert_eq!(found[0], Tile::new(0, 0, 10, 30), "1 | 1 1 and 1 1 | 1 are as near half");
}

#[test]
fn halves_of_nearly_equal_weight_are_split_first() {
    let found = split(&[50, 30, 20], Tile::new(0, 0, 100, 100));
    assert_eq!(found[0], Tile::new(0, 0, 50, 100), "50 against 30 and 20");
    assert_eq!(found[1].area().saturating_add(found[2].area()), 5000);
}

proptest! {
    #[test]
    fn tiles_cover_the_tile_exactly_in_proportion_to_their_weights(
        mut weights in prop::collection::vec(prop_oneof![Just(0_u64), 1_u64..1_000_000], 1..60),
        width in 1_u32..2000,
        height in 1_u32..2000,
    ) {
        weights.sort_unstable_by(|first, second| second.cmp(first));
        let whole = Tile::new(5, 7, width, height);
        let tiles = split(&weights, whole);
        prop_assert_eq!(tiles.len(), weights.len());
        let covered: u64 = tiles.iter().map(|tile| tile.area()).sum();
        prop_assert_eq!(covered, whole.area(), "no gap");
        for (position, tile) in tiles.iter().enumerate() {
            prop_assert!(tile.left() >= whole.left() && right(*tile) <= right(whole), "{tile:?}");
            prop_assert!(tile.top() >= whole.top() && bottom(*tile) <= bottom(whole), "{tile:?}");
            for other in tiles.iter().skip(position.saturating_add(1)) {
                prop_assert!(tile.area() == 0 || other.area() == 0 || !overlap(*tile, *other));
            }
        }
        let slack = u64::from(width.saturating_add(height)).saturating_mul(8);
        for (heavier, lighter) in weights.iter().zip(&tiles).zip(weights.iter().zip(&tiles).skip(1)) {
            let ((_, big), (_, small)) = (heavier, lighter);
            prop_assert!(big.area().saturating_add(slack) >= small.area(), "{big:?} {small:?}");
        }
    }
}
