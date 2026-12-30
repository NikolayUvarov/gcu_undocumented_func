//! The fonts the system brings, for pages of `read` and `write`, and for PDF files that bring none. They are a part of the
//! programs that use them.
/// PT Serif upright, italic, bold and both; PT Mono; Arimo upright and bold.
pub static FILES: [&[u8]; 7] = [
    include_bytes!("../../third_party/fonts/PTSerif-Regular.ttf"), include_bytes!("../../third_party/fonts/PTSerif-Italic.ttf"),
    include_bytes!("../../third_party/fonts/PTSerif-Bold.ttf"), include_bytes!("../../third_party/fonts/PTSerif-BoldItalic.ttf"),
    include_bytes!("../../third_party/fonts/PTMono-Regular.ttf"),
    include_bytes!("../../third_party/fonts/Arimo-Regular.ttf"), include_bytes!("../../third_party/fonts/Arimo-Bold.ttf"),
];
/// Their names, as PDF files say them.
pub static NAMES: [&str; 7] = ["PTSerif-Regular", "PTSerif-Italic", "PTSerif-Bold", "PTSerif-BoldItalic", "PTMono-Regular", "Arimo-Regular", "Arimo-Bold"];
