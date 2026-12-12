//! MTProto 2.0 unencrypted handshake framing and Diffie-Hellman authorization-key creation (`req_pq_multi`,
//! `req_DH_params`, `set_client_DH_params`) with every mandatory MTProto client check (`253-COM-0015`).

use super::bignum::{
    check_dh_share_range, factorize_pq_u64, parse_pq_bytes, validate_server_dh_params, BigUint, DhCheckError,
};
use super::crypto::{
    aes256_ige_decrypt, aes256_ige_encrypt, auth_key_fingerprint, compute_new_nonce_hash,
    derive_dh_tmp_aes_key_iv, sha1,
};
use super::tl_generated::*;
use alloc::vec;
use alloc::vec::Vec;

pub const MAX_SERVER_CLOCK_SKEW_S: i64 = 300;

/// Server RSA public key (`(n, e)`) and its 64-bit MTProto fingerprint (`SHA1(tl_bytes(n) || tl_bytes(e))[12..20]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RsaPublicKey {
    pub n_be: Vec<u8>,
    pub e: u32,
}

impl RsaPublicKey {
    pub fn fingerprint(&self) -> i64 {
        let mut w = TlWriter::new();
        w.write_tl_bytes(&self.n_be);
        let e_bytes = BigUint::from_u32(self.e).to_be_bytes();
        w.write_tl_bytes(&e_bytes);
        let digest = sha1(w.as_slice());
        let mut fp = [0u8; 8];
        fp.copy_from_slice(&digest[12..20]);
        i64::from_le_bytes(fp)
    }

    /// Raw 2048-bit RSA encryption `m^e mod n` returning 256 big-endian bytes (`m < n`).
    pub fn encrypt_raw_256(&self, block_256: &[u8; 256]) -> Option<[u8; 256]> {
        let n = BigUint::from_be_bytes(&self.n_be);
        let m = BigUint::from_be_bytes(block_256);
        if m.cmp_val(&n) != core::cmp::Ordering::Less {
            return None;
        }
        let c = m.mod_pow(&BigUint::from_u32(self.e), &n);
        let padded = c.to_be_padded(256)?;
        let mut out = [0u8; 256];
        out.copy_from_slice(&padded);
        Some(out)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandshakeError {
    Tl(TlError),
    UnencryptedFraming,
    NonceMismatch,
    ServerNonceMismatch,
    InvalidPq,
    NoMatchingRsaKey,
    RsaEncryptFailed,
    IgeDecryptFailed,
    InnerSha1Mismatch,
    DhCheck(DhCheckError),
    ServerClockSkew { client_s: u64, server_s: i32 },
    DhGenRetry,
    DhGenFail,
    NewNonceHashMismatch,
}

impl From<TlError> for HandshakeError {
    fn from(e: TlError) -> Self {
        Self::Tl(e)
    }
}

impl From<DhCheckError> for HandshakeError {
    fn from(e: DhCheckError) -> Self {
        Self::DhCheck(e)
    }
}

/// Wraps an unencrypted handshake TL payload as `[auth_key_id = 0_i64][msg_id: i64][len: u32][payload]`.
pub fn wrap_unencrypted_message(msg_id: i64, tl_payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(20 + tl_payload.len());
    out.extend_from_slice(&0i64.to_le_bytes());
    out.extend_from_slice(&msg_id.to_le_bytes());
    out.extend_from_slice(&(tl_payload.len() as u32).to_le_bytes());
    out.extend_from_slice(tl_payload);
    out
}

/// Unwraps an unencrypted handshake packet `[auth_key_id == 0][msg_id][len][payload]`, returning `(msg_id, payload)`.
pub fn unwrap_unencrypted_message(packet: &[u8]) -> Result<(i64, &[u8]), HandshakeError> {
    if packet.len() < 20 {
        return Err(HandshakeError::UnencryptedFraming);
    }
    let auth_id = i64::from_le_bytes([
        packet[0], packet[1], packet[2], packet[3], packet[4], packet[5], packet[6], packet[7],
    ]);
    if auth_id != 0 {
        return Err(HandshakeError::UnencryptedFraming);
    }
    let msg_id = i64::from_le_bytes([
        packet[8], packet[9], packet[10], packet[11], packet[12], packet[13], packet[14], packet[15],
    ]);
    let len = u32::from_le_bytes([packet[16], packet[17], packet[18], packet[19]]) as usize;
    if len == 0 || len % 4 != 0 || 20 + len != packet.len() {
        return Err(HandshakeError::UnencryptedFraming);
    }
    Ok((msg_id, &packet[20..20 + len]))
}

#[derive(Clone, PartialEq, Eq)]
pub struct AuthorizedKey {
    pub auth_key: [u8; 256],
    pub auth_key_id: i64,
    pub initial_salt: i64,
    pub time_offset_s: i64,
}

impl core::fmt::Debug for AuthorizedKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AuthorizedKey")
            .field("auth_key_id", &self.auth_key_id)
            .field("initial_salt", &self.initial_salt)
            .field("time_offset_s", &self.time_offset_s)
            .field("auth_key", &"<redacted 256-byte MTProto auth_key>")
            .finish()
    }
}

pub struct DhHandshake {
    nonce: [u8; 16],
    new_nonce: [u8; 32],
    dc_id: i32,
    server_nonce: Option<[u8; 16]>,
    auth_key: Option<[u8; 256]>,
    time_offset_s: i64,
}

impl DhHandshake {
    pub fn new(nonce: [u8; 16], new_nonce: [u8; 32], dc_id: i32) -> Self {
        Self {
            nonce,
            new_nonce,
            dc_id,
            server_nonce: None,
            auth_key: None,
            time_offset_s: 0,
        }
    }

    pub fn build_req_pq_multi(&self) -> Vec<u8> {
        FnReqPqMulti { nonce: self.nonce }.to_bytes()
    }

    pub fn on_res_pq(
        &mut self,
        res_pq_bytes: &[u8],
        rsa_keys: &[RsaPublicKey],
        random_pad: &[u8; 256],
    ) -> Result<Vec<u8>, HandshakeError> {
        let ResPq::ResPq(res) = FnReqPqMulti::decode_response(res_pq_bytes)?;
        if res.nonce != self.nonce {
            return Err(HandshakeError::NonceMismatch);
        }
        let pq_val = parse_pq_bytes(&res.pq).ok_or(HandshakeError::InvalidPq)?;
        let (p_u32, q_u32) = factorize_pq_u64(pq_val).ok_or(HandshakeError::InvalidPq)?;
        let p_bytes = p_u32.to_be_bytes().to_vec();
        let q_bytes = q_u32.to_be_bytes().to_vec();

        let (rsa_key, fp) = rsa_keys
            .iter()
            .find_map(|k| {
                let kfp = k.fingerprint();
                res.server_public_key_fingerprints
                    .contains(&kfp)
                    .then_some((k, kfp))
            })
            .ok_or(HandshakeError::NoMatchingRsaKey)?;

        self.server_nonce = Some(res.server_nonce);

        let inner = TlPQInnerDataDc {
            pq: res.pq.clone(),
            p: p_bytes.clone(),
            q: q_bytes.clone(),
            nonce: self.nonce,
            server_nonce: res.server_nonce,
            new_nonce: self.new_nonce,
            dc: self.dc_id,
        }
        .to_bytes();

        // Standard MTProto RSA inner block: `[0x00 || SHA1(inner) (20) || inner || random_pad]` (256 bytes total).
        if 1 + 20 + inner.len() > 256 {
            return Err(HandshakeError::RsaEncryptFailed);
        }
        let mut rsa_plain = [0u8; 256];
        rsa_plain[0] = 0;
        let inner_hash = sha1(&inner);
        rsa_plain[1..21].copy_from_slice(&inner_hash);
        rsa_plain[21..21 + inner.len()].copy_from_slice(&inner);
        let pad_start = 21 + inner.len();
        rsa_plain[pad_start..].copy_from_slice(&random_pad[..256 - pad_start]);

        let encrypted_data = rsa_key
            .encrypt_raw_256(&rsa_plain)
            .ok_or(HandshakeError::RsaEncryptFailed)?
            .to_vec();

        Ok(FnReqDhParams {
            nonce: self.nonce,
            server_nonce: res.server_nonce,
            p: p_bytes,
            q: q_bytes,
            public_key_fingerprint: fp,
            encrypted_data,
        }
        .to_bytes())
    }

    pub fn on_server_dh_params(
        &mut self,
        resp_bytes: &[u8],
        client_unix_time_s: u64,
        b_secret_256: &[u8; 256],
        random_pad_16: &[u8; 16],
    ) -> Result<Vec<u8>, HandshakeError> {
        let server_nonce = self.server_nonce.ok_or(HandshakeError::ServerNonceMismatch)?;
        let ServerDhParams::ServerDhParamsOk(params) = FnReqDhParams::decode_response(resp_bytes)?;
        if params.nonce != self.nonce {
            return Err(HandshakeError::NonceMismatch);
        }
        if params.server_nonce != server_nonce {
            return Err(HandshakeError::ServerNonceMismatch);
        }

        let (tmp_key, tmp_iv) = derive_dh_tmp_aes_key_iv(&self.new_nonce, &server_nonce);
        let answer_with_hash = aes256_ige_decrypt(&tmp_key, &tmp_iv, &params.encrypted_answer)
            .ok_or(HandshakeError::IgeDecryptFailed)?;
        if answer_with_hash.len() < 24 {
            return Err(HandshakeError::IgeDecryptFailed);
        }
        let expected_sha1 = &answer_with_hash[0..20];
        let mut reader = TlReader::new(&answer_with_hash[20..]);
        let inner = TlServerDhInnerData::decode_boxed(&mut reader)?;
        let consumed = reader.position();
        if answer_with_hash.len() - (20 + consumed) >= 16 {
            return Err(HandshakeError::InnerSha1Mismatch);
        }
        let actual_sha1 = sha1(&answer_with_hash[20..20 + consumed]);
        if actual_sha1 != expected_sha1 {
            return Err(HandshakeError::InnerSha1Mismatch);
        }
        if inner.nonce != self.nonce {
            return Err(HandshakeError::NonceMismatch);
        }
        if inner.server_nonce != server_nonce {
            return Err(HandshakeError::ServerNonceMismatch);
        }

        // Mandatory MTProto 2.0 DH client checks: 2048-bit safe prime `p`, generator `g`, and `g_a` safety range!
        let p = BigUint::from_be_bytes(&inner.dh_prime);
        let g_a = BigUint::from_be_bytes(&inner.g_a);
        validate_server_dh_params(&p, inner.g, &g_a)?;

        if client_unix_time_s > 0 {
            let diff = (inner.server_time as i64) - (client_unix_time_s as i64);
            if diff.abs() > MAX_SERVER_CLOCK_SKEW_S {
                return Err(HandshakeError::ServerClockSkew {
                    client_s: client_unix_time_s,
                    server_s: inner.server_time,
                });
            }
            self.time_offset_s = diff;
        } else {
            self.time_offset_s = inner.server_time as i64;
        }

        let mut b_sec = BigUint::from_be_bytes(b_secret_256);
        if b_sec.is_zero() {
            b_sec = BigUint::from_u32(65537);
        }
        let g_big = BigUint::from_u32(inner.g as u32);
        let g_b = g_big.mod_pow(&b_sec, &p);
        // Mandatory check on `g_b` safety range (`2^{2048-64} < g_b < p - 2^{2048-64}`)!
        check_dh_share_range(&p, &g_b)?;

        let shared = g_a.mod_pow(&b_sec, &p);
        let shared_padded = shared
            .to_be_padded(256)
            .ok_or(HandshakeError::DhCheck(DhCheckError::WrongPrimeBitLength(0)))?;
        let mut auth_key = [0u8; 256];
        auth_key.copy_from_slice(&shared_padded);
        self.auth_key = Some(auth_key);

        let g_b_bytes = g_b
            .to_be_padded(256)
            .ok_or(HandshakeError::DhCheck(DhCheckError::WrongPrimeBitLength(0)))?;
        let client_inner = TlClientDhInnerData {
            nonce: self.nonce,
            server_nonce,
            retry_id: 0,
            g_b: g_b_bytes,
        }
        .to_bytes();
        let client_sha1 = sha1(&client_inner);
        let unpadded_len = 20 + client_inner.len();
        let pad_len = (16 - (unpadded_len % 16)) % 16;
        let mut to_enc = vec![0u8; unpadded_len + pad_len];
        to_enc[..20].copy_from_slice(&client_sha1);
        to_enc[20..20 + client_inner.len()].copy_from_slice(&client_inner);
        to_enc[unpadded_len..].copy_from_slice(&random_pad_16[..pad_len]);

        let encrypted_data =
            aes256_ige_encrypt(&tmp_key, &tmp_iv, &to_enc).ok_or(HandshakeError::IgeDecryptFailed)?;

        Ok(FnSetClientDhParams {
            nonce: self.nonce,
            server_nonce,
            encrypted_data,
        }
        .to_bytes())
    }

    pub fn on_dh_gen_answer(&self, resp_bytes: &[u8]) -> Result<AuthorizedKey, HandshakeError> {
        let server_nonce = self.server_nonce.ok_or(HandshakeError::ServerNonceMismatch)?;
        let auth_key = self.auth_key.ok_or(HandshakeError::DhGenFail)?;
        let (auth_key_id, aux_hash) = auth_key_fingerprint(&auth_key);

        match FnSetClientDhParams::decode_response(resp_bytes)? {
            SetClientDhParamsAnswer::DhGenOk(ok) => {
                if ok.nonce != self.nonce {
                    return Err(HandshakeError::NonceMismatch);
                }
                if ok.server_nonce != server_nonce {
                    return Err(HandshakeError::ServerNonceMismatch);
                }
                let want_hash = compute_new_nonce_hash(&self.new_nonce, 1, &aux_hash);
                if ok.new_nonce_hash1 != want_hash {
                    return Err(HandshakeError::NewNonceHashMismatch);
                }
                let mut nn8 = [0u8; 8];
                let mut sn8 = [0u8; 8];
                nn8.copy_from_slice(&self.new_nonce[0..8]);
                sn8.copy_from_slice(&server_nonce[0..8]);
                let initial_salt = i64::from_le_bytes(nn8) ^ i64::from_le_bytes(sn8);
                Ok(AuthorizedKey {
                    auth_key,
                    auth_key_id,
                    initial_salt,
                    time_offset_s: self.time_offset_s,
                })
            }
            SetClientDhParamsAnswer::DhGenRetry(ret) => {
                if ret.nonce != self.nonce || ret.server_nonce != server_nonce {
                    return Err(HandshakeError::NonceMismatch);
                }
                let want = compute_new_nonce_hash(&self.new_nonce, 2, &aux_hash);
                if ret.new_nonce_hash2 != want {
                    return Err(HandshakeError::NewNonceHashMismatch);
                }
                Err(HandshakeError::DhGenRetry)
            }
            SetClientDhParamsAnswer::DhGenFail(fail) => {
                if fail.nonce != self.nonce || fail.server_nonce != server_nonce {
                    return Err(HandshakeError::NonceMismatch);
                }
                let want = compute_new_nonce_hash(&self.new_nonce, 3, &aux_hash);
                if fail.new_nonce_hash3 != want {
                    return Err(HandshakeError::NewNonceHashMismatch);
                }
                Err(HandshakeError::DhGenFail)
            }
        }
    }
}
