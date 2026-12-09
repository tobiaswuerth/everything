use super::{ART, SIDE, rgba};

fn at(pixels: &[u8], column: usize, row: usize) -> [u8; 4] {
    let (rows, _) = pixels.as_chunks::<128>();
    let (cells, _) = rows[row].as_chunks::<4>();
    cells[column]
}

#[test]
fn the_icon_is_a_square_of_known_cells() {
    let side = usize::try_from(SIDE).expect("small");
    assert_eq!(ART.len(), side);
    for row in ART {
        assert_eq!(row.len(), side, "{row}");
        assert!(row.bytes().all(|cell| b".b123w".contains(&cell)), "{row}");
    }
    assert_eq!(rgba().len(), side * side * 4);
}

#[test]
fn the_icon_is_a_white_magnifier_on_a_blue_square_with_clear_corners() {
    let pixels = rgba();
    assert_eq!(at(&pixels, 0, 0), [0, 0, 0, 0], "corners are transparent");
    assert_eq!(at(&pixels, 16, 30), [9, 105, 218, 255], "the background is blue");
    assert_eq!(at(&pixels, 13, 13), [9, 105, 218, 255], "the lens is see-through");
    assert_eq!(at(&pixels, 5, 13), [255, 255, 255, 255], "the ring is white");
    assert_eq!(at(&pixels, 24, 24), [255, 255, 255, 255], "so is the handle");
    assert_eq!(at(&pixels, 8, 6), [71, 143, 227, 255], "edges are smoothed");
    assert_eq!(at(&pixels, 7, 7), [132, 180, 237, 255]);
    assert_eq!(at(&pixels, 11, 5), [194, 218, 246, 255]);
}
