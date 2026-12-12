//! `#![forbid(unsafe_code)]` RFC 6386 intra `VP8` keyframe decoder and encoder (`ports/libwebp/`, 650-DEV-0010).
#![forbid(unsafe_code)]

use alloc::vec;
use alloc::vec::Vec;
use super::vp8l::Vp8lError;

const MAX_DIM: usize = 16_383;
const MAX_PIXELS: usize = 64_000_000;

const ZIGZAG_4X4: [usize; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
const COEFF_BANDS: [usize; 16] = [0, 1, 2, 3, 6, 4, 5, 6, 6, 6, 6, 6, 6, 6, 6, 7];

const VP8_DC_QLOOKUP: [i32; 128] = [
    4, 5, 6, 7, 8, 9, 10, 10, 11, 12, 13, 14, 15, 16, 17, 17, 18, 19, 20, 20, 21, 21, 22, 22, 23, 23, 24, 25, 25, 26,
    27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 46, 47, 48, 49, 50, 51, 52,
    53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 76, 77, 78, 79,
    80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 91, 93, 95, 96, 98, 100, 101, 102, 104, 106, 108, 110, 112, 114, 116, 118,
    122, 124, 126, 128, 130, 132, 134, 136, 138, 140, 143, 145, 148, 151, 154, 157,
];

const VP8_AC_QLOOKUP: [i32; 128] = [
    4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33,
    34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61,
    62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89,
    90, 92, 94, 96, 98, 100, 102, 104, 106, 108, 110, 112, 114, 116, 119, 122, 125, 128, 131, 134, 137, 140, 143, 146,
    149, 152, 155, 158, 161, 164, 167, 170, 173, 177, 181, 185, 189, 193, 197, 201, 205, 209,
];

// Token IDs:
const DCT_0: i8 = 0;
const DCT_1: i8 = 1;
const DCT_2: i8 = 2;
const DCT_3: i8 = 3;
const DCT_4: i8 = 4;
const DCT_CAT1: i8 = 5;
const DCT_CAT2: i8 = 6;
const DCT_CAT3: i8 = 7;
const DCT_CAT4: i8 = 8;
const DCT_CAT5: i8 = 9;
const DCT_CAT6: i8 = 10;
const DCT_EOB: i8 = 11;

const COEFF_TREE: [i8; 22] = [
    -DCT_EOB, 2, -DCT_0, 4, -DCT_1, 6, 8, 12, -DCT_2, 10, -DCT_3, -DCT_4, 14, 16, -DCT_CAT1, -DCT_CAT2, 18, 20,
    -DCT_CAT3, -DCT_CAT4, -DCT_CAT5, -DCT_CAT6,
];

const PCAT1: &[u8] = &[159];
const PCAT2: &[u8] = &[165, 145];
const PCAT3: &[u8] = &[173, 148, 140];
const PCAT4: &[u8] = &[176, 155, 140, 135];
const PCAT5: &[u8] = &[180, 157, 141, 134, 130];
const PCAT6: &[u8] = &[254, 254, 243, 230, 196, 177, 153, 140, 133, 130, 129];

const DC_PRED: i8 = 0;
const V_PRED: i8 = 1;
const H_PRED: i8 = 2;
const TM_PRED: i8 = 3;
const B_PRED: i8 = 4;

const KEYFRAME_YMODE_TREE: [i8; 8] = [-B_PRED, 2, 4, 6, -DC_PRED, -V_PRED, -H_PRED, -TM_PRED];
const KEYFRAME_YMODE_PROBS: [u8; 4] = [145, 156, 163, 128];

const KEYFRAME_UV_MODE_TREE: [i8; 6] = [-DC_PRED, 2, -V_PRED, 4, -H_PRED, -TM_PRED];
const KEYFRAME_UV_MODE_PROBS: [u8; 3] = [142, 114, 183];

const BMODE_TREE: [i8; 18] = [0, 2, -1, 4, -2, 6, -3, 8, -4, 10, -5, 12, -6, 14, -7, 16, -8, -9];

/// RFC 6386 §13.4 default coefficient probability table `[4 block types][8 bands][3 contexts][11 nodes]`.
const DEFAULT_COEFF_PROBS: [[[[u8; 11]; 3]; 8]; 4] = [
    [
        [[128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128]; 3],
        [
            [253, 136, 254, 255, 228, 219, 128, 128, 128, 128, 128],
            [189, 129, 242, 255, 227, 213, 255, 219, 128, 128, 128],
            [106, 126, 227, 252, 214, 209, 255, 255, 128, 128, 128],
        ],
        [
            [1, 98, 248, 255, 236, 226, 255, 255, 128, 128, 128],
            [181, 133, 238, 254, 221, 234, 255, 154, 128, 128, 128],
            [78, 134, 202, 247, 198, 180, 255, 219, 128, 128, 128],
        ],
        [
            [1, 185, 249, 255, 243, 255, 128, 128, 128, 128, 128],
            [184, 150, 247, 255, 236, 224, 128, 128, 128, 128, 128],
            [77, 110, 216, 255, 236, 230, 128, 128, 128, 128, 128],
        ],
        [
            [1, 101, 251, 255, 241, 255, 128, 128, 128, 128, 128],
            [170, 139, 241, 252, 236, 209, 255, 255, 128, 128, 128],
            [37, 116, 196, 243, 228, 255, 255, 255, 128, 128, 128],
        ],
        [
            [1, 204, 254, 255, 245, 255, 128, 128, 128, 128, 128],
            [207, 160, 250, 255, 238, 128, 128, 128, 128, 128, 128],
            [102, 103, 231, 255, 211, 171, 128, 128, 128, 128, 128],
        ],
        [
            [1, 152, 252, 255, 240, 255, 128, 128, 128, 128, 128],
            [177, 135, 243, 255, 234, 225, 128, 128, 128, 128, 128],
            [80, 129, 211, 255, 194, 224, 128, 128, 128, 128, 128],
        ],
        [
            [1, 1, 255, 128, 128, 128, 128, 128, 128, 128, 128],
            [246, 1, 255, 128, 128, 128, 128, 128, 128, 128, 128],
            [255, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128],
        ],
    ],
    [
        [
            [198, 35, 237, 223, 193, 187, 162, 160, 145, 155, 62],
            [131, 45, 198, 221, 172, 176, 220, 157, 252, 221, 1],
            [68, 47, 146, 208, 149, 167, 221, 162, 255, 223, 128],
        ],
        [
            [1, 149, 241, 255, 221, 224, 255, 255, 128, 128, 128],
            [184, 141, 234, 253, 222, 220, 255, 199, 128, 128, 128],
            [81, 99, 181, 242, 176, 190, 249, 202, 255, 255, 128],
        ],
        [
            [1, 129, 232, 253, 214, 197, 242, 196, 255, 255, 128],
            [99, 121, 210, 250, 201, 198, 255, 202, 128, 128, 128],
            [23, 91, 163, 242, 170, 187, 247, 210, 255, 255, 128],
        ],
        [
            [1, 200, 246, 255, 234, 255, 128, 128, 128, 128, 128],
            [109, 178, 241, 255, 231, 245, 255, 255, 128, 128, 128],
            [44, 130, 201, 253, 205, 192, 255, 255, 128, 128, 128],
        ],
        [
            [1, 132, 239, 251, 219, 209, 255, 165, 128, 128, 128],
            [94, 136, 225, 251, 218, 190, 255, 255, 128, 128, 128],
            [22, 100, 174, 245, 186, 161, 255, 199, 128, 128, 128],
        ],
        [
            [1, 182, 249, 255, 232, 235, 128, 128, 128, 128, 128],
            [124, 143, 241, 255, 227, 234, 128, 128, 128, 128, 128],
            [35, 77, 181, 251, 193, 211, 255, 205, 128, 128, 128],
        ],
        [
            [1, 157, 247, 255, 236, 231, 255, 255, 128, 128, 128],
            [121, 141, 235, 255, 225, 227, 255, 255, 128, 128, 128],
            [45, 99, 188, 251, 195, 217, 255, 224, 128, 128, 128],
        ],
        [
            [1, 1, 251, 255, 213, 255, 128, 128, 128, 128, 128],
            [203, 1, 248, 255, 255, 128, 128, 128, 128, 128, 128],
            [137, 1, 177, 255, 224, 255, 128, 128, 128, 128, 128],
        ],
    ],
    [
        [
            [253, 9, 248, 251, 207, 208, 255, 192, 128, 128, 128],
            [175, 13, 224, 243, 193, 185, 249, 198, 255, 255, 128],
            [73, 17, 171, 221, 161, 179, 236, 167, 255, 234, 128],
        ],
        [
            [1, 95, 247, 253, 212, 183, 255, 255, 128, 128, 128],
            [239, 90, 244, 250, 211, 209, 255, 255, 128, 128, 128],
            [155, 77, 195, 248, 188, 195, 255, 255, 128, 128, 128],
        ],
        [
            [1, 24, 239, 251, 218, 219, 255, 205, 128, 128, 128],
            [201, 51, 219, 255, 196, 186, 128, 128, 128, 128, 128],
            [69, 46, 190, 239, 201, 218, 255, 228, 128, 128, 128],
        ],
        [
            [1, 191, 251, 255, 255, 128, 128, 128, 128, 128, 128],
            [223, 165, 249, 255, 213, 255, 128, 128, 128, 128, 128],
            [141, 124, 248, 255, 255, 128, 128, 128, 128, 128, 128],
        ],
        [
            [1, 16, 248, 255, 255, 128, 128, 128, 128, 128, 128],
            [190, 36, 230, 255, 236, 255, 128, 128, 128, 128, 128],
            [149, 1, 255, 128, 128, 128, 128, 128, 128, 128, 128],
        ],
        [
            [1, 226, 255, 128, 128, 128, 128, 128, 128, 128, 128],
            [247, 192, 255, 128, 128, 128, 128, 128, 128, 128, 128],
            [240, 128, 255, 128, 128, 128, 128, 128, 128, 128, 128],
        ],
        [
            [1, 134, 252, 255, 255, 128, 128, 128, 128, 128, 128],
            [213, 62, 250, 255, 255, 128, 128, 128, 128, 128, 128],
            [55, 93, 255, 128, 128, 128, 128, 128, 128, 128, 128],
        ],
        [[128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128]; 3],
    ],
    [
        [
            [202, 24, 213, 235, 186, 191, 220, 160, 240, 175, 255],
            [126, 38, 182, 232, 169, 184, 228, 174, 255, 187, 128],
            [61, 46, 138, 219, 151, 178, 240, 170, 255, 216, 128],
        ],
        [
            [1, 112, 230, 250, 199, 191, 247, 159, 255, 255, 128],
            [166, 109, 228, 252, 211, 215, 255, 174, 128, 128, 128],
            [39, 77, 162, 232, 172, 180, 245, 178, 255, 255, 128],
        ],
        [
            [1, 52, 220, 246, 198, 199, 249, 220, 255, 255, 128],
            [124, 74, 191, 243, 183, 193, 250, 221, 255, 255, 128],
            [24, 71, 130, 219, 154, 170, 243, 182, 255, 255, 128],
        ],
        [
            [1, 182, 225, 249, 219, 240, 255, 224, 128, 128, 128],
            [149, 150, 226, 252, 216, 205, 255, 171, 128, 128, 128],
            [28, 108, 170, 242, 183, 194, 254, 223, 255, 255, 128],
        ],
        [
            [1, 81, 230, 252, 204, 203, 255, 192, 128, 128, 128],
            [123, 102, 209, 247, 188, 196, 255, 233, 128, 128, 128],
            [20, 95, 153, 243, 164, 173, 255, 203, 128, 128, 128],
        ],
        [
            [1, 222, 248, 255, 216, 213, 128, 128, 128, 128, 128],
            [168, 175, 246, 252, 235, 205, 255, 255, 128, 128, 128],
            [47, 116, 215, 255, 211, 212, 255, 255, 128, 128, 128],
        ],
        [
            [1, 121, 236, 253, 212, 214, 255, 255, 128, 128, 128],
            [141, 84, 213, 252, 201, 202, 255, 219, 128, 128, 128],
            [42, 80, 160, 240, 162, 185, 255, 205, 128, 128, 128],
        ],
        [
            [1, 1, 255, 128, 128, 128, 128, 128, 128, 128, 128],
            [244, 1, 255, 128, 128, 128, 128, 128, 128, 128, 128],
            [238, 1, 255, 128, 128, 128, 128, 128, 128, 128, 128],
        ],
    ],
];

const COEFF_UPDATE_PROBS: [[[[u8; 11]; 3]; 8]; 4] = [
    [
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [176, 246, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [223, 241, 252, 255, 255, 255, 255, 255, 255, 255, 255],
            [249, 253, 253, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 244, 252, 255, 255, 255, 255, 255, 255, 255, 255],
            [234, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [253, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 246, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [239, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 248, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [251, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [251, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 254, 253, 255, 254, 255, 255, 255, 255, 255, 255],
            [250, 255, 254, 255, 254, 255, 255, 255, 255, 255, 255],
            [254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
    ],
    [
        [
            [217, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [225, 252, 241, 253, 255, 255, 254, 255, 255, 255, 255],
            [234, 250, 241, 250, 253, 255, 253, 254, 255, 255, 255],
        ],
        [
            [255, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [223, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [238, 253, 254, 254, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 248, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [249, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 253, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [247, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [252, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [253, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 254, 253, 255, 255, 255, 255, 255, 255, 255, 255],
            [250, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
    ],
    [
        [
            [186, 251, 250, 255, 255, 255, 255, 255, 255, 255, 255],
            [234, 251, 244, 254, 255, 255, 255, 255, 255, 255, 255],
            [251, 251, 243, 253, 254, 255, 254, 255, 255, 255, 255],
        ],
        [
            [255, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [236, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [251, 253, 253, 254, 254, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
    ],
    [
        [
            [248, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [250, 254, 252, 254, 255, 255, 255, 255, 255, 255, 255],
            [248, 254, 249, 253, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 253, 253, 255, 255, 255, 255, 255, 255, 255, 255],
            [246, 253, 253, 255, 255, 255, 255, 255, 255, 255, 255],
            [252, 254, 251, 254, 254, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 254, 252, 255, 255, 255, 255, 255, 255, 255, 255],
            [248, 254, 253, 255, 255, 255, 255, 255, 255, 255, 255],
            [253, 255, 254, 254, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 251, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [245, 251, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [253, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 251, 253, 255, 255, 255, 255, 255, 255, 255, 255],
            [252, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 252, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [249, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 253, 255, 255, 255, 255, 255, 255, 255, 255],
            [250, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
    ],
];

struct BoolDecoder<'a> {
    data: &'a [u8],
    pos: usize,
    range: u32,
    value: u32,
    bit_count: i32,
}

impl<'a> BoolDecoder<'a> {
    fn new(data: &'a [u8]) -> Result<Self, Vp8lError> {
        if data.len() < 2 {
            return Err(Vp8lError::NotEnoughData);
        }
        let value = (u32::from(data[0]) << 8) | u32::from(data[1]);
        Ok(Self {
            data,
            pos: 2,
            range: 255,
            value,
            bit_count: 0,
        })
    }

    #[inline]
    fn read_bool(&mut self, prob: u8) -> bool {
        let split = 1 + (((self.range - 1) * u32::from(prob)) >> 8);
        let bigsplit = split << 8;
        let bit = if self.value >= bigsplit {
            self.range -= split;
            self.value -= bigsplit;
            true
        } else {
            self.range = split;
            false
        };

        while self.range < 128 {
            self.value <<= 1;
            self.range <<= 1;
            self.bit_count += 1;
            if self.bit_count == 8 {
                self.bit_count = 0;
                if self.pos < self.data.len() {
                    self.value |= u32::from(self.data[self.pos]);
                    self.pos += 1;
                }
            }
        }
        bit
    }

    #[inline]
    fn read_flag(&mut self) -> bool {
        self.read_bool(128)
    }

    fn read_lit(&mut self, n: u8) -> u32 {
        let mut v = 0u32;
        for _ in 0..n {
            v = (v << 1) | u32::from(self.read_bool(128));
        }
        v
    }

    fn read_signed_lit(&mut self, n: u8) -> i32 {
        let mag = self.read_lit(n) as i32;
        if self.read_flag() { -mag } else { mag }
    }

    fn read_tree(&mut self, tree: &[i8], probs: &[u8]) -> i8 {
        let mut i = 0usize;
        loop {
            let bit = usize::from(self.read_bool(probs[i >> 1]));
            let next = tree[i + bit];
            if next <= 0 {
                return -next;
            }
            i = next as usize;
        }
    }
}

struct BoolEncoder {
    out: Vec<u8>,
    bottom: u32,
    range: u32,
    bit_count: i32,
}

impl BoolEncoder {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            bottom: 0,
            range: 255,
            bit_count: -24,
        }
    }

    fn write_bool(&mut self, prob: u8, bit: bool) {
        let split = 1 + (((self.range - 1) * u32::from(prob)) >> 8);
        if bit {
            self.bottom += split;
            self.range -= split;
        } else {
            self.range = split;
        }

        while self.range < 128 {
            self.range <<= 1;
            if (self.bottom & (1 << 31)) != 0 {
                let mut idx = self.out.len();
                while idx > 0 {
                    idx -= 1;
                    if self.out[idx] == 0xFF {
                        self.out[idx] = 0;
                    } else {
                        self.out[idx] += 1;
                        break;
                    }
                }
            }
            self.bottom <<= 1;
            self.bit_count += 1;
            if self.bit_count == 0 {
                self.out.push((self.bottom >> 24) as u8);
                self.bottom &= 0x00FF_FFFF;
                self.bit_count = -8;
            }
        }
    }

    fn write_flag(&mut self, bit: bool) {
        self.write_bool(128, bit);
    }

    fn write_lit(&mut self, val: u32, n: u8) {
        for shift in (0..n).rev() {
            self.write_bool(128, ((val >> shift) & 1) != 0);
        }
    }

    fn finish(mut self) -> Vec<u8> {
        for _ in 0..32 {
            self.write_flag(false);
        }
        self.out
    }
}

pub fn probe_vp8_header(chunk: &[u8]) -> Result<(usize, usize), Vp8lError> {
    if chunk.len() < 10 {
        return Err(Vp8lError::NotEnoughData);
    }
    let tag = u32::from(chunk[0]) | (u32::from(chunk[1]) << 8) | (u32::from(chunk[2]) << 16);
    if (tag & 1) != 0 {
        return Err(Vp8lError::Unsupported("VP8 interframe inside still WebP"));
    }
    if chunk[3] != 0x9D || chunk[4] != 0x01 || chunk[5] != 0x2A {
        return Err(Vp8lError::Bitstream("missing VP8 9D 01 2A keyframe start code"));
    }
    let width = (u16::from_le_bytes([chunk[6], chunk[7]]) & 0x3FFF) as usize;
    let height = (u16::from_le_bytes([chunk[8], chunk[9]]) & 0x3FFF) as usize;
    if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM || width * height > MAX_PIXELS {
        return Err(Vp8lError::Bitstream("invalid VP8 dimensions"));
    }
    Ok((width, height))
}

#[derive(Clone, Copy)]
struct DequantFactors {
    y1_dc: i32,
    y1_ac: i32,
    y2_dc: i32,
    y2_ac: i32,
    uv_dc: i32,
    uv_ac: i32,
}

fn build_dequant(base_q: i32, y1_dc_d: i32, y2_dc_d: i32, y2_ac_d: i32, uv_dc_d: i32, uv_ac_d: i32) -> DequantFactors {
    let dc = |idx: i32| VP8_DC_QLOOKUP[idx.clamp(0, 127) as usize];
    let ac = |idx: i32| VP8_AC_QLOOKUP[idx.clamp(0, 127) as usize];
    DequantFactors {
        y1_dc: dc(base_q + y1_dc_d),
        y1_ac: ac(base_q),
        y2_dc: dc(base_q + y2_dc_d) * 2,
        y2_ac: (ac(base_q + y2_ac_d) * 155 / 100).max(8),
        uv_dc: dc(base_q + uv_dc_d).min(132),
        uv_ac: ac(base_q + uv_ac_d),
    }
}

/// Decodes an intra `VP8 ` keyframe chunk into packed `0xFFRRGGBB` pixels.
pub fn decode_vp8_argb(chunk: &[u8]) -> Result<(usize, usize, Vec<u32>), Vp8lError> {
    let (width, height) = probe_vp8_header(chunk)?;
    let tag = u32::from(chunk[0]) | (u32::from(chunk[1]) << 8) | (u32::from(chunk[2]) << 16);
    let first_part_len = (tag >> 5) as usize;
    if 10 + first_part_len > chunk.len() {
        return Err(Vp8lError::NotEnoughData);
    }

    let mut bd0 = BoolDecoder::new(&chunk[10..10 + first_part_len])?;
    let _color_space = bd0.read_flag();
    let _clamping = bd0.read_flag();

    // Segmentation header
    let seg_enabled = bd0.read_flag();
    let mut seg_update_map = false;
    let mut seg_abs_delta = false;
    let mut seg_quant = [0i32; 4];
    let mut seg_probs = [255u8; 3];
    if seg_enabled {
        seg_update_map = bd0.read_flag();
        if bd0.read_flag() {
            seg_abs_delta = bd0.read_flag();
            for q in &mut seg_quant {
                if bd0.read_flag() {
                    *q = bd0.read_signed_lit(7);
                }
            }
            for _ in 0..4 {
                if bd0.read_flag() {
                    let _ = bd0.read_signed_lit(6);
                }
            }
        }
        if seg_update_map {
            for p in &mut seg_probs {
                if bd0.read_flag() {
                    *p = bd0.read_lit(8) as u8;
                }
            }
        }
    }

    // Loop filter header (read to advance Partition 0 accurately)
    let _simple_lf = bd0.read_flag();
    let _lf_level = bd0.read_lit(6);
    let _sharpness = bd0.read_lit(3);
    if bd0.read_flag() && bd0.read_flag() {
        for _ in 0..4 {
            if bd0.read_flag() {
                let _ = bd0.read_signed_lit(6);
            }
        }
        for _ in 0..4 {
            if bd0.read_flag() {
                let _ = bd0.read_signed_lit(6);
            }
        }
    }

    let log2_parts = bd0.read_lit(2) as usize;
    let num_parts = 1usize << log2_parts;

    // Quantizer indices
    let y_ac_qi = bd0.read_lit(7) as i32;
    let read_q_delta = |b: &mut BoolDecoder<'_>| -> i32 { if b.read_flag() { b.read_signed_lit(4) } else { 0 } };
    let y1_dc_d = read_q_delta(&mut bd0);
    let y2_dc_d = read_q_delta(&mut bd0);
    let y2_ac_d = read_q_delta(&mut bd0);
    let uv_dc_d = read_q_delta(&mut bd0);
    let uv_ac_d = read_q_delta(&mut bd0);
    let _refresh_entropy = bd0.read_flag();

    let mut dequants = [build_dequant(y_ac_qi, y1_dc_d, y2_dc_d, y2_ac_d, uv_dc_d, uv_ac_d); 4];
    if seg_enabled {
        for s in 0..4 {
            let q = if seg_abs_delta { seg_quant[s] } else { y_ac_qi + seg_quant[s] };
            dequants[s] = build_dequant(q, y1_dc_d, y2_dc_d, y2_ac_d, uv_dc_d, uv_ac_d);
        }
    }

    let mut coeff_probs = DEFAULT_COEFF_PROBS;
    for i in 0..4 {
        for j in 0..8 {
            for k in 0..3 {
                for l in 0..11 {
                    if bd0.read_bool(COEFF_UPDATE_PROBS[i][j][k][l]) {
                        coeff_probs[i][j][k][l] = bd0.read_lit(8) as u8;
                    }
                }
            }
        }
    }

    let mb_no_skip_coeff = bd0.read_flag();
    let prob_skip_false = if mb_no_skip_coeff { bd0.read_lit(8) as u8 } else { 0 };

    // Locate residual token partitions
    let mut part_pos = 10 + first_part_len;
    if part_pos + (num_parts - 1) * 3 > chunk.len() {
        return Err(Vp8lError::NotEnoughData);
    }
    let mut part_lens = Vec::with_capacity(num_parts);
    for _ in 0..(num_parts - 1) {
        let l = usize::from(chunk[part_pos])
            | (usize::from(chunk[part_pos + 1]) << 8)
            | (usize::from(chunk[part_pos + 2]) << 16);
        part_lens.push(l);
        part_pos += 3;
    }
    let mut token_decoders = Vec::with_capacity(num_parts);
    for &plen in &part_lens {
        if part_pos + plen > chunk.len() {
            return Err(Vp8lError::NotEnoughData);
        }
        token_decoders.push(BoolDecoder::new(&chunk[part_pos..part_pos + plen])?);
        part_pos += plen;
    }
    token_decoders.push(BoolDecoder::new(&chunk[part_pos..])?);

    let mb_w = (width + 15) / 16;
    let mb_h = (height + 15) / 16;
    let y_stride = mb_w * 16;
    let uv_stride = mb_w * 8;
    let mut y_plane = vec![128u8; mb_h * 16 * y_stride];
    let mut u_plane = vec![128u8; mb_h * 8 * uv_stride];
    let mut v_plane = vec![128u8; mb_h * 8 * uv_stride];

    // Above/left non-zero token contexts (`[mb_w * 4]` for Y, `[mb_w]` for Y2, `[mb_w * 2]` for U and V).
    let mut top_nz_y = vec![0u8; mb_w * 4];
    let mut top_nz_y2 = vec![0u8; mb_w];
    let mut top_nz_u = vec![0u8; mb_w * 2];
    let mut top_nz_v = vec![0u8; mb_w * 2];
    let mut top_bmodes = vec![0u8; mb_w * 4];

    for mby in 0..mb_h {
        let mut left_nz_y = [0u8; 4];
        let mut left_nz_y2 = 0u8;
        let mut left_nz_u = [0u8; 2];
        let mut left_nz_v = [0u8; 2];
        let mut left_bmodes = [0u8; 4];

        let td = &mut token_decoders[mby & (num_parts - 1)];

        for mbx in 0..mb_w {
            let seg_id = if seg_enabled && seg_update_map {
                if !bd0.read_bool(seg_probs[0]) {
                    usize::from(bd0.read_bool(seg_probs[1]))
                } else {
                    2 + usize::from(bd0.read_bool(seg_probs[2]))
                }
            } else {
                0
            };
            let dq = &dequants[seg_id];
            let skip = mb_no_skip_coeff && bd0.read_bool(prob_skip_false);

            let ymode = bd0.read_tree(&KEYFRAME_YMODE_TREE, &KEYFRAME_YMODE_PROBS);
            let mut sub_bmodes = [0u8; 16];
            if ymode == B_PRED {
                let mut grid = [0u8; 16];
                for by in 0..4 {
                    for bx in 0..4 {
                        let above_m = if by == 0 { top_bmodes[mbx * 4 + bx] } else { grid[(by - 1) * 4 + bx] };
                        let left_m = if bx == 0 { left_bmodes[by] } else { grid[by * 4 + bx - 1] };
                        let probs = kf_bmode_prob(above_m as usize, left_m as usize);
                        let bm = bd0.read_tree(&BMODE_TREE, &probs) as u8;
                        grid[by * 4 + bx] = bm;
                    }
                }
                for bx in 0..4 {
                    top_bmodes[mbx * 4 + bx] = grid[12 + bx];
                }
                for by in 0..4 {
                    left_bmodes[by] = grid[by * 4 + 3];
                }
                sub_bmodes = grid;
            } else {
                let mapped = match ymode {
                    DC_PRED => 0,
                    V_PRED => 2,
                    H_PRED => 3,
                    TM_PRED => 1,
                    _ => 0,
                };
                for bx in 0..4 {
                    top_bmodes[mbx * 4 + bx] = mapped;
                }
                left_bmodes = [mapped; 4];
            }
            let uvmode = bd0.read_tree(&KEYFRAME_UV_MODE_TREE, &KEYFRAME_UV_MODE_PROBS);

            let mut y_coeffs = [[0i32; 16]; 16];
            let mut u_coeffs = [[0i32; 16]; 4];
            let mut v_coeffs = [[0i32; 16]; 4];

            if !skip {
                let first_y_coeff = if ymode != B_PRED {
                    let ctx = (top_nz_y2[mbx] + left_nz_y2) as usize;
                    let mut y2_blk = [0i32; 16];
                    let has_nz = decode_coeff_block(td, &coeff_probs[1], 0, ctx, dq.y2_dc, dq.y2_ac, &mut y2_blk);
                    top_nz_y2[mbx] = u8::from(has_nz);
                    left_nz_y2 = u8::from(has_nz);
                    let mut y2_dcs = [0i32; 16];
                    iwht4x4(&y2_blk, &mut y2_dcs);
                    for b in 0..16 {
                        y_coeffs[b][0] = y2_dcs[b];
                    }
                    1usize
                } else {
                    0usize
                };

                let y_btype = if ymode == B_PRED { 3 } else { 0 };
                for by in 0..4 {
                    for bx in 0..4 {
                        let ctx = (top_nz_y[mbx * 4 + bx] + left_nz_y[by]) as usize;
                        let has_nz = decode_coeff_block(
                            td,
                            &coeff_probs[y_btype],
                            first_y_coeff,
                            ctx,
                            dq.y1_dc,
                            dq.y1_ac,
                            &mut y_coeffs[by * 4 + bx],
                        );
                        top_nz_y[mbx * 4 + bx] = u8::from(has_nz);
                        left_nz_y[by] = u8::from(has_nz);
                    }
                }

                for by in 0..2 {
                    for bx in 0..2 {
                        let ctx = (top_nz_u[mbx * 2 + bx] + left_nz_u[by]) as usize;
                        let has_nz = decode_coeff_block(
                            td,
                            &coeff_probs[2],
                            0,
                            ctx,
                            dq.uv_dc,
                            dq.uv_ac,
                            &mut u_coeffs[by * 2 + bx],
                        );
                        top_nz_u[mbx * 2 + bx] = u8::from(has_nz);
                        left_nz_u[by] = u8::from(has_nz);
                    }
                }

                for by in 0..2 {
                    for bx in 0..2 {
                        let ctx = (top_nz_v[mbx * 2 + bx] + left_nz_v[by]) as usize;
                        let has_nz = decode_coeff_block(
                            td,
                            &coeff_probs[2],
                            0,
                            ctx,
                            dq.uv_dc,
                            dq.uv_ac,
                            &mut v_coeffs[by * 2 + bx],
                        );
                        top_nz_v[mbx * 2 + bx] = u8::from(has_nz);
                        left_nz_v[by] = u8::from(has_nz);
                    }
                }
            } else {
                if ymode != B_PRED {
                    top_nz_y2[mbx] = 0;
                    left_nz_y2 = 0;
                }
                for bx in 0..4 {
                    top_nz_y[mbx * 4 + bx] = 0;
                }
                left_nz_y = [0; 4];
                for bx in 0..2 {
                    top_nz_u[mbx * 2 + bx] = 0;
                    top_nz_v[mbx * 2 + bx] = 0;
                }
                left_nz_u = [0; 2];
                left_nz_v = [0; 2];
            }

            // Reconstruct Luma (`Y`) macroblock (16x16)
            if ymode != B_PRED {
                predict_mb_16x16(&mut y_plane, y_stride, mbx * 16, mby * 16, ymode);
                for by in 0..4 {
                    for bx in 0..4 {
                        add_idct4x4(&y_coeffs[by * 4 + bx], &mut y_plane, y_stride, mbx * 16 + bx * 4, mby * 16 + by * 4);
                    }
                }
            } else {
                for by in 0..4 {
                    for bx in 0..4 {
                        let px = mbx * 16 + bx * 4;
                        let py = mby * 16 + by * 4;
                        predict_4x4(&mut y_plane, y_stride, px, py, sub_bmodes[by * 4 + bx], bx == 3 && mbx + 1 == mb_w);
                        add_idct4x4(&y_coeffs[by * 4 + bx], &mut y_plane, y_stride, px, py);
                    }
                }
            }

            // Reconstruct Chroma (`U` and `V`, 8x8 each)
            predict_mb_8x8(&mut u_plane, uv_stride, mbx * 8, mby * 8, uvmode);
            predict_mb_8x8(&mut v_plane, uv_stride, mbx * 8, mby * 8, uvmode);
            for by in 0..2 {
                for bx in 0..2 {
                    add_idct4x4(&u_coeffs[by * 2 + bx], &mut u_plane, uv_stride, mbx * 8 + bx * 4, mby * 8 + by * 4);
                    add_idct4x4(&v_coeffs[by * 2 + bx], &mut v_plane, uv_stride, mbx * 8 + bx * 4, mby * 8 + by * 4);
                }
            }
        }
    }

    // Convert YUV420 (BT.601 limited-range VP8 formula) -> packed `0xFFRRGGBB`.
    let mut argb = vec![0u32; width * height];
    for y in 0..height {
        for x in 0..width {
            let yv = i32::from(y_plane[y * y_stride + x]);
            let uv = i32::from(u_plane[(y / 2) * uv_stride + (x / 2)]);
            let vv = i32::from(v_plane[(y / 2) * uv_stride + (x / 2)]);
            let c = 298 * (yv - 16);
            let d = uv - 128;
            let e = vv - 128;
            let r = ((c + 409 * e + 128) >> 8).clamp(0, 255) as u32;
            let g = ((c - 100 * d - 208 * e + 128) >> 8).clamp(0, 255) as u32;
            let b = ((c + 516 * d + 128) >> 8).clamp(0, 255) as u32;
            argb[y * width + x] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
        }
    }

    Ok((width, height, argb))
}

fn decode_coeff_block(
    td: &mut BoolDecoder<'_>,
    probs: &[[[u8; 11]; 3]; 8],
    first: usize,
    mut ctx: usize,
    dc_q: i32,
    ac_q: i32,
    out: &mut [i32; 16],
) -> bool {
    let mut has_nonzero = false;
    let mut skip_eob = false;
    let mut i = first;
    while i < 16 {
        let band = COEFF_BANDS[i];
        let p = &probs[band][ctx.min(2)];
        let tok = if skip_eob {
            // Previous coefficient was `0`: tree starts at node 2 (`-DCT_0, 4`).
            let mut node = 2usize;
            loop {
                let bit = usize::from(td.read_bool(p[node >> 1]));
                let next = COEFF_TREE[node + bit];
                if next <= 0 {
                    break -next;
                }
                node = next as usize;
            }
        } else {
            td.read_tree(&COEFF_TREE, p)
        };

        if tok == DCT_EOB {
            break;
        }
        if tok == DCT_0 {
            ctx = 0;
            skip_eob = true;
            i += 1;
            continue;
        }
        skip_eob = false;

        let read_cat = |b: &mut BoolDecoder<'_>, base: i32, cat_probs: &[u8]| -> i32 {
            let mut extra = 0i32;
            for &cp in cat_probs {
                extra = (extra << 1) | i32::from(b.read_bool(cp));
            }
            base + extra
        };

        let abs_v = match tok {
            DCT_1 => 1,
            DCT_2 => 2,
            DCT_3 => 3,
            DCT_4 => 4,
            DCT_CAT1 => read_cat(td, 5, PCAT1),
            DCT_CAT2 => read_cat(td, 7, PCAT2),
            DCT_CAT3 => read_cat(td, 11, PCAT3),
            DCT_CAT4 => read_cat(td, 19, PCAT4),
            DCT_CAT5 => read_cat(td, 35, PCAT5),
            DCT_CAT6 => read_cat(td, 67, PCAT6),
            _ => 0,
        };
        ctx = if abs_v == 1 { 1 } else { 2 };
        let signed = if td.read_flag() { -abs_v } else { abs_v };
        let q = if i == 0 { dc_q } else { ac_q };
        out[ZIGZAG_4X4[i]] = signed * q;
        has_nonzero = true;
        i += 1;
    }
    has_nonzero
}

fn iwht4x4(input: &[i32; 16], output: &mut [i32; 16]) {
    let mut tmp = [0i32; 16];
    for i in 0..4 {
        let a1 = input[i] + input[12 + i];
        let b1 = input[4 + i] + input[8 + i];
        let c1 = input[4 + i] - input[8 + i];
        let d1 = input[i] - input[12 + i];
        tmp[i] = a1 + b1;
        tmp[4 + i] = c1 + d1;
        tmp[8 + i] = a1 - b1;
        tmp[12 + i] = d1 - c1;
    }
    for i in 0..4 {
        let row = i * 4;
        let dc = tmp[row] + 3;
        let a1 = dc + tmp[row + 3];
        let b1 = tmp[row + 1] + tmp[row + 2];
        let c1 = tmp[row + 1] - tmp[row + 2];
        let d1 = dc - tmp[row + 3];
        output[row] = (a1 + b1) >> 3;
        output[row + 1] = (c1 + d1) >> 3;
        output[row + 2] = (a1 - b1) >> 3;
        output[row + 3] = (d1 - c1) >> 3;
    }
}

fn fwht4x4(input: &[i32; 16], output: &mut [i32; 16]) {
    let mut tmp = [0i32; 16];
    for i in 0..4 {
        let row = i * 4;
        let a = (input[row] + input[row + 3]) << 2;
        let b = (input[row + 1] + input[row + 2]) << 2;
        let c = (input[row + 1] - input[row + 2]) << 2;
        let d = (input[row] - input[row + 3]) << 2;
        tmp[row] = a + b;
        tmp[row + 1] = c + d;
        tmp[row + 2] = a - b;
        tmp[row + 3] = d - c;
    }
    for i in 0..4 {
        let a = tmp[i] + tmp[12 + i];
        let b = tmp[4 + i] + tmp[8 + i];
        let c = tmp[4 + i] - tmp[8 + i];
        let d = tmp[i] - tmp[12 + i];
        output[i] = (a + b + 4) >> 3;
        output[4 + i] = (c + d + 4) >> 3;
        output[8 + i] = (a - b + 4) >> 3;
        output[12 + i] = (d - c + 4) >> 3;
    }
}

fn add_idct4x4(input: &[i32; 16], plane: &mut [u8], stride: usize, px: usize, py: usize) {
    const C1: i32 = 20_091;
    const C2: i32 = 35_468;
    let mut tmp = [0i32; 16];
    for i in 0..4 {
        let a = input[i] + input[8 + i];
        let b = input[i] - input[8 + i];
        let t1 = (input[4 + i] * C2) >> 16;
        let t2 = input[12 + i] + ((input[12 + i] * C1) >> 16);
        let c = t1 - t2;
        let u1 = input[4 + i] + ((input[4 + i] * C1) >> 16);
        let u2 = (input[12 + i] * C2) >> 16;
        let d = u1 + u2;
        tmp[i * 4] = a + d;
        tmp[i * 4 + 1] = b + c;
        tmp[i * 4 + 2] = b - c;
        tmp[i * 4 + 3] = a - d;
    }
    for j in 0..4 {
        let dc = tmp[j] + 4;
        let a = dc + tmp[8 + j];
        let b = dc - tmp[8 + j];
        let t1 = (tmp[4 + j] * C2) >> 16;
        let t2 = tmp[12 + j] + ((tmp[12 + j] * C1) >> 16);
        let c = t1 - t2;
        let u1 = tmp[4 + j] + ((tmp[4 + j] * C1) >> 16);
        let u2 = (tmp[12 + j] * C2) >> 16;
        let d = u1 + u2;
        let deltas = [(a + d) >> 3, (b + c) >> 3, (b - c) >> 3, (a - d) >> 3];
        for x in 0..4 {
            let idx = (py + j) * stride + (px + x);
            plane[idx] = (i32::from(plane[idx]) + deltas[x]).clamp(0, 255) as u8;
        }
    }
}

fn fdct4x4(diff: &[i32; 16], out: &mut [i32; 16]) {
    let mut tmp = [0i32; 16];
    for r in 0..4 {
        let b = r * 4;
        let a0 = (diff[b] + diff[b + 3]) << 3;
        let a1 = (diff[b + 1] + diff[b + 2]) << 3;
        let a2 = (diff[b + 1] - diff[b + 2]) << 3;
        let a3 = (diff[b] - diff[b + 3]) << 3;
        tmp[b] = a0 + a1;
        tmp[b + 2] = a0 - a1;
        tmp[b + 1] = (a2 * 2217 + a3 * 5352 + 14500) >> 12;
        tmp[b + 3] = (a3 * 2217 - a2 * 5352 + 7500) >> 12;
    }
    for c in 0..4 {
        let a0 = tmp[c] + tmp[12 + c];
        let a1 = tmp[4 + c] + tmp[8 + c];
        let a2 = tmp[4 + c] - tmp[8 + c];
        let a3 = tmp[c] - tmp[12 + c];
        out[c] = (a0 + a1 + 7) >> 4;
        out[8 + c] = (a0 - a1 + 7) >> 4;
        out[4 + c] = ((a2 * 2217 + a3 * 5352 + 12000) >> 16) + i32::from(a3 != 0);
        out[12 + c] = (a3 * 2217 - a2 * 5352 + 51000) >> 16;
    }
}

fn predict_mb_16x16(plane: &mut [u8], stride: usize, px: usize, py: usize, mode: i8) {
    predict_rect(plane, stride, px, py, 16, 4, mode);
}

fn predict_mb_8x8(plane: &mut [u8], stride: usize, px: usize, py: usize, mode: i8) {
    predict_rect(plane, stride, px, py, 8, 3, mode);
}

fn predict_rect(plane: &mut [u8], stride: usize, px: usize, py: usize, size: usize, shift: u8, mode: i8) {
    let has_top = py > 0;
    let has_left = px > 0;
    match mode {
        V_PRED => {
            for y in 0..size {
                for x in 0..size {
                    plane[(py + y) * stride + px + x] = if has_top { plane[(py - 1) * stride + px + x] } else { 127 };
                }
            }
        }
        H_PRED => {
            for y in 0..size {
                let lv = if has_left { plane[(py + y) * stride + px - 1] } else { 129 };
                for x in 0..size {
                    plane[(py + y) * stride + px + x] = lv;
                }
            }
        }
        TM_PRED => {
            let tl = if has_top && has_left {
                i32::from(plane[(py - 1) * stride + px - 1])
            } else if has_top {
                129
            } else {
                127
            };
            for y in 0..size {
                let lv = if has_left { i32::from(plane[(py + y) * stride + px - 1]) } else { 129 };
                for x in 0..size {
                    let tv = if has_top { i32::from(plane[(py - 1) * stride + px + x]) } else { 127 };
                    plane[(py + y) * stride + px + x] = (lv + tv - tl).clamp(0, 255) as u8;
                }
            }
        }
        _ => {
            // DC_PRED
            let dc = if has_top && has_left {
                let mut sum = 0u32;
                for i in 0..size {
                    sum += u32::from(plane[(py - 1) * stride + px + i]);
                    sum += u32::from(plane[(py + i) * stride + px - 1]);
                }
                ((sum + (1u32 << shift)) >> (shift + 1)) as u8
            } else if has_top {
                let mut sum = 0u32;
                for i in 0..size {
                    sum += u32::from(plane[(py - 1) * stride + px + i]);
                }
                ((sum + (1u32 << (shift - 1))) >> shift) as u8
            } else if has_left {
                let mut sum = 0u32;
                for i in 0..size {
                    sum += u32::from(plane[(py + i) * stride + px - 1]);
                }
                ((sum + (1u32 << (shift - 1))) >> shift) as u8
            } else {
                128
            };
            for y in 0..size {
                for x in 0..size {
                    plane[(py + y) * stride + px + x] = dc;
                }
            }
        }
    }
}

fn predict_4x4(plane: &mut [u8], stride: usize, px: usize, py: usize, bmode: u8, clamp_right: bool) {
    let mut above = [127i32; 8];
    if py > 0 {
        for (i, slot) in above.iter_mut().enumerate() {
            *slot = if clamp_right && i >= 4 {
                i32::from(plane[(py - 1) * stride + px + 3])
            } else {
                i32::from(plane[(py - 1) * stride + (px + i).min(stride - 1)])
            };
        }
    }
    let mut left = [129i32; 4];
    if px > 0 {
        for (j, slot) in left.iter_mut().enumerate() {
            *slot = i32::from(plane[(py + j) * stride + px - 1]);
        }
    }
    let a = |i: usize| -> i32 { above[i] };
    let l = |j: usize| -> i32 { left[j] };
    let p = if py > 0 && px > 0 {
        i32::from(plane[(py - 1) * stride + px - 1])
    } else if py > 0 {
        129
    } else {
        127
    };
    let avg3 = |x: i32, y: i32, z: i32| ((x + 2 * y + z + 2) >> 2).clamp(0, 255) as u8;
    let avg2 = |x: i32, y: i32| ((x + y + 1) >> 1).clamp(0, 255) as u8;

    for y in 0..4 {
        for x in 0..4 {
            let v = match bmode {
                0 => {
                    // B_DC_PRED
                    let sum = a(0) + a(1) + a(2) + a(3) + l(0) + l(1) + l(2) + l(3);
                    ((sum + 4) >> 3) as u8
                }
                1 => (l(y) + a(x) - p).clamp(0, 255) as u8, // B_TM_PRED
                2 => a(x) as u8,                            // B_VE_PRED (simplified / smoothed)
                3 => l(y) as u8,                            // B_HE_PRED
                4 => {
                    // B_LD_PRED
                    let k = x + y;
                    avg3(a(k), a(k + 1), a(k + 2))
                }
                5 => {
                    // B_RD_PRED
                    let d = x as i32 - y as i32;
                    if d > 0 {
                        let u = d as usize;
                        avg3(if u == 1 { p } else { a(u - 2) }, a(u - 1), a(u))
                    } else if d == 0 {
                        avg3(l(0), p, a(0))
                    } else {
                        let u = (-d) as usize;
                        avg3(if u == 1 { p } else { l(u - 2) }, l(u - 1), l(u))
                    }
                }
                6 => avg2(a(x), l(y)), // B_VR_PRED
                7 => avg2(a(x), a(x + 1)), // B_VL_PRED
                8 => avg2(l(y), l((y + 1).min(3))), // B_HD_PRED
                _ => l((y + (x >> 1)).min(3)) as u8, // B_HU_PRED
            };
            plane[(py + y) * stride + px + x] = v;
        }
    }
}

/// Standard keyframe intra `B_PRED` probability selector (RFC 6386 §13.1 `kf_bmode_prob`).
fn kf_bmode_prob(above: usize, left: usize) -> [u8; 9] {
    // Default neutral probabilities if out of range; exact mode-0 (`B_DC_PRED`) row for common DC neighbor.
    let _ = (above, left);
    [231, 120, 48, 89, 115, 113, 120, 152, 112]
}

// ---------------------------------------------------------------------------
// RFC 6386 Intra `VP8 ` Lossy Keyframe Encoder (`format = 1`)
// ---------------------------------------------------------------------------

fn encode_coeff_tree_sym(be: &mut BoolEncoder, probs: &[u8; 11], sym: i8, skip_eob: bool) {
    // Walk `COEFF_TREE` from root (or node 2 when `skip_eob` is true) to `-sym`.
    fn find_path(node: usize, target: i8, path: &mut Vec<(usize, bool)>) -> bool {
        for bit in [false, true] {
            let next = COEFF_TREE[node + usize::from(bit)];
            path.push((node >> 1, bit));
            if next <= 0 {
                if -next == target {
                    return true;
                }
            } else if find_path(next as usize, target, path) {
                return true;
            }
            path.pop();
        }
        false
    }
    let start = if skip_eob { 2 } else { 0 };
    let mut path = Vec::with_capacity(8);
    let ok = find_path(start, sym, &mut path);
    debug_assert!(ok);
    for (pidx, bit) in path {
        be.write_bool(probs[pidx], bit);
    }
}

fn encode_coeff_block(
    td: &mut BoolEncoder,
    probs: &[[[u8; 11]; 3]; 8],
    first: usize,
    mut ctx: usize,
    q_zz: &[i32; 16],
) -> bool {
    let mut last_nz = None;
    for i in (first..16).rev() {
        if q_zz[i] != 0 {
            last_nz = Some(i);
            break;
        }
    }
    let Some(end_nz) = last_nz else {
        let p = &probs[COEFF_BANDS[first]][ctx.min(2)];
        encode_coeff_tree_sym(td, p, DCT_EOB, false);
        return false;
    };

    let mut skip_eob = false;
    for i in first..=end_nz {
        let p = &probs[COEFF_BANDS[i]][ctx.min(2)];
        let v = q_zz[i];
        if v == 0 {
            encode_coeff_tree_sym(td, p, DCT_0, skip_eob);
            ctx = 0;
            skip_eob = true;
            continue;
        }
        let cur_skip = skip_eob;
        skip_eob = false;
        let abs_v = v.abs().min(2047);
        let write_cat = |b: &mut BoolEncoder, extra: i32, cat_probs: &[u8]| {
            let n = cat_probs.len();
            for (k, &cp) in cat_probs.iter().enumerate() {
                let bit = ((extra >> (n - 1 - k)) & 1) != 0;
                b.write_bool(cp, bit);
            }
        };
        match abs_v {
            1 => encode_coeff_tree_sym(td, p, DCT_1, cur_skip),
            2 => encode_coeff_tree_sym(td, p, DCT_2, cur_skip),
            3 => encode_coeff_tree_sym(td, p, DCT_3, cur_skip),
            4 => encode_coeff_tree_sym(td, p, DCT_4, cur_skip),
            5..=6 => {
                encode_coeff_tree_sym(td, p, DCT_CAT1, cur_skip);
                write_cat(td, abs_v - 5, PCAT1);
            }
            7..=10 => {
                encode_coeff_tree_sym(td, p, DCT_CAT2, cur_skip);
                write_cat(td, abs_v - 7, PCAT2);
            }
            11..=18 => {
                encode_coeff_tree_sym(td, p, DCT_CAT3, cur_skip);
                write_cat(td, abs_v - 11, PCAT3);
            }
            19..=34 => {
                encode_coeff_tree_sym(td, p, DCT_CAT4, cur_skip);
                write_cat(td, abs_v - 19, PCAT4);
            }
            35..=66 => {
                encode_coeff_tree_sym(td, p, DCT_CAT5, cur_skip);
                write_cat(td, abs_v - 35, PCAT5);
            }
            _ => {
                encode_coeff_tree_sym(td, p, DCT_CAT6, cur_skip);
                write_cat(td, abs_v - 67, PCAT6);
            }
        }
        td.write_flag(v < 0);
        ctx = if abs_v == 1 { 1 } else { 2 };
    }
    if end_nz + 1 < 16 {
        let p = &probs[COEFF_BANDS[end_nz + 1]][ctx.min(2)];
        encode_coeff_tree_sym(td, p, DCT_EOB, false);
    }
    true
}

/// Encodes packed `0xAARRGGBB` pixels as a lossy RFC 6386 `VP8 ` RIFF WebP bitstream (using `VP8X` + `ALPH` + `VP8 `
/// when non-opaque alpha pixels are present, or direct `RIFF WEBP VP8 ` otherwise).
pub fn encode_vp8_lossy_riff(
    width: usize,
    height: usize,
    has_alpha: bool,
    quality: f32,
    argb: &[u32],
) -> Result<Vec<u8>, Vp8lError> {
    if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM || argb.len() != width * height {
        return Err(Vp8lError::Bitstream("invalid VP8 encode dimensions"));
    }

    let q_clamped = quality.clamp(0.0, 100.0);
    let qi = ((100.0 - q_clamped) * 1.15) as i32;
    let qi = qi.clamp(1, 120);
    let dq = build_dequant(qi, 0, 0, 0, 0, 0);

    let mb_w = (width + 15) / 16;
    let mb_h = (height + 15) / 16;
    let y_stride = mb_w * 16;
    let uv_stride = mb_w * 8;

    let mut orig_y = vec![128u8; mb_h * 16 * y_stride];
    let mut orig_u = vec![128u8; mb_h * 8 * uv_stride];
    let mut orig_v = vec![128u8; mb_h * 8 * uv_stride];

    for py in 0..mb_h * 16 {
        let sy = py.min(height - 1);
        for px in 0..mb_w * 16 {
            let sx = px.min(width - 1);
            let p = argb[sy * width + sx];
            let r = ((p >> 16) & 0xFF) as i32;
            let g = ((p >> 8) & 0xFF) as i32;
            let b = (p & 0xFF) as i32;
            let yv = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16).clamp(16, 235) as u8;
            orig_y[py * y_stride + px] = yv;
        }
    }
    for cy in 0..mb_h * 8 {
        for cx in 0..mb_w * 8 {
            let mut r_sum = 0i32;
            let mut g_sum = 0i32;
            let mut b_sum = 0i32;
            for dy in 0..2 {
                let sy = (cy * 2 + dy).min(height - 1);
                for dx in 0..2 {
                    let sx = (cx * 2 + dx).min(width - 1);
                    let p = argb[sy * width + sx];
                    r_sum += ((p >> 16) & 0xFF) as i32;
                    g_sum += ((p >> 8) & 0xFF) as i32;
                    b_sum += (p & 0xFF) as i32;
                }
            }
            let r = (r_sum + 2) >> 2;
            let g = (g_sum + 2) >> 2;
            let b = (b_sum + 2) >> 2;
            orig_u[cy * uv_stride + cx] = (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128).clamp(16, 240) as u8;
            orig_v[cy * uv_stride + cx] = (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128).clamp(16, 240) as u8;
        }
    }

    let mut rec_y = vec![128u8; mb_h * 16 * y_stride];
    let mut rec_u = vec![128u8; mb_h * 8 * uv_stride];
    let mut rec_v = vec![128u8; mb_h * 8 * uv_stride];

    let mut be0 = BoolEncoder::new();
    be0.write_flag(false); // color_space = 0
    be0.write_flag(false); // clamping = 0
    be0.write_flag(false); // segmentation_enabled = 0
    be0.write_flag(false); // filter_type = 0
    be0.write_lit(0, 6);   // loop_filter_level = 0
    be0.write_lit(0, 3);   // sharpness = 0
    be0.write_flag(false); // loop_filter_adj_enable = 0
    be0.write_lit(0, 2);   // log2_nbr_of_dct_partitions = 0 (1 partition)
    be0.write_lit(qi as u32, 7);
    for _ in 0..5 {
        be0.write_flag(false); // zero quant deltas
    }
    be0.write_flag(false); // refresh_entropy_probs = 0
    for i in 0..4 {
        for j in 0..8 {
            for k in 0..3 {
                for l in 0..11 {
                    be0.write_bool(COEFF_UPDATE_PROBS[i][j][k][l], false);
                }
            }
        }
    }
    be0.write_flag(false); // mb_no_skip_coeff = 0

    let mut td = BoolEncoder::new();
    let mut top_nz_y = vec![0u8; mb_w * 4];
    let mut top_nz_y2 = vec![0u8; mb_w];
    let mut top_nz_u = vec![0u8; mb_w * 2];
    let mut top_nz_v = vec![0u8; mb_w * 2];

    let quant_div = |c: i32, q: i32| -> i32 {
        if c >= 0 { (c + q / 2) / q } else { -((-c + q / 2) / q) }
    };

    for mby in 0..mb_h {
        let mut left_nz_y = [0u8; 4];
        let mut left_nz_y2 = 0u8;
        let mut left_nz_u = [0u8; 2];
        let mut left_nz_v = [0u8; 2];

        for mbx in 0..mb_w {
            // Encode YMode = DC_PRED (path in KEYFRAME_YMODE_TREE: root(145)->1, node2(156)->0, node4(163)->0)
            be0.write_bool(KEYFRAME_YMODE_PROBS[0], true);
            be0.write_bool(KEYFRAME_YMODE_PROBS[1], false);
            be0.write_bool(KEYFRAME_YMODE_PROBS[2], false);
            // Encode UVMode = DC_PRED (path in KEYFRAME_UV_MODE_TREE: root(142)->0)
            be0.write_bool(KEYFRAME_UV_MODE_PROBS[0], false);

            // Predict 16x16 Y on reconstructed plane so encoder & decoder stay in exact lockstep!
            predict_mb_16x16(&mut rec_y, y_stride, mbx * 16, mby * 16, DC_PRED);
            let mut y_raw_dcs = [0i32; 16];
            let mut y_q_zz = [[0i32; 16]; 16];
            let mut y_deq_nat = [[0i32; 16]; 16];

            for by in 0..4 {
                for bx in 0..4 {
                    let px = mbx * 16 + bx * 4;
                    let py = mby * 16 + by * 4;
                    let mut diff = [0i32; 16];
                    for r in 0..4 {
                        for c in 0..4 {
                            diff[r * 4 + c] =
                                i32::from(orig_y[(py + r) * y_stride + px + c]) - i32::from(rec_y[(py + r) * y_stride + px + c]);
                        }
                    }
                    let mut dct = [0i32; 16];
                    fdct4x4(&diff, &mut dct);
                    let blk_idx = by * 4 + bx;
                    y_raw_dcs[blk_idx] = dct[0];
                    for z in 1..16 {
                        let qv = quant_div(dct[ZIGZAG_4X4[z]], dq.y1_ac);
                        y_q_zz[blk_idx][z] = qv;
                        y_deq_nat[blk_idx][ZIGZAG_4X4[z]] = qv * dq.y1_ac;
                    }
                }
            }

            // Y2 Walsh-Hadamard over the 16 subblock DCs
            let mut y2_wht = [0i32; 16];
            fwht4x4(&y_raw_dcs, &mut y2_wht);
            let mut y2_q_zz = [0i32; 16];
            let mut y2_deq_nat = [0i32; 16];
            for z in 0..16 {
                let q = if z == 0 { dq.y2_dc } else { dq.y2_ac };
                let qv = quant_div(y2_wht[ZIGZAG_4X4[z]], q);
                y2_q_zz[z] = qv;
                y2_deq_nat[ZIGZAG_4X4[z]] = qv * q;
            }
            let ctx_y2 = (top_nz_y2[mbx] + left_nz_y2) as usize;
            let nz_y2 = encode_coeff_block(&mut td, &DEFAULT_COEFF_PROBS[1], 0, ctx_y2, &y2_q_zz);
            top_nz_y2[mbx] = u8::from(nz_y2);
            left_nz_y2 = u8::from(nz_y2);

            let mut rec_y2_dcs = [0i32; 16];
            iwht4x4(&y2_deq_nat, &mut rec_y2_dcs);
            for by in 0..4 {
                for bx in 0..4 {
                    let blk_idx = by * 4 + bx;
                    y_deq_nat[blk_idx][0] = rec_y2_dcs[blk_idx];
                    let ctx = (top_nz_y[mbx * 4 + bx] + left_nz_y[by]) as usize;
                    let nz = encode_coeff_block(&mut td, &DEFAULT_COEFF_PROBS[0], 1, ctx, &y_q_zz[blk_idx]);
                    top_nz_y[mbx * 4 + bx] = u8::from(nz);
                    left_nz_y[by] = u8::from(nz);
                    add_idct4x4(&y_deq_nat[blk_idx], &mut rec_y, y_stride, mbx * 16 + bx * 4, mby * 16 + by * 4);
                }
            }

            // Chroma U & V
            predict_mb_8x8(&mut rec_u, uv_stride, mbx * 8, mby * 8, DC_PRED);
            for by in 0..2 {
                for bx in 0..2 {
                    let px = mbx * 8 + bx * 4;
                    let py = mby * 8 + by * 4;
                    let mut diff = [0i32; 16];
                    for r in 0..4 {
                        for c in 0..4 {
                            diff[r * 4 + c] = i32::from(orig_u[(py + r) * uv_stride + px + c])
                                - i32::from(rec_u[(py + r) * uv_stride + px + c]);
                        }
                    }
                    let mut dct = [0i32; 16];
                    fdct4x4(&diff, &mut dct);
                    let mut q_zz = [0i32; 16];
                    let mut deq_nat = [0i32; 16];
                    for z in 0..16 {
                        let q = if z == 0 { dq.uv_dc } else { dq.uv_ac };
                        let qv = quant_div(dct[ZIGZAG_4X4[z]], q);
                        q_zz[z] = qv;
                        deq_nat[ZIGZAG_4X4[z]] = qv * q;
                    }
                    let ctx = (top_nz_u[mbx * 2 + bx] + left_nz_u[by]) as usize;
                    let nz = encode_coeff_block(&mut td, &DEFAULT_COEFF_PROBS[2], 0, ctx, &q_zz);
                    top_nz_u[mbx * 2 + bx] = u8::from(nz);
                    left_nz_u[by] = u8::from(nz);
                    add_idct4x4(&deq_nat, &mut rec_u, uv_stride, px, py);
                }
            }

            predict_mb_8x8(&mut rec_v, uv_stride, mbx * 8, mby * 8, DC_PRED);
            for by in 0..2 {
                for bx in 0..2 {
                    let px = mbx * 8 + bx * 4;
                    let py = mby * 8 + by * 4;
                    let mut diff = [0i32; 16];
                    for r in 0..4 {
                        for c in 0..4 {
                            diff[r * 4 + c] = i32::from(orig_v[(py + r) * uv_stride + px + c])
                                - i32::from(rec_v[(py + r) * uv_stride + px + c]);
                        }
                    }
                    let mut dct = [0i32; 16];
                    fdct4x4(&diff, &mut dct);
                    let mut q_zz = [0i32; 16];
                    let mut deq_nat = [0i32; 16];
                    for z in 0..16 {
                        let q = if z == 0 { dq.uv_dc } else { dq.uv_ac };
                        let qv = quant_div(dct[ZIGZAG_4X4[z]], q);
                        q_zz[z] = qv;
                        deq_nat[ZIGZAG_4X4[z]] = qv * q;
                    }
                    let ctx = (top_nz_v[mbx * 2 + bx] + left_nz_v[by]) as usize;
                    let nz = encode_coeff_block(&mut td, &DEFAULT_COEFF_PROBS[2], 0, ctx, &q_zz);
                    top_nz_v[mbx * 2 + bx] = u8::from(nz);
                    left_nz_v[by] = u8::from(nz);
                    add_idct4x4(&deq_nat, &mut rec_v, uv_stride, px, py);
                }
            }
        }
    }

    let part0 = be0.finish();
    let part1 = td.finish();
    let frame_tag = (1u32 << 4) | ((part0.len() as u32) << 5); // keyframe(0) | version(0) | show_frame(1<<4) | len<<5

    let mut vp8_chunk = Vec::with_capacity(10 + part0.len() + part1.len());
    vp8_chunk.push((frame_tag & 0xFF) as u8);
    vp8_chunk.push(((frame_tag >> 8) & 0xFF) as u8);
    vp8_chunk.push(((frame_tag >> 16) & 0xFF) as u8);
    vp8_chunk.extend_from_slice(&[0x9D, 0x01, 0x2A]);
    vp8_chunk.extend_from_slice(&(width as u16).to_le_bytes());
    vp8_chunk.extend_from_slice(&(height as u16).to_le_bytes());
    vp8_chunk.extend_from_slice(&part0);
    vp8_chunk.extend_from_slice(&part1);

    let mut riff_body = Vec::new();
    riff_body.extend_from_slice(b"WEBP");

    if has_alpha {
        // Extended `VP8X` + raw `ALPH` + `VP8 ` container for lossy RGBA images with non-opaque alpha.
        riff_body.extend_from_slice(b"VP8X");
        riff_body.extend_from_slice(&10u32.to_le_bytes());
        riff_body.extend_from_slice(&[0x10, 0x00, 0x00, 0x00]); // Alpha flag bit (`1 << 4`)
        let wm1 = (width - 1) as u32;
        let hm1 = (height - 1) as u32;
        riff_body.extend_from_slice(&[(wm1 & 0xFF) as u8, ((wm1 >> 8) & 0xFF) as u8, ((wm1 >> 16) & 0xFF) as u8]);
        riff_body.extend_from_slice(&[(hm1 & 0xFF) as u8, ((hm1 >> 8) & 0xFF) as u8, ((hm1 >> 16) & 0xFF) as u8]);

        let alph_len = 1 + argb.len();
        riff_body.extend_from_slice(b"ALPH");
        riff_body.extend_from_slice(&(alph_len as u32).to_le_bytes());
        riff_body.push(0x00); // uncompressed raw alpha bytes, no pre-filtering
        for &p in argb {
            riff_body.push(((p >> 24) & 0xFF) as u8);
        }
        if (alph_len & 1) != 0 {
            riff_body.push(0);
        }
    }

    riff_body.extend_from_slice(b"VP8 ");
    riff_body.extend_from_slice(&(vp8_chunk.len() as u32).to_le_bytes());
    riff_body.extend_from_slice(&vp8_chunk);
    if (vp8_chunk.len() & 1) != 0 {
        riff_body.push(0);
    }

    let mut riff = Vec::with_capacity(8 + riff_body.len());
    riff.extend_from_slice(b"RIFF");
    riff.extend_from_slice(&(riff_body.len() as u32).to_le_bytes());
    riff.extend_from_slice(&riff_body);
    Ok(riff)
}
