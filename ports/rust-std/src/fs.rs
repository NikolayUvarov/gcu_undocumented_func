//! `std::fs` over `libmind_posix.a` file and directory descriptors (650-DEV-0004).

use alloc::ffi::CString;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_int, c_void, CStr};
use crate::io::{self, Error, ErrorKind, Read, Seek, SeekFrom, Write};
use crate::pal::{self, CDir, CStat};
use crate::path::{Path, PathBuf};

pub(crate) fn cstring_path(p: &Path) -> io::Result<CString> {
    CString::new(p.as_bytes()).map_err(|_| Error::new(ErrorKind::InvalidInput, "path contains interior NUL"))
}

#[derive(Clone, Debug)]
pub struct Metadata {
    raw: CStat,
}

impl Metadata {
    pub fn len(&self) -> u64 {
        self.raw.st_size.max(0) as u64
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn is_dir(&self) -> bool {
        (self.raw.st_mode & pal::S_IFMT) == pal::S_IFDIR
    }

    pub fn is_file(&self) -> bool {
        (self.raw.st_mode & pal::S_IFMT) == pal::S_IFREG
    }

    pub fn modified_unix_secs(&self) -> i64 {
        self.raw.st_mtime
    }
}

#[derive(Clone, Debug, Default)]
pub struct OpenOptions {
    read: bool,
    write: bool,
    append: bool,
    truncate: bool,
    create: bool,
    create_new: bool,
}

impl OpenOptions {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn read(&mut self, read: bool) -> &mut Self {
        self.read = read;
        self
    }
    pub fn write(&mut self, write: bool) -> &mut Self {
        self.write = write;
        self
    }
    pub fn append(&mut self, append: bool) -> &mut Self {
        self.append = append;
        self
    }
    pub fn truncate(&mut self, truncate: bool) -> &mut Self {
        self.truncate = truncate;
        self
    }
    pub fn create(&mut self, create: bool) -> &mut Self {
        self.create = create;
        self
    }
    pub fn create_new(&mut self, create_new: bool) -> &mut Self {
        self.create_new = create_new;
        self
    }

    pub fn open<P: AsRef<Path>>(&self, path: P) -> io::Result<File> {
        let mut flags = match (self.read, self.write || self.append) {
            (true, false) => pal::O_RDONLY,
            (false, true) => pal::O_WRONLY,
            (true, true) => pal::O_RDWR,
            (false, false) => return Err(Error::new(ErrorKind::InvalidInput, "must specify read, write, or append")),
        };
        if self.append {
            flags |= pal::O_APPEND;
        }
        if self.truncate {
            flags |= pal::O_TRUNC;
        }
        if self.create_new {
            flags |= pal::O_CREAT | pal::O_EXCL;
        } else if self.create {
            flags |= pal::O_CREAT;
        }
        let cpath = cstring_path(path.as_ref())?;
        let fd = unsafe { pal::open(cpath.as_ptr(), flags, 0o644) };
        if fd < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(File { fd })
        }
    }
}

pub struct File {
    fd: c_int,
}

impl File {
    pub fn open<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        OpenOptions::new().read(true).open(path)
    }

    pub fn create<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        OpenOptions::new().write(true).create(true).truncate(true).open(path)
    }

    pub fn options() -> OpenOptions {
        OpenOptions::new()
    }

    pub fn as_raw_fd(&self) -> c_int {
        self.fd
    }

    pub fn try_clone(&self) -> io::Result<Self> {
        let fd = unsafe { pal::dup(self.fd) };
        if fd < 0 { Err(Error::last_os_error()) } else { Ok(Self { fd }) }
    }

    pub fn sync_all(&self) -> io::Result<()> {
        if unsafe { pal::fsync(self.fd) } == 0 { Ok(()) } else { Err(Error::last_os_error()) }
    }

    pub fn set_len(&self, size: u64) -> io::Result<()> {
        if unsafe { pal::ftruncate(self.fd, size as i64) } == 0 {
            Ok(())
        } else {
            Err(Error::last_os_error())
        }
    }

    pub fn metadata(&self) -> io::Result<Metadata> {
        let mut st = CStat::default();
        if unsafe { pal::fstat(self.fd, &mut st) } == 0 {
            Ok(Metadata { raw: st })
        } else {
            Err(Error::last_os_error())
        }
    }
}

impl Read for File {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = unsafe { pal::read(self.fd, buf.as_mut_ptr() as *mut c_void, buf.len()) };
        if n < 0 { Err(Error::last_os_error()) } else { Ok(n as usize) }
    }
}

impl Write for File {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = unsafe { pal::write(self.fd, buf.as_ptr() as *const c_void, buf.len()) };
        if n < 0 { Err(Error::last_os_error()) } else { Ok(n as usize) }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for File {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let (off, whence) = match pos {
            SeekFrom::Start(n) => (n as i64, pal::SEEK_SET),
            SeekFrom::Current(n) => (n, pal::SEEK_CUR),
            SeekFrom::End(n) => (n, pal::SEEK_END),
        };
        let res = unsafe { pal::lseek(self.fd, off, whence) };
        if res < 0 { Err(Error::last_os_error()) } else { Ok(res as u64) }
    }
}

impl Drop for File {
    fn drop(&mut self) {
        unsafe {
            let _ = pal::close(self.fd);
        }
    }
}

pub fn read<P: AsRef<Path>>(path: P) -> io::Result<Vec<u8>> {
    let mut f = File::open(path)?;
    let cap = f.metadata().map(|m| m.len() as usize).unwrap_or(0);
    let mut out = Vec::with_capacity(cap);
    f.read_to_end(&mut out)?;
    Ok(out)
}

pub fn read_to_string<P: AsRef<Path>>(path: P) -> io::Result<String> {
    let mut f = File::open(path)?;
    let cap = f.metadata().map(|m| m.len() as usize).unwrap_or(0);
    let mut out = String::with_capacity(cap);
    f.read_to_string(&mut out)?;
    Ok(out)
}

pub fn write<P: AsRef<Path>, C: AsRef<[u8]>>(path: P, contents: C) -> io::Result<()> {
    let mut f = File::create(path)?;
    f.write_all(contents.as_ref())
}

pub fn metadata<P: AsRef<Path>>(path: P) -> io::Result<Metadata> {
    let cpath = cstring_path(path.as_ref())?;
    let mut st = CStat::default();
    if unsafe { pal::stat(cpath.as_ptr(), &mut st) } == 0 {
        Ok(Metadata { raw: st })
    } else {
        Err(Error::last_os_error())
    }
}

pub fn create_dir<P: AsRef<Path>>(path: P) -> io::Result<()> {
    let cpath = cstring_path(path.as_ref())?;
    if unsafe { pal::mkdir(cpath.as_ptr(), 0o755) } == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

pub fn create_dir_all<P: AsRef<Path>>(path: P) -> io::Result<()> {
    let p = path.as_ref();
    if p.as_str().is_empty() || p.is_dir() {
        return Ok(());
    }
    if let Some(parent) = p.parent() {
        create_dir_all(parent)?;
    }
    match create_dir(p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::AlreadyExists && p.is_dir() => Ok(()),
        Err(e) => Err(e),
    }
}

pub fn remove_file<P: AsRef<Path>>(path: P) -> io::Result<()> {
    let cpath = cstring_path(path.as_ref())?;
    if unsafe { pal::unlink(cpath.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

pub fn remove_dir<P: AsRef<Path>>(path: P) -> io::Result<()> {
    let cpath = cstring_path(path.as_ref())?;
    if unsafe { pal::rmdir(cpath.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

pub fn rename<P: AsRef<Path>, Q: AsRef<Path>>(from: P, to: Q) -> io::Result<()> {
    let cfrom = cstring_path(from.as_ref())?;
    let cto = cstring_path(to.as_ref())?;
    if unsafe { pal::rename(cfrom.as_ptr(), cto.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

#[derive(Clone, Debug)]
pub struct DirEntry {
    base: PathBuf,
    name: String,
    dtype: u8,
}

impl DirEntry {
    pub fn file_name(&self) -> &str {
        &self.name
    }

    pub fn path(&self) -> PathBuf {
        self.base.join(&self.name)
    }

    pub fn is_dir(&self) -> bool {
        self.dtype == pal::DT_DIR
    }

    pub fn is_file(&self) -> bool {
        self.dtype == pal::DT_REG
    }
}

pub struct ReadDir {
    dirp: *mut CDir,
    base: PathBuf,
}

impl Iterator for ReadDir {
    type Item = io::Result<DirEntry>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let ent = unsafe { pal::readdir(self.dirp) };
            if ent.is_null() {
                return None;
            }
            let cstr = unsafe { CStr::from_ptr((*ent).d_name.as_ptr()) };
            let Ok(name_str) = cstr.to_str() else {
                continue;
            };
            if name_str == "." || name_str == ".." {
                continue;
            }
            return Some(Ok(DirEntry {
                base: self.base.clone(),
                name: String::from(name_str),
                dtype: unsafe { (*ent).d_type },
            }));
        }
    }
}

impl Drop for ReadDir {
    fn drop(&mut self) {
        if !self.dirp.is_null() {
            unsafe {
                let _ = pal::closedir(self.dirp);
            }
        }
    }
}

pub fn read_dir<P: AsRef<Path>>(path: P) -> io::Result<ReadDir> {
    let base = path.as_ref().to_path_buf();
    let cpath = cstring_path(path.as_ref())?;
    let dirp = unsafe { pal::opendir(cpath.as_ptr()) };
    if dirp.is_null() {
        Err(Error::last_os_error())
    } else {
        Ok(ReadDir { dirp, base })
    }
}
