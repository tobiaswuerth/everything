// An explicit path, as the build script includes this file from another folder.
#[cfg(test)]
#[path = "resource/tests.rs"]
mod tests;

// Bits of a mask byte, leftmost pixel first.
const BITS: [u8; 8] = [0x80, 0x40, 0x20, 0x10, 0x08, 0x04, 0x02, 0x01];
const DIB_HEADER: u32 = 40;
// Flags and language as the resource compiler writes them: images moveable and discardable, the
// group pure as well, all in US English.
const GROUP: [u16; 2] = [0x1030, 0x0409];
const IMAGE: [u16; 2] = [0x1010, 0x0409];
const RT_GROUP_ICON: u16 = 14;
const RT_ICON: u16 = 3;

// A .res file holding the icon that Explorer shows for the program: one image per scale, each
// pixel of the drawing repeated scale times across and down, and the group that lists them. The
// linker takes the file as the resource compiler would have written it. Images are at most 256
// pixels wide, the most an icon group can list.
pub(crate) fn icon_resources(rgba: &[u8], side: u32, scales: &[u32]) -> Vec<u8> {
    let mut file = Vec::new();
    push_resource(&mut file, (0, 0), [0, 0], &[]);
    let mut group = Vec::new();
    push_words(&mut group, &[0, 1, u16::try_from(scales.len()).unwrap_or(u16::MAX)]);
    for (id, &scale) in (1_u16..).zip(scales) {
        let image = image(rgba, side, scale);
        let listed = u8::try_from(side.saturating_mul(scale)).unwrap_or(0);
        group.extend([listed, listed, 0, 0]);
        push_words(&mut group, &[1, 32]);
        group.extend(u32::try_from(image.len()).unwrap_or(u32::MAX).to_le_bytes());
        group.extend(id.to_le_bytes());
        push_resource(&mut file, (RT_ICON, id), IMAGE, &image);
    }
    push_resource(&mut file, (RT_GROUP_ICON, 1), GROUP, &group);
    file
}

// A bitmap as an icon holds it: header, colours bottom row first, then the mask of clear pixels.
fn image(rgba: &[u8], side: u32, scale: u32) -> Vec<u8> {
    let scaled = side.saturating_mul(scale);
    let (pixels, _) = rgba.as_chunks::<4>();
    let source = |at: u32| at.checked_div(scale).unwrap_or(0);
    let rows: Vec<Vec<[u8; 4]>> = (0..scaled)
        .rev()
        .map(|y| {
            let start = source(y).saturating_mul(side);
            let row =
                |x: u32| usize::try_from(start.saturating_add(source(x))).unwrap_or(usize::MAX);
            (0..scaled).map(|x| pixels.get(row(x)).copied().unwrap_or_default()).collect()
        })
        .collect();
    let mut image = Vec::new();
    image.extend(DIB_HEADER.to_le_bytes());
    image.extend(scaled.to_le_bytes());
    image.extend(scaled.saturating_mul(2).to_le_bytes());
    push_words(&mut image, &[1, 32]);
    image.extend([0_u8; 24]);
    for &[red, green, blue, alpha] in rows.iter().flatten() {
        image.extend([blue, green, red, alpha]);
    }
    for row in &rows {
        image.extend(mask(row));
    }
    image
}

fn mask(row: &[[u8; 4]]) -> Vec<u8> {
    let clear =
        |byte: u8, (pixel, bit): (&[u8; 4], &u8)| if pixel[3] == 0 { byte | bit } else { byte };
    let mut bytes: Vec<u8> =
        row.chunks(8).map(|eight| eight.iter().zip(&BITS).fold(0, clear)).collect();
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
}

fn push_resource(
    file: &mut Vec<u8>,
    (kind, id): (u16, u16),
    [flags, language]: [u16; 2],
    data: &[u8],
) {
    file.extend(u32::try_from(data.len()).unwrap_or(u32::MAX).to_le_bytes());
    file.extend(32_u32.to_le_bytes());
    push_words(file, &[0xFFFF, kind, 0xFFFF, id, 0, 0, flags, language]);
    file.extend([0_u8; 8]);
    file.extend(data);
    file.resize(file.len().next_multiple_of(4), 0);
}

fn push_words(bytes: &mut Vec<u8>, words: &[u16]) {
    bytes.extend(words.iter().flat_map(|word| word.to_le_bytes()));
}
