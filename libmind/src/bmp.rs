//! BMP pictures (267-APP-0281) read a row at a time, top first: 1 to 32 bits a pixel, with a palette or with masks, not
//! compressed. `wm`'s backgrounds and `gallery` read them so. No system calls: tested on the host by tests/image_host.rs.
use alloc::vec;
use alloc::vec::Vec;

pub type Error = &'static str;

const CUT: Error = "a BMP cut short";
/// The file's header, and the smallest one of a picture after it that is read.
const FILE: usize = 14;
const INFO: usize = 40;

fn u16_at(data: &[u8], at: usize) -> Option<u32> { data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as u32) }
fn u32_at(data: &[u8], at: usize) -> Option<u32> { data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }

/// The picture's width and height, from its header.
pub fn size(data: &[u8]) -> Option<(usize, usize)> {
    if !data.starts_with(b"BM") || (u32_at(data, FILE)? as usize) < INFO { return None; }
    Some(((u32_at(data, 18)? as i32).max(0) as usize, (u32_at(data, 22)? as i32).unsigned_abs() as usize))
}

// A channel under its mask, stretched to 8 bits.
fn channel(pixel: u32, mask: u32) -> u32 {
    if mask == 0 { return 0; }
    let (value, most) = ((pixel & mask) >> mask.trailing_zeros(), mask >> mask.trailing_zeros());
    (value as u64 * 255 / most as u64) as u32
}

/// Decodes `data`, handing each row (its number, its pixels, `0x00RRGGBB`) to `row`. Refuses pictures wider or taller than
/// `limit` pixels.
pub fn decode(data: &[u8], limit: usize, row: &mut dyn FnMut(usize, &[u32])) -> Result<(usize, usize), Error> {
    let (width, height) = size(data).ok_or("not a BMP that can be read")?;
    if width == 0 || height == 0 || width > limit || height > limit { return Err("too large a BMP, or an empty one"); }
    let (offset, head) = (u32_at(data, 10).ok_or(CUT)? as usize, u32_at(data, FILE).ok_or(CUT)? as usize);
    let (bits, packing, colours) = (u16_at(data, 28).ok_or(CUT)?, u32_at(data, 30).ok_or(CUT)?, u32_at(data, 46).ok_or(CUT)? as usize);
    // 0: as they are; 3 and 6: by masks, which follow the smallest header or are the first of a larger one.
    let masks = match (packing, bits) {
        (0, 1 | 4 | 8 | 24) => [0; 3],
        (0, 16) => [0x7C00, 0x3E0, 0x1F],
        (0, 32) => [0xFF0000, 0xFF00, 0xFF],
        (3 | 6, 16 | 32) => [u32_at(data, 54).ok_or(CUT)?, u32_at(data, 58).ok_or(CUT)?, u32_at(data, 62).ok_or(CUT)?],
        (1 | 2 | 4 | 5, _) => return Err("a compressed BMP"),
        _ => return Err("a BMP of an unknown kind"),
    };
    let palette: Vec<u32> = if bits > 8 { Vec::new() } else {
        let most = 1 << bits;
        let from = FILE.saturating_add(head);
        (0..if colours == 0 { most } else { colours.min(most) }).map_while(|i| u32_at(data, from.checked_add(i * 4)?).map(|c| c & 0xFFFFFF)).collect()
    };
    let stride = (width * bits as usize).div_ceil(32) * 4;
    let rows = data.get(offset..).filter(|rows| rows.len() >= stride * height).ok_or(CUT)?;
    // Its rows go up unless its height is negative.
    let down = data[25] & 0x80 != 0;
    let mut pixels = vec![0u32; width];
    for y in 0..height {
        let line = &rows[if down { y } else { height - 1 - y } * stride..][..stride];
        for (x, p) in pixels.iter_mut().enumerate() {
            *p = match bits {
                24 => (line[x * 3 + 2] as u32) << 16 | (line[x * 3 + 1] as u32) << 8 | line[x * 3] as u32,
                16 | 32 => {
                    let value = if bits == 16 { u16_at(line, x * 2) } else { u32_at(line, x * 4) }.unwrap_or(0);
                    if masks == [0xFF0000, 0xFF00, 0xFF] { value & 0xFFFFFF } else { channel(value, masks[0]) << 16 | channel(value, masks[1]) << 8 | channel(value, masks[2]) }
                }
                _ => {
                    let (bits, at) = (bits as usize, x * bits as usize);
                    let index = line[at / 8] as usize >> (8 - bits - at % 8) & ((1 << bits) - 1);
                    palette.get(index).copied().unwrap_or(0)
                }
            };
        }
        row(y, &pixels);
    }
    Ok((width, height))
}
