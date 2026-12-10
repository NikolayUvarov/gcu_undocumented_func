//! The products under MatMul, MatMulInteger and Conv: C += A B in f32, and C = (A - za)(B - zb) in i32, exactly.
//! AVX2 with FMA when the processor and the system enable them (CPUID and XCR0, checked once), else plain loops;
//! the two f32 paths round differently (FMA rounds once), the i32 ones agree to the bit. A product splits into parts
//! for several workers (`split`, `f32_part`, `i8_part`), each part's sums the whole product's to the bit (178-APP-0166).
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicPtr, Ordering};

/// A matrix in a slice, row major: `rows` rows of `cols` elements, `stride` apart.
#[derive(Clone, Copy)]
pub struct Shape { pub rows: usize, pub cols: usize, pub stride: usize }

impl Shape {
    pub fn dense(rows: usize, cols: usize) -> Self { Self { rows, cols, stride: cols } }
    fn fits(&self, len: usize) -> bool { self.cols <= self.stride && (self.rows == 0 || self.cols == 0 || (self.rows - 1) * self.stride + self.cols <= len) }
}

/// How B's elements lie for `i8`: in rows; or in panels of 16 columns (k even, n a multiple of 16), one after another,
/// each holding for every pair of rows p the pairs (b[2p][j], b[2p+1][j]) of its columns j in order. The converter
/// lays MatMulInteger's weights out so (tensor code 7): one load then gives a vpmaddwd its operand, and a panel is read
/// straight through.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layout { Rows, Panels }

/// One worker's part of a product's output: rows `rows.0..rows.1`, columns `cols.0..cols.1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part { pub rows: (usize, usize), pub cols: (usize, usize) }

/// An m x n output split for at most `parts` workers (178-APP-0166): blocks of whole rows whose counts differ by one at
/// most; with fewer rows than workers, each block's columns split too, in runs of `align` columns (16 for B in panels)
/// but the last. Every element lies in exactly one part; an empty output has none.
pub fn split(m: usize, n: usize, parts: usize, align: usize) -> Vec<Part> {
    if m == 0 || n == 0 { return Vec::new(); }
    let (parts, align) = (parts.max(1), align.max(1));
    let (r, units) = (m.min(parts), n.div_ceil(align));
    let c = (parts / r).min(units);
    let mut out = Vec::with_capacity(r * c);
    for i in 0..r {
        for j in 0..c { out.push(Part { rows: (m * i / r, m * (i + 1) / r), cols: ((units * j / c * align).min(n), (units * (j + 1) / c * align).min(n)) }); }
    }
    out
}

/// A product as `f32` or `i8` received it, offered to the program's workers (178-APP-0166).
pub enum Product<'p> {
    F32 { a: &'p [f32], sa: Shape, b: &'p [f32], sb: Shape, c: &'p mut [f32], sc: Shape },
    I8 { a: &'p [u8], sa: Shape, za: u8, b: &'p [i8], sb: Shape, layout: Layout, zb: i8, c: &'p mut [i32] },
}

/// What runs a product on the program's workers: true once c holds the result, false to leave it to this CPU.
pub type Workers = fn(&mut Product<'_>) -> bool;

static WORKERS: AtomicPtr<()> = AtomicPtr::new(core::ptr::null_mut());

/// Sets, or with None clears, what `f32` and `i8` offer each product to first (`mind::nn_pool` sets it).
pub fn set_workers(workers: Option<Workers>) { WORKERS.store(workers.map_or(core::ptr::null_mut(), |w| w as *mut ()), Ordering::Release) }

fn workers() -> Option<Workers> {
    let at = WORKERS.load(Ordering::Acquire);
    // SAFETY: a non-null value was stored from a `Workers` by set_workers.
    (!at.is_null()).then(|| unsafe { core::mem::transmute::<*mut (), Workers>(at) })
}

/// Whether the products use SIMD; `Some(false)` turns it off, `Some(true)` back on where the processor has it.
pub fn simd(set: Option<bool>) -> bool {
    #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
    {
        use core::sync::atomic::Ordering;
        if let Some(on) = set { x86::STATE.store(if on { 0 } else { 1 }, Ordering::Relaxed); }
        x86::avx2()
    }
    #[cfg(not(all(target_arch = "x86_64", target_feature = "sse2")))]
    { let _ = set; false }
}

/// c += a b: `a` is m x k, `b` k x n, `c` m x n; offered to the program's workers first.
pub fn f32(a: &[f32], sa: Shape, b: &[f32], sb: Shape, c: &mut [f32], sc: Shape) {
    assert!(f32_fits(a, sa, b, sb, c, sc));
    if let Some(workers) = workers() {
        if workers(&mut Product::F32 { a, sa, b, sb, c: &mut *c, sc }) { return; }
    }
    f32_here(a, sa, b, sb, c, sc)
}

// Whether the shapes agree and fit the slices.
fn f32_fits(a: &[f32], sa: Shape, b: &[f32], sb: Shape, c: &[f32], sc: Shape) -> bool {
    sb.rows == sa.cols && sc.rows == sa.rows && sc.cols == sb.cols && sa.fits(a.len()) && sb.fits(b.len()) && sc.fits(c.len())
}

// c += a b on this CPU.
fn f32_here(a: &[f32], sa: Shape, b: &[f32], sb: Shape, c: &mut [f32], sc: Shape) {
    let (m, k, n) = (sa.rows, sa.cols, sb.cols);
    assert!(f32_fits(a, sa, b, sb, c, sc));
    #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
    if x86::avx2() {
        // SAFETY: the shapes fit the slices (asserted), and the processor has AVX2 and FMA.
        unsafe { x86::f32(m, k, n, a.as_ptr(), sa.stride, b.as_ptr(), sb.stride, c.as_mut_ptr(), sc.stride) };
        return;
    }
    for i in 0..m {
        let row = &mut c[i * sc.stride..i * sc.stride + n];
        for kk in 0..k {
            let s = a[i * sa.stride + kk];
            let col = &b[kk * sb.stride..kk * sb.stride + n];
            for (o, &w) in row.iter_mut().zip(col) { *o += s * w; }
        }
    }
}

/// c += a b over one part of c only, as a worker runs it: the same sums as the whole product's, element by element.
pub fn f32_part(a: &[f32], sa: Shape, b: &[f32], sb: Shape, c: &mut [f32], sc: Shape, part: Part) {
    let ((r0, r1), (c0, c1)) = (part.rows, part.cols);
    assert!(r0 <= r1 && r1 <= sa.rows && c0 <= c1 && c1 <= sb.cols && sc.rows == sa.rows && sc.cols == sb.cols);
    if r0 == r1 || c0 == c1 || sa.cols == 0 { return; }
    let rows = r1 - r0;
    f32_here(&a[r0 * sa.stride..], Shape { rows, ..sa }, &b[c0..], Shape { cols: c1 - c0, ..sb }, &mut c[r0 * sc.stride + c0..], Shape { rows, cols: c1 - c0, stride: sc.stride });
}

/// c = (a - za)(b - zb): `a` is m x k, `b` k x n laid out as `layout` says, `c` m x n (dense); offered to the program's
/// workers first.
pub fn i8(a: &[u8], sa: Shape, za: u8, b: &[i8], sb: Shape, layout: Layout, zb: i8, c: &mut [i32]) {
    assert!(c.len() == sa.rows * sb.cols && i8_fits(a, sa, b, sb, layout));
    if let Some(workers) = workers() {
        if workers(&mut Product::I8 { a, sa, za, b, sb, layout, zb, c: &mut *c }) { return; }
    }
    i8_into(a, sa, za, b, sb, layout, zb, c, sb.cols);
}

/// The same over one part of c only (c m x n, dense), as a worker runs it; in panels the part's columns are whole panels.
pub fn i8_part(a: &[u8], sa: Shape, za: u8, b: &[i8], sb: Shape, layout: Layout, zb: i8, c: &mut [i32], part: Part) {
    let ((r0, r1), (c0, c1), (k, n)) = (part.rows, part.cols, (sa.cols, sb.cols));
    assert!(r0 <= r1 && r1 <= sa.rows && c0 <= c1 && c1 <= n && c.len() == sa.rows * n);
    if r0 == r1 || c0 == c1 { return; }
    let (a, sa, c) = (&a[r0 * sa.stride..], Shape { rows: r1 - r0, ..sa }, &mut c[r0 * n + c0..]);
    match layout {
        Layout::Rows if k == 0 => i8_into(a, sa, za, b, Shape { cols: c1 - c0, ..sb }, layout, zb, c, n),
        Layout::Rows => i8_into(a, sa, za, &b[c0..], Shape { cols: c1 - c0, ..sb }, layout, zb, c, n),
        Layout::Panels => {
            assert!(c0 % 16 == 0 && (c1 - c0) % 16 == 0);
            i8_into(a, sa, za, &b[c0 * k..], Shape::dense(k, c1 - c0), layout, zb, c, n)
        }
    }
}

// Whether A and B agree and fit their slices, B in its layout.
fn i8_fits(a: &[u8], sa: Shape, b: &[i8], sb: Shape, layout: Layout) -> bool {
    let (k, n) = (sa.cols, sb.cols);
    sb.rows == k && sa.fits(a.len()) && sb.fits(b.len()) && (layout == Layout::Rows || (k % 2 == 0 && n % 16 == 0 && b.len() >= k * n))
}

// c = (a - za)(b - zb) with c's rows `ldc` apart.
fn i8_into(a: &[u8], sa: Shape, za: u8, b: &[i8], sb: Shape, layout: Layout, zb: i8, c: &mut [i32], ldc: usize) {
    let (m, k, n) = (sa.rows, sa.cols, sb.cols);
    assert!(i8_fits(a, sa, b, sb, layout) && n <= ldc && (m == 0 || (m - 1) * ldc + n <= c.len()));
    let panels = layout == Layout::Panels;
    // A less its zero point, in i16 pairs along k (k made even with a zero).
    let k2 = k + (k & 1);
    let mut a16 = vec![0i16; m * k2];
    for i in 0..m {
        for (o, &x) in a16[i * k2..i * k2 + k].iter_mut().zip(&a[i * sa.stride..i * sa.stride + k]) { *o = x as i16 - za as i16; }
    }
    #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
    if x86::avx2() {
        // SAFETY: a16 is m x k2, b fits k x n in its layout, c m rows of n, ldc apart (asserted); the processor has AVX2.
        unsafe {
            if panels { x86::i8_panels(m, k, n, a16.as_ptr(), b.as_ptr(), zb, c.as_mut_ptr(), ldc) } else { x86::i8(m, k, n, a16.as_ptr(), k2, b.as_ptr(), sb.stride, zb, c.as_mut_ptr(), ldc) }
        };
        return;
    }
    if panels {
        for i in 0..m {
            let row = &a16[i * k..(i + 1) * k];
            for (panel, out) in b.chunks_exact(16 * k).zip(c[i * ldc..i * ldc + n].chunks_exact_mut(16)) {
                let mut acc = [0i32; 16];
                for (pair, w) in row.chunks_exact(2).zip(panel.chunks_exact(32)) {
                    for (o, w) in acc.iter_mut().zip(w.chunks_exact(2)) { *o += pair[0] as i32 * (w[0] as i32 - zb as i32) + pair[1] as i32 * (w[1] as i32 - zb as i32); }
                }
                out.copy_from_slice(&acc);
            }
        }
        return;
    }
    let mut acc: Vec<i32> = vec![0; n];
    for i in 0..m {
        acc.fill(0);
        for kk in 0..k {
            let s = a16[i * k2 + kk] as i32;
            if s == 0 { continue; }
            let col = &b[kk * sb.stride..kk * sb.stride + n];
            for (o, &w) in acc.iter_mut().zip(col) { *o += s * (w as i32 - zb as i32); }
        }
        c[i * ldc..i * ldc + n].copy_from_slice(&acc);
    }
}

#[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
mod x86 {
    use core::arch::x86_64::*;
    use core::sync::atomic::{AtomicU8, Ordering};

    /// 0: not checked yet, 1: no AVX2, 2: AVX2 and FMA.
    pub(super) static STATE: AtomicU8 = AtomicU8::new(0);

    pub(super) fn avx2() -> bool {
        match STATE.load(Ordering::Relaxed) {
            1 => false,
            2 => true,
            _ => { let yes = detect(); STATE.store(if yes { 2 } else { 1 }, Ordering::Relaxed); yes }
        }
    }

    // AVX, FMA and AVX2 in CPUID, and the system saving the AVX registers (OSXSAVE, XCR0's SSE and AVX bits).
    #[allow(unused_unsafe)]
    fn detect() -> bool {
        // SAFETY: CPUID is on every x86_64 processor; XGETBV runs only when CPUID says the system enabled XSAVE.
        unsafe {
            let one = __cpuid(1);
            let (fma, osxsave, avx) = ((one.ecx >> 12) & 1 == 1, (one.ecx >> 27) & 1 == 1, (one.ecx >> 28) & 1 == 1);
            if !(fma && osxsave && avx) || __get_cpuid_max(0).0 < 7 { return false; }
            (__cpuid_count(7, 0).ebx >> 5) & 1 == 1 && xcr0() & 6 == 6
        }
    }

    #[target_feature(enable = "xsave")]
    unsafe fn xcr0() -> u64 { _xgetbv(0) }

    // Depth of a block of k: its rows of a 16-column block of B (16 KiB) stay in the first-level cache for every row.
    const KC: usize = 256;

    #[target_feature(enable = "avx2,fma")]
    pub(super) unsafe fn f32(m: usize, k: usize, n: usize, a: *const f32, lda: usize, b: *const f32, ldb: usize, c: *mut f32, ldc: usize) {
        // The block of B, copied into one contiguous run so that it is read straight through.
        let mut panel: alloc::vec::Vec<f32> = alloc::vec![0.0; KC * 16];
        let mut j = 0;
        while j + 16 <= n {
            let mut p = 0;
            while p < k {
                let kc = (k - p).min(KC);
                for r in 0..kc { core::ptr::copy_nonoverlapping(b.add((p + r) * ldb + j), panel.as_mut_ptr().add(r * 16), 16); }
                let (ap, bp) = (a.add(p), panel.as_ptr());
                let mut i = 0;
                while i + 6 <= m { f32_wide::<6>(i, 0, kc, ap, lda, bp, 16, c.add(j), ldc); i += 6; }
                if i + 4 <= m { f32_wide::<4>(i, 0, kc, ap, lda, bp, 16, c.add(j), ldc); i += 4; }
                if i + 2 <= m { f32_wide::<2>(i, 0, kc, ap, lda, bp, 16, c.add(j), ldc); i += 2; }
                if i < m { f32_wide::<1>(i, 0, kc, ap, lda, bp, 16, c.add(j), ldc); }
                p += kc;
            }
            j += 16;
        }
        // The last columns (fewer than 16), 8 at a time, B's copied 8 to a row: no load reads past a row's end (QEMU's
        // emulation faults on masked loads at a page's edge, though the processor does not); the extra lanes are dropped.
        if j < n {
            let mut narrow: alloc::vec::Vec<f32> = alloc::vec![0.0; k * 8];
            while j < n {
                let w = (n - j).min(8);
                for r in 0..k { core::ptr::copy_nonoverlapping(b.add(r * ldb + j), narrow.as_mut_ptr().add(r * 8), w); }
                let mut i = 0;
                while i + 6 <= m { f32_narrow::<6>(i, j, w, k, a, lda, narrow.as_ptr(), c, ldc); i += 6; }
                while i < m { f32_narrow::<1>(i, j, w, k, a, lda, narrow.as_ptr(), c, ldc); i += 1; }
                j += w;
            }
        }
    }

    // Rows i..i+R, columns j..j+16.
    #[target_feature(enable = "avx2,fma")]
    #[inline]
    unsafe fn f32_wide<const R: usize>(i: usize, j: usize, k: usize, a: *const f32, lda: usize, b: *const f32, ldb: usize, c: *mut f32, ldc: usize) {
        let mut acc = [[_mm256_setzero_ps(); 2]; R];
        for (r, acc) in acc.iter_mut().enumerate() {
            let p = c.add((i + r) * ldc + j);
            *acc = [_mm256_loadu_ps(p), _mm256_loadu_ps(p.add(8))];
        }
        for kk in 0..k {
            let row = b.add(kk * ldb + j);
            let (b0, b1) = (_mm256_loadu_ps(row), _mm256_loadu_ps(row.add(8)));
            for (r, acc) in acc.iter_mut().enumerate() {
                let x = _mm256_broadcast_ss(&*a.add((i + r) * lda + kk));
                acc[0] = _mm256_fmadd_ps(x, b0, acc[0]);
                acc[1] = _mm256_fmadd_ps(x, b1, acc[1]);
            }
        }
        for (r, acc) in acc.iter().enumerate() {
            let p = c.add((i + r) * ldc + j);
            _mm256_storeu_ps(p, acc[0]);
            _mm256_storeu_ps(p.add(8), acc[1]);
        }
    }

    // Rows i..i+R, `w` (at most 8) columns from j; `panel` holds them for every k, 8 to a row.
    #[target_feature(enable = "avx2,fma")]
    #[inline]
    unsafe fn f32_narrow<const R: usize>(i: usize, j: usize, w: usize, k: usize, a: *const f32, lda: usize, panel: *const f32, c: *mut f32, ldc: usize) {
        let mut acc = [_mm256_setzero_ps(); R];
        let mut row = [0.0f32; 8];
        for (r, acc) in acc.iter_mut().enumerate() {
            core::ptr::copy_nonoverlapping(c.add((i + r) * ldc + j), row.as_mut_ptr(), w);
            *acc = _mm256_loadu_ps(row.as_ptr());
        }
        for kk in 0..k {
            let b0 = _mm256_loadu_ps(panel.add(kk * 8));
            for (r, acc) in acc.iter_mut().enumerate() { *acc = _mm256_fmadd_ps(_mm256_broadcast_ss(&*a.add((i + r) * lda + kk)), b0, *acc); }
        }
        for (r, acc) in acc.iter().enumerate() {
            _mm256_storeu_ps(row.as_mut_ptr(), *acc);
            core::ptr::copy_nonoverlapping(row.as_ptr(), c.add((i + r) * ldc + j), w);
        }
    }

    // a: m x k2 in i16 (k2 even), b: k x n in i8 rows ldb apart, c: m x n, rows ldc apart.
    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn i8(m: usize, k: usize, n: usize, a: *const i16, k2: usize, b: *const i8, ldb: usize, zb: i8, c: *mut i32, ldc: usize) {
        let mut j = 0;
        while j + 16 <= n {
            let mut i = 0;
            while i + 6 <= m { i8_wide::<6>(i, j, k, a, k2, b, ldb, zb, c, ldc); i += 6; }
            while i < m { i8_wide::<1>(i, j, k, a, k2, b, ldb, zb, c, ldc); i += 1; }
            j += 16;
        }
        for i in 0..m {
            for jj in j..n {
                let mut s = 0i32;
                for kk in 0..k { s += *a.add(i * k2 + kk) as i32 * (*b.add(kk * ldb + jj) as i32 - zb as i32); }
                *c.add(i * ldc + jj) = s;
            }
        }
    }

    // a: m x k in i16 (k even), b: k x n in panels (Layout::Panels), c: m x n, rows ldc apart.
    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn i8_panels(m: usize, k: usize, n: usize, a: *const i16, b: *const i8, zb: i8, c: *mut i32, ldc: usize) {
        for p in 0..n / 16 {
            let panel = b.add(p * 16 * k);
            let mut i = 0;
            while i + 6 <= m { i8_panel::<6>(i, p * 16, k, a, panel, zb, c, ldc); i += 6; }
            while i < m { i8_panel::<1>(i, p * 16, k, a, panel, zb, c, ldc); i += 1; }
        }
    }

    // Rows i..i+R, columns j..j+16 from their panel: per pair of rows 32 bytes, widened to two vpmaddwd operands.
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn i8_panel<const R: usize>(i: usize, j: usize, k: usize, a: *const i16, panel: *const i8, zb: i8, c: *mut i32, ldc: usize) {
        let z = _mm256_set1_epi16(zb as i16);
        let mut acc = [[_mm256_setzero_si256(); 2]; R];
        let mut p = 0;
        while p < k {
            let at = panel.add(p * 16) as *const __m128i;
            let lo = _mm256_sub_epi16(_mm256_cvtepi8_epi16(_mm_loadu_si128(at)), z);
            let hi = _mm256_sub_epi16(_mm256_cvtepi8_epi16(_mm_loadu_si128(at.add(1))), z);
            for (r, acc) in acc.iter_mut().enumerate() {
                let pair = _mm256_set1_epi32((a.add((i + r) * k + p) as *const i32).read_unaligned());
                acc[0] = _mm256_add_epi32(acc[0], _mm256_madd_epi16(pair, lo));
                acc[1] = _mm256_add_epi32(acc[1], _mm256_madd_epi16(pair, hi));
            }
            p += 2;
        }
        for (r, acc) in acc.iter().enumerate() {
            let out = c.add((i + r) * ldc + j) as *mut __m256i;
            _mm256_storeu_si256(out, acc[0]);
            _mm256_storeu_si256(out.add(1), acc[1]);
        }
    }

    // Rows i..i+R, columns j..j+16: B's rows 2p and 2p+1 widened to i16 and interleaved, so that one vpmaddwd per
    // eight columns adds a row of A's pair (a[2p], a[2p+1]) times them; every product and pair sum fits i32 exactly.
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn i8_wide<const R: usize>(i: usize, j: usize, k: usize, a: *const i16, k2: usize, b: *const i8, ldb: usize, zb: i8, c: *mut i32, ldc: usize) {
        let z = _mm256_set1_epi16(zb as i16);
        let mut acc = [[_mm256_setzero_si256(); 2]; R];
        let mut p = 0;
        while p < k {
            let r0 = b.add(p * ldb + j);
            let r1 = if p + 1 < k { b.add((p + 1) * ldb + j) } else { r0 }; // A's pad is 0 there
            let x0 = _mm256_sub_epi16(_mm256_cvtepi8_epi16(_mm_loadu_si128(r0 as *const __m128i)), z);
            let x1 = _mm256_sub_epi16(_mm256_cvtepi8_epi16(_mm_loadu_si128(r1 as *const __m128i)), z);
            // Per 128-bit lane: lo holds columns 0-3 and 8-11, hi 4-7 and 12-15.
            let (lo, hi) = (_mm256_unpacklo_epi16(x0, x1), _mm256_unpackhi_epi16(x0, x1));
            for (r, acc) in acc.iter_mut().enumerate() {
                let pair = _mm256_set1_epi32((a.add((i + r) * k2 + p) as *const i32).read_unaligned());
                acc[0] = _mm256_add_epi32(acc[0], _mm256_madd_epi16(pair, lo));
                acc[1] = _mm256_add_epi32(acc[1], _mm256_madd_epi16(pair, hi));
            }
            p += 2;
        }
        for (r, acc) in acc.iter().enumerate() {
            let out = c.add((i + r) * ldc + j) as *mut __m256i;
            _mm256_storeu_si256(out, _mm256_permute2x128_si256(acc[0], acc[1], 0x20));
            _mm256_storeu_si256(out.add(1), _mm256_permute2x128_si256(acc[0], acc[1], 0x31));
        }
    }
}
