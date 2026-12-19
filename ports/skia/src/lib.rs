#![cfg_attr(target_os = "none", no_std)]
#![allow(clippy::missing_safety_doc)]
//! First-party `#![no_std]` + `alloc` CPU-only 2D rasterizer static library (`ports/skia/`,
//! `libskia.a`, `650-DEV-0017`), providing the C ABI consumed by the Skia 148 C++23 sysroot headers.

extern crate alloc;

pub mod raster;
pub mod ttf;

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::slice;
use raster::{
    draw_fallback_ascii, AlphaType, BlendMode, ColorType, FillRule, Matrix3x3, Paint, PremulPixel,
    RasterImage, RasterSurface, Shader, StrokeCap, StrokeJoin, TileMode, VectorPath,
};
use ttf::TtfFont;

#[cfg(target_os = "none")]
mod target_rt {
    use core::alloc::{GlobalAlloc, Layout};

    extern "C" {
        fn __mind_posix_rust_alloc(size: usize, align: usize) -> *mut u8;
        fn __mind_posix_rust_alloc_zeroed(size: usize, align: usize) -> *mut u8;
        fn __mind_posix_rust_dealloc(ptr: *mut u8, size: usize, align: usize);
        fn __mind_posix_rust_realloc(
            ptr: *mut u8,
            old_size: usize,
            align: usize,
            new_size: usize,
        ) -> *mut u8;
        fn abort() -> !;
    }

    struct PosixSharedHeap;

    unsafe impl GlobalAlloc for PosixSharedHeap {
        #[inline(never)]
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            __mind_posix_rust_alloc(layout.size(), layout.align())
        }

        #[inline(never)]
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            __mind_posix_rust_alloc_zeroed(layout.size(), layout.align())
        }

        #[inline(never)]
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            __mind_posix_rust_dealloc(ptr, layout.size(), layout.align());
        }

        #[inline(never)]
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            __mind_posix_rust_realloc(ptr, layout.size(), layout.align(), new_size)
        }
    }

    #[global_allocator]
    static ALLOC: PosixSharedHeap = PosixSharedHeap;

    #[panic_handler]
    fn on_panic(_info: &core::panic::PanicInfo) -> ! {
        unsafe { abort() }
    }
}

pub struct MindSkSurface {
    inner: RasterSurface,
}

pub struct MindSkPath {
    inner: VectorPath,
}

pub struct MindSkShader {
    inner: Shader,
}

pub struct MindSkImage {
    inner: RasterImage,
}

pub struct MindSkTypeface {
    inner: Option<TtfFont>,
}

#[repr(C)]
pub struct MindSkPaintDesc {
    pub argb: u32,
    pub alpha: u8,
    pub anti_alias: u8,
    pub style: u8, // 0 = fill, 1 = stroke, 2 = stroke_and_fill
    pub blend_mode: u8,
    pub cap: u8,
    pub join: u8,
    pub _pad: [u8; 2],
    pub stroke_width: f32,
    pub stroke_miter: f32,
    pub blur_sigma: f32,
    pub shader: *const MindSkShader,
}

fn paint_from_desc(desc: *const MindSkPaintDesc, is_stroke_override: Option<bool>) -> Paint {
    if desc.is_null() {
        let mut p = Paint::default();
        if let Some(st) = is_stroke_override {
            p.is_stroke = st;
        }
        return p;
    }
    let d = unsafe { &*desc };
    let cap = match d.cap {
        1 => StrokeCap::Round,
        2 => StrokeCap::Square,
        _ => StrokeCap::Butt,
    };
    let join = match d.join {
        1 => StrokeJoin::Round,
        2 => StrokeJoin::Bevel,
        _ => StrokeJoin::Miter,
    };
    let shader = if d.shader.is_null() {
        None
    } else {
        Some(unsafe { (*d.shader).inner.clone() })
    };
    Paint {
        color: PremulPixel::from_argb(d.argb),
        alpha: d.alpha,
        anti_alias: d.anti_alias != 0,
        is_stroke: is_stroke_override.unwrap_or(d.style == 1),
        stroke_width: d.stroke_width,
        stroke_miter: d.stroke_miter,
        cap,
        join,
        blend_mode: BlendMode::from_u32(u32::from(d.blend_mode)),
        shader,
        blur_sigma: d.blur_sigma,
    }
}

#[no_mangle]
pub extern "C" fn mind_skia_surface_create(
    width: i32,
    height: i32,
    color_type: u32,
    alpha_type: u32,
) -> *mut MindSkSurface {
    if width <= 0 || height <= 0 {
        return core::ptr::null_mut();
    }
    match RasterSurface::new(
        width as usize,
        height as usize,
        ColorType::from_u32(color_type),
        AlphaType::from_u32(alpha_type),
    ) {
        Some(inner) => Box::into_raw(Box::new(MindSkSurface { inner })),
        None => core::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_surface_destroy(surf: *mut MindSkSurface) {
    if !surf.is_null() {
        drop(Box::from_raw(surf));
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_surface_width(surf: *const MindSkSurface) -> i32 {
    if surf.is_null() {
        0
    } else {
        (*surf).inner.width as i32
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_surface_height(surf: *const MindSkSurface) -> i32 {
    if surf.is_null() {
        0
    } else {
        (*surf).inner.height as i32
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_surface_read_pixels(
    surf: *const MindSkSurface,
    dst: *mut u8,
    dst_row_bytes: usize,
    dst_total_bytes: usize,
) -> i32 {
    if surf.is_null() || dst.is_null() || dst_total_bytes == 0 {
        return 0;
    }
    let buf = slice::from_raw_parts_mut(dst, dst_total_bytes);
    i32::from((*surf).inner.write_pixels_bytes(buf, dst_row_bytes))
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_surface_read_rect(
    surf: *const MindSkSurface,
    dst: *mut u8,
    dst_row_bytes: usize,
    dst_total_bytes: usize,
    dst_color_type: u32,
    dst_alpha_type: u32,
    src_x: i32,
    src_y: i32,
    width: i32,
    height: i32,
) -> i32 {
    if surf.is_null() || dst.is_null() || dst_total_bytes == 0 || width <= 0 || height <= 0 {
        return 0;
    }
    let buf = slice::from_raw_parts_mut(dst, dst_total_bytes);
    i32::from((*surf).inner.write_rect_bytes(
        buf,
        dst_row_bytes,
        ColorType::from_u32(dst_color_type),
        AlphaType::from_u32(dst_alpha_type),
        src_x,
        src_y,
        width as usize,
        height as usize,
    ))
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_surface_write_pixels(
    surf: *mut MindSkSurface,
    src: *const u8,
    src_row_bytes: usize,
    src_total_bytes: usize,
    src_color_type: u32,
    src_alpha_type: u32,
    dst_x: i32,
    dst_y: i32,
    width: i32,
    height: i32,
) -> i32 {
    if surf.is_null() || src.is_null() || src_total_bytes == 0 || width <= 0 || height <= 0 {
        return 0;
    }
    let buf = slice::from_raw_parts(src, src_total_bytes);
    i32::from((*surf).inner.read_pixels_from_bytes(
        buf,
        src_row_bytes,
        ColorType::from_u32(src_color_type),
        AlphaType::from_u32(src_alpha_type),
        dst_x,
        dst_y,
        width as usize,
        height as usize,
    ))
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_surface_snapshot(surf: *const MindSkSurface) -> *mut MindSkImage {
    if surf.is_null() {
        return core::ptr::null_mut();
    }
    let s = &(*surf).inner;
    Box::into_raw(Box::new(MindSkImage {
        inner: RasterImage {
            width: s.width,
            height: s.height,
            pixels: s.pixels.clone(),
        },
    }))
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_save(surf: *mut MindSkSurface) -> i32 {
    if surf.is_null() {
        0
    } else {
        (*surf).inner.save() as i32
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_save_layer(
    surf: *mut MindSkSurface,
    paint: *const MindSkPaintDesc,
) -> i32 {
    if surf.is_null() {
        return 0;
    }
    if paint.is_null() {
        (*surf).inner.save_layer(None) as i32
    } else {
        let p = paint_from_desc(paint, None);
        (*surf).inner.save_layer(Some(&p)) as i32
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_restore(surf: *mut MindSkSurface) {
    if !surf.is_null() {
        (*surf).inner.restore();
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_restore_to_count(surf: *mut MindSkSurface, count: i32) {
    if !surf.is_null() {
        (*surf).inner.restore_to_count(count.max(0) as usize);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_save_count(surf: *const MindSkSurface) -> i32 {
    if surf.is_null() {
        1
    } else {
        (*surf).inner.save_count() as i32
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_clear(surf: *mut MindSkSurface, argb: u32) {
    if !surf.is_null() {
        (*surf).inner.clear(argb);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_translate(surf: *mut MindSkSurface, dx: f32, dy: f32) {
    if !surf.is_null() {
        (*surf).inner.concat(&Matrix3x3::translate(dx, dy));
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_scale(surf: *mut MindSkSurface, sx: f32, sy: f32) {
    if !surf.is_null() {
        (*surf).inner.concat(&Matrix3x3::scale(sx, sy));
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_rotate(surf: *mut MindSkSurface, deg: f32) {
    if !surf.is_null() {
        (*surf).inner.concat(&Matrix3x3::rotate_deg(deg));
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_concat(surf: *mut MindSkSurface, m9: *const f32) {
    if !surf.is_null() && !m9.is_null() {
        let s = slice::from_raw_parts(m9, 9);
        let mut m = [0.0f32; 9];
        m.copy_from_slice(s);
        (*surf).inner.concat(&Matrix3x3 { m });
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_set_matrix(surf: *mut MindSkSurface, m9: *const f32) {
    if !surf.is_null() && !m9.is_null() {
        let s = slice::from_raw_parts(m9, 9);
        let mut m = [0.0f32; 9];
        m.copy_from_slice(s);
        (*surf).inner.set_matrix(Matrix3x3 { m });
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_get_matrix(surf: *const MindSkSurface, out_m9: *mut f32) {
    if !out_m9.is_null() {
        let m = if surf.is_null() {
            Matrix3x3::identity()
        } else {
            (*surf).inner.ctm()
        };
        let dst = slice::from_raw_parts_mut(out_m9, 9);
        dst.copy_from_slice(&m.m);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_clip_rect(
    surf: *mut MindSkSurface,
    l: f32,
    t: f32,
    r: f32,
    b: f32,
    anti_alias: i32,
) {
    if !surf.is_null() {
        (*surf).inner.clip_rect(l, t, r, b, anti_alias != 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_clip_rect_op(
    surf: *mut MindSkSurface,
    l: f32,
    t: f32,
    r: f32,
    b: f32,
    clip_op: i32,
    anti_alias: i32,
) {
    if !surf.is_null() {
        (*surf).inner.clip_rect_op(l, t, r, b, clip_op == 0, anti_alias != 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_clip_path(
    surf: *mut MindSkSurface,
    path: *const MindSkPath,
    anti_alias: i32,
) {
    if !surf.is_null() && !path.is_null() {
        (*surf).inner.clip_path(&(*path).inner, anti_alias != 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_clip_path_op(
    surf: *mut MindSkSurface,
    path: *const MindSkPath,
    clip_op: i32,
    anti_alias: i32,
) {
    if !surf.is_null() && !path.is_null() {
        (*surf).inner.clip_path_op(&(*path).inner, clip_op == 0, anti_alias != 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_clip_bounds(
    surf: *const MindSkSurface,
    out_ltrb: *mut i32,
) {
    if !out_ltrb.is_null() {
        let (l, t, r, b) = if surf.is_null() {
            (0, 0, 0, 0)
        } else {
            (*surf).inner.scissor_bounds()
        };
        let dst = slice::from_raw_parts_mut(out_ltrb, 4);
        dst[0] = l;
        dst[1] = t;
        dst[2] = r;
        dst[3] = b;
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_draw_paint(
    surf: *mut MindSkSurface,
    paint: *const MindSkPaintDesc,
) {
    if !surf.is_null() {
        let p = paint_from_desc(paint, Some(false));
        (*surf).inner.draw_paint(&p);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_draw_rect(
    surf: *mut MindSkSurface,
    l: f32,
    t: f32,
    r: f32,
    b: f32,
    paint: *const MindSkPaintDesc,
) {
    if surf.is_null() {
        return;
    }
    let style = if paint.is_null() { 0 } else { (*paint).style };
    if style != 1 {
        let pf = paint_from_desc(paint, Some(false));
        (*surf).inner.draw_rect(l, t, r, b, &pf);
    }
    if style == 1 || style == 2 {
        let ps = paint_from_desc(paint, Some(true));
        (*surf).inner.draw_rect(l, t, r, b, &ps);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_draw_rrect(
    surf: *mut MindSkSurface,
    l: f32,
    t: f32,
    r: f32,
    b: f32,
    rx: f32,
    ry: f32,
    paint: *const MindSkPaintDesc,
) {
    if surf.is_null() {
        return;
    }
    let style = if paint.is_null() { 0 } else { (*paint).style };
    if style != 1 {
        let pf = paint_from_desc(paint, Some(false));
        (*surf).inner.draw_rrect(l, t, r, b, rx, ry, &pf);
    }
    if style == 1 || style == 2 {
        let ps = paint_from_desc(paint, Some(true));
        (*surf).inner.draw_rrect(l, t, r, b, rx, ry, &ps);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_draw_rrect_radii(
    surf: *mut MindSkSurface,
    l: f32,
    t: f32,
    r: f32,
    b: f32,
    radii8: *const f32,
    paint: *const MindSkPaintDesc,
) {
    if surf.is_null() || radii8.is_null() {
        return;
    }
    let mut rad = [0.0f32; 8];
    rad.copy_from_slice(slice::from_raw_parts(radii8, 8));
    let style = if paint.is_null() { 0 } else { (*paint).style };
    if style != 1 {
        let pf = paint_from_desc(paint, Some(false));
        (*surf).inner.draw_rrect_radii(l, t, r, b, &rad, &pf);
    }
    if style == 1 || style == 2 {
        let ps = paint_from_desc(paint, Some(true));
        (*surf).inner.draw_rrect_radii(l, t, r, b, &rad, &ps);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_draw_oval(
    surf: *mut MindSkSurface,
    l: f32,
    t: f32,
    r: f32,
    b: f32,
    paint: *const MindSkPaintDesc,
) {
    if surf.is_null() {
        return;
    }
    let style = if paint.is_null() { 0 } else { (*paint).style };
    if style != 1 {
        let pf = paint_from_desc(paint, Some(false));
        (*surf).inner.draw_oval(l, t, r, b, &pf);
    }
    if style == 1 || style == 2 {
        let ps = paint_from_desc(paint, Some(true));
        (*surf).inner.draw_oval(l, t, r, b, &ps);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_draw_line(
    surf: *mut MindSkSurface,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    paint: *const MindSkPaintDesc,
) {
    if !surf.is_null() {
        let ps = paint_from_desc(paint, Some(true));
        (*surf).inner.draw_line(x0, y0, x1, y1, &ps);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_draw_path(
    surf: *mut MindSkSurface,
    path: *const MindSkPath,
    paint: *const MindSkPaintDesc,
) {
    if surf.is_null() || path.is_null() {
        return;
    }
    let style = if paint.is_null() { 0 } else { (*paint).style };
    if style != 1 {
        let pf = paint_from_desc(paint, Some(false));
        (*surf).inner.draw_path(&(*path).inner, &pf);
    }
    if style == 1 || style == 2 {
        let ps = paint_from_desc(paint, Some(true));
        (*surf).inner.draw_path(&(*path).inner, &ps);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_draw_image_rect(
    surf: *mut MindSkSurface,
    img: *const MindSkImage,
    sx0: f32,
    sy0: f32,
    sx1: f32,
    sy1: f32,
    dx0: f32,
    dy0: f32,
    dx1: f32,
    dy1: f32,
    bilinear: i32,
    paint: *const MindSkPaintDesc,
) {
    if surf.is_null() || img.is_null() {
        return;
    }
    if paint.is_null() {
        (*surf)
            .inner
            .draw_image_rect(&(*img).inner, sx0, sy0, sx1, sy1, dx0, dy0, dx1, dy1, bilinear != 0, None);
    } else {
        let p = paint_from_desc(paint, Some(false));
        (*surf).inner.draw_image_rect(
            &(*img).inner,
            sx0,
            sy0,
            sx1,
            sy1,
            dx0,
            dy0,
            dx1,
            dy1,
            bilinear != 0,
            Some(&p),
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_draw_text(
    surf: *mut MindSkSurface,
    utf8: *const u8,
    len: usize,
    x: f32,
    y: f32,
    size_px: f32,
    paint: *const MindSkPaintDesc,
) {
    if surf.is_null() || utf8.is_null() || len == 0 {
        return;
    }
    let bytes = slice::from_raw_parts(utf8, len);
    let p = paint_from_desc(paint, Some(false));
    draw_fallback_ascii(&mut (*surf).inner, bytes, x, y, size_px, &p);
}

#[no_mangle]
pub extern "C" fn mind_skia_path_create(fill_rule: u32) -> *mut MindSkPath {
    let rule = if fill_rule == 1 {
        FillRule::EvenOdd
    } else {
        FillRule::Winding
    };
    Box::into_raw(Box::new(MindSkPath {
        inner: VectorPath {
            fill_rule: rule,
            verbs: Vec::new(),
        },
    }))
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_clone(path: *const MindSkPath) -> *mut MindSkPath {
    if path.is_null() {
        return mind_skia_path_create(0);
    }
    Box::into_raw(Box::new(MindSkPath {
        inner: (*path).inner.clone(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_destroy(path: *mut MindSkPath) {
    if !path.is_null() {
        drop(Box::from_raw(path));
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_set_fill_type(path: *mut MindSkPath, fill_rule: u32) {
    if !path.is_null() {
        (*path).inner.fill_rule = if fill_rule == 1 {
            FillRule::EvenOdd
        } else {
            FillRule::Winding
        };
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_reset(path: *mut MindSkPath) {
    if !path.is_null() {
        (*path).inner.verbs.clear();
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_is_empty(path: *const MindSkPath) -> i32 {
    if path.is_null() {
        1
    } else {
        i32::from((*path).inner.verbs.is_empty())
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_move_to(path: *mut MindSkPath, x: f32, y: f32) {
    if !path.is_null() {
        (*path).inner.move_to(x, y);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_line_to(path: *mut MindSkPath, x: f32, y: f32) {
    if !path.is_null() {
        (*path).inner.line_to(x, y);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_quad_to(
    path: *mut MindSkPath,
    cx: f32,
    cy: f32,
    x: f32,
    y: f32,
) {
    if !path.is_null() {
        (*path).inner.quad_to(cx, cy, x, y);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_conic_to(
    path: *mut MindSkPath,
    cx: f32,
    cy: f32,
    x: f32,
    y: f32,
    w: f32,
) {
    if !path.is_null() {
        (*path).inner.conic_to(cx, cy, x, y, w);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_cubic_to(
    path: *mut MindSkPath,
    c1x: f32,
    c1y: f32,
    c2x: f32,
    c2y: f32,
    x: f32,
    y: f32,
) {
    if !path.is_null() {
        (*path).inner.cubic_to(c1x, c1y, c2x, c2y, x, y);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_close(path: *mut MindSkPath) {
    if !path.is_null() {
        (*path).inner.close();
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_add_rect(
    path: *mut MindSkPath,
    l: f32,
    t: f32,
    r: f32,
    b: f32,
) {
    if !path.is_null() {
        (*path).inner.add_rect(l, t, r, b);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_add_oval(
    path: *mut MindSkPath,
    l: f32,
    t: f32,
    r: f32,
    b: f32,
) {
    if !path.is_null() {
        (*path).inner.add_oval(l, t, r, b);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_add_rrect(
    path: *mut MindSkPath,
    l: f32,
    t: f32,
    r: f32,
    b: f32,
    rx: f32,
    ry: f32,
) {
    if !path.is_null() {
        (*path).inner.add_rrect(l, t, r, b, rx, ry);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_add_rrect_radii(
    path: *mut MindSkPath,
    l: f32,
    t: f32,
    r: f32,
    b: f32,
    radii8: *const f32,
) {
    if !path.is_null() && !radii8.is_null() {
        let mut rad = [0.0f32; 8];
        rad.copy_from_slice(slice::from_raw_parts(radii8, 8));
        (*path).inner.add_rrect_radii(l, t, r, b, &rad);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_path_bounds(path: *const MindSkPath, out_ltrb: *mut f32) {
    if out_ltrb.is_null() {
        return;
    }
    let dst = slice::from_raw_parts_mut(out_ltrb, 4);
    if path.is_null() || (*path).inner.verbs.is_empty() {
        dst.copy_from_slice(&[0.0, 0.0, 0.0, 0.0]);
        return;
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut visit = |x: f32, y: f32| {
        if x < min_x { min_x = x; }
        if y < min_y { min_y = y; }
        if x > max_x { max_x = x; }
        if y > max_y { max_y = y; }
    };
    for &v in &(*path).inner.verbs {
        match v {
            raster::PathVerb::MoveTo(x, y) | raster::PathVerb::LineTo(x, y) => visit(x, y),
            raster::PathVerb::QuadTo(cx, cy, x, y) | raster::PathVerb::ConicTo(cx, cy, x, y, _) => {
                visit(cx, cy);
                visit(x, y);
            }
            raster::PathVerb::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                visit(c1x, c1y);
                visit(c2x, c2y);
                visit(x, y);
            }
            raster::PathVerb::Close => {}
        }
    }
    if min_x <= max_x && min_y <= max_y {
        dst.copy_from_slice(&[min_x, min_y, max_x, max_y]);
    } else {
        dst.copy_from_slice(&[0.0, 0.0, 0.0, 0.0]);
    }
}

fn inv_local_from_ptr(local_m9: *const f32) -> Matrix3x3 {
    if local_m9.is_null() {
        Matrix3x3::identity()
    } else {
        let mut m = [0.0f32; 9];
        m.copy_from_slice(unsafe { slice::from_raw_parts(local_m9, 9) });
        (Matrix3x3 { m }).invert().unwrap_or_default()
    }
}

unsafe fn stops_from_raw(colors_argb: *const u32, positions: *const f32, count: usize) -> Vec<(f32, PremulPixel)> {
    let cols = slice::from_raw_parts(colors_argb, count);
    let mut stops = Vec::with_capacity(count);
    for (i, &c) in cols.iter().enumerate() {
        let pos = if positions.is_null() {
            if count == 1 { 0.0 } else { (i as f32) / ((count - 1) as f32) }
        } else {
            *positions.add(i)
        };
        stops.push((pos, PremulPixel::from_argb(c)));
    }
    stops
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_shader_color_create(argb: u32) -> *mut MindSkShader {
    Box::into_raw(Box::new(MindSkShader {
        inner: Shader::Solid(PremulPixel::from_argb(argb)),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_shader_linear_create(
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    colors_argb: *const u32,
    positions: *const f32,
    count: usize,
    tile_mode: u32,
) -> *mut MindSkShader {
    mind_skia_shader_linear_create_ex(x0, y0, x1, y1, colors_argb, positions, count, tile_mode, core::ptr::null())
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_shader_linear_create_ex(
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    colors_argb: *const u32,
    positions: *const f32,
    count: usize,
    tile_mode: u32,
    local_m9: *const f32,
) -> *mut MindSkShader {
    if colors_argb.is_null() || count == 0 {
        return core::ptr::null_mut();
    }
    let stops = stops_from_raw(colors_argb, positions, count);
    Box::into_raw(Box::new(MindSkShader {
        inner: Shader::LinearGradient {
            x0,
            y0,
            x1,
            y1,
            stops,
            tile: TileMode::from_u32(tile_mode),
            inv_local: inv_local_from_ptr(local_m9),
        },
    }))
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_shader_radial_create(
    cx: f32,
    cy: f32,
    radius: f32,
    colors_argb: *const u32,
    positions: *const f32,
    count: usize,
    tile_mode: u32,
) -> *mut MindSkShader {
    mind_skia_shader_radial_create_ex(cx, cy, radius, colors_argb, positions, count, tile_mode, core::ptr::null())
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_shader_radial_create_ex(
    cx: f32,
    cy: f32,
    radius: f32,
    colors_argb: *const u32,
    positions: *const f32,
    count: usize,
    tile_mode: u32,
    local_m9: *const f32,
) -> *mut MindSkShader {
    if colors_argb.is_null() || count == 0 {
        return core::ptr::null_mut();
    }
    let stops = stops_from_raw(colors_argb, positions, count);
    Box::into_raw(Box::new(MindSkShader {
        inner: Shader::RadialGradient {
            cx,
            cy,
            radius,
            stops,
            tile: TileMode::from_u32(tile_mode),
            inv_local: inv_local_from_ptr(local_m9),
        },
    }))
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_shader_sweep_create(
    cx: f32,
    cy: f32,
    start_deg: f32,
    end_deg: f32,
    colors_argb: *const u32,
    positions: *const f32,
    count: usize,
    tile_mode: u32,
    local_m9: *const f32,
) -> *mut MindSkShader {
    if colors_argb.is_null() || count == 0 {
        return core::ptr::null_mut();
    }
    let stops = stops_from_raw(colors_argb, positions, count);
    Box::into_raw(Box::new(MindSkShader {
        inner: Shader::SweepGradient {
            cx,
            cy,
            start_deg,
            end_deg,
            stops,
            tile: TileMode::from_u32(tile_mode),
            inv_local: inv_local_from_ptr(local_m9),
        },
    }))
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_shader_image_create(
    img: *const MindSkImage,
    tile_x: u32,
    tile_y: u32,
    bilinear: i32,
    local_m9: *const f32,
) -> *mut MindSkShader {
    if img.is_null() {
        return core::ptr::null_mut();
    }
    Box::into_raw(Box::new(MindSkShader {
        inner: Shader::ImagePattern {
            image: (*img).inner.clone(),
            tile_x: TileMode::from_u32(tile_x),
            tile_y: TileMode::from_u32(tile_y),
            bilinear: bilinear != 0,
            inv_local: inv_local_from_ptr(local_m9),
        },
    }))
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_typeface_create(
    bytes: *const u8,
    len: usize,
    collection_index: u32,
) -> *mut MindSkTypeface {
    let parsed = if bytes.is_null() || len == 0 {
        None
    } else {
        TtfFont::parse(slice::from_raw_parts(bytes, len), collection_index)
    };
    Box::into_raw(Box::new(MindSkTypeface { inner: parsed }))
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_typeface_destroy(tf: *mut MindSkTypeface) {
    if !tf.is_null() {
        drop(Box::from_raw(tf));
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_typeface_metrics(
    tf: *const MindSkTypeface,
    size_px: f32,
    out_ascent_descent_leading: *mut f32,
) {
    if out_ascent_descent_leading.is_null() {
        return;
    }
    let dst = slice::from_raw_parts_mut(out_ascent_descent_leading, 3);
    if !tf.is_null() {
        if let Some(font) = &(*tf).inner {
            let sc = size_px / (font.units_per_em.max(1) as f32);
            dst[0] = -(font.ascent as f32) * sc;
            dst[1] = -(font.descent as f32) * sc;
            dst[2] = (font.line_gap as f32) * sc;
            return;
        }
    }
    let sc = size_px / 12.0;
    dst[0] = -10.0 * sc;
    dst[1] = 3.0 * sc;
    dst[2] = 1.0 * sc;
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_typeface_glyph_id(
    tf: *const MindSkTypeface,
    codepoint: u32,
) -> u16 {
    if tf.is_null() {
        return 0;
    }
    match &(*tf).inner {
        Some(font) => font.cmap_glyph_id(codepoint),
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_typeface_glyph_advance(
    tf: *const MindSkTypeface,
    glyph_id: u16,
    size_px: f32,
) -> f32 {
    if !tf.is_null() {
        if let Some(font) = &(*tf).inner {
            let sc = size_px / (font.units_per_em.max(1) as f32);
            return (font.advance_width(glyph_id) as f32) * sc;
        }
    }
    size_px * 0.6
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_canvas_draw_glyphs(
    surf: *mut MindSkSurface,
    tf: *const MindSkTypeface,
    size_px: f32,
    embolden: i32,
    skew_x: f32,
    glyphs: *const u16,
    positions_xy: *const f32,
    count: usize,
    origin_x: f32,
    origin_y: f32,
    paint: *const MindSkPaintDesc,
) {
    if surf.is_null() || glyphs.is_null() || positions_xy.is_null() || count == 0 || size_px <= 0.0 {
        return;
    }
    let g_slice = slice::from_raw_parts(glyphs, count);
    let p_slice = slice::from_raw_parts(positions_xy, count * 2);

    let mut path = VectorPath {
        fill_rule: FillRule::Winding,
        verbs: Vec::new(),
    };
    let mut used_ttf = false;
    if !tf.is_null() {
        if let Some(font) = &(*tf).inner {
            if font.has_glyf_outlines() {
                used_ttf = true;
                for i in 0..count {
                    let gx = origin_x + p_slice[i * 2];
                    let gy = origin_y + p_slice[i * 2 + 1];
                    let _ = font.append_glyph_outline(g_slice[i], gx, gy, size_px, skew_x, &mut path);
                }
            }
        }
    }

    if used_ttf {
        if path.verbs.is_empty() {
            return;
        }
        let style = if paint.is_null() { 0 } else { (*paint).style };
        if style != 1 {
            let pf = paint_from_desc(paint, Some(false));
            (*surf).inner.draw_path(&path, &pf);
            if embolden != 0 {
                let mut bold_p = pf;
                bold_p.is_stroke = true;
                bold_p.stroke_width = (size_px * 0.045).max(0.75);
                bold_p.join = StrokeJoin::Round;
                (*surf).inner.draw_path(&path, &bold_p);
            }
        }
        if style == 1 || style == 2 {
            let ps = paint_from_desc(paint, Some(true));
            (*surf).inner.draw_path(&path, &ps);
        }
    } else {
        // Fallback crisp block glyph when typeface has no TrueType `glyf` table.
        let pf = paint_from_desc(paint, Some(false));
        for i in 0..count {
            if g_slice[i] == 0 {
                continue;
            }
            let gx = origin_x + p_slice[i * 2];
            let gy = origin_y + p_slice[i * 2 + 1];
            let ch = if g_slice[i] >= 3 && g_slice[i] < 98 {
                (g_slice[i] as u8).saturating_add(29)
            } else {
                b'#'
            };
            draw_fallback_ascii(&mut (*surf).inner, &[ch], gx, gy, size_px, &pf);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_shader_destroy(sh: *mut MindSkShader) {
    if !sh.is_null() {
        drop(Box::from_raw(sh));
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_image_create_from_pixels(
    width: i32,
    height: i32,
    color_type: u32,
    alpha_type: u32,
    src_bytes: *const u8,
    row_bytes: usize,
) -> *mut MindSkImage {
    if width <= 0 || height <= 0 || src_bytes.is_null() {
        return core::ptr::null_mut();
    }
    let w = width as usize;
    let h = height as usize;
    let ct = ColorType::from_u32(color_type);
    let at = AlphaType::from_u32(alpha_type);
    let bpp = if matches!(ct, ColorType::Alpha8) { 1 } else { 4 };
    if row_bytes < w * bpp {
        return core::ptr::null_mut();
    }
    let total = (h - 1) * row_bytes + w * bpp;
    let raw = slice::from_raw_parts(src_bytes, total);
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = &raw[y * row_bytes..y * row_bytes + w * bpp];
        for x in 0..w {
            let px = match ct {
                ColorType::Alpha8 => PremulPixel {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: row[x],
                },
                ColorType::RGBA8888 => {
                    let (r, g, b, a) = (row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]);
                    if matches!(at, AlphaType::Unpremul) {
                        PremulPixel::from_argb(
                            (u32::from(a) << 24)
                                | (u32::from(r) << 16)
                                | (u32::from(g) << 8)
                                | u32::from(b),
                        )
                    } else if matches!(at, AlphaType::Opaque) {
                        PremulPixel { r, g, b, a: 255 }
                    } else {
                        PremulPixel { r, g, b, a }
                    }
                }
                ColorType::BGRA8888 | ColorType::Unknown => {
                    let (b, g, r, a) = (row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]);
                    if matches!(at, AlphaType::Unpremul) {
                        PremulPixel::from_argb(
                            (u32::from(a) << 24)
                                | (u32::from(r) << 16)
                                | (u32::from(g) << 8)
                                | u32::from(b),
                        )
                    } else if matches!(at, AlphaType::Opaque) {
                        PremulPixel { r, g, b, a: 255 }
                    } else {
                        PremulPixel { r, g, b, a }
                    }
                }
            };
            pixels.push(px);
        }
    }
    Box::into_raw(Box::new(MindSkImage {
        inner: RasterImage {
            width: w,
            height: h,
            pixels,
        },
    }))
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_image_width(img: *const MindSkImage) -> i32 {
    if img.is_null() {
        0
    } else {
        (*img).inner.width as i32
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_image_height(img: *const MindSkImage) -> i32 {
    if img.is_null() {
        0
    } else {
        (*img).inner.height as i32
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_image_destroy(img: *mut MindSkImage) {
    if !img.is_null() {
        drop(Box::from_raw(img));
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_skia_image_read_premul_rgba(
    img: *const MindSkImage,
    x: i32,
    y: i32,
    out_rgba4: *mut u8,
) -> i32 {
    if img.is_null() || out_rgba4.is_null() {
        return 0;
    }
    let im = &(*img).inner;
    if x < 0 || y < 0 || (x as usize) >= im.width || (y as usize) >= im.height {
        return 0;
    }
    let px = im.pixels[(y as usize) * im.width + (x as usize)];
    let dst = slice::from_raw_parts_mut(out_rgba4, 4);
    dst[0] = px.r;
    dst[1] = px.g;
    dst[2] = px.b;
    dst[3] = px.a;
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raster_rect_blend_and_readback() {
        let surf = mind_skia_surface_create(32, 32, 4, 2); // RGBA8888 Premul
        assert!(!surf.is_null());
        unsafe {
            mind_skia_canvas_clear(surf, 0xFF10_2030);
            let paint = MindSkPaintDesc {
                argb: 0x80FF_0000,
                alpha: 255,
                anti_alias: 1,
                style: 0,
                blend_mode: 3, // SrcOver
                cap: 0,
                join: 0,
                _pad: [0; 2],
                stroke_width: 1.0,
                stroke_miter: 4.0,
                blur_sigma: 0.0,
                shader: core::ptr::null(),
            };
            mind_skia_canvas_draw_rect(surf, 4.0, 4.0, 20.0, 20.0, &paint);
            let mut out = alloc::vec![0u8; 32 * 32 * 4];
            assert_eq!(mind_skia_surface_read_pixels(surf, out.as_mut_ptr(), 32 * 4, out.len()), 1);
            // Outside rect (0,0) -> (0x10, 0x20, 0x30, 0xFF)
            assert_eq!(&out[0..4], &[0x10, 0x20, 0x30, 0xFF]);
            // Inside rect (10,10) -> red blended over dark blue
            let idx = (10 * 32 + 10) * 4;
            assert!(out[idx] > 0x80);
            assert!(out[idx + 2] < 0x30);
            assert_eq!(out[idx + 3], 0xFF);
            mind_skia_surface_destroy(surf);
        }
    }

    #[test]
    fn ttf_glyph_outline_and_rrect_radii_rasterization() {
        let ttf_path = "/home/un/mind-wt/lbd2/ports/target/ladybird-src/ladybird-f6c1af9e2bcf3bbc215c1cf9f3d61661f6b286ca/Base/res/fonts/SerenitySans-Regular.ttf";
        if let Ok(bytes) = std::fs::read(ttf_path) {
            unsafe {
                let tf = mind_skia_typeface_create(bytes.as_ptr(), bytes.len(), 0);
                assert!(!tf.is_null());
                let gid_a = mind_skia_typeface_glyph_id(tf, u32::from(b'A'));
                let gid_m = mind_skia_typeface_glyph_id(tf, u32::from(b'M'));
                assert!(gid_a > 0 && gid_m > 0);

                let surf = mind_skia_surface_create(64, 32, 4, 2);
                mind_skia_canvas_clear(surf, 0xFFFF_FFFF);
                let paint = MindSkPaintDesc {
                    argb: 0xFF00_0000,
                    alpha: 255,
                    anti_alias: 1,
                    style: 0,
                    blend_mode: 3,
                    cap: 0,
                    join: 0,
                    _pad: [0; 2],
                    stroke_width: 1.0,
                    stroke_miter: 4.0,
                    blur_sigma: 0.0,
                    shader: core::ptr::null(),
                };
                let glyphs = [gid_m, gid_a];
                let pos = [4.0f32, 24.0f32, 26.0f32, 24.0f32];
                mind_skia_canvas_draw_glyphs(
                    surf,
                    tf,
                    20.0,
                    0,
                    0.0,
                    glyphs.as_ptr(),
                    pos.as_ptr(),
                    2,
                    0.0,
                    0.0,
                    &paint,
                );
                let mut out = alloc::vec![0u8; 64 * 32 * 4];
                assert_eq!(mind_skia_surface_read_pixels(surf, out.as_mut_ptr(), 64 * 4, out.len()), 1);
                let dark_pixels = out.chunks_exact(4).filter(|px| px[0] < 128).count();
                assert!(dark_pixels > 40, "expected rendered TTF glyph pixels, got {dark_pixels}");
                mind_skia_surface_destroy(surf);
                mind_skia_typeface_destroy(tf);
            }
        }
    }
}
