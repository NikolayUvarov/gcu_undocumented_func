#!/usr/bin/env python3
"""Binary MTProto 2.0 TCP test-DC stand-in server for MIND Core's `tgtxt` Stage 2 & Stage 3 suites
(253-COM-0015, issues/253-telegram-and-whatsapp-text-client.md §§2–3).

Uses only Python 3 standard library modules plus `scripts/tl_gen.py` (Layer 195 TL schema codec).
Implements:
- TCP Intermediate (`0xeeeeeeee`) and Padded-Intermediate (`0xdddddddd`) transport framing;
- Unencrypted MTProto 2.0 Diffie-Hellman authorization-key creation (`req_pq_multi` -> `resPQ`,
  2048-bit RSA `req_DH_params` -> `AES-256-IGE` `server_DH_Params_ok` with RFC 3526 2048-bit safe
  prime `p` and `g = 2`, `set_client_DH_params` -> `dh_gen_ok`);
- Encrypted MTProto 2.0 sessions (`SHA-256` `msg_key` + `AES-256-IGE`, `x = 0` client->server and
  `x = 8` server->client, client `msg_id % 4 == 0` check, `msgs_ack`, `msg_container`, `ping`/`pong`,
  and one-shot `bad_server_salt` injection to verify automatic client salt update & retransmission);
- User API RPCs: `help.getConfig`, `auth.exportLoginToken`, `auth.sendCode`, `auth.signIn`,
  `account.getPassword`, `auth.checkPassword` (real 2FA SRP-6a verification), `updates.getState`,
  `updates.getDifference`, `messages.getDialogs`, `messages.getHistory`, `messages.sendMessage`,
  `messages.sendMedia`, `messages.readHistory`, `messages.editMessage`, `messages.deleteMessages`,
  `upload.saveFilePart`, and `upload.getFile` (including `FILE_MIGRATE_3` secondary-DC routing).
"""

import argparse
import hashlib
import hmac
import json
import os
import pathlib
import socketserver
import struct
import sys
import threading
import time

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO_ROOT / "scripts"))
import tl_gen  # noqa: E402

SCHEMA = tl_gen.load_default_schema()

RPC_RESULT_ID = 0xF35C6D01
MSG_CONTAINER_ID = 0x73F1F8DC

# RFC 3526 Group 14 2048-bit MODP safe prime (p = 2q + 1, p mod 8 == 7, generator g = 2).
RFC3526_P_HEX = (
    "FFFFFFFFFFFFFFFFC90FDAA22168C234C4C6628B80DC1CD1"
    "29024E088A67CC74020BBEA63B139B22514A08798E3404DD"
    "EF9519B3CD3A431B302B0A6DF25F14374FE1356D6D51C245"
    "E485B576625E7EC6F44C42E9A637ED6B0BFF5CB6F406B7ED"
    "EE386BFB5A899FA5AE9F24117C4B1FE649286651ECE45B3D"
    "C2007CB8A163BF0598DA48361C55D39A69163FA8FD24CF5F"
    "83655D23DCA3AD961C62F356208552BB9ED529077096966D"
    "670C354E4ABC9804F1746C08CA18217C32905E462E36CE3B"
    "E39E772C180E86039B2783A2EC07A28FB5C55DF06F4C52C9"
    "DE2BCBF6955817183995497CEA956AE515D2261898FA0510"
    "15728E5A8AACAA68FFFFFFFFFFFFFFFF"
)
DH_P = int(RFC3526_P_HEX, 16)
DH_G = 2
DH_P_BYTES = DH_P.to_bytes(256, "big")
DH_MARGIN = 1 << (2048 - 64)

# Deterministic 2048-bit RSA test keypair from two published 1024-bit RFC primes:
# - P_RSA: RFC 2409 §6.2 Oakley Group 2 1024-bit safe prime
# - Q_RSA: RFC 5114 §2.1 1024-bit MODP prime
# Product N_RSA has exact bit_length() == 2048 (top byte 0xB1).
_P_RSA = int(
    "FFFFFFFFFFFFFFFFC90FDAA22168C234C4C6628B80DC1CD1"
    "29024E088A67CC74020BBEA63B139B22514A08798E3404DD"
    "EF9519B3CD3A431B302B0A6DF25F14374FE1356D6D51C245"
    "E485B576625E7EC6F44C42E9A637ED6B0BFF5CB6F406B7ED"
    "EE386BFB5A899FA5AE9F24117C4B1FE649286651ECE65381"
    "FFFFFFFFFFFFFFFF",
    16,
)
_Q_RSA = int(
    "B10B8F96A080E01DDE92DE5EAE5D54EC52C99FBCFB06A3C6"
    "9A6A9DCA52D23B616073E28675A23D189838EF1E2EE652C0"
    "13ECB4AEA906112324975C3CD49B83BFACCBDD7D90C4BD70"
    "98488E9C219A73724EFFD6FAE5644738FAA31A4FF55BCCC0"
    "A151AF5F0DC8B4BD45BF37DF365C1A65E68CFDA76D4DA708"
    "DF1FB2BC2E4A4371",
    16,
)
RSA_E = 65537
RSA_N = _P_RSA * _Q_RSA
assert RSA_N.bit_length() == 2048
RSA_D = pow(RSA_E, -1, (_P_RSA - 1) * (_Q_RSA - 1))
RSA_N_BYTES = RSA_N.to_bytes(256, "big")
assert pow(pow(0x123456789ABCDEF, RSA_E, RSA_N), RSA_D, RSA_N) == 0x123456789ABCDEF

PQ_P = 1_000_003
PQ_Q = 1_000_033
PQ_VAL = PQ_P * PQ_Q
PQ_BYTES = PQ_VAL.to_bytes(8, "big")


def rsa_fingerprint(n_bytes: bytes, e_int: int) -> int:
    e_bytes = e_int.to_bytes((e_int.bit_length() + 7) // 8, "big")
    raw = tl_gen.py_encode_tl_bytes(n_bytes) + tl_gen.py_encode_tl_bytes(e_bytes)
    digest = hashlib.sha1(raw).digest()
    return struct.unpack("<q", digest[12:20])[0]


RSA_FP = rsa_fingerprint(RSA_N_BYTES, RSA_E)


# ============================================================================
# Pure-Python FIPS-197 AES-256 & AES-256-IGE
# ============================================================================

_SBOX = (
    0x63, 0x7C, 0x77, 0x7B, 0xF2, 0x6B, 0x6F, 0xC5, 0x30, 0x01, 0x67, 0x2B, 0xFE, 0xD7, 0xAB, 0x76,
    0xCA, 0x82, 0xC9, 0x7D, 0xFA, 0x59, 0x47, 0xF0, 0xAD, 0xD4, 0xA2, 0xAF, 0x9C, 0xA4, 0x72, 0xC0,
    0xB7, 0xFD, 0x93, 0x26, 0x36, 0x3F, 0xF7, 0xCC, 0x34, 0xA5, 0xE5, 0xF1, 0x71, 0xD8, 0x31, 0x15,
    0x04, 0xC7, 0x23, 0xC3, 0x18, 0x96, 0x05, 0x9A, 0x07, 0x12, 0x80, 0xE2, 0xEB, 0x27, 0xB2, 0x75,
    0x09, 0x83, 0x2C, 0x1A, 0x1B, 0x6E, 0x5A, 0xA0, 0x52, 0x3B, 0xD6, 0xB3, 0x29, 0xE3, 0x2F, 0x84,
    0x53, 0xD1, 0x00, 0xED, 0x20, 0xFC, 0xB1, 0x5B, 0x6A, 0xCB, 0xBE, 0x39, 0x4A, 0x4C, 0x58, 0xCF,
    0xD0, 0xEF, 0xAA, 0xFB, 0x43, 0x4D, 0x33, 0x85, 0x45, 0xF9, 0x02, 0x7F, 0x50, 0x3C, 0x9F, 0xA8,
    0x51, 0xA3, 0x40, 0x8F, 0x92, 0x9D, 0x38, 0xF5, 0xBC, 0xB6, 0xDA, 0x21, 0x10, 0xFF, 0xF3, 0xD2,
    0xCD, 0x0C, 0x13, 0xEC, 0x5F, 0x97, 0x44, 0x17, 0xC4, 0xA7, 0x7E, 0x3D, 0x64, 0x5D, 0x19, 0x73,
    0x60, 0x81, 0x4F, 0xDC, 0x22, 0x2A, 0x90, 0x88, 0x46, 0xEE, 0xB8, 0x14, 0xDE, 0x5E, 0x0B, 0xDB,
    0xE0, 0x32, 0x3A, 0x0A, 0x49, 0x06, 0x24, 0x5C, 0xC2, 0xD3, 0xAC, 0x62, 0x91, 0x95, 0xE4, 0x79,
    0xE7, 0xC8, 0x37, 0x6D, 0x8D, 0xD5, 0x4E, 0xA9, 0x6C, 0x56, 0xF4, 0xEA, 0x65, 0x7A, 0xAE, 0x08,
    0xBA, 0x78, 0x25, 0x2E, 0x1C, 0xA6, 0xB4, 0xC6, 0xE8, 0xDD, 0x74, 0x1F, 0x4B, 0xBD, 0x8B, 0x8A,
    0x70, 0x3E, 0xB5, 0x66, 0x48, 0x03, 0xF6, 0x0E, 0x61, 0x35, 0x57, 0xB9, 0x86, 0xC1, 0x1D, 0x9E,
    0xE1, 0xF8, 0x98, 0x11, 0x69, 0xD9, 0x8E, 0x94, 0x9B, 0x1E, 0x87, 0xE9, 0xCE, 0x55, 0x28, 0xDF,
    0x8C, 0xA1, 0x89, 0x0D, 0xBF, 0xE6, 0x42, 0x68, 0x41, 0x99, 0x2D, 0x0F, 0xB0, 0x54, 0xBB, 0x16,
)

_INV_SBOX = [0] * 256
for _idx, _val in enumerate(_SBOX):
    _INV_SBOX[_val] = _idx
_INV_SBOX = tuple(_INV_SBOX)

_RCON = (0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80)
_XTIME = tuple(((x << 1) ^ 0x1B) & 0xFF if (x & 0x80) else (x << 1) for x in range(256))


def _gf_mul(a: int, b: int) -> int:
    p = 0
    for _ in range(8):
        if b & 1:
            p ^= a
        a = _XTIME[a]
        b >>= 1
    return p


_MUL09 = tuple(_gf_mul(x, 0x09) for x in range(256))
_MUL0B = tuple(_gf_mul(x, 0x0B) for x in range(256))
_MUL0D = tuple(_gf_mul(x, 0x0D) for x in range(256))
_MUL0E = tuple(_gf_mul(x, 0x0E) for x in range(256))


class Aes256:
    def __init__(self, key: bytes):
        assert len(key) == 32
        w = [list(key[i * 4 : (i + 1) * 4]) for i in range(8)]
        for i in range(8, 60):
            t = list(w[i - 1])
            if i % 8 == 0:
                t = [_SBOX[t[1]] ^ _RCON[(i // 8) - 1], _SBOX[t[2]], _SBOX[t[3]], _SBOX[t[0]]]
            elif i % 8 == 4:
                t = [_SBOX[t[0]], _SBOX[t[1]], _SBOX[t[2]], _SBOX[t[3]]]
            p = w[i - 8]
            w.append([p[0] ^ t[0], p[1] ^ t[1], p[2] ^ t[2], p[3] ^ t[3]])
        self.rk = [bytes(w[r * 4] + w[r * 4 + 1] + w[r * 4 + 2] + w[r * 4 + 3]) for r in range(15)]

    def encrypt_block(self, block: bytes) -> bytes:
        rk = self.rk
        rk0 = rk[0]
        s = [block[i] ^ rk0[i] for i in range(16)]
        for r in range(1, 14):
            s = [
                _SBOX[s[0]], _SBOX[s[5]], _SBOX[s[10]], _SBOX[s[15]],
                _SBOX[s[4]], _SBOX[s[9]], _SBOX[s[14]], _SBOX[s[3]],
                _SBOX[s[8]], _SBOX[s[13]], _SBOX[s[2]], _SBOX[s[7]],
                _SBOX[s[12]], _SBOX[s[1]], _SBOX[s[6]], _SBOX[s[11]],
            ]
            rkr = rk[r]
            for c in range(0, 16, 4):
                a0, a1, a2, a3 = s[c], s[c + 1], s[c + 2], s[c + 3]
                t = a0 ^ a1 ^ a2 ^ a3
                s[c] = a0 ^ t ^ _XTIME[a0 ^ a1] ^ rkr[c]
                s[c + 1] = a1 ^ t ^ _XTIME[a1 ^ a2] ^ rkr[c + 1]
                s[c + 2] = a2 ^ t ^ _XTIME[a2 ^ a3] ^ rkr[c + 2]
                s[c + 3] = a3 ^ t ^ _XTIME[a3 ^ a0] ^ rkr[c + 3]
        s = [
            _SBOX[s[0]], _SBOX[s[5]], _SBOX[s[10]], _SBOX[s[15]],
            _SBOX[s[4]], _SBOX[s[9]], _SBOX[s[14]], _SBOX[s[3]],
            _SBOX[s[8]], _SBOX[s[13]], _SBOX[s[2]], _SBOX[s[7]],
            _SBOX[s[12]], _SBOX[s[1]], _SBOX[s[6]], _SBOX[s[11]],
        ]
        rk14 = rk[14]
        return bytes(s[i] ^ rk14[i] for i in range(16))

    def decrypt_block(self, block: bytes) -> bytes:
        rk = self.rk
        rk14 = rk[14]
        s = [block[i] ^ rk14[i] for i in range(16)]
        for r in range(13, 0, -1):
            rkr = rk[r]
            s = [
                _INV_SBOX[s[0]] ^ rkr[0], _INV_SBOX[s[13]] ^ rkr[1], _INV_SBOX[s[10]] ^ rkr[2], _INV_SBOX[s[7]] ^ rkr[3],
                _INV_SBOX[s[4]] ^ rkr[4], _INV_SBOX[s[1]] ^ rkr[5], _INV_SBOX[s[14]] ^ rkr[6], _INV_SBOX[s[11]] ^ rkr[7],
                _INV_SBOX[s[8]] ^ rkr[8], _INV_SBOX[s[5]] ^ rkr[9], _INV_SBOX[s[2]] ^ rkr[10], _INV_SBOX[s[15]] ^ rkr[11],
                _INV_SBOX[s[12]] ^ rkr[12], _INV_SBOX[s[9]] ^ rkr[13], _INV_SBOX[s[6]] ^ rkr[14], _INV_SBOX[s[3]] ^ rkr[15],
            ]
            for c in range(0, 16, 4):
                a0, a1, a2, a3 = s[c], s[c + 1], s[c + 2], s[c + 3]
                s[c] = _MUL0E[a0] ^ _MUL0B[a1] ^ _MUL0D[a2] ^ _MUL09[a3]
                s[c + 1] = _MUL09[a0] ^ _MUL0E[a1] ^ _MUL0B[a2] ^ _MUL0D[a3]
                s[c + 2] = _MUL0D[a0] ^ _MUL09[a1] ^ _MUL0E[a2] ^ _MUL0B[a3]
                s[c + 3] = _MUL0B[a0] ^ _MUL0D[a1] ^ _MUL09[a2] ^ _MUL0E[a3]
        rk0 = rk[0]
        return bytes([
            _INV_SBOX[s[0]] ^ rk0[0], _INV_SBOX[s[13]] ^ rk0[1], _INV_SBOX[s[10]] ^ rk0[2], _INV_SBOX[s[7]] ^ rk0[3],
            _INV_SBOX[s[4]] ^ rk0[4], _INV_SBOX[s[1]] ^ rk0[5], _INV_SBOX[s[14]] ^ rk0[6], _INV_SBOX[s[11]] ^ rk0[7],
            _INV_SBOX[s[8]] ^ rk0[8], _INV_SBOX[s[5]] ^ rk0[9], _INV_SBOX[s[2]] ^ rk0[10], _INV_SBOX[s[15]] ^ rk0[11],
            _INV_SBOX[s[12]] ^ rk0[12], _INV_SBOX[s[9]] ^ rk0[13], _INV_SBOX[s[6]] ^ rk0[14], _INV_SBOX[s[3]] ^ rk0[15],
        ])


def xor16(a: bytes, b: bytes) -> bytes:
    return bytes(x ^ y for x, y in zip(a, b))


def aes256_ige_encrypt(key: bytes, iv: bytes, plaintext: bytes) -> bytes:
    assert len(plaintext) % 16 == 0
    aes = Aes256(key)
    c_prev = iv[:16]
    m_prev = iv[16:32]
    out = bytearray()
    for off in range(0, len(plaintext), 16):
        chunk = plaintext[off : off + 16]
        c = xor16(aes.encrypt_block(xor16(chunk, c_prev)), m_prev)
        out.extend(c)
        c_prev = c
        m_prev = chunk
    return bytes(out)


def aes256_ige_decrypt(key: bytes, iv: bytes, ciphertext: bytes) -> bytes:
    assert len(ciphertext) % 16 == 0
    aes = Aes256(key)
    c_prev = iv[:16]
    m_prev = iv[16:32]
    out = bytearray()
    for off in range(0, len(ciphertext), 16):
        chunk = ciphertext[off : off + 16]
        m = xor16(aes.decrypt_block(xor16(chunk, m_prev)), c_prev)
        out.extend(m)
        c_prev = chunk
        m_prev = m
    return bytes(out)


# Self-check NIST FIPS-197 AES-256 vector at import time.
_fips_k = bytes(range(32))
_fips_pt = bytes.fromhex("00112233445566778899aabbccddeeff")
_fips_ct = bytes.fromhex("8ea2b7ca516745bfeafc49904b496089")
assert Aes256(_fips_k).encrypt_block(_fips_pt) == _fips_ct
assert Aes256(_fips_k).decrypt_block(_fips_ct) == _fips_pt


# ============================================================================
# MTProto 2.0 Key Derivation & Framing Helpers
# ============================================================================

def derive_dh_tmp_aes_key_iv(new_nonce: bytes, server_nonce: bytes):
    h1 = hashlib.sha1(new_nonce + server_nonce).digest()
    h2 = hashlib.sha1(server_nonce + new_nonce).digest()
    h3 = hashlib.sha1(new_nonce + new_nonce).digest()
    tmp_key = h1 + h2[:12]
    tmp_iv = h2[12:20] + h3 + new_nonce[:4]
    return tmp_key, tmp_iv


def auth_key_fingerprint(auth_key: bytes):
    d = hashlib.sha1(auth_key).digest()
    return struct.unpack("<q", d[12:20])[0], d[:8]


def compute_new_nonce_hash(new_nonce: bytes, num: int, aux_hash: bytes) -> bytes:
    return hashlib.sha1(new_nonce + bytes([num]) + aux_hash).digest()[4:20]


def compute_msg_key(auth_key: bytes, x: int, padded_plain: bytes) -> bytes:
    return hashlib.sha256(auth_key[88 + x : 88 + x + 32] + padded_plain).digest()[8:24]


def derive_aes_key_iv(auth_key: bytes, msg_key: bytes, x: int):
    sha_a = hashlib.sha256(msg_key + auth_key[x : x + 36]).digest()
    sha_b = hashlib.sha256(auth_key[40 + x : 40 + x + 36] + msg_key).digest()
    aes_key = sha_a[:8] + sha_b[8:24] + sha_a[24:32]
    aes_iv = sha_b[:8] + sha_a[8:24] + sha_b[24:32]
    return aes_key, aes_iv


# ============================================================================
# Server State (Dialogs, Messages, Uploaded/Migrated Files, 2FA SRP-6a)
# ============================================================================

class KeyRecord:
    def __init__(self, auth_key: bytes, initial_salt: int):
        self.auth_key = auth_key
        self.server_salt = initial_salt
        self.injected_bad_salt = False
        self.logged_in = False
        self.pending_code_hash = "mind_code_hash_195"


class MtProtoState:
    def __init__(self, dc2_host: str, dc2_port: int, dc3_port: int, phone: str, code: str, password: str, state_path: pathlib.Path):
        self.lock = threading.Lock()
        self.dc2_host = dc2_host
        self.dc2_port = dc2_port
        self.dc3_port = dc3_port
        self.phone = phone
        self.code = code
        self.password = password
        self.state_path = state_path

        self.keys = {}  # auth_key_id -> KeyRecord
        self.last_srv_msg_id = 0
        self.pts = 10
        self.next_msg_id = 50
        self.next_doc_id = 9100
        self.events = []
        self.upload_parts = {}  # file_id -> {part_idx: bytes}

        self.self_user = {
            "self_user": True,
            "contact": True,
            "bot": False,
            "id": 4242,
            "access_hash": 0x1122334455667788,
            "first_name": "Alice",
            "last_name": "MIND",
            "username": "alice_mt",
            "phone": phone,
        }
        self.peer_bob = {
            "self_user": False,
            "contact": True,
            "bot": False,
            "id": 701,
            "access_hash": 0x7010000000000701,
            "first_name": "Bob",
            "last_name": "MT",
            "username": "bob_mt",
            "phone": "15550701",
        }
        self.lab_channel = {
            "creator": False,
            "broadcast": False,
            "megagroup": True,
            "id": 501,
            "access_hash": 0x5010000000000501,
            "title": "MIND MTProto Lab",
            "username": "mind_mt_lab",
            "date": 1797040000,
        }

        # Documents stored per DC (doc 9001 lives on DC 3 to exercise FILE_MIGRATE_3!).
        self.documents = {
            9001: {
                "dc_id": 3 if dc3_port > 0 else 2,
                "access_hash": 556677,
                "file_name": "dc3_manual.txt",
                "mime_type": "text/plain",
                "bytes": b"MIND Core MTProto 2.0 DC-3 migrated file contents!\n",
                "date": 1797040005,
            }
        }

        now = int(time.time())
        doc9001 = self.documents[9001]
        self.messages_by_peer = {
            701: [
                {
                    "out": False,
                    "id": 11,
                    "from_id": ("peerUser", {"user_id": 701}),
                    "peer_id": ("peerUser", {"user_id": 701}),
                    "reply_to": None,
                    "date": now - 60,
                    "message": "Hello Alice over MTProto 2.0!",
                    "media": (
                        "messageMediaDocument",
                        {
                            "document": (
                                "document",
                                {
                                    "id": 9001,
                                    "access_hash": doc9001["access_hash"],
                                    "file_reference": b"",
                                    "date": doc9001["date"],
                                    "mime_type": doc9001["mime_type"],
                                    "size": len(doc9001["bytes"]),
                                    "dc_id": doc9001["dc_id"],
                                    "attributes": [
                                        ("documentAttributeFilename", {"file_name": doc9001["file_name"]})
                                    ],
                                },
                            )
                        },
                    ),
                    "edit_date": None,
                }
            ],
            -1_000_000_000_501: [
                {
                    "out": False,
                    "id": 12,
                    "from_id": ("peerUser", {"user_id": 701}),
                    "peer_id": ("peerChannel", {"channel_id": 501}),
                    "reply_to": None,
                    "date": now - 30,
                    "message": "Welcome to MIND MTProto Lab (Layer 195)!",
                    "media": None,
                    "edit_date": None,
                }
            ],
        }
        self.diff_queue = []  # (pts, ("message", dict))

        # Optional 2FA SRP-6a parameters when `--password` is configured.
        self.srp_salt1 = b"mind_srp_salt1_a"
        self.srp_salt2 = b"mind_srp_salt2_b"
        self.srp_id = 88990011
        self.srp_b_sec = int.from_bytes(bytes([0x42]) * 256, "big")
        self.srp_v = 0
        self.srp_B_bytes = b""
        if password:
            pw_b = password.encode("utf-8")
            inner_pw = hashlib.sha256(self.srp_salt1 + pw_b + self.srp_salt1).digest()
            ph1 = hashlib.sha256(self.srp_salt2 + inner_pw + self.srp_salt2).digest()
            pbkdf = hashlib.pbkdf2_hmac("sha512", ph1, self.srp_salt1, 100_000, dklen=64)
            ph2 = hashlib.sha256(self.srp_salt2 + pbkdf + self.srp_salt2).digest()
            x = int.from_bytes(ph2, "big")
            self.srp_v = pow(DH_G, x, DH_P)
            g_pad = DH_G.to_bytes(256, "big")
            k = int.from_bytes(hashlib.sha256(DH_P_BYTES + g_pad).digest(), "big")
            srp_B = (k * self.srp_v + pow(DH_G, self.srp_b_sec, DH_P)) % DH_P
            self.srp_B_bytes = srp_B.to_bytes(256, "big")

        self._persist_locked()

    def next_server_msg_id_locked(self) -> int:
        cand = (int(time.time()) << 32) | 1
        if cand <= self.last_srv_msg_id:
            cand = self.last_srv_msg_id + 4
        self.last_srv_msg_id = cand
        return cand

    def record_event_locked(self, tag: str):
        self.events.append(tag)
        self._persist_locked()

    def _persist_locked(self):
        sent_summary = []
        for pid, msgs in self.messages_by_peer.items():
            for m in msgs:
                if m["out"]:
                    sent_summary.append(
                        {
                            "peer_id": pid,
                            "id": m["id"],
                            "text": m["message"],
                            "edited": m["edit_date"] is not None,
                            "has_media": m["media"] is not None,
                        }
                    )
        data = {
            "layer": SCHEMA.layer,
            "authorized_keys": len(self.keys),
            "pts": self.pts,
            "events": self.events[-200:],
            "sent_messages": sent_summary,
            "documents_count": len(self.documents),
        }
        tmp = self.state_path.with_suffix(".tmp")
        tmp.write_text(json.dumps(data, indent=2), encoding="utf-8")
        tmp.replace(self.state_path)


def _recv_exact(sock, n: int) -> bytes:
    buf = bytearray()
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            raise EOFError("client closed socket")
        buf.extend(chunk)
    return bytes(buf)


def _input_peer_to_dialog_and_tl(in_peer):
    cname, fields = in_peer
    if cname == "inputPeerChannel":
        cid = fields["channel_id"]
        return -1_000_000_000_000 - cid, ("peerChannel", {"channel_id": cid})
    if cname == "inputPeerChat":
        cid = fields["chat_id"]
        return -cid, ("peerChat", {"chat_id": cid})
    if cname == "inputPeerUser":
        uid = fields["user_id"]
        return uid, ("peerUser", {"user_id": uid})
    return 4242, ("peerUser", {"user_id": 4242})


def make_handler(state_holder, this_dc_id: int):
    class Handler(socketserver.BaseRequestHandler):
        def setup(self):
            self.state = state_holder[0]
            self.mode = None
            self.hs_nonce = None
            self.hs_server_nonce = None
            self.hs_new_nonce = None
            self.hs_a = None

        def send_frame(self, payload: bytes):
            if self.mode == "padded":
                # Exercise full 0..15-byte MTProto padded-intermediate tail (including >=4 bytes) on client!
                pad = os.urandom(7)
                body = payload + pad
            else:
                body = payload
            self.request.sendall(struct.pack("<I", len(body)) + body)

        def recv_frame(self) -> bytes:
            hdr = _recv_exact(self.request, 4)
            length = struct.unpack("<I", hdr)[0]
            if length > 4 * 1024 * 1024:
                raise ValueError(f"frame too large: {length}")
            body = _recv_exact(self.request, length)
            if self.mode == "padded" and len(body) >= 20:
                auth_key_id = struct.unpack_from("<q", body, 0)[0]
                if auth_key_id == 0:
                    mlen = struct.unpack_from("<I", body, 16)[0]
                    exact = 20 + mlen
                    if exact <= len(body) <= exact + 15:
                        body = body[:exact]
                elif len(body) >= 40:
                    rem = (len(body) - 24) % 16
                    if rem:
                        body = body[:-rem]
            return body

        def handle(self):
            state = self.state
            try:
                init = _recv_exact(self.request, 4)
            except EOFError:
                return
            magic = struct.unpack("<I", init)[0]
            if magic == 0xEEEEEEEE:
                self.mode = "intermediate"
            elif magic == 0xDDDDDDDD:
                self.mode = "padded"
            else:
                return
            with state.lock:
                state.record_event_locked(f"DC{this_dc_id}_CONN_{self.mode}")

            while True:
                try:
                    pkt = self.recv_frame()
                except (EOFError, OSError):
                    break
                if len(pkt) < 20:
                    break
                auth_key_id = struct.unpack_from("<q", pkt, 0)[0]
                if auth_key_id == 0:
                    self.handle_unencrypted(pkt)
                else:
                    self.handle_encrypted(auth_key_id, pkt)

        def send_unencrypted(self, tl_payload: bytes):
            state = self.state
            with state.lock:
                srv_mid = state.next_server_msg_id_locked()
            pkt = struct.pack("<qqI", 0, srv_mid, len(tl_payload)) + tl_payload
            self.send_frame(pkt)

        def handle_unencrypted(self, pkt: bytes):
            state = self.state
            _, _cli_mid, mlen = struct.unpack_from("<qqI", pkt, 0)
            tl_body = pkt[20 : 20 + mlen]
            (cname, fields), _ = tl_gen.py_decode_boxed(SCHEMA, tl_body, 0)

            if cname == "req_pq_multi":
                self.hs_nonce = fields["nonce"]
                self.hs_server_nonce = os.urandom(16)
                resp = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "resPQ",
                    {
                        "nonce": self.hs_nonce,
                        "server_nonce": self.hs_server_nonce,
                        "pq": PQ_BYTES,
                        "server_public_key_fingerprints": [RSA_FP],
                    },
                )
                self.send_unencrypted(resp)

            elif cname == "req_DH_params":
                assert fields["nonce"] == self.hs_nonce
                assert fields["server_nonce"] == self.hs_server_nonce
                assert fields["public_key_fingerprint"] == RSA_FP
                enc_int = int.from_bytes(fields["encrypted_data"], "big")
                rsa_plain = pow(enc_int, RSA_D, RSA_N).to_bytes(256, "big")
                assert rsa_plain[0] == 0
                want_sha1 = rsa_plain[1:21]
                (icname, ifields), end_off = tl_gen.py_decode_boxed(SCHEMA, rsa_plain, 21)
                assert icname == "p_q_inner_data_dc"
                assert hashlib.sha1(rsa_plain[21:end_off]).digest() == want_sha1
                p_i = int.from_bytes(ifields["p"], "big")
                q_i = int.from_bytes(ifields["q"], "big")
                assert (p_i, q_i) == (PQ_P, PQ_Q)
                self.hs_new_nonce = ifields["new_nonce"]

                # Pick server DH secret `a` so `g_a` is inside (2^{2048-64}, p - 2^{2048-64}).
                while True:
                    a_cand = int.from_bytes(os.urandom(255), "big") | 65537
                    g_a = pow(DH_G, a_cand, DH_P)
                    if DH_MARGIN < g_a < (DH_P - DH_MARGIN):
                        self.hs_a = a_cand
                        break

                inner_dh = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "server_DH_inner_data",
                    {
                        "nonce": self.hs_nonce,
                        "server_nonce": self.hs_server_nonce,
                        "g": DH_G,
                        "dh_prime": DH_P_BYTES,
                        "g_a": g_a.to_bytes(256, "big"),
                        "server_time": int(time.time()),
                    },
                )
                raw = hashlib.sha1(inner_dh).digest() + inner_dh
                pad_len = (16 - (len(raw) % 16)) % 16
                raw_padded = raw + os.urandom(pad_len)
                tmp_key, tmp_iv = derive_dh_tmp_aes_key_iv(self.hs_new_nonce, self.hs_server_nonce)
                enc_ans = aes256_ige_encrypt(tmp_key, tmp_iv, raw_padded)
                resp = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "server_DH_Params_ok",
                    {
                        "nonce": self.hs_nonce,
                        "server_nonce": self.hs_server_nonce,
                        "encrypted_answer": enc_ans,
                    },
                )
                self.send_unencrypted(resp)

            elif cname == "set_client_DH_params":
                assert fields["nonce"] == self.hs_nonce
                assert fields["server_nonce"] == self.hs_server_nonce
                tmp_key, tmp_iv = derive_dh_tmp_aes_key_iv(self.hs_new_nonce, self.hs_server_nonce)
                dec = aes256_ige_decrypt(tmp_key, tmp_iv, fields["encrypted_data"])
                want_sha1 = dec[:20]
                (ccname, cfields), c_end = tl_gen.py_decode_boxed(SCHEMA, dec, 20)
                assert ccname == "client_DH_inner_data"
                assert hashlib.sha1(dec[20:c_end]).digest() == want_sha1
                g_b = int.from_bytes(cfields["g_b"], "big")
                assert DH_MARGIN < g_b < (DH_P - DH_MARGIN)

                shared = pow(g_b, self.hs_a, DH_P).to_bytes(256, "big")
                key_id, aux_hash = auth_key_fingerprint(shared)
                nn0 = struct.unpack_from("<q", self.hs_new_nonce, 0)[0]
                sn0 = struct.unpack_from("<q", self.hs_server_nonce, 0)[0]
                init_salt = nn0 ^ sn0
                with state.lock:
                    state.keys[key_id] = KeyRecord(shared, init_salt)
                    state.record_event_locked(f"DC{this_dc_id}_DH_KEY_OK")

                nh1 = compute_new_nonce_hash(self.hs_new_nonce, 1, aux_hash)
                resp = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "dh_gen_ok",
                    {
                        "nonce": self.hs_nonce,
                        "server_nonce": self.hs_server_nonce,
                        "new_nonce_hash1": nh1,
                    },
                )
                self.send_unencrypted(resp)

        def seal_server_packet(self, krec: KeyRecord, session_id: int, seq_no: int, inner_tl: bytes) -> bytes:
            state = self.state
            with state.lock:
                srv_mid = state.next_server_msg_id_locked()
            hdr = struct.pack("<qqqii", krec.server_salt, session_id, srv_mid, seq_no, len(inner_tl))
            base = hdr + inner_tl
            pad_len = 12
            rem = (len(base) + pad_len) % 16
            if rem:
                pad_len += 16 - rem
            plain = base + os.urandom(pad_len)
            msg_key = compute_msg_key(krec.auth_key, 8, plain)
            aes_k, aes_iv = derive_aes_key_iv(krec.auth_key, msg_key, 8)
            ct = aes256_ige_encrypt(aes_k, aes_iv, plain)
            key_id, _ = auth_key_fingerprint(krec.auth_key)
            return struct.pack("<q", key_id) + msg_key + ct

        def send_rpc_result(self, krec: KeyRecord, session_id: int, req_msg_id: int, result_tl: bytes):
            wrapped = struct.pack("<Iq", RPC_RESULT_ID, req_msg_id) + result_tl
            self.send_frame(self.seal_server_packet(krec, session_id, 1, wrapped))

        def send_rpc_error(self, krec: KeyRecord, session_id: int, req_msg_id: int, code: int, message: str):
            err_tl = tl_gen.py_encode_combinator(
                SCHEMA,
                "rpc_error",
                {"error_code": code, "error_message": message},
            )
            self.send_rpc_result(krec, session_id, req_msg_id, err_tl)

        def handle_encrypted(self, auth_key_id: int, pkt: bytes):
            state = self.state
            with state.lock:
                krec = state.keys.get(auth_key_id)
            if krec is None:
                self.request.sendall(struct.pack("<i", -404))
                return
            msg_key = pkt[8:24]
            ct = pkt[24:]
            aes_k, aes_iv = derive_aes_key_iv(krec.auth_key, msg_key, 0)
            plain = aes256_ige_decrypt(aes_k, aes_iv, ct)
            want_mk = compute_msg_key(krec.auth_key, 0, plain)
            if not hmac.compare_digest(msg_key, want_mk):
                raise ValueError("client msg_key mismatch")

            salt, session_id, cli_mid, cli_seq, msg_len = struct.unpack_from("<qqqii", plain, 0)
            if cli_mid % 4 != 0:
                raise ValueError(f"invalid client msg_id parity {cli_mid}")
            pad_len = len(plain) - (32 + msg_len)
            if not (12 <= pad_len <= 1024):
                raise ValueError(f"invalid client MTProto 2.0 padding {pad_len}")
            body = plain[32 : 32 + msg_len]

            cid = struct.unpack_from("<I", body, 0)[0]
            if cid == MSG_CONTAINER_ID:
                count = struct.unpack_from("<I", body, 4)[0]
                at = 8
                for _ in range(count):
                    im_id, im_seq, im_bytes = struct.unpack_from("<qii", body, at)
                    at += 16
                    sub = body[at : at + im_bytes]
                    at += im_bytes
                    self.dispatch_inner(krec, salt, session_id, im_id, im_seq, sub)
            else:
                self.dispatch_inner(krec, salt, session_id, cli_mid, cli_seq, body)

        def dispatch_inner(self, krec: KeyRecord, salt: int, session_id: int, cli_mid: int, cli_seq: int, body: bytes):
            state = self.state
            (cname, fields), _ = tl_gen.py_decode_boxed(SCHEMA, body, 0)

            if cname == "msgs_ack":
                with state.lock:
                    state.record_event_locked(f"ACK:{len(fields['msg_ids'])}")
                return

            if cname == "ping":
                pong = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "pong",
                    {"msg_id": cli_mid, "ping_id": fields["ping_id"]},
                )
                self.send_frame(self.seal_server_packet(krec, session_id, 0, pong))
                return

            # Exercise `bad_server_salt` once per DC 2 key on the first `messages.sendMessage` call,
            # or whenever the client sends an outdated salt!
            with state.lock:
                force_rotate = (
                    this_dc_id == 2
                    and cname == "messages.sendMessage"
                    and not krec.injected_bad_salt
                )
                if force_rotate:
                    krec.injected_bad_salt = True
                    krec.server_salt = struct.unpack("<q", os.urandom(8))[0]
                wrong_salt = salt != krec.server_salt
                cur_salt = krec.server_salt
                if wrong_salt:
                    state.record_event_locked("BAD_SERVER_SALT")

            if wrong_salt:
                bad_tl = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "bad_server_salt",
                    {
                        "bad_msg_id": cli_mid,
                        "bad_msg_seqno": cli_seq,
                        "error_code": 48,
                        "new_server_salt": cur_salt,
                    },
                )
                self.send_frame(self.seal_server_packet(krec, session_id, 0, bad_tl))
                return

            if cname == "help.getConfig":
                dcs = [
                    (
                        "dcOption",
                        {
                            "ipv6": False,
                            "media_only": False,
                            "tcpo_only": False,
                            "cdn": False,
                            "static_addr": True,
                            "id": 2,
                            "ip_address": state.dc2_host,
                            "port": state.dc2_port,
                        },
                    )
                ]
                if state.dc3_port > 0:
                    dcs.append(
                        (
                            "dcOption",
                            {
                                "ipv6": False,
                                "media_only": False,
                                "tcpo_only": False,
                                "cdn": False,
                                "static_addr": True,
                                "id": 3,
                                "ip_address": state.dc2_host,
                                "port": state.dc3_port,
                            },
                        )
                    )
                now = int(time.time())
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "config",
                    {
                        "date": now,
                        "expires": now + 3600,
                        "test_mode": True,
                        "this_dc": this_dc_id,
                        "dc_options": dcs,
                        "chat_size_max": 200,
                        "message_length_max": 4096,
                    },
                )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "auth.exportLoginToken":
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "auth.loginToken",
                    {"expires": int(time.time()) + 300, "token": b"mind_qr_login_tok_195"},
                )
                with state.lock:
                    state.record_event_locked("QR_EXPORT_TOKEN")
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "auth.sendCode":
                if fields["phone_number"] != state.phone:
                    self.send_rpc_error(krec, session_id, cli_mid, 400, "PHONE_NUMBER_INVALID")
                    return
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "auth.sentCode",
                    {
                        "type": ("auth.sentCodeTypeApp", {"length": len(state.code)}),
                        "phone_code_hash": krec.pending_code_hash,
                        "timeout": 60,
                    },
                )
                with state.lock:
                    state.record_event_locked("AUTH_SEND_CODE")
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "auth.signIn":
                if fields.get("phone_code") != state.code or fields["phone_code_hash"] != krec.pending_code_hash:
                    self.send_rpc_error(krec, session_id, cli_mid, 400, "PHONE_CODE_INVALID")
                    return
                if state.password:
                    with state.lock:
                        state.record_event_locked("AUTH_2FA_REQUIRED")
                    self.send_rpc_error(krec, session_id, cli_mid, 401, "SESSION_PASSWORD_NEEDED")
                    return
                krec.logged_in = True
                with state.lock:
                    state.record_event_locked("AUTH_SIGN_IN_OK")
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "auth.authorization",
                    {"tmp_sessions": None, "user": ("user", state.self_user)},
                )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "account.getPassword":
                algo = (
                    "passwordKdfAlgoSHA256SHA256PBKDF2HMACSHA512iter100000SHA256ModPow",
                    {
                        "salt1": state.srp_salt1,
                        "salt2": state.srp_salt2,
                        "g": DH_G,
                        "p": DH_P_BYTES,
                    },
                )
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "account.password",
                    {
                        "has_password": True,
                        "current_algo": algo,
                        "srp_B": state.srp_B_bytes,
                        "srp_id": state.srp_id,
                        "hint": "MIND test cloud password",
                    },
                )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "auth.checkPassword":
                p_cname, p_fields = fields["password"]
                if p_cname != "inputCheckPasswordSRP" or p_fields["srp_id"] != state.srp_id:
                    self.send_rpc_error(krec, session_id, cli_mid, 400, "SRP_ID_INVALID")
                    return
                a_pad = p_fields["A"]
                a_int = int.from_bytes(a_pad, "big")
                if not (DH_MARGIN < a_int < (DH_P - DH_MARGIN)):
                    self.send_rpc_error(krec, session_id, cli_mid, 400, "PASSWORD_HASH_INVALID")
                    return
                u = int.from_bytes(hashlib.sha256(a_pad + state.srp_B_bytes).digest(), "big")
                s_srv = pow((a_int * pow(state.srp_v, u, DH_P)) % DH_P, state.srp_b_sec, DH_P).to_bytes(256, "big")
                k_shared = hashlib.sha256(s_srv).digest()
                hp = hashlib.sha256(DH_P_BYTES).digest()
                hg = hashlib.sha256(DH_G.to_bytes(256, "big")).digest()
                h_xor = bytes(x ^ y for x, y in zip(hp, hg))
                want_m1 = hashlib.sha256(
                    h_xor
                    + hashlib.sha256(state.srp_salt1).digest()
                    + hashlib.sha256(state.srp_salt2).digest()
                    + a_pad
                    + state.srp_B_bytes
                    + k_shared
                ).digest()
                if not hmac.compare_digest(want_m1, p_fields["M1"]):
                    self.send_rpc_error(krec, session_id, cli_mid, 400, "PASSWORD_HASH_INVALID")
                    return
                krec.logged_in = True
                with state.lock:
                    state.record_event_locked("AUTH_2FA_SRP_OK")
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "auth.authorization",
                    {"tmp_sessions": None, "user": ("user", state.self_user)},
                )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "updates.getState":
                with state.lock:
                    pts = state.pts
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "updates.state",
                    {"pts": pts, "qts": 0, "date": int(time.time()), "seq": 1, "unread_count": 0},
                )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "updates.getDifference":
                cli_pts = fields["pts"]
                with state.lock:
                    cur_pts = state.pts
                    fresh = [m for (p, m) in state.diff_queue if p > cli_pts]
                now = int(time.time())
                if not fresh:
                    res = tl_gen.py_encode_combinator(
                        SCHEMA,
                        "updates.differenceEmpty",
                        {"date": now, "seq": 1},
                    )
                else:
                    res = tl_gen.py_encode_combinator(
                        SCHEMA,
                        "updates.difference",
                        {
                            "new_messages": fresh,
                            "other_updates": [],
                            "chats": [("channel", state.lab_channel)],
                            "users": [("user", state.self_user), ("user", state.peer_bob)],
                            "state": (
                                "updates.state",
                                {"pts": cur_pts, "qts": 0, "date": now, "seq": 1, "unread_count": 0},
                            ),
                        },
                    )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "messages.getDialogs":
                with state.lock:
                    dialogs = []
                    top_msgs = []
                    for pid, msgs in state.messages_by_peer.items():
                        top_id = msgs[-1]["id"] if msgs else 0
                        if pid == -1_000_000_000_501:
                            tl_peer = ("peerChannel", {"channel_id": 501})
                        else:
                            tl_peer = ("peerUser", {"user_id": pid})
                        unread = sum(1 for m in msgs if not m["out"])
                        dialogs.append(
                            (
                                "dialog",
                                {
                                    "pinned": pid == 701,
                                    "peer": tl_peer,
                                    "top_message": top_id,
                                    "read_inbox_max_id": 0,
                                    "read_outbox_max_id": top_id,
                                    "unread_count": unread,
                                },
                            )
                        )
                        if msgs:
                            top_msgs.append(("message", dict(msgs[-1])))
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "messages.dialogs",
                    {
                        "dialogs": dialogs,
                        "messages": top_msgs,
                        "chats": [("channel", state.lab_channel)],
                        "users": [("user", state.self_user), ("user", state.peer_bob)],
                    },
                )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "messages.getHistory":
                pid, _ = _input_peer_to_dialog_and_tl(fields["peer"])
                limit = max(1, min(100, fields["limit"]))
                with state.lock:
                    msgs = [("message", dict(m)) for m in state.messages_by_peer.get(pid, [])[-limit:]]
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "messages.messages",
                    {
                        "messages": msgs,
                        "chats": [("channel", state.lab_channel)],
                        "users": [("user", state.self_user), ("user", state.peer_bob)],
                    },
                )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "messages.sendMessage":
                pid, tl_peer = _input_peer_to_dialog_and_tl(fields["peer"])
                now = int(time.time())
                with state.lock:
                    mid = state.next_msg_id
                    state.next_msg_id += 1
                    state.pts += 1
                    pts = state.pts
                    msg_dict = {
                        "out": True,
                        "id": mid,
                        "from_id": ("peerUser", {"user_id": 4242}),
                        "peer_id": tl_peer,
                        "reply_to": fields.get("reply_to"),
                        "date": now,
                        "message": fields["message"],
                        "media": None,
                        "edit_date": None,
                    }
                    state.messages_by_peer.setdefault(pid, []).append(msg_dict)
                    state.record_event_locked(f"SEND_MSG:{pid}:{mid}")
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "updateShortSentMessage",
                    {"out": True, "id": mid, "pts": pts, "pts_count": 1, "date": now},
                )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "messages.editMessage":
                pid, _ = _input_peer_to_dialog_and_tl(fields["peer"])
                target_id = fields["id"]
                new_text = fields.get("message") or ""
                now = int(time.time())
                edited_msg = None
                with state.lock:
                    for m in state.messages_by_peer.get(pid, []):
                        if m["id"] == target_id:
                            m["message"] = new_text
                            m["edit_date"] = now
                            edited_msg = dict(m)
                            break
                    if edited_msg is not None:
                        state.pts += 1
                        pts = state.pts
                        state.record_event_locked(f"EDIT_MSG:{pid}:{target_id}")
                if edited_msg is None:
                    self.send_rpc_error(krec, session_id, cli_mid, 400, "MESSAGE_ID_INVALID")
                    return
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "updates",
                    {
                        "updates": [
                            ("updateEditMessage", {"message": ("message", edited_msg), "pts": pts, "pts_count": 1})
                        ],
                        "users": [("user", state.self_user), ("user", state.peer_bob)],
                        "chats": [("channel", state.lab_channel)],
                        "date": now,
                        "seq": 1,
                    },
                )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "messages.deleteMessages":
                del_set = set(fields["id"])
                with state.lock:
                    for msgs in state.messages_by_peer.values():
                        msgs[:] = [m for m in msgs if m["id"] not in del_set]
                    state.pts += 1
                    pts = state.pts
                    state.record_event_locked(f"DELETE_MSGS:{len(del_set)}")
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "messages.affectedMessages",
                    {"pts": pts, "pts_count": 1},
                )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "messages.readHistory":
                with state.lock:
                    pts = state.pts
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "messages.affectedMessages",
                    {"pts": pts, "pts_count": 0},
                )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "upload.saveFilePart":
                fid = fields["file_id"]
                part = fields["file_part"]
                with state.lock:
                    state.upload_parts.setdefault(fid, {})[part] = fields["bytes"]
                res = struct.pack("<I", tl_gen.BOOL_TRUE_ID)
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "messages.sendMedia":
                pid, tl_peer = _input_peer_to_dialog_and_tl(fields["peer"])
                m_cname, m_fields = fields["media"]
                assert m_cname == "inputMediaUploadedDocument"
                _, f_fields = m_fields["file"]
                up_fid = f_fields["id"]
                parts_n = f_fields["parts"]
                fname = f_fields["name"]
                mime = m_fields["mime_type"]
                now = int(time.time())
                with state.lock:
                    part_map = state.upload_parts.pop(up_fid, {})
                    assembled = b"".join(part_map.get(i, b"") for i in range(parts_n))
                    doc_id = state.next_doc_id
                    state.next_doc_id += 1
                    access_hash = 0x44000000 | doc_id
                    state.documents[doc_id] = {
                        "dc_id": this_dc_id,
                        "access_hash": access_hash,
                        "file_name": fname,
                        "mime_type": mime,
                        "bytes": assembled,
                        "date": now,
                    }
                    mid = state.next_msg_id
                    state.next_msg_id += 1
                    state.pts += 1
                    pts = state.pts
                    tl_doc = (
                        "document",
                        {
                            "id": doc_id,
                            "access_hash": access_hash,
                            "file_reference": b"",
                            "date": now,
                            "mime_type": mime,
                            "size": len(assembled),
                            "dc_id": this_dc_id,
                            "attributes": [("documentAttributeFilename", {"file_name": fname})],
                        },
                    )
                    msg_dict = {
                        "out": True,
                        "id": mid,
                        "from_id": ("peerUser", {"user_id": 4242}),
                        "peer_id": tl_peer,
                        "reply_to": fields.get("reply_to"),
                        "date": now,
                        "message": fields["message"],
                        "media": ("messageMediaDocument", {"document": tl_doc}),
                        "edit_date": None,
                    }
                    state.messages_by_peer.setdefault(pid, []).append(msg_dict)
                    state.record_event_locked(f"UPLOAD_DOC:{doc_id}:{len(assembled)}")
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "updates",
                    {
                        "updates": [
                            ("updateNewMessage", {"message": ("message", msg_dict), "pts": pts, "pts_count": 1})
                        ],
                        "users": [("user", state.self_user), ("user", state.peer_bob)],
                        "chats": [("channel", state.lab_channel)],
                        "date": now,
                        "seq": 1,
                    },
                )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            elif cname == "upload.getFile":
                loc_cname, loc_fields = fields["location"]
                if loc_cname != "inputDocumentFileLocation":
                    self.send_rpc_error(krec, session_id, cli_mid, 400, "LOCATION_INVALID")
                    return
                doc_id = loc_fields["id"]
                with state.lock:
                    doc = state.documents.get(doc_id)
                if doc is None or doc["access_hash"] != loc_fields["access_hash"]:
                    self.send_rpc_error(krec, session_id, cli_mid, 400, "DOCUMENT_INVALID")
                    return
                if doc["dc_id"] != this_dc_id:
                    with state.lock:
                        state.record_event_locked(f"FILE_MIGRATE_{doc['dc_id']}")
                    self.send_rpc_error(krec, session_id, cli_mid, 303, f"FILE_MIGRATE_{doc['dc_id']}")
                    return
                off = max(0, fields["offset"])
                lim = max(1, fields["limit"])
                chunk = doc["bytes"][off : off + lim]
                with state.lock:
                    state.record_event_locked(f"DOWNLOAD_DOC:DC{this_dc_id}:{doc_id}:{len(chunk)}")
                res = tl_gen.py_encode_combinator(
                    SCHEMA,
                    "upload.file",
                    {
                        "type": ("storage.fileUnknown", {}),
                        "mtime": doc["date"],
                        "bytes": chunk,
                    },
                )
                self.send_rpc_result(krec, session_id, cli_mid, res)

            else:
                self.send_rpc_error(krec, session_id, cli_mid, 400, f"METHOD_INVALID_{cname}")

    return Handler


class ThreadedTCPServer(socketserver.ThreadingMixIn, socketserver.TCPServer):
    daemon_threads = True
    allow_reuse_address = True


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--bind", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=0, help="DC 2 TCP port (0 = ephemeral)")
    ap.add_argument("--dc-host", default="10.0.2.2", help="DC IP/host advertised in help.getConfig")
    ap.add_argument("--dc3-port", type=int, default=-1, help="DC 3 TCP port (0 = ephemeral, -1 = disable)")
    ap.add_argument("--rsa-pub-out", type=pathlib.Path, required=True)
    ap.add_argument("--state-json", type=pathlib.Path, required=True)
    ap.add_argument("--phone", default="15550199")
    ap.add_argument("--code", default="42424")
    ap.add_argument("--password", default="", help="if set, requires 2FA SRP-6a cloud password")
    args = ap.parse_args()

    args.rsa_pub_out.parent.mkdir(parents=True, exist_ok=True)
    args.rsa_pub_out.write_text(f"n={RSA_N_BYTES.hex()}\ne={RSA_E}\n", encoding="utf-8")

    # Bind servers first so exact ephemeral ports are known for `help.getConfig`.
    state_holder = [None]

    srv2 = ThreadedTCPServer((args.bind, args.port), make_handler(state_holder, 2))
    dc2_port = srv2.server_address[1]
    srv3 = None
    dc3_port = 0
    if args.dc3_port >= 0:
        srv3 = ThreadedTCPServer((args.bind, args.dc3_port), make_handler(state_holder, 3))
        dc3_port = srv3.server_address[1]

    state_holder[0] = MtProtoState(
        dc2_host=args.dc_host,
        dc2_port=dc2_port,
        dc3_port=dc3_port,
        phone=args.phone,
        code=args.code,
        password=args.password,
        state_path=args.state_json,
    )

    if srv3 is not None:
        t3 = threading.Thread(target=srv3.serve_forever, daemon=True)
        t3.start()

    print(f"READY {dc2_port} {dc3_port}", flush=True)
    try:
        srv2.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        srv2.server_close()
        if srv3 is not None:
            srv3.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
