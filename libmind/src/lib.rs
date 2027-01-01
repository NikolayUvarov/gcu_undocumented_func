#![no_std]
//! libmind is the MIND CORE program SDK: system calls, IPC, memory, devices, graphics and service clients.
#[cfg(feature = "alloc")]
extern crate alloc;

#[path = "../../common/abi.rs"]
pub mod abi;
#[path = "../../common/fadt.rs"]
pub mod fadt;
#[path = "../../common/font.rs"]
pub mod font;
#[path = "../../common/font16.rs"]
pub mod font16;
#[path = "../../common/glyph_scale.rs"]
pub mod glyph_scale;
#[path = "../../common/nodes.rs"]
pub mod nodes; // the platform's nodes as PLATFORM_NODES hands them out (100000-KRN-0171)

pub mod apart; // a file read by a worker that has nothing but its bytes (259-APP-0335)
pub mod arrow; // the pointer on a program's own screen
pub mod assertion;
pub mod audio;
pub mod battery;
pub mod acpi_i2c; // an I2C device and its controller in the ACPI tables, for i2c_hid (100006-KRN-0417)
pub mod block;
pub mod block_protocol;
pub mod blockstore;
pub mod car;
pub mod checkpoint;
pub mod clipboard; // the system clipboard's client (000-APP-0032); paste needs alloc
pub mod cid;
pub mod control;
pub mod dag;
pub mod index;
pub mod journal;
pub mod archive; // a recorder's archive: segments as objects, kept in generations under bounded names (307-STO-0062)
pub mod peer; // a peer's names pulled from a copy, kept apart, conflicts reported (315-STO-0061)
pub mod tree;
pub mod vector;
pub mod worktree;
pub mod debug;
pub mod deadline;
pub mod dev;
pub mod display;
pub mod effector;
pub mod fs;
pub mod firmware;
pub mod gfx;
pub mod gpio;
#[cfg(feature = "alloc")]
pub mod held_wait; // a driver's `wait` held by a thread that wakes the service's loop (205-NET-0146)
pub mod heap;
pub mod hostname;
pub mod hid;
pub mod trackpad_conf; // the trackpad's settings' file read by usb_hid and bt_hci (700-BLT-0014)
pub mod flow;
pub mod http;
pub mod http_serve;
pub mod multipart;
pub mod idl;
pub mod input;
pub mod io;
pub mod ipc;
pub mod keyboard;
pub mod keys;
pub mod line;
pub mod log;
pub mod mask;
pub mod mem;
pub mod memconf;
pub mod displays;
pub mod network;
pub mod parse;
pub mod partition; // MBR and GPT, and the block store's own partition (307-KRN-0177)
pub mod release;
pub mod json;
pub mod models;
pub mod model_object; // a model as one object of the block store (251-STO-0014, 0015)
pub mod tpm;
pub mod netring;
pub mod output;
pub mod platform;
pub mod platform_power;
pub mod proxy;
pub mod process;
pub mod request_note;
mod arch;
pub mod random;
pub mod rtc;
#[path = "sha256_instructions.rs"]
pub mod sha256; // the portable sha256.rs and the processor's instructions (310-STO-0058, 0059)
pub mod stat;
pub mod sys;
pub mod thread;
pub mod thread_local;
pub mod time;
pub mod tls; // the TLS service's client, connects waited for on the program's side (801-NET-0110)
pub mod wallclock;
pub mod tts;
pub mod tui;
pub mod usb;
pub mod video;
pub mod util;
pub mod window;
pub mod windowed;
#[cfg(feature = "alloc")]
pub mod avi;
#[cfg(feature = "alloc")]
pub mod movie; // Motion JPEG videos in AVI files read for the gallery (267-APP-0283)
#[cfg(feature = "alloc")]
pub mod bmp; // BMP pictures read by rows, for wm's backgrounds and gallery (267-APP-0281)
#[cfg(feature = "alloc")]
pub mod gif; // the first picture of a GIF file read by rows (000-APP-0387)
#[cfg(feature = "alloc")]
pub mod llm; // language-model provider interface and streaming SSE wire adapters (260-AGT-0001)
#[cfg(feature = "alloc")]
pub mod jpeg;
#[cfg(feature = "alloc")]
pub mod jpegdec;
#[cfg(feature = "alloc")]
pub mod inflate;
#[cfg(feature = "alloc")]
pub mod http_coding;
pub mod sntp;
#[cfg(feature = "alloc")]
pub mod nts;
#[cfg(feature = "alloc")]
pub mod sse;
#[cfg(feature = "alloc")]
pub mod zip;
#[cfg(feature = "alloc")]
pub mod deflate; // DEFLATE and a ZIP archive written, for the documents `calc` saves (259-APP-0290)
#[cfg(feature = "alloc")]
pub mod chooser; // the dialog that chooses a file, for `edit`, fm's editor and `calc` (259-APP-0291)
#[cfg(feature = "alloc")]
pub mod form; // a dialog of lines to type in, boxes and choices, for `calc` and `write` (258-APP-0339)
#[cfg(feature = "alloc")]
pub mod staged; // a file written whole or not at all, for `edit` and `calc` (259-APP-0291)
#[cfg(feature = "alloc")]
pub mod unsaved; // what is typed and not saved, kept for a crash: `edit`, `fm` and `write` (257-APP-0311, 258-APP-0340)
#[cfg(feature = "alloc")]
pub mod own; // a program's own directory as `unsaved` uses it
#[cfg(feature = "alloc")]
pub mod charset; // the encodings of a text, guessed and decoded, for `read` and the tables `calc` reads (266-APP-0274)
#[cfg(feature = "alloc")]
pub mod png;
pub mod uac;
#[cfg(feature = "alloc")]
pub mod uvc;
#[cfg(feature = "alloc")]
pub mod script;
#[cfg(feature = "alloc")]
pub mod pattern;
#[cfg(feature = "alloc")]
pub mod opentype; // TrueType and OpenType files: glyphs, measures and outlines, for the page view of `read` (256-APP-0324)
#[cfg(feature = "alloc")]
pub mod cff; // outlines of cubic curves, as OpenType's `CFF ` has them (256-APP-0324)
#[cfg(feature = "alloc")]
pub mod shape; // characters to glyphs in their places: ligatures, kerning, accents (256-APP-0324)
#[cfg(feature = "alloc")]
pub mod raster; // outlines filled with smooth edges (256-APP-0324)
#[cfg(feature = "alloc")]
pub mod regex; // expressions with groups, in time by the text's length (257-APP-0286)
#[cfg(feature = "alloc")]
pub mod path;
#[cfg(feature = "alloc")]
pub mod voice;
#[cfg(feature = "alloc")]
pub mod nn;
#[cfg(feature = "alloc")]
pub mod nn_pool;
#[cfg(feature = "alloc")]
pub mod model_file;
#[cfg(feature = "alloc")]
pub mod vt; // a VT100 and xterm terminal emulator for telnet and ssh (265-APP-0167)
#[cfg(feature = "alloc")]
pub mod flac; // FLAC decoded from memory for the audio player (268-APP-0253)
#[cfg(feature = "alloc")]
pub mod flacenc; // sound into FLAC for the recorder (269-APP-0272)
pub mod md5;
#[cfg(feature = "alloc")]
pub mod resample; // music to 48 kHz for the audio player (268-APP-0254)
#[cfg(feature = "alloc")]
pub mod stretch; // sound faster or slower at its own pitch (269-APP-0271)
#[cfg(feature = "alloc")]
pub mod mp3; // MPEG audio Layer III decoded from memory for the audio player (268-APP-0256)
#[cfg(feature = "alloc")]
pub mod ogg; // Ogg pages and packets read from memory for the audio player (268-APP-0257)
#[cfg(feature = "alloc")]
pub mod vorbis; // Vorbis I decoded from an Ogg stream in memory for the audio player (268-APP-0257)
#[cfg(feature = "alloc")]
pub mod opus; // Opus decoded in integers, and Ogg Opus read from memory, for the audio player (268-APP-0258)
#[cfg(feature = "alloc")]
pub mod mp4; // The sound track and tags of an MP4 file read from memory for the audio player (268-APP-0267)
#[cfg(feature = "alloc")]
pub mod alac; // Apple Lossless decoded from an MP4 file in memory for the audio player (268-APP-0267)
#[cfg(feature = "alloc")]
pub mod xml; // a bounded reader of XML for the books `read` shows (266-APP-0275)
#[cfg(feature = "alloc")]
pub mod css; // what style sheets say, for the books of `read` and the web pages `write` opens (258-APP-0353)
#[cfg(feature = "alloc")]
pub mod package; // ZIP archives of XML documents, for the files of `write` (258-APP-0341)
#[cfg(feature = "alloc")]
pub mod numbers; // the numbers of a document's lists, for `read` and `write` (266-APP-0279, 258-APP-0342)
#[cfg(feature = "alloc")]
pub mod letters; // the fonts the system brings, for the pages of `read` and `write` (258-APP-0343)
#[cfg(feature = "alloc")]
pub mod faces; // glyphs of a page's letters in their places and as dots, for `read` and `write` (266-APP-0325)
#[cfg(feature = "alloc")]
pub mod hyphen; // where a Russian or English word may be broken, for `read` and `write` (266-APP-0274)
#[cfg(feature = "alloc")]
pub mod breaking; // where a paragraph's lines end, for `read` and `write` (266-APP-0325)
#[cfg(feature = "alloc")]
pub mod waiting; // the dialog over a program that waits for its worker (259-APP-0335)
#[cfg(feature = "alloc")]
pub mod waited; // a worker's answer waited for with that dialog, in `calc` and `write` (258-APP-0341)
#[cfg(feature = "alloc")]
pub mod exif; // how a camera held a JPEG's picture, when and which, for `gallery` and `write` (267-APP-0281)
#[cfg(feature = "alloc")]
pub mod picture; // a JPEG, PNG, GIF or BMP shrunk and drawn in cells, for play's covers and read's books (268-APP-0264, 266-APP-0276)
#[cfg(feature = "alloc")]
pub mod spell; // Russian and English words, and what may have been meant by one that is not known (257-APP-0321)
#[cfg(feature = "alloc")]
pub mod misspelt; // the dialog over such a word, in `edit` and `write` (258-APP-0345)
#[cfg(feature = "alloc")]
pub mod html; // safe HTML-to-text reducer and link extractor for mail and www (261-COM-0004)
#[cfg(feature = "alloc")]
pub mod mime; // RFC 5322, MIME, RFC 2047/2231 and format=flowed (261-COM-0004)
#[cfg(feature = "alloc")]
pub mod mail; // IMAP4rev2 and RFC 6409 submission framing and SASL (261-COM-0004)
#[cfg(feature = "alloc")]
pub mod telegram; // Telegram Bot API JSON/multipart codecs, redaction and backoff (253-COM-0006)
#[cfg(feature = "alloc")]
pub mod mastodon; // Mastodon / Fediverse OAuth PKCE, JSON/multipart, Link paging and SSE codecs (254-COM-0012)
pub mod virtio;
#[doc(hidden)]
pub mod rt;
#[doc(hidden)]
#[path = "../../common/mem_words.rs"]
pub mod mem_words; // the memset, memcpy, memmove and memcmp the compiler calls (000-KRN-0445)

pub use abi::BootInfo;
pub use sys::{Error, Result};

/// With the `alloc` feature the program gets a heap (`Vec`, `String`, `Box` after `extern crate alloc;`).
#[cfg(feature = "alloc")]
mod global {
    use crate::abi::{SYSCALL_ALLOC, SYSCALL_FREE};
    use crate::heap::{Heap, PageSource, Stats};
    use core::alloc::{GlobalAlloc, Layout};
    use core::cell::UnsafeCell;

    pub struct Kernel;
    impl PageSource for Kernel {
        fn alloc(&mut self, bytes: usize) -> usize { crate::sys::call(SYSCALL_ALLOC, bytes, 0) }
        fn free(&mut self, address: usize, _bytes: usize) { crate::sys::call(SYSCALL_FREE, address, 0); }
    }

    pub struct Global {
        lock: crate::thread::RawMutex,
        heap: UnsafeCell<Heap<Kernel>>,
    }
    unsafe impl Sync for Global {}
    unsafe impl GlobalAlloc for Global {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            self.lock.lock();
            let ptr = (*self.heap.get()).alloc(layout);
            self.lock.unlock();
            ptr
        }
        unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
            self.lock.lock();
            (*self.heap.get()).dealloc(pointer, layout);
            self.lock.unlock();
        }
    }

    #[global_allocator]
    static HEAP: Global = Global { lock: crate::thread::RawMutex::new(), heap: UnsafeCell::new(Heap::new(Kernel)) };

    /// Arenas, large blocks and pages in use by this program's heap.
    pub fn stats() -> Stats {
        HEAP.lock.lock();
        let s = unsafe { (*HEAP.heap.get()).stats() };
        HEAP.lock.unlock();
        s
    }
}
#[cfg(feature = "alloc")]
pub use global::stats as heap_stats;

/// Declares the `_start` entry point, initializes the mailbox and exits the process after `main`.
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[no_mangle]
        #[link_section = ".text._start"]
        pub extern "C" fn _start(info: &'static $crate::abi::BootInfo, mailbox: *mut $crate::abi::SyscallMailbox) -> ! {
            unsafe { $crate::sys::init(mailbox) };
            $crate::process::check_abi(info);
            let _tls = $crate::thread_local::init_main();
            $crate::sha256::tell(info.cpu_features & $crate::abi::FEATURE_SHA2 != 0); // aarch64's SHA2 (310-STO-0059)
            $crate::log::prepare();
            $crate::output::prepare();
            let main: fn(&'static $crate::abi::BootInfo) = $main;
            main(info);
            $crate::process::exit()
        }
    };
}

/// Formatted output to the process log (LOGS command, UART for the active program).
#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {{ let _ = core::fmt::Write::write_fmt(&mut $crate::process::Log, format_args!($($arg)*)); }};
}
#[macro_export]
macro_rules! println {
    () => { $crate::process::log(b"\n") };
    ($($arg:tt)*) => {{ $crate::process::log_line(format_args!($($arg)*)); }};
}
