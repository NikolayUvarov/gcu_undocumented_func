//! Fixed firmware pair for the POCO C40 V13.0.17.0.RGFRUXM (100005-MOB-0045).
use crate::{qcom_ipc::tftp::FileStore, sha256};

pub const DSP: &str = "data/firmware/qcom/jr510/wlanmdsp.mbn";
pub const BOARD: &str = "data/firmware/qcom/jr510/bdwlan.bin";
const DSP_LEN: usize = 4_041_588;
const BOARD_LEN: usize = 26_328;
pub const INPUT: usize = 39;
pub const STAGED: usize = 4 << 20;
pub const BYTES: usize = DSP_LEN + BOARD_LEN;
const DSP_HASH: [u8; 32] = [
    0x6f, 0x2d, 0xd6, 0x51, 0xbc, 0xc5, 0x4d, 0x91, 0xa5, 0x2b, 0xf3, 0xbd, 0x3e, 0xfe, 0xe6, 0x60,
    0x9b, 0x26, 0x58, 0xc4, 0x59, 0x3b, 0xb8, 0xfa, 0x0c, 0x27, 0xc9, 0x98, 0x32, 0xcf, 0xa6, 0xf0,
];
const BOARD_HASH: [u8; 32] = [
    0xf1, 0x63, 0xde, 0xc7, 0xee, 0x8e, 0x02, 0x7c, 0x6c, 0x71, 0x16, 0x63, 0xcf, 0xb1, 0xc8, 0xa4,
    0x00, 0x10, 0x30, 0x49, 0xc7, 0xfa, 0xc6, 0x08, 0x62, 0x96, 0x34, 0x9e, 0x6a, 0xb6, 0xf9, 0xc1,
];

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Memory,
    Open,
    Size,
    Read,
    Digest,
}

#[derive(Default)]
pub struct Store<'a> {
    dsp: &'a [u8],
    board: &'a [u8],
}

impl<'a> Store<'a> {
    /// Publish neither file until both private copies match the supported release.
    pub fn load(
        buf: &'a mut [u8],
        read: impl FnMut(&str, &mut [u8]) -> Result<(), Error>,
    ) -> Result<Self, (&'static str, Error)> {
        Self::check(buf, read, [DSP_HASH, BOARD_HASH])
    }

    fn check(
        buf: &'a mut [u8],
        mut read: impl FnMut(&str, &mut [u8]) -> Result<(), Error>,
        digests: [[u8; 32]; 2],
    ) -> Result<Self, (&'static str, Error)> {
        if buf.len() != BYTES {
            return Err((DSP, Error::Memory));
        }
        let (dsp, board) = buf.split_at_mut(DSP_LEN);
        for (path, out, hash) in [
            (DSP, &mut *dsp, digests[0]),
            (BOARD, &mut *board, digests[1]),
        ] {
            read(path, out).map_err(|e| (path, e))?;
            if sha256::digest(out) != hash {
                return Err((path, Error::Digest));
            }
        }
        Ok(Self { dsp, board })
    }

    pub fn board(&self) -> &[u8] {
        self.board
    }
}

// The board file travels only over WLFW, never over the modem file service.
impl FileStore for Store<'_> {
    fn size(&mut self, path: &str) -> Option<usize> {
        (path == DSP && !self.dsp.is_empty()).then_some(self.dsp.len())
    }

    fn read_at(&mut self, path: &str, offset: usize, out: &mut [u8]) -> Option<usize> {
        self.size(path)?;
        out.copy_from_slice(self.dsp.get(offset..offset.checked_add(out.len())?)?);
        Some(out.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_verified_dsp_can_serve_reads_and_the_board_stays_local() {
        let mut buf = vec![0; BYTES];
        let hashes = [
            sha256::digest(&vec![3; DSP_LEN]),
            sha256::digest(&vec![5; BOARD_LEN]),
        ];
        let mut calls = Vec::new();
        let mut store = Store::check(
            &mut buf,
            |name, dst| {
                calls.push(name.to_owned());
                dst.fill(if name == DSP { 3 } else { 5 });
                Ok(())
            },
            hashes,
        )
        .unwrap();
        assert_eq!(calls, [DSP, BOARD]);
        assert_eq!(store.board(), vec![5; BOARD_LEN]);
        assert_eq!(store.size(DSP), Some(DSP_LEN));
        let mut out = [0; 7680];
        for offset in (0..DSP_LEN).step_by(out.len()) {
            let n = out.len().min(DSP_LEN - offset);
            assert_eq!(store.read_at(DSP, offset, &mut out[..n]), Some(n));
            assert!(out[..n].iter().all(|&b| b == 3));
        }
        for name in [BOARD, "wlanmdsp.mbn", "data/firmware/qcom/jr510/other"] {
            assert_eq!(store.size(name), None);
            assert_eq!(store.read_at(name, 0, &mut out), None);
        }
        for offset in [DSP_LEN - 1, DSP_LEN, usize::MAX] {
            assert_eq!(store.read_at(DSP, offset, &mut out), None);
        }
        assert_eq!(Store::default().size(DSP), None);
    }

    #[test]
    fn bad_or_partial_firmware_is_never_published() {
        let mut buf = vec![0; BYTES];
        let zeros = [
            sha256::digest(&buf[..DSP_LEN]),
            sha256::digest(&buf[DSP_LEN..]),
        ];
        assert_eq!(
            Store::load(&mut buf[..BYTES - 1], |_, _| panic!()).err(),
            Some((DSP, Error::Memory))
        );
        assert_eq!(
            Store::load(&mut buf, |_, _| Ok(())).err(),
            Some((DSP, Error::Digest))
        );
        for name in [DSP, BOARD] {
            for e in [Error::Open, Error::Size, Error::Read, Error::Digest] {
                let bad = Store::check(
                    &mut buf,
                    |path, dst| {
                        dst.fill(0);
                        if path == name {
                            match e {
                                Error::Open => return Err(Error::Open),
                                Error::Size => return Err(Error::Size),
                                Error::Read => return Err(Error::Read),
                                _ => dst[0] ^= 1,
                            }
                        }
                        Ok(())
                    },
                    zeros,
                );
                assert_eq!(bad.err(), Some((name, e)));
            }
        }
    }
}

// Live USB input is a packed pair. The normal firmware verifier checks both digests before W4.
pub fn staged(data: &[u8], path: &str, out: &mut [u8]) -> Result<(), Error> {
    if data.len() != STAGED || data[BYTES..].iter().any(|&b| b != 0) { return Err(Error::Size); }
    let file = match path {
        DSP => &data[..DSP_LEN],
        BOARD => &data[DSP_LEN..BYTES],
        _ => return Err(Error::Open),
    };
    if file.len() != out.len() { return Err(Error::Size); }
    out.copy_from_slice(file);
    Ok(())
}
