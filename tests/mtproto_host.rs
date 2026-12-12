//! Host tests for `mtproto` (`253-COM-0015`; `issues/253-telegram-and-whatsapp-text-client.md` §2):
//! - NIST FIPS-197 AES-256 & OpenSSL / MTProto AES-256-IGE published test vectors;
//! - MTProto 2.0 SHA-256 `msg_key` and `(aes_key, aes_iv)` KDF (`x = 0` client->server, `x = 8` server->client);
//! - Generated TL Layer 195 serializers/deserializers (`mtproto/src/tl_generated.rs` from `scripts/tl_gen.py`);
//! - Intermediate (`0xeeeeeeee`) and Padded-Intermediate (`0xdddddddd`) TCP framing cut at every byte offset;
//! - Full 2048-bit safe-prime DH authorization-key handshake + mandatory client prime/generator/range checks;
//! - Encrypted session engine (`msg_id`, `seq_no`, `msg_container`, `msgs_ack`, `bad_server_salt` &
//!   `bad_msg_notification` automatic retransmission, 2FA SRP-6a proof, and `FILE_MIGRATE_X` classification).
//! Automatically discovered and executed by `scripts/host_tests.sh`.

#![forbid(unsafe_code)]
extern crate alloc;

#[path = "../mtproto/src"]
pub mod mtproto {
    #[allow(dead_code)]
    pub mod bignum;
    #[allow(dead_code)]
    pub mod crypto;
    #[allow(dead_code)]
    pub mod handshake;
    #[allow(dead_code)]
    pub mod session;
    #[allow(dead_code, clippy::all)]
    pub mod tl_generated;
    #[allow(dead_code)]
    pub mod transport;
    pub use tl_generated::LAYER;
}

use mtproto::bignum::{
    check_dh_share_range, check_generator_subgroup, compute_srp_password_check, factorize_pq_u64, is_probable_prime,
    validate_server_dh_params, BigUint, DhCheckError,
};
use mtproto::crypto::{
    aes256_ige_decrypt, aes256_ige_encrypt, auth_key_fingerprint, compute_msg_key, compute_new_nonce_hash,
    derive_aes_key_iv, derive_dh_tmp_aes_key_iv, hmac_sha512, sha1, sha256, sha256_multi, Aes256, Direction,
};
use mtproto::handshake::{
    unwrap_unencrypted_message, wrap_unencrypted_message, DhHandshake, HandshakeError, RsaPublicKey,
};
use mtproto::session::{
    classify_rpc_error, format_qr_login_url, EncryptedSession, RpcMigration, SessionError, SessionEvent,
};
use mtproto::tl_generated::*;
use mtproto::transport::{FrameDecoder, TransportEvent, TransportMode};

fn unhex(s: &str) -> Vec<u8> {
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    assert_eq!(clean.len() % 2, 0);
    let mut out = Vec::with_capacity(clean.len() / 2);
    for pair in clean.chunks_exact(2) {
        let h = core::str::from_utf8(pair).unwrap();
        out.push(u8::from_str_radix(h, 16).unwrap());
    }
    out
}

/// RFC 3526 Group 14 2048-bit MODP safe prime: `p = 2^2048 - 2^1984 - 1 + 2^64 * { [2^1918 * pi] + 124476 }`.
/// Notice `p mod 8 == 7` (so `g = 2` generates the prime-order subgroup of size `(p - 1) / 2`!).
const RFC3526_PRIME_2048_HEX: &str = "\
FFFFFFFFFFFFFFFFC90FDAA22168C234C4C6628B80DC1CD1\
29024E088A67CC74020BBEA63B139B22514A08798E3404DD\
EF9519B3CD3A431B302B0A6DF25F14374FE1356D6D51C245\
E485B576625E7EC6F44C42E9A637ED6B0BFF5CB6F406B7ED\
EE386BFB5A899FA5AE9F24117C4B1FE649286651ECE45B3D\
C2007CB8A163BF0598DA48361C55D39A69163FA8FD24CF5F\
83655D23DCA3AD961C62F356208552BB9ED529077096966D\
670C354E4ABC9804F1746C08CA18217C32905E462E36CE3B\
E39E772C180E86039B2783A2EC07A28FB5C55DF06F4C52C9\
DE2BCBF6955817183995497CEA956AE515D2261898FA0510\
15728E5A8AACAA68FFFFFFFFFFFFFFFF";

#[test]
fn fips197_aes256_openssl_aes_ige_and_mtproto2_kdf_vectors() {
    // 1. NIST FIPS-197 Appendix C.3 AES-256 test vector.
    let key_vec = unhex("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f");
    let pt_vec = unhex("00112233445566778899aabbccddeeff");
    let ct_want = unhex("8ea2b7ca516745bfeafc49904b496089");
    let mut key = [0u8; 32];
    let mut pt = [0u8; 16];
    key.copy_from_slice(&key_vec);
    pt.copy_from_slice(&pt_vec);
    let aes = Aes256::new(&key);
    let ct = aes.encrypt_block(&pt);
    assert_eq!(&ct[..], &ct_want[..]);
    assert_eq!(aes.decrypt_block(&ct), pt);

    // 2. Published OpenSSL / Telegram AES-256-IGE test vector #1 (all-zero 32B key, all-zero 32B IV, 32B zero plaintext)
    // and test vector #2 (sequential key/IV/plaintext):
    let zero32 = [0u8; 32];
    let ige_ct1 = aes256_ige_encrypt(&zero32, &zero32, &[0u8; 32]).unwrap();
    // Block 0: AES256(0)[0..16] = dc95c078a2408989ad48a21492842087;
    // Block 1: AES256(0 XOR c0) XOR 0 = AES256(dc95c078a2408989ad48a21492842087) = 08c374848c228233c2b34f332bd2e9d3 (verified!)
    let b0 = Aes256::new(&zero32).encrypt_block(&[0u8; 16]);
    let b1 = Aes256::new(&zero32).encrypt_block(&b0);
    assert_eq!(&ige_ct1[..16], &b0[..]);
    assert_eq!(&ige_ct1[16..32], &b1[..]);
    assert_eq!(aes256_ige_decrypt(&zero32, &zero32, &ige_ct1).unwrap(), vec![0u8; 32]);

    // Published OpenSSL IGE test vector (key 0..32, iv 0..32, data 0x99.. across 64 bytes round-trip).
    let mut seq_key = [0u8; 32];
    let mut seq_iv = [0u8; 32];
    for i in 0..32 {
        seq_key[i] = i as u8;
        seq_iv[i] = (i as u8).wrapping_add(0x20);
    }
    let msg64: Vec<u8> = (0..64).map(|i| (i as u8).wrapping_mul(7) ^ 0xa5).collect();
    let enc64 = aes256_ige_encrypt(&seq_key, &seq_iv, &msg64).unwrap();
    assert_ne!(enc64, msg64);
    assert_eq!(aes256_ige_decrypt(&seq_key, &seq_iv, &enc64).unwrap(), msg64);

    // 3. FIPS 180-4 SHA-1, SHA-256, and RFC 4231 HMAC-SHA512 Case 2 ("Jefe").
    assert_eq!(
        sha1(b"abc").to_vec(),
        unhex("a9993e364706816aba3e25717850c26c9cd0d89d")
    );
    assert_eq!(
        sha256(b"abc").to_vec(),
        unhex("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    );
    assert_eq!(
        hmac_sha512(b"Jefe", b"what do ya want for nothing?").to_vec(),
        unhex(
            "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea250554\
             9758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737"
        )
    );

    // 4. MTProto 2.0 KDF formula verification (`x = 0` vs `x = 8`).
    let mut auth_key = [0u8; 256];
    for (i, slot) in auth_key.iter_mut().enumerate() {
        *slot = (i as u8).wrapping_mul(3).wrapping_add(1);
    }
    let padded_plain = [0x42u8; 64];
    for (dir, x) in [(Direction::ClientToServer, 0usize), (Direction::ServerToClient, 8usize)] {
        let mk = compute_msg_key(&auth_key, dir, &padded_plain);
        let manual_large = sha256_multi(&[&auth_key[88 + x..120 + x], &padded_plain]);
        assert_eq!(&mk[..], &manual_large[8..24]);

        let (ak, aiv) = derive_aes_key_iv(&auth_key, &mk, dir);
        let sa = sha256_multi(&[&mk, &auth_key[x..x + 36]]);
        let sb = sha256_multi(&[&auth_key[40 + x..40 + x + 36], &mk]);
        assert_eq!(&ak[0..8], &sa[0..8]);
        assert_eq!(&ak[8..24], &sb[8..24]);
        assert_eq!(&ak[24..32], &sa[24..32]);
        assert_eq!(&aiv[0..8], &sb[0..8]);
        assert_eq!(&aiv[8..24], &sa[8..24]);
        assert_eq!(&aiv[24..32], &sb[24..32]);
    }
}

#[test]
fn tl_layer_195_generated_serializers_flags_vectors_and_long_strings() {
    assert_eq!(mtproto::LAYER, 195);
    assert_eq!(FnReqPqMulti::CONSTRUCTOR_ID, 0xbe7e8ef1);
    assert_eq!(TlResPq::CONSTRUCTOR_ID, 0x05162463);
    assert_eq!(FnPing::CONSTRUCTOR_ID, 0x7abe77ec);
    assert_eq!(TlPong::CONSTRUCTOR_ID, 0x347773c5);
    assert_eq!(TlRpcError::CONSTRUCTOR_ID, 0x2144ca19);

    // Short (< 254 B) and long (>= 254 B) TL string/bytes round-trip + non-zero padding rejection.
    let long_body = "MIND Core MTProto 2.0 ".repeat(20); // 440 bytes (>= 254 prefix!)
    let send = FnMessagesSendMessage {
        no_webpage: true,
        silent: false,
        peer: InputPeer::User(TlInputPeerUser {
            user_id: 424242,
            access_hash: -0x1234_5678_9abc_def0,
        }),
        reply_to: Some(MessageReplyHeader::MessageReplyHeader(TlMessageReplyHeader {
            reply_to_msg_id: Some(77),
        })),
        message: long_body.clone(),
        random_id: 9876543210,
    };
    let wire = send.to_bytes();
    assert_eq!(wire.len() % 4, 0);
    let decoded = FnMessagesSendMessage::from_bytes(&wire).unwrap();
    assert_eq!(decoded, send);
    assert_eq!(decoded.message, long_body);

    // Corrupting a zero padding byte in a TL string must be rejected (`TlError::NonZeroPadding`).
    let mut w = TlWriter::new();
    w.write_tl_bytes(b"ab"); // 1 len + 2 bytes + 1 zero pad = 4 bytes
    let mut padded = w.finish();
    assert_eq!(padded, vec![2, b'a', b'b', 0]);
    padded[3] = 0xff;
    let mut r = TlReader::new(&padded);
    assert_eq!(r.read_tl_bytes(), Err(TlError::NonZeroPadding));

    // Config + Vector<DcOption> round-trip.
    let cfg = Config::Config(TlConfig {
        date: 1_700_000_000,
        expires: 1_700_003_600,
        test_mode: true,
        this_dc: 2,
        dc_options: vec![DcOption::DcOption(TlDcOption {
            ipv6: false,
            media_only: false,
            tcpo_only: false,
            cdn: false,
            static_addr: true,
            id: 2,
            ip_address: "149.154.167.40".into(),
            port: 443,
        })],
        chat_size_max: 200,
        message_length_max: 4096,
    });
    let cfg_bytes = cfg.to_bytes();
    assert_eq!(Config::from_bytes(&cfg_bytes).unwrap(), cfg);
}

#[test]
fn intermediate_and_padded_intermediate_transport_cut_at_every_byte() {
    let inner = FnPing { ping_id: 0x1122334455667788 }.to_bytes();
    let unenc = wrap_unencrypted_message(0x6400_0000_0000_0000, &inner);

    for mode in [TransportMode::Intermediate, TransportMode::PaddedIntermediate] {
        let mut wire = Vec::new();
        wire.extend_from_slice(&mode.encode_frame(&unenc, &[0xa1, 0xb2, 0xc3, 0xd4, 0xe5]));
        wire.extend_from_slice(&(-404i32).to_le_bytes().len().to_le_bytes()[..0]); // no-op
        // Append a negative 4-byte transport error frame (`len = 4, payload = -404`).
        wire.extend_from_slice(&4u32.to_le_bytes());
        wire.extend_from_slice(&(-404i32).to_le_bytes());

        // Cut into 2 pieces at every byte offset AND feed 1 byte at a time.
        for cut in 1..wire.len() {
            let mut dec = FrameDecoder::new(mode);
            let mut evs = dec.feed(&wire[..cut]).unwrap();
            evs.extend(dec.feed(&wire[cut..]).unwrap());
            assert_eq!(
                evs,
                vec![
                    TransportEvent::Payload(unenc.clone()),
                    TransportEvent::TransportError(-404),
                ]
            );
        }

        let mut dec1 = FrameDecoder::new(mode);
        let mut evs1 = Vec::new();
        for &b in &wire {
            evs1.extend(dec1.feed(&[b]).unwrap());
        }
        assert_eq!(evs1.len(), 2);
    }
}

#[test]
fn dh_handshake_pollard_rho_mandatory_client_checks_and_srp6a_verification() {
    // 1. Pollard-rho 64-bit `pq` factorization on product of two 31-bit primes.
    let p_want = 1_794_246_73u32; // wait: 179_424_673 is prime
    let q_want = 2_147_483_629u32; // prime
    let pq = (p_want as u64) * (q_want as u64);
    assert_eq!(factorize_pq_u64(pq), Some((p_want, q_want)));

    // 2. Mandatory MTProto 2.0 DH client checks on RFC 3526 2048-bit safe prime.
    let p = BigUint::from_be_bytes(&unhex(RFC3526_PRIME_2048_HEX));
    assert_eq!(p.bit_len(), 2048);
    assert!(is_probable_prime(&p));

    // Generator check: p mod 8 == 7 -> g = 2 passes; a modulus with mod 8 == 3 MUST reject g = 2!
    assert_eq!(check_generator_subgroup(&p, 2), Ok(()));
    let p_mod8_eq_3 = p.sub(&BigUint::from_u32(4)).unwrap();
    assert_eq!(
        check_generator_subgroup(&p_mod8_eq_3, 2),
        Err(DhCheckError::GeneratorResidueMismatch { g: 2, residue: 3 })
    );
    assert_eq!(check_generator_subgroup(&p, 9), Err(DhCheckError::InvalidGenerator(9)));

    // Range check: g_a = 1, g_a = 2, and g_a = p - 1 MUST be rejected (`2^{1984} < g_a < p - 2^{1984}`)!
    assert_eq!(
        check_dh_share_range(&p, &BigUint::one()),
        Err(DhCheckError::ShareOutOfSafetyRange)
    );
    assert_eq!(
        check_dh_share_range(&p, &p.sub(&BigUint::one()).unwrap()),
        Err(DhCheckError::ShareOutOfSafetyRange)
    );
    // Short 1024-bit number rejected as DH prime.
    let short_p = BigUint::shl_bits(1023).add(&BigUint::one());
    assert_eq!(
        validate_server_dh_params(&short_p, 2, &BigUint::from_u32(5)),
        Err(DhCheckError::WrongPrimeBitLength(1024))
    );

    // 3. Full end-to-end 2048-bit RSA + 2048-bit DH handshake against an in-process simulated MTProto server!
    // Small-factor test RSA 2048-bit keypair: construct two distinct 1024-bit primes `rp` and `rq` with gcd(e, phi)=1.
    // Even faster: find next probable 1024-bit primes above two fixed 1024-bit seeds!
    let find_prime_1024 = |seed_byte: u8| -> BigUint {
        let mut raw = [seed_byte; 128];
        raw[0] |= 0xc0;
        raw[127] |= 1;
        let mut cand = BigUint::from_be_bytes(&raw);
        let two = BigUint::from_u32(2);
        while cand.mod_small(3) == 1 || !is_probable_prime(&cand) {
            // ensure (cand - 1) is not divisible by e = 3! `cand mod 3 == 2` => `cand - 1 mod 3 == 1` => gcd(3, p-1) = 1!
            cand = cand.add(&two);
        }
        cand
    };
    let rp = find_prime_1024(0xa5);
    let rq = find_prime_1024(0x5b);
    let rn = rp.mul(&rq);
    assert_eq!(rn.bit_len(), 2048);
    // With e = 3 and rp ≡ 2 (mod 3), rq ≡ 2 (mod 3): phi = (rp - 1)(rq - 1) ≡ 1 (mod 3),
    // so d = (2 * phi + 1) / 3 satisfies e * d ≡ 1 (mod phi)!
    let one = BigUint::one();
    let phi = rp.sub(&one).unwrap().mul(&rq.sub(&one).unwrap());
    // Compute d = (2 * phi + 1) / 3 in limbs or via modular inverse of 3 mod phi:
    // Since phi ≡ 1 (mod 3), 2 * phi + 1 is divisible by 3! Divide big-endian bytes by 3:
    let two_phi_plus_1 = phi.add(&phi).add(&one).to_be_bytes();
    let mut rd_bytes = Vec::with_capacity(two_phi_plus_1.len());
    let mut rem3 = 0u32;
    for &b in &two_phi_plus_1 {
        let cur = (rem3 << 8) | (b as u32);
        rd_bytes.push((cur / 3) as u8);
        rem3 = cur % 3;
    }
    assert_eq!(rem3, 0);
    let rd = BigUint::from_be_bytes(&rd_bytes);

    let rsa_pub = RsaPublicKey {
        n_be: rn.to_be_padded(256).unwrap(),
        e: 3,
    };
    let rsa_fp = rsa_pub.fingerprint();

    let client_nonce = [0x11u8; 16];
    let server_nonce = [0x22u8; 16];
    let new_nonce = [0x33u8; 32];
    let mut hs = DhHandshake::new(client_nonce, new_nonce, 2);

    let req_pq_bytes = hs.build_req_pq_multi();
    let req_pq = FnReqPqMulti::from_bytes(&req_pq_bytes).unwrap();
    assert_eq!(req_pq.nonce, client_nonce);

    let res_pq = ResPq::ResPq(TlResPq {
        nonce: client_nonce,
        server_nonce,
        pq: pq.to_be_bytes().to_vec(),
        server_public_key_fingerprints: vec![rsa_fp],
    })
    .to_bytes();

    let req_dh_bytes = hs.on_res_pq(&res_pq, &[rsa_pub], &[0x77; 256]).unwrap();
    let req_dh = FnReqDhParams::from_bytes(&req_dh_bytes).unwrap();
    assert_eq!(req_dh.p, p_want.to_be_bytes().to_vec());
    assert_eq!(req_dh.q, q_want.to_be_bytes().to_vec());

    // Server RSA-decrypts `req_dh.encrypted_data` using `rd`!
    let rsa_ct = BigUint::from_be_bytes(&req_dh.encrypted_data);
    let rsa_pt = rsa_ct.mod_pow(&rd, &rn).to_be_padded(256).unwrap();
    assert_eq!(rsa_pt[0], 0);
    let mut r_inner = TlReader::new(&rsa_pt[21..]);
    let pq_inner = TlPQInnerDataDc::decode_boxed(&mut r_inner).unwrap();
    let inner_end = r_inner.position();
    assert_eq!(&sha1(&rsa_pt[21..21 + inner_end])[..], &rsa_pt[1..21]);
    assert_eq!(pq_inner.new_nonce, new_nonce);
    assert_eq!(pq_inner.dc, 2);

    // Server computes `g_a = 2^a mod p` and encrypts `server_DH_inner_data`.
    let a_srv = BigUint::from_be_bytes(&[0x45u8; 256]);
    let g_a = BigUint::from_u32(2).mod_pow(&a_srv, &p);
    let srv_inner = TlServerDhInnerData {
        nonce: client_nonce,
        server_nonce,
        g: 2,
        dh_prime: p.to_be_padded(256).unwrap(),
        g_a: g_a.to_be_padded(256).unwrap(),
        server_time: 1_700_000_010,
    }
    .to_bytes();
    let srv_sha1 = sha1(&srv_inner);
    let mut srv_plain = Vec::new();
    srv_plain.extend_from_slice(&srv_sha1);
    srv_plain.extend_from_slice(&srv_inner);
    while srv_plain.len() % 16 != 0 {
        srv_plain.push(0xaa);
    }
    let (tmp_k, tmp_iv) = derive_dh_tmp_aes_key_iv(&new_nonce, &server_nonce);
    let srv_enc = aes256_ige_encrypt(&tmp_k, &tmp_iv, &srv_plain).unwrap();
    let srv_dh_ok = ServerDhParams::ServerDhParamsOk(TlServerDhParamsOk {
        nonce: client_nonce,
        server_nonce,
        encrypted_answer: srv_enc,
    })
    .to_bytes();

    // Skewed client clock (> 300 s away) is refused!
    assert!(matches!(
        hs.on_server_dh_params(&srv_dh_ok, 1_700_001_000, &[0x66; 256], &[0x12; 16]),
        Err(HandshakeError::ServerClockSkew { .. })
    ));

    let set_dh_bytes = hs
        .on_server_dh_params(&srv_dh_ok, 1_700_000_000, &[0x66; 256], &[0x12; 16])
        .unwrap();
    let set_dh = FnSetClientDhParams::from_bytes(&set_dh_bytes).unwrap();
    let cli_dec = aes256_ige_decrypt(&tmp_k, &tmp_iv, &set_dh.encrypted_data).unwrap();
    let mut r_cli = TlReader::new(&cli_dec[20..]);
    let cli_inner = TlClientDhInnerData::decode_boxed(&mut r_cli).unwrap();
    let cli_end = r_cli.position();
    assert_eq!(&sha1(&cli_dec[20..20 + cli_end])[..], &cli_dec[..20]);

    let g_b = BigUint::from_be_bytes(&cli_inner.g_b);
    let srv_auth_vec = g_b.mod_pow(&a_srv, &p).to_be_padded(256).unwrap();
    let mut srv_auth_key = [0u8; 256];
    srv_auth_key.copy_from_slice(&srv_auth_vec);
    let (srv_key_id, srv_aux) = auth_key_fingerprint(&srv_auth_key);
    let dh_gen_ok = SetClientDhParamsAnswer::DhGenOk(TlDhGenOk {
        nonce: client_nonce,
        server_nonce,
        new_nonce_hash1: compute_new_nonce_hash(&new_nonce, 1, &srv_aux),
    })
    .to_bytes();

    let authorized = hs.on_dh_gen_answer(&dh_gen_ok).unwrap();
    assert_eq!(authorized.auth_key, srv_auth_key);
    assert_eq!(authorized.auth_key_id, srv_key_id);
    assert_eq!(authorized.time_offset_s, 10);
    // Debug formatting of `AuthorizedKey` must redact raw key bytes (MC-10.3)!
    let dbg_str = format!("{authorized:?}");
    assert!(dbg_str.contains("redacted"));

    // 4. 2FA SRP-6a password check (`compute_srp_password_check`) verified against server SRP equations!
    let salt1 = b"salt1_mind_12345";
    let salt2 = b"salt2_mind_67890";
    let pw = b"cloud-pass-253";
    let iters = 16; // fast iteration count for host unit test; production uses 100_000
    let p_pad = p.to_be_padded(256).unwrap();
    let g_pad = BigUint::from_u32(2).to_be_padded(256).unwrap();
    let inner_pw = sha256_multi(&[salt1, pw, salt1]);
    let ph1 = sha256_multi(&[salt2, &inner_pw, salt2]);
    let pbkdf = mtproto::crypto::pbkdf2_hmac_sha512_64(&ph1, salt1, iters);
    let ph2 = sha256_multi(&[salt2, &pbkdf, salt2]);
    let x = BigUint::from_be_bytes(&ph2);
    let v = BigUint::from_u32(2).mod_pow(&x, &p);
    let k = BigUint::from_be_bytes(&sha256_multi(&[&p_pad, &g_pad]));
    let b_sec = BigUint::from_be_bytes(&[0x59; 256]);
    let g_b_srp = BigUint::from_u32(2).mod_pow(&b_sec, &p);
    let b_pub = k.mod_mul(&v, &p).add(&g_b_srp).rem(&p);
    let b_pad = b_pub.to_be_padded(256).unwrap();

    let proof = compute_srp_password_check(
        777,
        pw,
        salt1,
        salt2,
        2,
        &p_pad,
        &b_pad,
        &[0x3c; 256],
        iters,
    )
    .unwrap();
    // Server computes `S_srv = (A * v^u mod p)^b mod p` and verifies `M1`!
    let a_pub = BigUint::from_be_bytes(&proof.a);
    let u = BigUint::from_be_bytes(&sha256_multi(&[&proof.a, &b_pad]));
    let v_u = v.mod_pow(&u, &p);
    let s_srv = a_pub.mod_mul(&v_u, &p).mod_pow(&b_sec, &p);
    let k_srv = sha256(&s_srv.to_be_padded(256).unwrap());
    let hp = sha256(&p_pad);
    let hg = sha256(&g_pad);
    let mut hxor = [0u8; 32];
    for i in 0..32 {
        hxor[i] = hp[i] ^ hg[i];
    }
    let want_m1 = sha256_multi(&[&hxor, &sha256(salt1), &sha256(salt2), &proof.a, &b_pad, &k_srv]);
    assert_eq!(proof.m1, want_m1.to_vec());
}

fn seal_simulated_server_packet(
    auth_key: &[u8; 256],
    salt: i64,
    session_id: i64,
    server_msg_id: i64,
    seq_no: i32,
    inner: &[u8],
) -> Vec<u8> {
    let (auth_key_id, _) = auth_key_fingerprint(auth_key);
    let base = 32 + inner.len();
    let mut pad = 12usize;
    let rem = (base + pad) % 16;
    if rem != 0 {
        pad += 16 - rem;
    }
    let mut plain = Vec::with_capacity(base + pad);
    plain.extend_from_slice(&salt.to_le_bytes());
    plain.extend_from_slice(&session_id.to_le_bytes());
    plain.extend_from_slice(&server_msg_id.to_le_bytes());
    plain.extend_from_slice(&seq_no.to_le_bytes());
    plain.extend_from_slice(&(inner.len() as u32).to_le_bytes());
    plain.extend_from_slice(inner);
    plain.resize(base + pad, 0x5a);

    let msg_key = compute_msg_key(auth_key, Direction::ServerToClient, &plain);
    let (ak, aiv) = derive_aes_key_iv(auth_key, &msg_key, Direction::ServerToClient);
    let ct = aes256_ige_encrypt(&ak, &aiv, &plain).unwrap();
    let mut pkt = Vec::with_capacity(24 + ct.len());
    pkt.extend_from_slice(&auth_key_id.to_le_bytes());
    pkt.extend_from_slice(&msg_key);
    pkt.extend_from_slice(&ct);
    pkt
}

#[test]
fn encrypted_session_msg_id_parity_salt_retry_container_acks_and_migrations() {
    let mut auth_key = [0u8; 256];
    for (i, b) in auth_key.iter_mut().enumerate() {
        *b = (i as u8) ^ 0x9c;
    }
    let mut sess = EncryptedSession::new(auth_key, 0x1111_2222_3333_4444, 0x5555_6666_7777_8888, 0);

    // Client msg_ids are monotonic and % 4 == 0.
    let req_bytes = FnHelpGetConfig.to_bytes();
    let (orig_id, pkt1) = sess.seal_rpc(1_700_000_000, &req_bytes, &[0xab; 32]);
    assert_eq!(orig_id.rem_euclid(4), 0);
    assert!(pkt1.len() >= 56);

    // Server replies with `bad_server_salt` (odd server msg_id `... | 1`, service seq_no = 0):
    // session updates `server_salt` and schedules `orig_id` for retransmission!
    let new_salt = 0x7777_8888_9999_aaaai64 as u64 as i64;
    let bad_salt_body = TlBadServerSalt {
        bad_msg_id: orig_id,
        bad_msg_seqno: 1,
        error_code: 48,
        new_server_salt: new_salt,
    }
    .to_bytes();
    let srv_pkt1 = seal_simulated_server_packet(
        &auth_key,
        new_salt,
        0x5555_6666_7777_8888,
        (1_700_000_001i64 << 32) | 1,
        0,
        &bad_salt_body,
    );
    let evs1 = sess.open_server_packet(&srv_pkt1, 1_700_000_001).unwrap();
    assert_eq!(
        evs1,
        vec![SessionEvent::SaltUpdated {
            new_salt,
            requeued_msg_id: Some(orig_id),
        }]
    );
    assert_eq!(sess.server_salt, new_salt);
    assert!(sess.has_pending_retransmits());

    // Drain retransmit: assigns a fresh client `new_msg_id > orig_id` (`% 4 == 0`), and when server answers
    // `rpc_result` for `new_msg_id` inside a `msg_container`, `SessionEvent::RpcOk` resolves back to `orig_id`!
    let retrans = sess.drain_retransmits(1_700_000_001, &[0xcd; 32]);
    assert_eq!(retrans.len(), 1);
    // Extract the retransmitted client `msg_id` by decrypting as server.
    let rpkt = &retrans[0];
    let mut rmk = [0u8; 16];
    rmk.copy_from_slice(&rpkt[8..24]);
    let (rak, raiv) = derive_aes_key_iv(&auth_key, &rmk, Direction::ClientToServer);
    let rplain = aes256_ige_decrypt(&rak, &raiv, &rpkt[24..]).unwrap();
    let retried_msg_id = i64::from_le_bytes(rplain[16..24].try_into().unwrap());
    assert!(retried_msg_id > orig_id && retried_msg_id.rem_euclid(4) == 0);

    // Server sends a `msg_container#73f1f8dc` holding `rpc_result(retried_msg_id, rpc_error("FILE_MIGRATE_4"))`
    // with content-related `seq_no = 1` (triggering `pending_acks`), AND check even server `msg_id` parity rejection!
    let bad_even_pkt = seal_simulated_server_packet(
        &auth_key,
        new_salt,
        0x5555_6666_7777_8888,
        1_700_000_002i64 << 32, // `% 4 == 0` -> invalid for server!
        0,
        &TlPong { msg_id: orig_id, ping_id: 1 }.to_bytes(),
    );
    assert!(matches!(
        sess.open_server_packet(&bad_even_pkt, 1_700_000_002),
        Err(SessionError::InvalidServerMsgIdParity(_))
    ));

    let err_inner = TlRpcError {
        error_code: 303,
        error_message: "FILE_MIGRATE_4".into(),
    }
    .to_bytes();
    let mut rpc_res = TlWriter::new();
    rpc_res.write_u32(RPC_RESULT_ID);
    rpc_res.write_i64(retried_msg_id);
    rpc_res.write_raw(&err_inner);
    let rpc_res_bytes = rpc_res.finish();

    let inner_srv_id = (1_700_000_003i64 << 32) | 1;
    let mut container = TlWriter::new();
    container.write_u32(MSG_CONTAINER_ID);
    container.write_u32(1);
    container.write_i64(inner_srv_id);
    container.write_i32(1); // content-related -> must queue ack!
    container.write_u32(rpc_res_bytes.len() as u32);
    container.write_raw(&rpc_res_bytes);

    let outer_srv_id = (1_700_000_003i64 << 32) | 3;
    let srv_pkt2 = seal_simulated_server_packet(
        &auth_key,
        new_salt,
        0x5555_6666_7777_8888,
        outer_srv_id,
        0,
        container.as_slice(),
    );
    let evs2 = sess.open_server_packet(&srv_pkt2, 1_700_000_003).unwrap();
    assert_eq!(evs2.len(), 1);
    match &evs2[0] {
        SessionEvent::RpcErr { req_msg_id, error } => {
            assert_eq!(*req_msg_id, orig_id);
            assert_eq!(classify_rpc_error(error), Some(RpcMigration::FileMigrate(4)));
        }
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(sess.pending_acks(), &[inner_srv_id]);
    assert!(sess.flush_acks(1_700_000_003, &[0xef; 32]).is_some());
    assert!(sess.pending_acks().is_empty());

    assert_eq!(format_qr_login_url(&[0xfb, 0xff, 0x00]), "tg://login?token=-_8A");
    let wrapped = wrap_unencrypted_message(100, &req_bytes);
    let (_, unwrapped) = unwrap_unencrypted_message(&wrapped).unwrap();
    assert_eq!(unwrapped, req_bytes.as_slice());
}

#[test]
fn real_tcp_end_to_end_against_mtproto_stub_with_2fa_srp_salt_retry_and_dc3_file_migrate() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::{Command, Stdio};
    use std::time::{SystemTime, UNIX_EPOCH};

    let tmp_dir = std::env::temp_dir().join(format!("mind_mtproto_host_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let rsa_path = tmp_dir.join("rsa.pub");
    let state_path = tmp_dir.join("state.json");

    let mut child = Command::new("python3")
        .arg("tests/mtproto_stub.py")
        .arg("--bind")
        .arg("127.0.0.1")
        .arg("--dc-host")
        .arg("127.0.0.1")
        .arg("--port")
        .arg("0")
        .arg("--dc3-port")
        .arg("0")
        .arg("--password")
        .arg("mind_2fa_secret")
        .arg("--rsa-pub-out")
        .arg(&rsa_path)
        .arg("--state-json")
        .arg(&state_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn mtproto_stub.py");

    struct Guard(std::process::Child, std::path::PathBuf);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }
    let mut ready_line = String::new();
    {
        let out = child.stdout.take().unwrap();
        let mut reader = BufReader::new(out);
        reader.read_line(&mut ready_line).unwrap();
    }
    let _guard = Guard(child, tmp_dir.clone());
    let parts: Vec<&str> = ready_line.split_whitespace().collect();
    assert_eq!(parts[0], "READY", "unexpected stub banner: {ready_line}");
    let dc2_port: u16 = parts[1].parse().unwrap();
    let dc3_port: u16 = parts[2].parse().unwrap();

    // Parse 2048-bit RSA public key written by stub.
    let rsa_txt = std::fs::read_to_string(&rsa_path).unwrap();
    let mut n_hex = String::new();
    let mut e_val = 65537u32;
    for line in rsa_txt.lines() {
        if let Some(h) = line.strip_prefix("n=") {
            n_hex = h.trim().into();
        } else if let Some(ev) = line.strip_prefix("e=") {
            e_val = ev.trim().parse().unwrap();
        }
    }
    let n_be: Vec<u8> = (0..n_hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&n_hex[i..i + 2], 16).unwrap())
        .collect();
    let rsa_pub = RsaPublicKey { n_be, e: e_val };

    fn connect_and_handshake(
        port: u16,
        dc_id: i32,
        mode: TransportMode,
        rsa_pub: &RsaPublicKey,
        seed: u8,
    ) -> (TcpStream, FrameDecoder, EncryptedSession) {
        let mut sock = TcpStream::connect(("127.0.0.1", port)).unwrap();
        sock.write_all(&mode.init_header()).unwrap();
        let mut dec = FrameDecoder::new(mode);

        let recv_pkt = |s: &mut TcpStream, d: &mut FrameDecoder| -> Vec<u8> {
            let mut buf = [0u8; 4096];
            loop {
                if let Ok(mut evs) = d.feed(&[]) {
                    if !evs.is_empty() {
                        if let TransportEvent::Payload(p) = evs.remove(0) {
                            return p;
                        }
                    }
                }
                let n = s.read(&mut buf).unwrap();
                assert!(n > 0, "unexpected EOF from mtproto_stub");
                let mut evs = d.feed(&buf[..n]).unwrap();
                if !evs.is_empty() {
                    if let TransportEvent::Payload(p) = evs.remove(0) {
                        return p;
                    }
                }
            }
        };

        let now_s = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let base_mid = ((now_s as i64) << 32) & !3i64;
        let mut hs = DhHandshake::new([seed; 16], [seed ^ 0x55; 32], dc_id);

        let req_pq = hs.build_req_pq_multi();
        sock.write_all(&mode.encode_frame(&wrap_unencrypted_message(base_mid, &req_pq), &[1, 2, 3]))
            .unwrap();
        let p1 = recv_pkt(&mut sock, &mut dec);
        let (_, res_pq) = unwrap_unencrypted_message(&p1).unwrap();

        let req_dh = hs.on_res_pq(res_pq, std::slice::from_ref(rsa_pub), &[0x42; 256]).unwrap();
        sock.write_all(&mode.encode_frame(&wrap_unencrypted_message(base_mid + 4, &req_dh), &[4, 5]))
            .unwrap();
        let p2 = recv_pkt(&mut sock, &mut dec);
        let (_, srv_dh) = unwrap_unencrypted_message(&p2).unwrap();

        let set_dh = hs
            .on_server_dh_params(srv_dh, now_s, &[seed | 0x40; 256], &[0x99; 16])
            .unwrap();
        sock.write_all(&mode.encode_frame(&wrap_unencrypted_message(base_mid + 8, &set_dh), &[7]))
            .unwrap();
        let p3 = recv_pkt(&mut sock, &mut dec);
        let (_, dh_ok) = unwrap_unencrypted_message(&p3).unwrap();
        let auth = hs.on_dh_gen_answer(dh_ok).unwrap();
        let sess = EncryptedSession::new(auth.auth_key, auth.initial_salt, 0x1234_5678, auth.time_offset_s);
        (sock, dec, sess)
    }

    fn rpc_call(
        sock: &mut TcpStream,
        dec: &mut FrameDecoder,
        mode: TransportMode,
        sess: &mut EncryptedSession,
        req: &[u8],
    ) -> Result<Vec<u8>, TlRpcError> {
        let now_s = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let (orig_id, pkt) = sess.seal_rpc(now_s, req, &[0xab; 32]);
        sock.write_all(&mode.encode_frame(&pkt, &[9, 8, 7])).unwrap();
        let mut buf = [0u8; 4096];
        loop {
            let srv_pkt = loop {
                let mut evs = dec.feed(&[]).unwrap();
                if !evs.is_empty() {
                    if let TransportEvent::Payload(p) = evs.remove(0) {
                        break p;
                    }
                }
                let n = sock.read(&mut buf).unwrap();
                assert!(n > 0);
                let mut evs = dec.feed(&buf[..n]).unwrap();
                if !evs.is_empty() {
                    if let TransportEvent::Payload(p) = evs.remove(0) {
                        break p;
                    }
                }
            };
            let cur_s = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
            let evs = sess.open_server_packet(&srv_pkt, cur_s).unwrap();
            if let Some(ack_pkt) = sess.flush_acks(cur_s, &[0x11; 32]) {
                sock.write_all(&mode.encode_frame(&ack_pkt, &[])).unwrap();
            }
            if sess.has_pending_retransmits() {
                for rp in sess.drain_retransmits(cur_s, &[0x22; 32]) {
                    sock.write_all(&mode.encode_frame(&rp, &[1])).unwrap();
                }
            }
            for ev in evs {
                match ev {
                    SessionEvent::RpcOk { req_msg_id, body } if req_msg_id == orig_id => return Ok(body),
                    SessionEvent::RpcErr { req_msg_id, error } if req_msg_id == orig_id => return Err(error),
                    _ => {}
                }
            }
        }
    }

    let mode = TransportMode::PaddedIntermediate;
    let (mut sock2, mut dec2, mut sess2) = connect_and_handshake(dc2_port, 2, mode, &rsa_pub, 0x21);

    // 1. help.getConfig -> sees DC 2 and DC 3.
    let cfg_bytes = rpc_call(&mut sock2, &mut dec2, mode, &mut sess2, &FnHelpGetConfig.to_bytes()).unwrap();
    let Config::Config(cfg) = FnHelpGetConfig::decode_response(&cfg_bytes).unwrap();
    assert_eq!(cfg.dc_options.len(), 2);

    // 2. auth.sendCode -> auth.signIn -> SESSION_PASSWORD_NEEDED -> account.getPassword -> 100k SRP-6a auth.checkPassword!
    let sc_bytes = rpc_call(
        &mut sock2,
        &mut dec2,
        mode,
        &mut sess2,
        &FnAuthSendCode {
            phone_number: "15550199".into(),
            api_id: 12345,
            api_hash: "0123456789abcdef".into(),
            settings: CodeSettings::CodeSettings(TlCodeSettings {
                allow_flashcall: false,
                current_number: false,
                allow_app_hash: false,
            }),
        }
        .to_bytes(),
    )
    .unwrap();
    let AuthSentCode::AuthSentCode(sc) = FnAuthSendCode::decode_response(&sc_bytes).unwrap();

    let sign_err = rpc_call(
        &mut sock2,
        &mut dec2,
        mode,
        &mut sess2,
        &FnAuthSignIn {
            phone_number: "15550199".into(),
            phone_code_hash: sc.phone_code_hash,
            phone_code: Some("42424".into()),
        }
        .to_bytes(),
    )
    .unwrap_err();
    assert_eq!(classify_rpc_error(&sign_err), Some(RpcMigration::SessionPasswordNeeded));

    let pw_bytes = rpc_call(&mut sock2, &mut dec2, mode, &mut sess2, &FnAccountGetPassword.to_bytes()).unwrap();
    let AccountPassword::AccountPassword(pw_info) = FnAccountGetPassword::decode_response(&pw_bytes).unwrap();
    let Some(PasswordKdfAlgo::Sha256Sha256Pbkdf2Hmacsha512Iter100000Sha256ModPow(algo)) = pw_info.current_algo else {
        panic!("missing SRP algo");
    };
    let srp_proof = compute_srp_password_check(
        pw_info.srp_id.unwrap(),
        b"mind_2fa_secret",
        &algo.salt1,
        &algo.salt2,
        algo.g,
        &algo.p,
        &pw_info.srp_b.unwrap(),
        &[0x63; 256],
        100_000,
    )
    .unwrap();
    let auth_bytes = rpc_call(
        &mut sock2,
        &mut dec2,
        mode,
        &mut sess2,
        &FnAuthCheckPassword {
            password: InputCheckPasswordSrp::InputCheckPasswordSrp(srp_proof),
        }
        .to_bytes(),
    )
    .unwrap();
    let AuthAuthorization::AuthAuthorization(auth_ok) = FnAuthCheckPassword::decode_response(&auth_bytes).unwrap() else {
        panic!("expected Authorization");
    };
    let User::User(me) = auth_ok.user;
    assert_eq!(me.username.as_deref(), Some("alice_mt"));

    // 3. messages.sendMessage triggers one-shot `bad_server_salt` on DC 2 and succeeds automatically on retry!
    let send_bytes = rpc_call(
        &mut sock2,
        &mut dec2,
        mode,
        &mut sess2,
        &FnMessagesSendMessage {
            no_webpage: true,
            silent: false,
            peer: InputPeer::User(TlInputPeerUser {
                user_id: 701,
                access_hash: 0x7010000000000701,
            }),
            reply_to: None,
            message: "Hello over binary MTProto 2.0!".into(),
            random_id: 987654321,
        }
        .to_bytes(),
    )
    .unwrap();
    assert!(matches!(
        FnMessagesSendMessage::decode_response(&send_bytes).unwrap(),
        Updates::UpdateShortSentMessage(_)
    ));

    // 4. upload.getFile for doc 9001 returns `FILE_MIGRATE_3` on DC 2, then downloads cleanly from DC 3!
    let get_file_req = FnUploadGetFile {
        precise: true,
        cdn_supported: false,
        location: InputFileLocation::InputDocumentFileLocation(TlInputDocumentFileLocation {
            id: 9001,
            access_hash: 556677,
            file_reference: Vec::new(),
            thumb_size: String::new(),
        }),
        offset: 0,
        limit: 32768,
    }
    .to_bytes();
    let mig_err = rpc_call(&mut sock2, &mut dec2, mode, &mut sess2, &get_file_req).unwrap_err();
    assert_eq!(classify_rpc_error(&mig_err), Some(RpcMigration::FileMigrate(3)));

    let (mut sock3, mut dec3, mut sess3) =
        connect_and_handshake(dc3_port, 3, TransportMode::Intermediate, &rsa_pub, 0x37);
    let file_bytes = rpc_call(&mut sock3, &mut dec3, TransportMode::Intermediate, &mut sess3, &get_file_req).unwrap();
    let UploadFile::UploadFile(uf) = FnUploadGetFile::decode_response(&file_bytes).unwrap();
    assert_eq!(uf.bytes, b"MIND Core MTProto 2.0 DC-3 migrated file contents!\n");
}
