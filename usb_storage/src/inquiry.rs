// A USB disk's model from its standard INQUIRY data (SPC-4, 6.6.2), asked once at the start (352-DRV-0118): the vendor in
// bytes 8 to 15 and the product in 16 to 31, both padded. Built on the host for tests (tests/drive_model_host.rs).

/// The standard data's 36 bytes, the length every host asks first: some sticks answer no other.
pub const LENGTH: usize = 36;
pub const COMMAND: [u8; 6] = [0x12, 0, 0, 0, LENGTH as u8, 0];

/// The vendor and the product joined by one space, and the length; nothing from a refused INQUIRY (None) or from an
/// answer that ends before the product does.
pub fn model(answer: Option<&[u8]>) -> ([u8; 25], usize) {
    let (mut out, mut len) = ([0u8; 25], 0);
    let Some(answer) = answer.filter(|a| a.len() >= 32) else { return (out, 0) };
    for field in [&answer[8..16], &answer[16..32]] {
        let text = field.iter().rposition(|&b| b != b' ' && b != 0).map_or(&field[..0], |end| &field[..=end]);
        if text.is_empty() { continue; }
        if len > 0 { out[len] = b' '; len += 1; }
        out[len..len + text.len()].copy_from_slice(text);
        len += text.len();
    }
    (out, len)
}
