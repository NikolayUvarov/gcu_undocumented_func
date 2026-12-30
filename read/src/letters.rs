//! The fonts that `read` brings: its pages are set in them, and PDF files that bring none are drawn with them.
/// PT Serif upright, italic, bold and both; PT Mono; Arimo upright and bold.
pub static FILES: [&[u8]; 7] = [
    include_bytes!("../../third_party/fonts/PTSerif-Regular.ttf"), include_bytes!("../../third_party/fonts/PTSerif-Italic.ttf"),
    include_bytes!("../../third_party/fonts/PTSerif-Bold.ttf"), include_bytes!("../../third_party/fonts/PTSerif-BoldItalic.ttf"),
    include_bytes!("../../third_party/fonts/PTMono-Regular.ttf"),
    include_bytes!("../../third_party/fonts/Arimo-Regular.ttf"), include_bytes!("../../third_party/fonts/Arimo-Bold.ttf"),
];
