//! MTProto 2.0 TCP Intermediate (`0xeeeeeeee`) and Padded-Intermediate (`0xdddddddd`) stream framing (`253-COM-0015`).
//! Cut-at-every-byte safe streaming `FrameDecoder`.

use alloc::vec::Vec;

pub const INTERMEDIATE_INIT: [u8; 4] = [0xee, 0xee, 0xee, 0xee];
pub const PADDED_INTERMEDIATE_INIT: [u8; 4] = [0xdd, 0xdd, 0xdd, 0xdd];
pub const MAX_FRAME_LEN: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportMode {
    Intermediate,
    PaddedIntermediate,
}

impl TransportMode {
    pub fn init_header(self) -> [u8; 4] {
        match self {
            Self::Intermediate => INTERMEDIATE_INIT,
            Self::PaddedIntermediate => PADDED_INTERMEDIATE_INIT,
        }
    }

    pub fn encode_frame(self, payload: &[u8], pad_bytes: &[u8]) -> Vec<u8> {
        let pad_len = match self {
            Self::Intermediate => 0,
            Self::PaddedIntermediate => pad_bytes.len().min(15),
        };
        let total = payload.len() + pad_len;
        let mut out = Vec::with_capacity(4 + total);
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(payload);
        if pad_len > 0 {
            out.extend_from_slice(&pad_bytes[..pad_len]);
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportEvent {
    Payload(Vec<u8>),
    /// Negative 4-byte MTProto transport error (e.g. `-404` when `auth_key_id` is unknown).
    TransportError(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportError {
    EmptyFrame,
    FrameTooLarge(usize),
    BufferOverflow,
    UnalignedFrame(usize),
}

pub struct FrameDecoder {
    mode: TransportMode,
    buf: Vec<u8>,
}

impl FrameDecoder {
    pub fn new(mode: TransportMode) -> Self {
        Self {
            mode,
            buf: Vec::new(),
        }
    }

    pub fn feed(&mut self, data: &[u8]) -> Result<Vec<TransportEvent>, TransportError> {
        if self.buf.len().saturating_add(data.len()) > MAX_FRAME_LEN + 64 {
            return Err(TransportError::BufferOverflow);
        }
        self.buf.extend_from_slice(data);
        let mut events = Vec::new();

        loop {
            if self.buf.len() < 4 {
                break;
            }
            let len = u32::from_le_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]) as usize;
            if len == 0 {
                return Err(TransportError::EmptyFrame);
            }
            if len > MAX_FRAME_LEN {
                return Err(TransportError::FrameTooLarge(len));
            }
            if self.buf.len() < 4 + len {
                break;
            }
            let frame: Vec<u8> = self.buf[4..4 + len].to_vec();
            self.buf.drain(..4 + len);

            if len == 4 {
                let code = i32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
                if code < 0 {
                    events.push(TransportEvent::TransportError(code));
                    continue;
                }
            }

            match self.mode {
                TransportMode::Intermediate => {
                    if frame.len() % 4 != 0 {
                        return Err(TransportError::UnalignedFrame(frame.len()));
                    }
                    events.push(TransportEvent::Payload(frame));
                }
                TransportMode::PaddedIntermediate => {
                    // Strip trailing 0..=3 transport padding bytes that are not 4-byte aligned, and note that
                    // encrypted MTProto 2.0 packets are `[8 auth_key_id][16 msg_key][16*k ciphertext]` (8 + 16*m),
                    // while unencrypted handshake packets carry their exact `message_data_length` at bytes 16..20.
                    let trimmed = strip_padded_intermediate_tail(&frame)?;
                    events.push(TransportEvent::Payload(trimmed));
                }
            }
        }
        Ok(events)
    }
}

fn strip_padded_intermediate_tail(frame: &[u8]) -> Result<Vec<u8>, TransportError> {
    if frame.len() < 20 {
        return Err(TransportError::UnalignedFrame(frame.len()));
    }
    let auth_key_id = i64::from_le_bytes([
        frame[0], frame[1], frame[2], frame[3], frame[4], frame[5], frame[6], frame[7],
    ]);
    if auth_key_id == 0 {
        let msg_len = u32::from_le_bytes([frame[16], frame[17], frame[18], frame[19]]) as usize;
        let exact = 20usize
            .checked_add(msg_len)
            .ok_or(TransportError::FrameTooLarge(usize::MAX))?;
        if frame.len() < exact || frame.len() - exact > 15 {
            return Err(TransportError::UnalignedFrame(frame.len()));
        }
        Ok(frame[..exact].to_vec())
    } else {
        // Encrypted packet: 8-byte `auth_key_id` + 16-byte `msg_key` + `16*k` AES-IGE ciphertext (`len >= 40`).
        if frame.len() < 40 {
            return Err(TransportError::UnalignedFrame(frame.len()));
        }
        let rem = (frame.len() - 24) % 16;
        let exact = frame.len() - rem;
        Ok(frame[..exact].to_vec())
    }
}
