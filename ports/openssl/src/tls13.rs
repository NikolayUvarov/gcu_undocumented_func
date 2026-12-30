#![forbid(unsafe_code)]
//! Pure safe `#![no_std]` RFC 8446 TLS 1.3 client handshake & AEAD record layer for
//! `ports/openssl/` (`libssl.a`, `650-DEV-0015`).

use alloc::vec;
use alloc::vec::Vec;

use super::asym_x509::{
    p256_ecdh, p256_public_from_private, parse_ipv4_literal, parse_x509_der,
    verify_signature_with_pubkey, verify_x509_chain, x25519_public_from_private,
    x25519_scalarmult, ParsedX509, X509SigAlg, X509_V_ERR_CERT_SIGNATURE_FAILURE, X509_V_OK,
};
use super::hash_mac::{
    ct_eq, digest_oneshot, hkdf_extract, hmac_oneshot, tls13_hkdf_expand_label, DigestAlg,
    DigestState,
};
use super::sym_aead::{
    aes_gcm_open, aes_gcm_seal, chacha20_poly1305_open, chacha20_poly1305_seal, AesKey,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TlsSuite {
    Aes128GcmSha256,       // 0x1301
    Aes256GcmSha384,       // 0x1302
    ChaCha20Poly1305Sha256, // 0x1303
}

impl TlsSuite {
    pub fn from_id(id: u16) -> Option<Self> {
        match id {
            0x1301 => Some(Self::Aes128GcmSha256),
            0x1302 => Some(Self::Aes256GcmSha384),
            0x1303 => Some(Self::ChaCha20Poly1305Sha256),
            _ => None,
        }
    }

    pub const fn hash_alg(self) -> DigestAlg {
        match self {
            Self::Aes128GcmSha256 | Self::ChaCha20Poly1305Sha256 => DigestAlg::Sha256,
            Self::Aes256GcmSha384 => DigestAlg::Sha384,
        }
    }

    pub const fn key_len(self) -> usize {
        match self {
            Self::Aes128GcmSha256 => 16,
            Self::Aes256GcmSha384 | Self::ChaCha20Poly1305Sha256 => 32,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TlsError {
    Io,
    Protocol,
    Verify(i32),
    Alert(u8),
}

pub trait TlsTransport {
    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), TlsError>;
    fn write_all(&mut self, buf: &[u8]) -> Result<(), TlsError>;
}

struct TrafficKeys {
    suite: TlsSuite,
    secret: Vec<u8>,
    key: Vec<u8>,
    iv: [u8; 12],
    seq: u64,
}

impl TrafficKeys {
    fn from_secret(suite: TlsSuite, secret: &[u8]) -> Option<Self> {
        let halg = suite.hash_alg();
        let key = tls13_hkdf_expand_label(halg, secret, b"key", b"", suite.key_len())?;
        let iv_vec = tls13_hkdf_expand_label(halg, secret, b"iv", b"", 12)?;
        let mut iv = [0u8; 12];
        iv.copy_from_slice(&iv_vec);
        Some(Self {
            suite,
            secret: secret.to_vec(),
            key,
            iv,
            seq: 0,
        })
    }

    fn record_nonce(&self) -> [u8; 12] {
        let mut nonce = self.iv;
        let seq_bytes = self.seq.to_be_bytes();
        for i in 0..8 {
            nonce[4 + i] ^= seq_bytes[i];
        }
        nonce
    }

    fn seal_record(&mut self, inner_type: u8, payload: &[u8]) -> Option<Vec<u8>> {
        let mut inner = Vec::with_capacity(payload.len() + 1);
        inner.extend_from_slice(payload);
        inner.push(inner_type);
        let enc_len = inner.len() + 16;
        if enc_len > 0xFFFF {
            return None;
        }
        let hdr = [
            23u8,
            0x03,
            0x03,
            ((enc_len >> 8) & 0xFF) as u8,
            (enc_len & 0xFF) as u8,
        ];
        let nonce = self.record_nonce();
        let (ct, tag) = match self.suite {
            TlsSuite::Aes128GcmSha256 | TlsSuite::Aes256GcmSha384 => {
                let aes = AesKey::from_slice(&self.key)?;
                aes_gcm_seal(&aes, &nonce, &hdr, &inner)
            }
            TlsSuite::ChaCha20Poly1305Sha256 => {
                let mut k32 = [0u8; 32];
                k32.copy_from_slice(&self.key);
                chacha20_poly1305_seal(&k32, &nonce, &hdr, &inner)
            }
        };
        self.seq = self.seq.checked_add(1)?;
        let mut rec = Vec::with_capacity(5 + enc_len);
        rec.extend_from_slice(&hdr);
        rec.extend_from_slice(&ct);
        rec.extend_from_slice(&tag);
        Some(rec)
    }

    fn open_record(&mut self, hdr: &[u8; 5], body: &[u8]) -> Option<(u8, Vec<u8>)> {
        if body.len() < 17 {
            return None;
        }
        let ct_len = body.len() - 16;
        let ct = &body[..ct_len];
        let tag = &body[ct_len..];
        let nonce = self.record_nonce();
        let mut pt = match self.suite {
            TlsSuite::Aes128GcmSha256 | TlsSuite::Aes256GcmSha384 => {
                let aes = AesKey::from_slice(&self.key)?;
                aes_gcm_open(&aes, &nonce, hdr, ct, tag)?
            }
            TlsSuite::ChaCha20Poly1305Sha256 => {
                let mut k32 = [0u8; 32];
                k32.copy_from_slice(&self.key);
                chacha20_poly1305_open(&k32, &nonce, hdr, ct, tag)?
            }
        };
        self.seq = self.seq.checked_add(1)?;
        // Strip TLSInnerPlaintext zero padding from the end to find `ContentType`
        while pt.last() == Some(&0) {
            pt.pop();
        }
        let inner_type = pt.pop()?;
        Some((inner_type, pt))
    }

    fn key_update(&mut self) -> bool {
        let halg = self.suite.hash_alg();
        let Some(next_sec) =
            tls13_hkdf_expand_label(halg, &self.secret, b"traffic upd", b"", halg.output_len())
        else {
            return false;
        };
        if let Some(next) = Self::from_secret(self.suite, &next_sec) {
            *self = next;
            true
        } else {
            false
        }
    }
}

pub struct Tls13ClientSession {
    pub suite: TlsSuite,
    pub verify_result: i32,
    pub peer_leaf: Option<ParsedX509>,
    tx_app: TrafficKeys,
    rx_app: TrafficKeys,
    app_rx_buf: Vec<u8>,
    app_rx_pos: usize,
    hs_rx_buf: Vec<u8>,
    eof: bool,
}

fn read_tls_record<T: TlsTransport>(io: &mut T) -> Result<([u8; 5], Vec<u8>), TlsError> {
    let mut hdr = [0u8; 5];
    io.read_exact(&mut hdr)?;
    let len = u16::from_be_bytes([hdr[3], hdr[4]]) as usize;
    if len > 16384 + 256 {
        return Err(TlsError::Protocol);
    }
    let mut body = vec![0u8; len];
    io.read_exact(&mut body)?;
    Ok((hdr, body))
}

fn build_client_hello(
    client_random: &[u8; 32],
    session_id: &[u8; 32],
    sni_host: Option<&str>,
    x25519_pub: &[u8; 32],
    p256_pub: &[u8; 65],
) -> Vec<u8> {
    let mut exts = Vec::with_capacity(256);

    // 1. `server_name` (`0x0000`) — DNS names only (RFC 6066 §3 forbids IPv4/IPv6 literals in SNI)
    if let Some(host) = sni_host {
        if !host.is_empty()
            && host.len() <= 253
            && parse_ipv4_literal(host).is_none()
            && !host.contains(':')
        {
            let hbytes = host.as_bytes();
            let entry_len = 3 + hbytes.len();
            let ext_len = 2 + entry_len;
            exts.extend_from_slice(&0x0000u16.to_be_bytes());
            exts.extend_from_slice(&(ext_len as u16).to_be_bytes());
            exts.extend_from_slice(&(entry_len as u16).to_be_bytes());
            exts.push(0x00); // host_name
            exts.extend_from_slice(&(hbytes.len() as u16).to_be_bytes());
            exts.extend_from_slice(hbytes);
        }
    }

    // 2. `supported_groups` (`0x000a`): x25519 (0x001d), secp256r1 (0x0017)
    exts.extend_from_slice(&0x000au16.to_be_bytes());
    exts.extend_from_slice(&6u16.to_be_bytes());
    exts.extend_from_slice(&4u16.to_be_bytes());
    exts.extend_from_slice(&0x001du16.to_be_bytes());
    exts.extend_from_slice(&0x0017u16.to_be_bytes());

    // 3. `signature_algorithms` (`0x000d`)
    let sig_algs: [u16; 8] = [
        0x0403, // ecdsa_secp256r1_sha256
        0x0807, // ed25519
        0x0804, // rsa_pss_rsae_sha256
        0x0805, // rsa_pss_rsae_sha384
        0x0806, // rsa_pss_rsae_sha512
        0x0401, // rsa_pkcs1_sha256
        0x0501, // rsa_pkcs1_sha384
        0x0601, // rsa_pkcs1_sha512
    ];
    let sa_bytes_len = sig_algs.len() * 2;
    exts.extend_from_slice(&0x000du16.to_be_bytes());
    exts.extend_from_slice(&((2 + sa_bytes_len) as u16).to_be_bytes());
    exts.extend_from_slice(&(sa_bytes_len as u16).to_be_bytes());
    for sa in sig_algs {
        exts.extend_from_slice(&sa.to_be_bytes());
    }

    // 4. `supported_versions` (`0x002b`): TLS 1.3 (`0x0304`) exclusively
    exts.extend_from_slice(&0x002bu16.to_be_bytes());
    exts.extend_from_slice(&3u16.to_be_bytes());
    exts.push(2);
    exts.extend_from_slice(&0x0304u16.to_be_bytes());

    // 5. `psk_key_exchange_modes` (`0x002d`): `psk_dhe_ke` (`0x01`)
    exts.extend_from_slice(&0x002du16.to_be_bytes());
    exts.extend_from_slice(&2u16.to_be_bytes());
    exts.push(1);
    exts.push(0x01);

    // 6. `key_share` (`0x0033`): both `x25519` (32B) and `secp256r1` (65B)
    let ks_list_len = (4 + 32) + (4 + 65);
    exts.extend_from_slice(&0x0033u16.to_be_bytes());
    exts.extend_from_slice(&((2 + ks_list_len) as u16).to_be_bytes());
    exts.extend_from_slice(&(ks_list_len as u16).to_be_bytes());
    // x25519
    exts.extend_from_slice(&0x001du16.to_be_bytes());
    exts.extend_from_slice(&32u16.to_be_bytes());
    exts.extend_from_slice(x25519_pub);
    // secp256r1
    exts.extend_from_slice(&0x0017u16.to_be_bytes());
    exts.extend_from_slice(&65u16.to_be_bytes());
    exts.extend_from_slice(p256_pub);

    let mut body = Vec::with_capacity(128 + exts.len());
    body.extend_from_slice(&0x0303u16.to_be_bytes());
    body.extend_from_slice(client_random);
    body.push(32);
    body.extend_from_slice(session_id);
    // Cipher suites: TLS_AES_128_GCM_SHA256, TLS_AES_256_GCM_SHA384, TLS_CHACHA20_POLY1305_SHA256
    body.extend_from_slice(&6u16.to_be_bytes());
    body.extend_from_slice(&0x1301u16.to_be_bytes());
    body.extend_from_slice(&0x1302u16.to_be_bytes());
    body.extend_from_slice(&0x1303u16.to_be_bytes());
    // Legacy compression methods: null
    body.push(1);
    body.push(0);
    body.extend_from_slice(&(exts.len() as u16).to_be_bytes());
    body.extend_from_slice(&exts);

    let mut hs = Vec::with_capacity(4 + body.len());
    hs.push(1); // ClientHello
    let blen = body.len() as u32;
    hs.push(((blen >> 16) & 0xFF) as u8);
    hs.push(((blen >> 8) & 0xFF) as u8);
    hs.push((blen & 0xFF) as u8);
    hs.extend_from_slice(&body);
    hs
}

const HRR_RANDOM: [u8; 32] = [
    0xCF, 0x21, 0xAD, 0x74, 0xE5, 0x9A, 0x61, 0x11, 0xBE, 0x1D, 0x8C, 0x02, 0x1E, 0x65, 0xB8, 0x91,
    0xC2, 0xA2, 0x11, 0x16, 0x7A, 0xBB, 0x8C, 0x5E, 0x07, 0x9E, 0x09, 0xE2, 0xC8, 0xA8, 0x33, 0x9C,
];

fn parse_server_hello(hs: &[u8]) -> Result<(TlsSuite, u16, Vec<u8>), TlsError> {
    if hs.len() < 4 || hs[0] != 2 {
        return Err(TlsError::Protocol);
    }
    let mlen = ((hs[1] as usize) << 16) | ((hs[2] as usize) << 8) | (hs[3] as usize);
    if hs.len() != 4 + mlen || mlen < 38 {
        return Err(TlsError::Protocol);
    }
    let b = &hs[4..];
    if &b[..2] != &[0x03, 0x03] {
        return Err(TlsError::Protocol);
    }
    if &b[2..34] == &HRR_RANDOM {
        return Err(TlsError::Protocol);
    }
    let sid_len = b[34] as usize;
    if b.len() < 35 + sid_len + 5 {
        return Err(TlsError::Protocol);
    }
    let mut pos = 35 + sid_len;
    let suite_id = u16::from_be_bytes([b[pos], b[pos + 1]]);
    let suite = TlsSuite::from_id(suite_id).ok_or(TlsError::Protocol)?;
    if b[pos + 2] != 0 {
        return Err(TlsError::Protocol);
    }
    pos += 3;
    let exts_len = u16::from_be_bytes([b[pos], b[pos + 1]]) as usize;
    pos += 2;
    if pos + exts_len != b.len() {
        return Err(TlsError::Protocol);
    }
    let mut got_tls13 = false;
    let mut ks_group = 0u16;
    let mut ks_bytes = Vec::new();
    let end = pos + exts_len;
    while pos + 4 <= end {
        let etype = u16::from_be_bytes([b[pos], b[pos + 1]]);
        let elen = u16::from_be_bytes([b[pos + 2], b[pos + 3]]) as usize;
        pos += 4;
        if pos + elen > end {
            return Err(TlsError::Protocol);
        }
        let edata = &b[pos..pos + elen];
        pos += elen;
        if etype == 0x002b {
            if edata == &[0x03, 0x04] {
                got_tls13 = true;
            }
        } else if etype == 0x0033 {
            if edata.len() < 4 {
                return Err(TlsError::Protocol);
            }
            ks_group = u16::from_be_bytes([edata[0], edata[1]]);
            let klen = u16::from_be_bytes([edata[2], edata[3]]) as usize;
            if 4 + klen != edata.len() {
                return Err(TlsError::Protocol);
            }
            ks_bytes = edata[4..].to_vec();
        }
    }
    if !got_tls13 || ks_bytes.is_empty() {
        return Err(TlsError::Protocol);
    }
    Ok((suite, ks_group, ks_bytes))
}

fn parse_certificate_msg(body: &[u8]) -> Option<Vec<Vec<u8>>> {
    if body.len() < 4 {
        return None;
    }
    let ctx_len = body[0] as usize;
    if body.len() < 1 + ctx_len + 3 {
        return None;
    }
    let mut pos = 1 + ctx_len;
    let list_len = ((body[pos] as usize) << 16)
        | ((body[pos + 1] as usize) << 8)
        | (body[pos + 2] as usize);
    pos += 3;
    if pos + list_len != body.len() {
        return None;
    }
    let mut certs = Vec::new();
    let end = pos + list_len;
    while pos < end {
        if pos + 3 > end {
            return None;
        }
        let clen = ((body[pos] as usize) << 16)
            | ((body[pos + 1] as usize) << 8)
            | (body[pos + 2] as usize);
        pos += 3;
        if clen == 0 || pos + clen + 2 > end {
            return None;
        }
        certs.push(body[pos..pos + clen].to_vec());
        pos += clen;
        let ext_len = u16::from_be_bytes([body[pos], body[pos + 1]]) as usize;
        pos += 2;
        if pos + ext_len > end {
            return None;
        }
        pos += ext_len;
    }
    Some(certs)
}

fn map_tls13_sig_scheme(scheme: u16) -> Option<X509SigAlg> {
    match scheme {
        0x0403 => Some(X509SigAlg::EcdsaP256(DigestAlg::Sha256)),
        0x0503 => Some(X509SigAlg::EcdsaP256(DigestAlg::Sha384)),
        0x0807 => Some(X509SigAlg::Ed25519),
        0x0804 => Some(X509SigAlg::RsaPss(DigestAlg::Sha256)),
        0x0805 => Some(X509SigAlg::RsaPss(DigestAlg::Sha384)),
        0x0806 => Some(X509SigAlg::RsaPss(DigestAlg::Sha512)),
        0x0401 => Some(X509SigAlg::RsaPkcs1(DigestAlg::Sha256)),
        0x0501 => Some(X509SigAlg::RsaPkcs1(DigestAlg::Sha384)),
        0x0601 => Some(X509SigAlg::RsaPkcs1(DigestAlg::Sha512)),
        _ => None,
    }
}

fn pop_next_handshake_msg(buf: &mut Vec<u8>) -> Option<(u8, Vec<u8>, Vec<u8>)> {
    if buf.len() < 4 {
        return None;
    }
    let mtype = buf[0];
    let mlen = ((buf[1] as usize) << 16) | ((buf[2] as usize) << 8) | (buf[3] as usize);
    if buf.len() < 4 + mlen {
        return None;
    }
    let full = buf[..4 + mlen].to_vec();
    let body = buf[4..4 + mlen].to_vec();
    buf.drain(..4 + mlen);
    Some((mtype, body, full))
}

impl Tls13ClientSession {
    pub fn connect<T: TlsTransport>(
        io: &mut T,
        random_material: &[u8; 128],
        server_name: Option<&str>,
        verify_peer: bool,
        verify_host: bool,
        trusted_roots: &[ParsedX509],
        now_unix: Option<i64>,
    ) -> Result<Self, TlsError> {
        let mut client_random = [0u8; 32];
        let mut session_id = [0u8; 32];
        let mut x25519_priv = [0u8; 32];
        let mut p256_priv = [0u8; 32];
        client_random.copy_from_slice(&random_material[0..32]);
        session_id.copy_from_slice(&random_material[32..64]);
        x25519_priv.copy_from_slice(&random_material[64..96]);
        p256_priv.copy_from_slice(&random_material[96..128]);
        // Clamp P-256 private scalar strictly into `1 .. n - 1`
        p256_priv[0] &= 0x7F;
        if p256_priv == [0u8; 32] {
            p256_priv[31] = 1;
        }

        let x25519_pub = x25519_public_from_private(&x25519_priv);
        let p256_pub = p256_public_from_private(&p256_priv).ok_or(TlsError::Protocol)?;

        let ch_hs = build_client_hello(
            &client_random,
            &session_id,
            server_name,
            &x25519_pub,
            &p256_pub,
        );
        let mut ch_rec = Vec::with_capacity(5 + ch_hs.len());
        ch_rec.push(22);
        ch_rec.extend_from_slice(&0x0301u16.to_be_bytes());
        ch_rec.extend_from_slice(&(ch_hs.len() as u16).to_be_bytes());
        ch_rec.extend_from_slice(&ch_hs);
        io.write_all(&ch_rec)?;

        // Read ServerHello (skipping any dummy ChangeCipherSpec)
        let sh_hs = loop {
            let (hdr, body) = read_tls_record(io)?;
            match hdr[0] {
                20 => continue,
                21 => {
                    let desc = body.get(1).copied().unwrap_or(0);
                    return Err(TlsError::Alert(desc));
                }
                22 => break body,
                _ => return Err(TlsError::Protocol),
            }
        };

        let (suite, ks_group, peer_ks) = parse_server_hello(&sh_hs)?;
        let shared_secret: [u8; 32] = match ks_group {
            0x001d => {
                if peer_ks.len() != 32 {
                    return Err(TlsError::Protocol);
                }
                let mut pk = [0u8; 32];
                pk.copy_from_slice(&peer_ks);
                let ss = x25519_scalarmult(&x25519_priv, &pk);
                if ct_eq(&ss, &[0u8; 32]) {
                    return Err(TlsError::Protocol);
                }
                ss
            }
            0x0017 => p256_ecdh(&p256_priv, &peer_ks).ok_or(TlsError::Protocol)?,
            _ => return Err(TlsError::Protocol),
        };

        let halg = suite.hash_alg();
        let hlen = halg.output_len();
        let zeroes = vec![0u8; hlen];
        let empty_hash = digest_oneshot(halg, b"");

        let early_secret = hkdf_extract(halg, &zeroes, &zeroes);
        let derived_0 = tls13_hkdf_expand_label(halg, &early_secret, b"derived", &empty_hash, hlen)
            .ok_or(TlsError::Protocol)?;
        let handshake_secret = hkdf_extract(halg, &derived_0, &shared_secret);

        let mut transcript = DigestState::new(halg);
        transcript.update(&ch_hs);
        transcript.update(&sh_hs);
        let th_sh = transcript.clone().finalize_vec();

        let c_hs_sec =
            tls13_hkdf_expand_label(halg, &handshake_secret, b"c hs traffic", &th_sh, hlen)
                .ok_or(TlsError::Protocol)?;
        let s_hs_sec =
            tls13_hkdf_expand_label(halg, &handshake_secret, b"s hs traffic", &th_sh, hlen)
                .ok_or(TlsError::Protocol)?;
        let mut c_hs_keys =
            TrafficKeys::from_secret(suite, &c_hs_sec).ok_or(TlsError::Protocol)?;
        let mut s_hs_keys =
            TrafficKeys::from_secret(suite, &s_hs_sec).ok_or(TlsError::Protocol)?;

        let mut hs_buf = Vec::new();
        let mut got_ee = false;
        let mut cert_requested = false;
        let mut cert_req_ctx = Vec::new();
        let mut server_certs: Vec<Vec<u8>> = Vec::new();
        let mut peer_leaf: Option<ParsedX509> = None;
        let mut got_cv = false;
        let mut got_sfin = false;
        let mut verify_result = X509_V_OK;

        while !got_sfin {
            while let Some((mtype, mbody, mfull)) = pop_next_handshake_msg(&mut hs_buf) {
                match mtype {
                    8 => {
                        if got_ee {
                            return Err(TlsError::Protocol);
                        }
                        got_ee = true;
                        transcript.update(&mfull);
                    }
                    13 => {
                        if !got_ee || cert_requested || !server_certs.is_empty() {
                            return Err(TlsError::Protocol);
                        }
                        if mbody.is_empty() {
                            return Err(TlsError::Protocol);
                        }
                        let clen = mbody[0] as usize;
                        if mbody.len() < 1 + clen {
                            return Err(TlsError::Protocol);
                        }
                        cert_req_ctx = mbody[1..1 + clen].to_vec();
                        cert_requested = true;
                        transcript.update(&mfull);
                    }
                    11 => {
                        if !got_ee || !server_certs.is_empty() {
                            return Err(TlsError::Protocol);
                        }
                        let certs = parse_certificate_msg(&mbody).ok_or(TlsError::Protocol)?;
                        if certs.is_empty() {
                            return Err(TlsError::Verify(X509_V_ERR_CERT_SIGNATURE_FAILURE));
                        }
                        let leaf = parse_x509_der(&certs[0])
                            .ok_or(TlsError::Verify(X509_V_ERR_CERT_SIGNATURE_FAILURE))?;
                        let host_for_check = if verify_host { server_name } else { None };
                        if let Err(verr) =
                            verify_x509_chain(&certs, trusted_roots, host_for_check, now_unix)
                        {
                            verify_result = verr;
                            if verify_peer {
                                return Err(TlsError::Verify(verr));
                            }
                        }
                        peer_leaf = Some(leaf);
                        server_certs = certs;
                        transcript.update(&mfull);
                    }
                    15 => {
                        if server_certs.is_empty() || got_cv || mbody.len() < 4 {
                            return Err(TlsError::Protocol);
                        }
                        let scheme = u16::from_be_bytes([mbody[0], mbody[1]]);
                        let slen = u16::from_be_bytes([mbody[2], mbody[3]]) as usize;
                        if 4 + slen != mbody.len() {
                            return Err(TlsError::Protocol);
                        }
                        let sig = &mbody[4..];
                        let salg = map_tls13_sig_scheme(scheme)
                            .ok_or(TlsError::Verify(X509_V_ERR_CERT_SIGNATURE_FAILURE))?;
                        let th_before_cv = transcript.clone().finalize_vec();
                        let mut cv_input = Vec::with_capacity(64 + 34 + th_before_cv.len());
                        cv_input.extend_from_slice(&[0x20u8; 64]);
                        cv_input.extend_from_slice(b"TLS 1.3, server CertificateVerify\x00");
                        cv_input.extend_from_slice(&th_before_cv);

                        let leaf = peer_leaf.as_ref().ok_or(TlsError::Protocol)?;
                        if !verify_signature_with_pubkey(&leaf.pub_key, salg, &cv_input, sig) {
                            return Err(TlsError::Verify(X509_V_ERR_CERT_SIGNATURE_FAILURE));
                        }
                        got_cv = true;
                        transcript.update(&mfull);
                    }
                    20 => {
                        if !got_cv || mbody.len() != hlen {
                            return Err(TlsError::Protocol);
                        }
                        let th_before_sfin = transcript.clone().finalize_vec();
                        let s_fin_key =
                            tls13_hkdf_expand_label(halg, &s_hs_sec, b"finished", b"", hlen)
                                .ok_or(TlsError::Protocol)?;
                        let expected_vd = hmac_oneshot(halg, &s_fin_key, &th_before_sfin);
                        if !ct_eq(&mbody, &expected_vd) {
                            return Err(TlsError::Protocol);
                        }
                        transcript.update(&mfull);
                        got_sfin = true;
                        break;
                    }
                    _ => return Err(TlsError::Protocol),
                }
            }
            if got_sfin {
                break;
            }
            let (hdr, body) = read_tls_record(io)?;
            match hdr[0] {
                20 => continue,
                21 => {
                    let desc = body.get(1).copied().unwrap_or(0);
                    return Err(TlsError::Alert(desc));
                }
                23 => {
                    let (itype, pt) = s_hs_keys.open_record(&hdr, &body).ok_or(TlsError::Protocol)?;
                    match itype {
                        22 => hs_buf.extend_from_slice(&pt),
                        21 => {
                            let desc = pt.get(1).copied().unwrap_or(0);
                            return Err(TlsError::Alert(desc));
                        }
                        _ => return Err(TlsError::Protocol),
                    }
                }
                _ => return Err(TlsError::Protocol),
            }
        }

        // Derive Master Secret & Application Traffic Secrets at Server Finished (`th_sfin`)
        let th_sfin = transcript.clone().finalize_vec();
        let derived_1 =
            tls13_hkdf_expand_label(halg, &handshake_secret, b"derived", &empty_hash, hlen)
                .ok_or(TlsError::Protocol)?;
        let master_secret = hkdf_extract(halg, &derived_1, &zeroes);
        let c_ap_sec =
            tls13_hkdf_expand_label(halg, &master_secret, b"c ap traffic", &th_sfin, hlen)
                .ok_or(TlsError::Protocol)?;
        let s_ap_sec =
            tls13_hkdf_expand_label(halg, &master_secret, b"s ap traffic", &th_sfin, hlen)
                .ok_or(TlsError::Protocol)?;

        let tx_app = TrafficKeys::from_secret(suite, &c_ap_sec).ok_or(TlsError::Protocol)?;
        let rx_app = TrafficKeys::from_secret(suite, &s_ap_sec).ok_or(TlsError::Protocol)?;

        // Send dummy ChangeCipherSpec + optional empty Client Certificate + Client Finished
        let mut flight = Vec::new();
        flight.extend_from_slice(&[20u8, 0x03, 0x03, 0x00, 0x01, 0x01]);

        if cert_requested {
            let mut cc_body = Vec::with_capacity(1 + cert_req_ctx.len() + 3);
            cc_body.push(cert_req_ctx.len() as u8);
            cc_body.extend_from_slice(&cert_req_ctx);
            cc_body.extend_from_slice(&[0, 0, 0]); // empty certificate_list
            let mut cc_hs = Vec::with_capacity(4 + cc_body.len());
            cc_hs.push(11);
            let clen = cc_body.len() as u32;
            cc_hs.push(((clen >> 16) & 0xFF) as u8);
            cc_hs.push(((clen >> 8) & 0xFF) as u8);
            cc_hs.push((clen & 0xFF) as u8);
            cc_hs.extend_from_slice(&cc_body);
            transcript.update(&cc_hs);
            let rec = c_hs_keys.seal_record(22, &cc_hs).ok_or(TlsError::Protocol)?;
            flight.extend_from_slice(&rec);
        }

        let th_before_cfin = transcript.finalize_vec();
        let c_fin_key = tls13_hkdf_expand_label(halg, &c_hs_sec, b"finished", b"", hlen)
            .ok_or(TlsError::Protocol)?;
        let c_vd = hmac_oneshot(halg, &c_fin_key, &th_before_cfin);
        let mut cfin_hs = Vec::with_capacity(4 + c_vd.len());
        cfin_hs.push(20);
        let vlen = c_vd.len() as u32;
        cfin_hs.push(((vlen >> 16) & 0xFF) as u8);
        cfin_hs.push(((vlen >> 8) & 0xFF) as u8);
        cfin_hs.push((vlen & 0xFF) as u8);
        cfin_hs.extend_from_slice(&c_vd);
        let fin_rec = c_hs_keys
            .seal_record(22, &cfin_hs)
            .ok_or(TlsError::Protocol)?;
        flight.extend_from_slice(&fin_rec);
        io.write_all(&flight)?;

        Ok(Self {
            suite,
            verify_result,
            peer_leaf,
            tx_app,
            rx_app,
            app_rx_buf: Vec::new(),
            app_rx_pos: 0,
            hs_rx_buf: hs_buf,
            eof: false,
        })
    }

    pub fn write_app_data<T: TlsTransport>(
        &mut self,
        io: &mut T,
        data: &[u8],
    ) -> Result<usize, TlsError> {
        if data.is_empty() {
            return Ok(0);
        }
        let mut sent = 0usize;
        while sent < data.len() {
            let chunk = &data[sent..(sent + 16384).min(data.len())];
            let rec = self
                .tx_app
                .seal_record(23, chunk)
                .ok_or(TlsError::Protocol)?;
            io.write_all(&rec)?;
            sent += chunk.len();
        }
        Ok(sent)
    }

    pub fn read_app_data<T: TlsTransport>(
        &mut self,
        io: &mut T,
        out: &mut [u8],
    ) -> Result<usize, TlsError> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            if self.app_rx_pos < self.app_rx_buf.len() {
                let avail = self.app_rx_buf.len() - self.app_rx_pos;
                let take = avail.min(out.len());
                out[..take]
                    .copy_from_slice(&self.app_rx_buf[self.app_rx_pos..self.app_rx_pos + take]);
                self.app_rx_pos += take;
                if self.app_rx_pos >= self.app_rx_buf.len() {
                    self.app_rx_buf.clear();
                    self.app_rx_pos = 0;
                }
                return Ok(take);
            }
            if self.eof {
                return Ok(0);
            }
            let (hdr, body) = match read_tls_record(io) {
                Ok(pair) => pair,
                Err(TlsError::Io) if self.app_rx_pos >= self.app_rx_buf.len() => {
                    return Err(TlsError::Io);
                }
                Err(e) => return Err(e),
            };
            match hdr[0] {
                20 => continue,
                21 => {
                    let desc = body.get(1).copied().unwrap_or(0);
                    if desc == 0 {
                        self.eof = true;
                        return Ok(0);
                    }
                    return Err(TlsError::Alert(desc));
                }
                23 => {
                    let (itype, pt) = self
                        .rx_app
                        .open_record(&hdr, &body)
                        .ok_or(TlsError::Protocol)?;
                    match itype {
                        23 => {
                            if !pt.is_empty() {
                                self.app_rx_buf.extend_from_slice(&pt);
                            }
                        }
                        22 => {
                            // Post-handshake messages: `NewSessionTicket` (`4`) or `KeyUpdate` (`24`)
                            self.hs_rx_buf.extend_from_slice(&pt);
                            while let Some((mtype, mbody, _)) =
                                pop_next_handshake_msg(&mut self.hs_rx_buf)
                            {
                                match mtype {
                                    4 => {} // NewSessionTicket: ignore cleanly
                                    24 => {
                                        let req_peer = mbody.first().copied() == Some(1);
                                        if !self.rx_app.key_update() {
                                            return Err(TlsError::Protocol);
                                        }
                                        if req_peer {
                                            let ku_msg = [24u8, 0, 0, 1, 0];
                                            let rec = self
                                                .tx_app
                                                .seal_record(22, &ku_msg)
                                                .ok_or(TlsError::Protocol)?;
                                            io.write_all(&rec)?;
                                            if !self.tx_app.key_update() {
                                                return Err(TlsError::Protocol);
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        21 => {
                            let desc = pt.get(1).copied().unwrap_or(0);
                            if desc == 0 {
                                self.eof = true;
                                return Ok(0);
                            }
                            return Err(TlsError::Alert(desc));
                        }
                        _ => return Err(TlsError::Protocol),
                    }
                }
                _ => return Err(TlsError::Protocol),
            }
        }
    }

    pub fn shutdown<T: TlsTransport>(&mut self, io: &mut T) -> Result<(), TlsError> {
        let alert = [1u8, 0u8]; // warning(1), close_notify(0)
        if let Some(rec) = self.tx_app.seal_record(21, &alert) {
            let _ = io.write_all(&rec);
        }
        self.eof = true;
        Ok(())
    }

    pub fn cipher_name(&self) -> &'static str {
        match self.suite {
            TlsSuite::Aes128GcmSha256 => "TLS_AES_128_GCM_SHA256\0",
            TlsSuite::Aes256GcmSha384 => "TLS_AES_256_GCM_SHA384\0",
            TlsSuite::ChaCha20Poly1305Sha256 => "TLS_CHACHA20_POLY1305_SHA256\0",
        }
    }
}
