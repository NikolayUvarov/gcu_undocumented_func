#![no_std]
// On-target libmind core source module compiled natively by mrc (650-DEV-0022, ABI 57).

pub mod mind {
    pub const ABI_VERSION: u64 = 57;
    pub const REQUEST_CONSOLE: u64 = 1;
    pub const REQUEST_SYSINFO: u64 = 2;
    pub const REQUEST_FILE: u64 = 4;
    pub const REQUEST_LOG: u64 = 16;
    pub const REQUEST_FILES: u64 = 32;

    pub mod abi {
        pub const ABI_VERSION: u64 = 57;
        pub const ABI_MISMATCH_EXIT: u64 = 126;

        pub const REQUEST_CONSOLE: u64 = 1;
        pub const REQUEST_SYSINFO: u64 = 2;
        pub const REQUEST_FILE: u64 = 4;
        pub const REQUEST_LOG: u64 = 16;
        pub const REQUEST_FILES: u64 = 32;

        pub const SYSCALL_RDTSC: u64 = 1;
        pub const SYSCALL_LOG: u64 = 3;
        pub const SYSCALL_WAIT: u64 = 5;
        pub const SYSCALL_UPTIME: u64 = 6;
        pub const SYSCALL_EXIT: u64 = 7;
        pub const SYSCALL_ALLOC: u64 = 8;
        pub const SYSCALL_FREE: u64 = 9;
        pub const SYSCALL_IPC_SEND: u64 = 10;
        pub const SYSCALL_IPC_RECV: u64 = 11;
        pub const SYSCALL_ENDPOINT_CREATE: u64 = 12;
        pub const SYSCALL_CAP_DROP: u64 = 14;
        pub const SYSCALL_MEM_SHARE: u64 = 15;
        pub const SYSCALL_IPC_CALL: u64 = 22;
        pub const SYSCALL_IPC_REPLY: u64 = 23;
        pub const SYSCALL_CAP_INFO: u64 = 29;
        pub const SYSCALL_CLOCK: u64 = 44;
        pub const SYSCALL_CAP_REVOKE: u64 = 46;
        pub const SYSCALL_TEXT_READ: u64 = 63;
        pub const SYSCALL_RANDOM: u64 = 65;

        pub const SLOT_RTC: u64 = 2;
        pub const SLOT_VFS: u64 = 3;
        pub const SLOT_AUDIO: u64 = 4;
        pub const SLOT_LOADER: u64 = 5;
        pub const SLOT_TTS: u64 = 6;
        pub const SLOT_FILE: u64 = 7;
        pub const SLOT_WINDOW: u64 = 8;
        pub const SLOT_CONSOLE: u64 = 9;
        pub const SLOT_SYSINFO: u64 = 10;

        pub const CAP_KIND_ENDPOINT: u64 = 1;
        pub const CAP_KIND_MEMORY: u64 = 2;
        pub const ERR_FIRST: u64 = 0xFFFF_FFFF_FFFF_FFF0;

        pub const VFS_MAJOR: u64 = 2;
        pub const VFS_MODE_READ: u8 = 0;
        pub const VFS_MODE_WRITE_CREATE_TRUNC: u8 = 7;
        pub const VFS_BUF_BYTES: u64 = 20480;
        pub const VFS_CHUNK: usize = 16384;
    }

    pub mod sys {
        pub struct RawReply {
            pub result: u64,
            pub arg1: u64,
            pub arg2: u64,
            pub msg0: u64,
            pub msg1: u64,
            pub msg2: u64,
            pub msg3: u64,
        }

        pub fn syscall(
            num: u64,
            arg1: u64,
            arg2: u64,
            m0: u64,
            m1: u64,
            m2: u64,
            m3: u64,
        ) -> RawReply {
            return __mrc_syscall(num, arg1, arg2, m0, m1, m2, m3);
        }

        pub fn call(num: u64, arg1: u64, arg2: u64) -> u64 {
            let r: RawReply = __mrc_syscall(num, arg1, arg2, 0, 0, 0, 0);
            return r.result;
        }

        pub fn is_error(val: u64) -> bool {
            return val >= 0xFFFF_FFFF_FFFF_FFF0;
        }

        pub fn boot_abi_version() -> u64 {
            return __mrc_boot_abi_version();
        }

        pub fn exit(code: u64) {
            let _ = call(7, code & 0xFF_FFFF, 0);
            loop {}
        }

        pub fn uptime_ms() -> u64 {
            return call(6, 0, 0);
        }

        pub fn clock_ns() -> u64 {
            return call(44, 0, 0);
        }

        pub fn sleep_ms(ms: u64) {
            let _ = call(5, ms, 0);
        }

        pub fn cap_kind(slot: u64) -> u64 {
            return call(29, slot, 0);
        }

        pub fn args_len() -> usize {
            return __mrc_args_len();
        }

        pub fn copy_args(out: &mut [u8]) -> usize {
            let avail: usize = __mrc_args_len();
            let mut limit: usize = avail;
            if out.len() < limit {
                limit = out.len();
            }
            let mut i: usize = 0;
            while i < limit {
                out[i] = __mrc_args_byte(i);
                i += 1;
            }
            return limit;
        }

        pub fn stdin_read(out: &mut [u8]) -> usize {
            if out.len() == 0 {
                return 0;
            }
            let got: u64 = call(63, out.as_ptr(), out.len() as u64);
            if is_error(got) {
                return 0;
            }
            return got as usize;
        }

        pub fn log_raw(bytes: &[u8]) {
            let total: usize = bytes.len();
            let mut pos: usize = 0;
            while pos < total {
                let mut chunk: usize = total - pos;
                if chunk > 4096 {
                    chunk = 4096;
                }
                let ptr: u64 = bytes.as_ptr() + (pos as u64);
                let taken: u64 = call(3, ptr, chunk as u64);
                if taken > (chunk as u64) {
                    break;
                }
                pos += taken as usize;
                if pos < total && (taken as usize) < 4096 {
                    sleep_ms(2);
                }
            }
        }

        pub fn check_abi() {
            let got: u64 = boot_abi_version();
            if got != 57 {
                log_raw(b"ABI MISMATCH (MC-11.1)\n");
                exit(126);
            }
        }
    }

    pub mod console {
        pub fn write(bytes: &[u8]) {
            mind::sys::log_raw(bytes);
            if mind::sys::cap_kind(9) == 1 {
                let total: usize = bytes.len();
                let mut pos: usize = 0;
                while pos < total {
                    let mut n: usize = total - pos;
                    if n > 15 {
                        n = 15;
                    }
                    let mut raw: [u8; 16] = [0u8; 16];
                    raw[0] = n as u8;
                    let mut i: usize = 0;
                    while i < n {
                        raw[1 + i] = bytes[pos + i];
                        i += 1;
                    }
                    let mut w0: u64 = 0;
                    let mut w1: u64 = 0;
                    let mut k: usize = 0;
                    while k < 8 {
                        w0 |= (raw[k] as u64) << ((k * 8) as u64);
                        w1 |= (raw[8 + k] as u64) << ((k * 8) as u64);
                        k += 1;
                    }
                    let timeout_arg: u64 = 500 << 32;
                    let reply: mind::sys::RawReply =
                        mind::sys::syscall(10, 9, timeout_arg, 0, 0, w0, w1);
                    if mind::sys::is_error(reply.result) {
                        break;
                    }
                    pos += n;
                }
            }
        }

        pub fn print(text: &str) {
            write(text.as_bytes());
        }

        pub fn println(text: &str) {
            write(text.as_bytes());
            write(b"\n");
        }

        pub fn print_bytes(bytes: &[u8]) {
            write(bytes);
        }

        pub fn println_bytes(bytes: &[u8]) {
            write(bytes);
            write(b"\n");
        }

        pub fn print_u64(val: u64) {
            if val == 0 {
                write(b"0");
                return;
            }
            let mut buf: [u8; 24] = [0u8; 24];
            let mut cur: u64 = val;
            let mut idx: usize = 24;
            while cur > 0 {
                idx -= 1;
                buf[idx] = (48 + (cur % 10)) as u8;
                cur = cur / 10;
            }
            write(&buf[idx..24]);
        }

        pub fn println_u64(val: u64) {
            print_u64(val);
            write(b"\n");
        }

        pub fn print_i64(val: i64) {
            if val < 0 {
                write(b"-");
                let mag: u64 = (0 - (val as u64));
                print_u64(mag);
            } else {
                print_u64(val as u64);
            }
        }

        pub fn println_i64(val: i64) {
            print_i64(val);
            write(b"\n");
        }

        pub fn print_hex(val: u64) {
            let digits: &[u8] = b"0123456789abcdef";
            if val == 0 {
                write(b"0x0");
                return;
            }
            let mut buf: [u8; 18] = [0u8; 18];
            let mut cur: u64 = val;
            let mut idx: usize = 18;
            while cur > 0 {
                idx -= 1;
                let nib: usize = (cur & 15) as usize;
                buf[idx] = digits[nib];
                cur = cur >> 4;
            }
            idx -= 1;
            buf[idx] = 120;
            idx -= 1;
            buf[idx] = 48;
            write(&buf[idx..18]);
        }

        pub fn println_hex(val: u64) {
            print_hex(val);
            write(b"\n");
        }

        pub fn print_bool(val: bool) {
            if val {
                write(b"true");
            } else {
                write(b"false");
            }
        }
    }

    pub mod vfs {
        fn select_slot() -> u64 {
            if mind::sys::cap_kind(7) == 1 {
                return 7;
            }
            return 3;
        }

        fn wipe_and_free(buf: u64, size: u64) {
            let mut off: u64 = 0;
            while off < size {
                __mrc_mem_write_u32(buf + off, 0);
                off += 4;
            }
            let _ = mind::sys::call(9, buf, 0);
        }

        fn call_buffer(slot: u64, method: u64, buf: u64, req_len: u64) -> i64 {
            let cap: u64 = mind::sys::call(15, buf, 20480);
            if mind::sys::is_error(cap) {
                return -1;
            }
            let word0: u64 = method | (2 << 8) | (req_len << 16);
            let reply: mind::sys::RawReply = mind::sys::syscall(22, slot, 0, cap, 0, word0, 0);
            let _ = mind::sys::call(46, cap, 0);
            let _ = mind::sys::call(14, cap, 0);
            if mind::sys::is_error(reply.result) {
                return -1;
            }
            if (reply.msg2 & 0xFFFF) != 0 || reply.msg3 != 0 {
                return -1;
            }
            return (reply.msg2 >> 16) as i64;
        }

        fn close_handle(slot: u64, handle: u64) {
            let w0: u64 = 13 | (2 << 8) | (handle << 16);
            let _ = mind::sys::syscall(22, slot, 0, 0, 0, w0, 0);
        }

        fn flush_handle(slot: u64, handle: u64) {
            let w0: u64 = 12 | (2 << 8) | (handle << 16);
            let _ = mind::sys::syscall(22, slot, 0, 0, 0, w0, 0);
        }

        fn open_root(slot: u64, buf: u64, volume: &[u8]) -> i64 {
            if volume.len() > 16 {
                return -1;
            }
            __mrc_mem_write_u16(buf, volume.len() as u16);
            let mut i: usize = 0;
            while i < volume.len() {
                __mrc_mem_write_u8(buf + 2 + (i as u64), volume[i]);
                i += 1;
            }
            let rep_len: i64 = call_buffer(slot, 1, buf, (2 + volume.len()) as u64);
            if rep_len != 4 {
                return -1;
            }
            return __mrc_mem_read_u32(buf) as i64;
        }

        fn open_file(slot: u64, buf: u64, dir: u32, path: &[u8], mode: u8) -> i64 {
            if path.len() == 0 || path.len() > 255 {
                return -1;
            }
            __mrc_mem_write_u32(buf, dir);
            __mrc_mem_write_u16(buf + 4, path.len() as u16);
            let mut i: usize = 0;
            while i < path.len() {
                __mrc_mem_write_u8(buf + 6 + (i as u64), path[i]);
                i += 1;
            }
            __mrc_mem_write_u8(buf + 6 + (path.len() as u64), mode);
            let rep_len: i64 = call_buffer(slot, 3, buf, (7 + path.len()) as u64);
            if rep_len != 4 {
                return -1;
            }
            return __mrc_mem_read_u32(buf) as i64;
        }

        pub fn read_file(volume: &[u8], path: &[u8], out: &mut [u8]) -> i64 {
            let slot: u64 = select_slot();
            let buf: u64 = mind::sys::call(8, 20480, 0);
            if buf == 0 || mind::sys::is_error(buf) {
                return -1;
            }
            let dir: i64 = open_root(slot, buf, volume);
            if dir < 0 {
                wipe_and_free(buf, 20480);
                return -1;
            }
            let fh: i64 = open_file(slot, buf, dir as u32, path, 0);
            close_handle(slot, dir as u64);
            if fh < 0 {
                wipe_and_free(buf, 20480);
                return -1;
            }
            let mut total: usize = 0;
            while total < out.len() {
                let mut want: usize = out.len() - total;
                if want > 16384 {
                    want = 16384;
                }
                __mrc_mem_write_u32(buf, fh as u32);
                __mrc_mem_write_u32(buf + 4, total as u32);
                __mrc_mem_write_u32(buf + 8, want as u32);
                let rep_len: i64 = call_buffer(slot, 4, buf, 12);
                if rep_len < 2 {
                    close_handle(slot, fh as u64);
                    wipe_and_free(buf, 20480);
                    return -1;
                }
                let got: usize = __mrc_mem_read_u16(buf) as usize;
                if ((2 + got) as i64) != rep_len || got > want {
                    close_handle(slot, fh as u64);
                    wipe_and_free(buf, 20480);
                    return -1;
                }
                if got == 0 {
                    break;
                }
                let mut k: usize = 0;
                while k < got {
                    out[total + k] = __mrc_mem_read_u8(buf + 2 + (k as u64));
                    k += 1;
                }
                total += got;
                if got < want {
                    break;
                }
            }
            close_handle(slot, fh as u64);
            wipe_and_free(buf, 20480);
            return total as i64;
        }

        pub fn write_file(volume: &[u8], path: &[u8], data: &[u8]) -> i64 {
            let slot: u64 = select_slot();
            let buf: u64 = mind::sys::call(8, 20480, 0);
            if buf == 0 || mind::sys::is_error(buf) {
                return -1;
            }
            let dir: i64 = open_root(slot, buf, volume);
            if dir < 0 {
                wipe_and_free(buf, 20480);
                return -1;
            }
            let fh: i64 = open_file(slot, buf, dir as u32, path, 7);
            close_handle(slot, dir as u64);
            if fh < 0 {
                wipe_and_free(buf, 20480);
                return -1;
            }
            let mut total: usize = 0;
            while total < data.len() {
                let mut chunk: usize = data.len() - total;
                if chunk > 16384 {
                    chunk = 16384;
                }
                __mrc_mem_write_u32(buf, fh as u32);
                __mrc_mem_write_u32(buf + 4, total as u32);
                __mrc_mem_write_u16(buf + 8, chunk as u16);
                let mut k: usize = 0;
                while k < chunk {
                    __mrc_mem_write_u8(buf + 10 + (k as u64), data[total + k]);
                    k += 1;
                }
                let rep_len: i64 = call_buffer(slot, 5, buf, (10 + chunk) as u64);
                if rep_len != 4 {
                    close_handle(slot, fh as u64);
                    wipe_and_free(buf, 20480);
                    return -1;
                }
                let written: usize = __mrc_mem_read_u32(buf) as usize;
                if written == 0 {
                    close_handle(slot, fh as u64);
                    wipe_and_free(buf, 20480);
                    return -1;
                }
                total += written;
            }
            flush_handle(slot, fh as u64);
            close_handle(slot, fh as u64);
            wipe_and_free(buf, 20480);
            return total as i64;
        }
    }
}
