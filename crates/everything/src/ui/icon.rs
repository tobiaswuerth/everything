// Explicit paths, as the build script includes this file from another folder.
#[cfg(test)]
#[path = "icon/resource.rs"]
mod resource;
#[cfg(test)]
#[path = "icon/tests.rs"]
mod tests;

pub(crate) const SIDE: u32 = 32;

const ART: [&str; 32] = [
    "................................",
    ".....bbbbbbbbbbbbbbbbbbbbbb.....",
    "...bbbbbbbbbbbbbbbbbbbbbbbbbb...",
    "..bbbbbbbbbbbbbbbbbbbbbbbbbbbb..",
    "..bbbbbbbbbbbbbbbbbbbbbbbbbbbb..",
    ".bbbbbbbbb23www32bbbbbbbbbbbbbb.",
    ".bbbbbbb1wwwwwwwww1bbbbbbbbbbbb.",
    ".bbbbbb2wwwwwwwwwww2bbbbbbbbbbb.",
    ".bbbbb1www32bbb23www1bbbbbbbbbb.",
    ".bbbbbwww3bbbbbbb3wwwbbbbbbbbbb.",
    ".bbbb2ww3bbbbbbbbb3ww2bbbbbbbbb.",
    ".bbbb3ww2bbbbbbbbb2ww3bbbbbbbbb.",
    ".bbbbwwwbbbbbbbbbbbwwwbbbbbbbbb.",
    ".bbbbwwwbbbbbbbbbbbwwwbbbbbbbbb.",
    ".bbbbwwwbbbbbbbbbbbwwwbbbbbbbbb.",
    ".bbbb3ww2bbbbbbbbb2ww3bbbbbbbbb.",
    ".bbbb2ww3bbbbbbbbb3ww2bbbbbbbbb.",
    ".bbbbbwww3bbbbbbb3wwwbbbbbbbbbb.",
    ".bbbbb1www32bbb23wwww1bbbbbbbbb.",
    ".bbbbbb2wwwwwwwwwwwwww1bbbbbbbb.",
    ".bbbbbbb1wwwwwwwwwwwwww1bbbbbbb.",
    ".bbbbbbbbb23www32b1wwwww1bbbbbb.",
    ".bbbbbbbbbbbbbbbbbb1wwwww1bbbbb.",
    ".bbbbbbbbbbbbbbbbbbb1wwwww1bbbb.",
    ".bbbbbbbbbbbbbbbbbbbb1wwwww1bbb.",
    ".bbbbbbbbbbbbbbbbbbbbb1wwwwwbbb.",
    ".bbbbbbbbbbbbbbbbbbbbbb1wwwwbbb.",
    "..bbbbbbbbbbbbbbbbbbbbbb1ww1bb..",
    "..bbbbbbbbbbbbbbbbbbbbbbbbbbbb..",
    "...bbbbbbbbbbbbbbbbbbbbbbbbbb...",
    ".....bbbbbbbbbbbbbbbbbbbbbb.....",
    "................................",
];

const fn pixel(cell: u8) -> [u8; 4] {
    match cell {
        b'b' => [9, 105, 218, 255],
        b'1' => [71, 143, 227, 255],
        b'2' => [132, 180, 237, 255],
        b'3' => [194, 218, 246, 255],
        b'w' => [255, 255, 255, 255],
        _ => [0, 0, 0, 0],
    }
}

pub(crate) fn rgba() -> Vec<u8> {
    ART.iter().flat_map(|row| row.bytes()).flat_map(pixel).collect()
}
