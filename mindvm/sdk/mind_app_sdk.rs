//! `mind_app_sdk` (`105000-MVM-0004`): `#![no_std]`, zero-dependency Rust guest SDK for `.mapp` v1 applications
//! targeting `mind.wasm.component` v1.1 (`wasm32v1-none` / `wasm32-unknown-unknown`).
//!
//! Capabilities cross the ABI boundary exclusively as unforgeable 64-bit host-table handles `(generation << 32) | slot`.
//! No ambient constructors exist (`MC-3.1`); authority enters solely through `AppCaps` in `mind_app_entry!(main)`.
#![no_std]

pub const ERR_INVALID: i32 = -1;
pub const ERR_DENIED: i32 = -2;
pub const ERR_NOT_FOUND: i32 = -3;
pub const ERR_READ_ONLY: i32 = -4;
pub const ERR_PATH_TRAVERSAL: i32 = -5;
pub const ERR_TOO_LARGE: i32 = -6;
pub const ERR_STATE: i32 = -7;
pub const ERR_FENCED: i32 = -8;
pub const ERR_IO: i32 = -9;

mod sys {
    #[link(wasm_import_module = "mind:app@1.0")]
    extern "C" {
        pub fn cap_close(handle: i64) -> i32;
    }

    #[link(wasm_import_module = "mind:console@1.0")]
    extern "C" {
        pub fn log(caps: i64, ptr: *const u8, len: i32) -> i32;
        pub fn arg_count(caps: i64) -> i32;
        pub fn arg_read(caps: i64, index: i32, dst_ptr: *mut u8, dst_cap: i32) -> i32;
    }

    #[link(wasm_import_module = "mind:fs@1.0")]
    extern "C" {
        pub fn scope_open(caps: i64, alias_ptr: *const u8, alias_len: i32, writable: i32) -> i64;
        pub fn asset_read(
            caps: i64,
            path_ptr: *const u8,
            path_len: i32,
            dst_ptr: *mut u8,
            dst_cap: i32,
        ) -> i32;
        pub fn read_file(
            scope: i64,
            path_ptr: *const u8,
            path_len: i32,
            dst_ptr: *mut u8,
            dst_cap: i32,
        ) -> i32;
        pub fn write_file(
            scope: i64,
            path_ptr: *const u8,
            path_len: i32,
            src_ptr: *const u8,
            src_len: i32,
        ) -> i32;
        pub fn list_dir(
            scope: i64,
            path_ptr: *const u8,
            path_len: i32,
            dst_ptr: *mut u8,
            dst_cap: i32,
        ) -> i32;
    }

    #[link(wasm_import_module = "mind:store@1.0")]
    extern "C" {
        pub fn open(caps: i64) -> i64;
        pub fn load_state(store: i64, dst_ptr: *mut u8, dst_cap: i32) -> i32;
        pub fn save_state(store: i64, src_ptr: *const u8, src_len: i32) -> i32;
        pub fn epoch(store: i64) -> i64;
    }

    #[link(wasm_import_module = "mind:ui@1.0")]
    extern "C" {
        pub fn open_window(
            caps: i64,
            title_ptr: *const u8,
            title_len: i32,
            width: i32,
            height: i32,
        ) -> i64;
        pub fn clear(win: i64, rgb: i32) -> i32;
        pub fn fill_rect(win: i64, x: i32, y: i32, w: i32, h: i32, rgb: i32) -> i32;
        pub fn draw_text(
            win: i64,
            x: i32,
            y: i32,
            text_ptr: *const u8,
            text_len: i32,
            rgb: i32,
        ) -> i32;
        pub fn present(win: i64) -> i32;
        pub fn poll_event(win: i64) -> i64;
    }

    #[link(wasm_import_module = "mind:clock@1.0")]
    extern "C" {
        pub fn monotonic_ns(caps: i64) -> i64;
        pub fn wall_utc_s(caps: i64) -> i64;
    }
}

/// Root capability bundle passed exclusively by `mindvm` to `mind_main`.
#[derive(Clone, Copy)]
pub struct AppCaps(i64);

pub struct FsReadScope(i64);
pub struct FsWriteScope(i64);
pub struct StoreCap(i64);
pub struct UiWindow(i64);

#[doc(hidden)]
pub const fn __entry_caps_from_host(raw: i64) -> AppCaps {
    AppCaps(raw)
}

impl AppCaps {
    pub fn log(&self, text: &str) -> Result<usize, i32> {
        let rc = unsafe { sys::log(self.0, text.as_ptr(), text.len() as i32) };
        if rc < 0 {
            Err(rc)
        } else {
            Ok(rc as usize)
        }
    }

    pub fn log_str(&self, text: &str) -> Result<usize, i32> {
        self.log(text)
    }

    pub fn arg_count(&self) -> usize {
        let rc = unsafe { sys::arg_count(self.0) };
        rc.max(0) as usize
    }

    pub fn arg_read<'a>(&self, index: usize, buf: &'a mut [u8]) -> Result<&'a [u8], i32> {
        let rc = unsafe { sys::arg_read(self.0, index as i32, buf.as_mut_ptr(), buf.len() as i32) };
        if rc < 0 {
            Err(rc)
        } else {
            Ok(&buf[..rc as usize])
        }
    }

    pub fn read_asset<'a>(&self, path: &str, buf: &'a mut [u8]) -> Result<&'a [u8], i32> {
        let rc = unsafe {
            sys::asset_read(
                self.0,
                path.as_ptr(),
                path.len() as i32,
                buf.as_mut_ptr(),
                buf.len() as i32,
            )
        };
        if rc < 0 {
            Err(rc)
        } else {
            Ok(&buf[..rc as usize])
        }
    }

    pub fn fs_read(&self, alias: &str) -> Result<FsReadScope, i32> {
        let h = unsafe { sys::scope_open(self.0, alias.as_ptr(), alias.len() as i32, 0) };
        if h < 0 {
            Err(h as i32)
        } else {
            Ok(FsReadScope(h))
        }
    }

    pub fn fs_write(&self, alias: &str) -> Result<FsWriteScope, i32> {
        let h = unsafe { sys::scope_open(self.0, alias.as_ptr(), alias.len() as i32, 1) };
        if h < 0 {
            Err(h as i32)
        } else {
            Ok(FsWriteScope(h))
        }
    }

    pub fn open_store(&self) -> Result<StoreCap, i32> {
        let h = unsafe { sys::open(self.0) };
        if h < 0 {
            Err(h as i32)
        } else {
            Ok(StoreCap(h))
        }
    }

    pub fn open_window(&self, title: &str, width: u32, height: u32) -> Result<UiWindow, i32> {
        let h = unsafe {
            sys::open_window(
                self.0,
                title.as_ptr(),
                title.len() as i32,
                width as i32,
                height as i32,
            )
        };
        if h < 0 {
            Err(h as i32)
        } else {
            Ok(UiWindow(h))
        }
    }

    pub fn monotonic_ns(&self) -> Result<u64, i32> {
        let ns = unsafe { sys::monotonic_ns(self.0) };
        if ns < 0 {
            Err(ns as i32)
        } else {
            Ok(ns as u64)
        }
    }

    pub fn wall_utc_s(&self) -> Result<u64, i32> {
        let s = unsafe { sys::wall_utc_s(self.0) };
        if s < 0 {
            Err(s as i32)
        } else {
            Ok(s as u64)
        }
    }
}

impl FsReadScope {
    pub fn read<'a>(&self, path: &str, buf: &'a mut [u8]) -> Result<&'a [u8], i32> {
        let rc = unsafe {
            sys::read_file(
                self.0,
                path.as_ptr(),
                path.len() as i32,
                buf.as_mut_ptr(),
                buf.len() as i32,
            )
        };
        if rc < 0 {
            Err(rc)
        } else {
            Ok(&buf[..rc as usize])
        }
    }

    pub fn list<'a>(&self, path: &str, buf: &'a mut [u8]) -> Result<&'a [u8], i32> {
        let rc = unsafe {
            sys::list_dir(
                self.0,
                path.as_ptr(),
                path.len() as i32,
                buf.as_mut_ptr(),
                buf.len() as i32,
            )
        };
        if rc < 0 {
            Err(rc)
        } else {
            Ok(&buf[..rc as usize])
        }
    }

    /// Attempts a raw `mind:fs@1.0::write_file` call using this read-only handle
    /// (verified by negative/audit checks to return `ERR_READ_ONLY` from the host capability table).
    pub fn try_raw_write(&self, path: &str, data: &[u8]) -> i32 {
        unsafe {
            sys::write_file(
                self.0,
                path.as_ptr(),
                path.len() as i32,
                data.as_ptr(),
                data.len() as i32,
            )
        }
    }

    pub fn close(self) -> i32 {
        let h = self.0;
        core::mem::forget(self);
        unsafe { sys::cap_close(h) }
    }
}

impl Drop for FsReadScope {
    fn drop(&mut self) {
        let _ = unsafe { sys::cap_close(self.0) };
    }
}

impl FsWriteScope {
    pub fn read<'a>(&self, path: &str, buf: &'a mut [u8]) -> Result<&'a [u8], i32> {
        let rc = unsafe {
            sys::read_file(
                self.0,
                path.as_ptr(),
                path.len() as i32,
                buf.as_mut_ptr(),
                buf.len() as i32,
            )
        };
        if rc < 0 {
            Err(rc)
        } else {
            Ok(&buf[..rc as usize])
        }
    }

    pub fn write(&self, path: &str, data: &[u8]) -> Result<usize, i32> {
        let rc = unsafe {
            sys::write_file(
                self.0,
                path.as_ptr(),
                path.len() as i32,
                data.as_ptr(),
                data.len() as i32,
            )
        };
        if rc < 0 {
            Err(rc)
        } else {
            Ok(rc as usize)
        }
    }
}

impl Drop for FsWriteScope {
    fn drop(&mut self) {
        let _ = unsafe { sys::cap_close(self.0) };
    }
}

impl StoreCap {
    pub fn load<'a>(&self, buf: &'a mut [u8]) -> Result<Option<&'a [u8]>, i32> {
        let rc = unsafe { sys::load_state(self.0, buf.as_mut_ptr(), buf.len() as i32) };
        if rc < 0 {
            Err(rc)
        } else if rc == 0 {
            Ok(None)
        } else {
            Ok(Some(&buf[..rc as usize]))
        }
    }

    pub fn save(&self, state_bytes: &[u8]) -> Result<u64, i32> {
        let rc =
            unsafe { sys::save_state(self.0, state_bytes.as_ptr(), state_bytes.len() as i32) };
        if rc < 0 {
            Err(rc)
        } else {
            Ok(rc as u64)
        }
    }

    pub fn epoch(&self) -> u64 {
        unsafe { sys::epoch(self.0).max(0) as u64 }
    }
}

impl Drop for StoreCap {
    fn drop(&mut self) {
        let _ = unsafe { sys::cap_close(self.0) };
    }
}

impl UiWindow {
    pub fn clear(&self, rgb: u32) {
        let _ = unsafe { sys::clear(self.0, rgb as i32) };
    }

    pub fn fill_rect(&self, x: i32, y: i32, w: i32, h: i32, rgb: u32) {
        let _ = unsafe { sys::fill_rect(self.0, x, y, w, h, rgb as i32) };
    }

    pub fn draw_text(&self, x: i32, y: i32, text: &str, rgb: u32) {
        let _ = unsafe {
            sys::draw_text(
                self.0,
                x,
                y,
                text.as_ptr(),
                text.len() as i32,
                rgb as i32,
            )
        };
    }

    pub fn present(&self) -> u32 {
        unsafe { sys::present(self.0).max(0) as u32 }
    }

    pub fn poll_event(&self) -> u64 {
        unsafe { sys::poll_event(self.0) as u64 }
    }
}

impl Drop for UiWindow {
    fn drop(&mut self) {
        let _ = unsafe { sys::cap_close(self.0) };
    }
}

pub trait IntoExitCode {
    fn into_exit_code(self) -> i32;
}

impl IntoExitCode for i32 {
    fn into_exit_code(self) -> i32 {
        self
    }
}

impl IntoExitCode for Result<i32, i32> {
    fn into_exit_code(self) -> i32 {
        match self {
            Ok(code) | Err(code) => code,
        }
    }
}

#[macro_export]
macro_rules! mind_app_entry {
    ($main_fn:path) => {
        #[no_mangle]
        pub extern "C" fn mind_main(raw_caps: i64) -> i32 {
            let caps = $crate::__entry_caps_from_host(raw_caps);
            $crate::IntoExitCode::into_exit_code($main_fn(caps))
        }

        #[cfg(target_arch = "wasm32")]
        #[panic_handler]
        fn _mind_guest_panic(_info: &core::panic::PanicInfo) -> ! {
            core::arch::wasm32::unreachable()
        }
    };
}
