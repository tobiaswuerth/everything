use super::icon_resources;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;

// One compiled resource: its type, its id and its data.
#[derive(Debug, PartialEq, Eq)]
struct Resource {
    data: Vec<u8>,
    id: u16,
    kind: u16,
}

fn bytes<const N: usize>(file: &[u8], at: usize) -> [u8; N] {
    file.get(at..at.saturating_add(N)).and_then(|found| found.try_into().ok()).expect("in the file")
}

fn word(file: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes(file, at))
}

fn size(file: &[u8], at: usize) -> usize {
    usize::try_from(u32::from_le_bytes(bytes(file, at))).expect("fits")
}

// Reads a .res file whose resources are named by numbers, as the linker reads it.
fn parsed(file: &[u8]) -> Vec<Resource> {
    let mut found = Vec::new();
    let mut at = 0_usize;
    while at < file.len() {
        let (length, header) = (size(file, at), size(file, at.saturating_add(4)));
        let names = (word(file, at.saturating_add(8)), word(file, at.saturating_add(12)));
        assert_eq!(names, (0xFFFF, 0xFFFF), "named by numbers");
        let start = at.saturating_add(header);
        let data = file.get(start..start.saturating_add(length)).expect("in the file").to_vec();
        let (kind, id) = (word(file, at.saturating_add(10)), word(file, at.saturating_add(14)));
        found.push(Resource { data, id, kind });
        at = start.saturating_add(length.next_multiple_of(4));
    }
    found
}

#[test]
fn every_scale_becomes_an_icon_image_listed_by_one_group() {
    let rgba = [255_u8, 0, 0, 255].repeat(4);
    let resources = parsed(&icon_resources(&rgba, 2, &[1, 2, 128]));
    let kinds: Vec<(u16, u16)> = resources.iter().map(|found| (found.kind, found.id)).collect();
    assert_eq!(kinds, [(0, 0), (RT_ICON, 1), (RT_ICON, 2), (RT_ICON, 3), (RT_GROUP_ICON, 1)]);
    assert!(resources.first().is_some_and(|empty| empty.data.is_empty()), "the empty first");
    let group = &resources.last().expect("a group").data;
    assert_eq!((word(group, 0), word(group, 2), word(group, 4)), (0, 1, 3));
    for (entry, (side, image)) in [2_usize, 4, 256].into_iter().zip(&resources[1..4]).enumerate() {
        let at = entry.saturating_mul(14).saturating_add(6);
        let listed = if side == 256 { 0 } else { side };
        let [width, height] = bytes(group, at);
        assert_eq!((usize::from(width), usize::from(height)), (listed, listed), "{side}");
        assert_eq!((word(group, at.saturating_add(4)), word(group, at.saturating_add(6))), (1, 32));
        assert_eq!(size(group, at.saturating_add(8)), image.data.len(), "its length");
        assert_eq!(word(group, at.saturating_add(12)), image.id, "the image it lists");
        let header = (size(&image.data, 0), size(&image.data, 4), size(&image.data, 8));
        assert_eq!(header, (40, side, side.saturating_mul(2)));
        let mask_row = side.div_ceil(32).saturating_mul(4);
        let pixels = side.saturating_mul(side).saturating_mul(4);
        let expected = pixels.saturating_add(mask_row.saturating_mul(side)).saturating_add(40);
        assert_eq!(image.data.len(), expected, "{side}");
    }
}

#[test]
fn images_are_scaled_pixel_by_pixel_bottom_row_first_with_a_mask_of_clear_pixels() {
    let (red, clear) = ([255_u8, 0, 0, 255], [0_u8; 4]);
    let rgba = [red, clear, clear, red].concat();
    let resources = parsed(&icon_resources(&rgba, 2, &[2]));
    let image = &resources.get(1).expect("an image").data;
    let colours = image.get(40..104).expect("4 by 4 pixels");
    let pixels: Vec<[u8; 4]> = colours.chunks(4).map(|pixel| bytes(pixel, 0)).collect();
    let (stored_red, none) = ([0_u8, 0, 255, 255], [0_u8; 4]);
    let bottom = [none, none, stored_red, stored_red];
    let top = [stored_red, stored_red, none, none];
    assert_eq!(pixels, [bottom, bottom, top, top].concat(), "blue first, bottom row first");
    let mask: Vec<u8> = image.get(104..).expect("a mask").iter().step_by(4).copied().collect();
    assert_eq!(mask, [0b1100_0000, 0b1100_0000, 0b0011_0000, 0b0011_0000], "set where clear");
}
