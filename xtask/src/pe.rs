#[cfg(test)]
mod tests;

const DELAY_IMPORTS: Directory = Directory { index: 13, name_at: 4, size: 32 };
const IMPORTS: Directory = Directory { index: 1, name_at: 12, size: 20 };
const PE32_PLUS: usize = 0x20B;
const RESOURCES: usize = 2;
// An icon group lists images of the type RT_ICON (3); Explorer needs both.
const ICON_KINDS: [u32; 2] = [3, 14];
const SECTION_SIZE: usize = 40;

#[derive(Clone, Copy)]
struct Directory {
    index: usize,
    name_at: usize,
    size: usize,
}

struct Image<'bytes> {
    bytes: &'bytes [u8],
    directories: usize,
    section_count: usize,
    sections: usize,
}

impl Image<'_> {
    fn dll_names(&self, directory: Directory, names: &mut Vec<String>) -> Result<(), String> {
        let rva =
            u32_at(self.bytes, self.directories.saturating_add(directory.index.saturating_mul(8)))?;
        if rva == 0 {
            return Ok(());
        }
        let mut descriptor = self.offset(rva)?;
        loop {
            let name = u32_at(self.bytes, descriptor.saturating_add(directory.name_at))?;
            if name == 0 {
                return Ok(());
            }
            names.push(text_at(self.bytes, self.offset(name)?)?);
            descriptor = descriptor.saturating_add(directory.size);
        }
    }

    fn offset(&self, rva: u32) -> Result<usize, String> {
        (0..self.section_count)
            .map(|index| self.sections.saturating_add(index.saturating_mul(SECTION_SIZE)))
            .find_map(|section| {
                let [s0, s1, s2, s3, t0, t1, t2, t3, _, _, _, _, r0, r1, r2, r3] =
                    bytes_at::<16>(self.bytes, section.saturating_add(8)).ok()?;
                let size = u32::from_le_bytes([s0, s1, s2, s3]);
                let start = u32::from_le_bytes([t0, t1, t2, t3]);
                let raw = u32::from_le_bytes([r0, r1, r2, r3]);
                let inside = rva.checked_sub(start).filter(|&delta| delta < size)?;
                Some(widen(raw.checked_add(inside)?))
            })
            .ok_or_else(|| format!("the address {rva:#x} lies in no section"))
    }
}

fn bytes_at<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], String> {
    bytes
        .get(offset..offset.saturating_add(N))
        .and_then(|slice| slice.try_into().ok())
        .ok_or_else(|| format!("the file ends before offset {offset:#x}"))
}

fn image(bytes: &[u8]) -> Result<Image<'_>, String> {
    if bytes.get(..2) != Some(b"MZ") {
        return Err("not a Windows executable".to_owned());
    }
    let header = widen(u32_at(bytes, 0x3C)?);
    if bytes_at::<4>(bytes, header)? != *b"PE\0\0" {
        return Err("no PE header".to_owned());
    }
    let section_count = u16_at(bytes, header.saturating_add(6))?;
    let optional_size = u16_at(bytes, header.saturating_add(20))?;
    let optional = header.saturating_add(24);
    if u16_at(bytes, optional)? != PE32_PLUS {
        return Err("not a 64-bit executable".to_owned());
    }
    Ok(Image {
        bytes,
        directories: optional.saturating_add(112),
        section_count,
        sections: optional.saturating_add(optional_size),
    })
}

// Whether the image holds an icon group and icon images, which Explorer shows as the program's icon.
pub(crate) fn has_icon(bytes: &[u8]) -> Result<bool, String> {
    let image = image(bytes)?;
    let rva = u32_at(bytes, image.directories.saturating_add(RESOURCES.saturating_mul(8)))?;
    if rva == 0 {
        return Ok(false);
    }
    let root = image.offset(rva)?;
    let [n0, n1, m0, m1] = bytes_at::<4>(bytes, root.saturating_add(12))?;
    let named = usize::from(u16::from_le_bytes([n0, n1]));
    let numbered = usize::from(u16::from_le_bytes([m0, m1]));
    let first = root.saturating_add(16).saturating_add(named.saturating_mul(8));
    let kinds =
        (0..numbered).map(|entry| u32_at(bytes, first.saturating_add(entry.saturating_mul(8))));
    kinds
        .collect::<Result<Vec<u32>, String>>()
        .map(|found| ICON_KINDS.iter().all(|kind| found.contains(kind)))
}

pub(crate) fn imported_dlls(bytes: &[u8]) -> Result<Vec<String>, String> {
    let image = image(bytes)?;
    let mut names = Vec::new();
    image.dll_names(IMPORTS, &mut names)?;
    image.dll_names(DELAY_IMPORTS, &mut names)?;
    Ok(names)
}

fn text_at(bytes: &[u8], offset: usize) -> Result<String, String> {
    let rest = bytes.get(offset..).unwrap_or_default();
    let end = rest
        .iter()
        .position(|&byte| byte == 0)
        .ok_or_else(|| format!("the name at {offset:#x} has no end"))?;
    Ok(String::from_utf8_lossy(rest.get(..end).unwrap_or_default()).into_owned())
}

fn u16_at(bytes: &[u8], offset: usize) -> Result<usize, String> {
    bytes_at(bytes, offset).map(|pair| usize::from(u16::from_le_bytes(pair)))
}

fn u32_at(bytes: &[u8], offset: usize) -> Result<u32, String> {
    bytes_at(bytes, offset).map(u32::from_le_bytes)
}

fn widen(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}
