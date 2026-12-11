use proptest::prelude::*;

use super::Lens;

#[test]
fn a_flat_lens_shows_the_strip_as_it_is() {
    let lens = Lens::flat(600);
    assert_eq!(lens.length(), 600);
    assert_eq!([lens.seen(0), lens.seen(250), lens.seen(600)], [0, 250, 600]);
    assert_eq!([lens.place(0), lens.place(250), lens.place(600)], [0, 250, 600]);
    assert_eq!(lens.seen(900), 600, "nothing lies past the end");
}

#[test]
fn around_the_focus_places_spread_apart_and_towards_the_ends_they_crowd() {
    let lens = Lens::focused(400, 200, 3);
    assert_eq!(
        [lens.seen(0), lens.seen(200), lens.seen(400)],
        [0, 200, 400],
        "ends and focus stay"
    );
    assert_eq!(lens.seen(210), 234, "10 points beside the focus are seen 3.4 times as far");
    assert_eq!(lens.seen(390), 397, "and 10 points before the end crowd into 3");
    assert_eq!(lens.seen(190), 165, "the same on the other side, rounded down too");
    assert_eq!([lens.place(235), lens.place(165)], [210, 189]);
    assert_eq!(Lens::focused(400, 900, 3).seen(400), 400, "a focus past the end lies at it");
}

#[test]
fn a_focus_at_an_end_spreads_the_strip_one_way() {
    let top = Lens::focused(100, 0, 1);
    assert_eq!([top.seen(0), top.seen(50), top.seen(100)], [0, 66, 100]);
    let bottom = Lens::focused(100, 100, 1);
    assert_eq!([bottom.seen(0), bottom.seen(50), bottom.seen(100)], [0, 33, 100]);
    assert_eq!([Lens::focused(0, 0, 4).seen(0), Lens::focused(0, 0, 4).place(0)], [0, 0]);
}

proptest! {
    #[test]
    fn a_lens_keeps_order_and_ends_and_place_undoes_seen(
        length in 0_u32..5000,
        focus in 0_u32..5000,
        distortion in 0_u32..8,
        given in 0_u32..5000,
        later in 0_u32..5000,
    ) {
        let lens = Lens::focused(length, focus, distortion);
        let (place, other) = (given.min(length), later.min(length));
        prop_assert_eq!((lens.seen(0), lens.seen(length)), (0, length));
        prop_assert_eq!((lens.place(0), lens.place(length)), (0, length));
        if place <= other {
            prop_assert!(lens.seen(place) <= lens.seen(other));
            prop_assert!(lens.place(place) <= lens.place(other));
        }
        let back = lens.place(lens.seen(place));
        prop_assert!(back <= place && back.saturating_add(distortion).saturating_add(1) >= place);
        let again = lens.seen(lens.place(place));
        prop_assert!(again <= place && again.saturating_add(distortion).saturating_add(1) >= place);
    }
}
