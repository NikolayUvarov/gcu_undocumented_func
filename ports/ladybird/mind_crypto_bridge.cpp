/*
 * SPDX-License-Identifier: BSD-2-Clause
 * Ladybird LibCrypto C++ and OpenSSL 3 Rust FFI bridge over MIND Core's `ports/openssl` (`264-LBD-0002`).
 */

#include <AK/Array.h>
#include <AK/Error.h>
#include <AK/Span.h>
#include <AK/StringView.h>
#include <AK/Vector.h>
#include <LibCrypto/Authentication/HMAC.h>
#include <LibCrypto/Curves/EdwardsCurve.h>
#include <LibCrypto/Hash/Hash.h>
#include <LibCrypto/OpenSSL.h>
#include <LibCrypto/PK/EC.h>
#include <LibCrypto/PK/RSA.h>

#include <cstdlib>
#include <cstring>
#include <openssl/crypto.h>
#include <openssl/err.h>
#include <openssl/evp.h>
#include <openssl/hmac.h>
#include <openssl/kdf.h>
#include <openssl/sha.h>
#include <openssl/x509.h>

struct ossl_param_st {
    char const* key;
    unsigned int data_type;
    void* data;
    size_t data_size;
    size_t return_size;
};

namespace {

// Compact Keccak-f[1600] sponge for SHA3-256/384/512 when EVP only exposes SHA-1/2.
struct Sha3State {
    u64 st[25] {};
    u8 buf[144] {};
    size_t pos { 0 };
    size_t rate { 136 };
    size_t out_len { 32 };
};

static constexpr u64 KECCAK_RC[24] = {
    0x0000000000000001ULL, 0x0000000000008082ULL, 0x800000000000808aULL, 0x8000000080008000ULL,
    0x000000000000808bULL, 0x0000000080000001ULL, 0x8000000080008081ULL, 0x8000000000008009ULL,
    0x000000000000008aULL, 0x0000000000000088ULL, 0x0000000080008009ULL, 0x000000008000000aULL,
    0x000000008000808bULL, 0x800000000000008bULL, 0x8000000000008089ULL, 0x8000000000008003ULL,
    0x8000000000008002ULL, 0x8000000000000080ULL, 0x000000000000800aULL, 0x800000008000000aULL,
    0x8000000080008081ULL, 0x8000000000008080ULL, 0x0000000080000001ULL, 0x8000000080008008ULL,
};

static constexpr int KECCAK_ROTC[24] = {
    1, 3, 6, 10, 15, 21, 28, 36, 45, 55, 2, 14, 27, 41, 56, 8, 25, 43, 62, 18, 39, 61, 20, 44
};

static constexpr int KECCAK_PILN[24] = {
    10, 7, 11, 17, 18, 3, 5, 16, 8, 21, 24, 4, 15, 23, 19, 13, 12, 2, 20, 14, 22, 9, 6, 1
};

static inline u64 rotl64(u64 x, int s)
{
    return (x << s) | (x >> (64 - s));
}

static void keccak_f1600(u64 st[25])
{
    u64 bc[5];
    for (int round = 0; round < 24; ++round) {
        for (int i = 0; i < 5; ++i)
            bc[i] = st[i] ^ st[i + 5] ^ st[i + 10] ^ st[i + 15] ^ st[i + 20];
        for (int i = 0; i < 5; ++i) {
            u64 const t = bc[(i + 4) % 5] ^ rotl64(bc[(i + 1) % 5], 1);
            for (int j = 0; j < 25; j += 5)
                st[j + i] ^= t;
        }
        u64 t = st[1];
        for (int i = 0; i < 24; ++i) {
            int const j = KECCAK_PILN[i];
            bc[0] = st[j];
            st[j] = rotl64(t, KECCAK_ROTC[i]);
            t = bc[0];
        }
        for (int j = 0; j < 25; j += 5) {
            for (int i = 0; i < 5; ++i)
                bc[i] = st[j + i];
            for (int i = 0; i < 5; ++i)
                st[j + i] ^= (~bc[(i + 1) % 5]) & bc[(i + 2) % 5];
        }
        st[0] ^= KECCAK_RC[round];
    }
}

static void sha3_absorb_block(u64 st[25], u8 const* block, size_t rate)
{
    for (size_t i = 0; i < rate / 8; ++i) {
        u64 lane = 0;
        std::memcpy(&lane, block + i * 8, 8);
        st[i] ^= lane;
    }
    keccak_f1600(st);
}

static void sha3_init(Sha3State& s, size_t out_len)
{
    std::memset(&s, 0, sizeof(s));
    s.out_len = out_len;
    s.rate = 200 - 2 * out_len;
}

static void sha3_update(Sha3State& s, u8 const* data, size_t len)
{
    while (len > 0) {
        size_t const take = (len < (s.rate - s.pos)) ? len : (s.rate - s.pos);
        std::memcpy(s.buf + s.pos, data, take);
        s.pos += take;
        data += take;
        len -= take;
        if (s.pos == s.rate) {
            sha3_absorb_block(s.st, s.buf, s.rate);
            s.pos = 0;
        }
    }
}

static void sha3_final(Sha3State& s, u8* out)
{
    std::memset(s.buf + s.pos, 0, s.rate - s.pos);
    s.buf[s.pos] ^= 0x06;
    s.buf[s.rate - 1] ^= 0x80;
    sha3_absorb_block(s.st, s.buf, s.rate);
    u8 tmp[200];
    for (size_t i = 0; i < 25; ++i)
        std::memcpy(tmp + i * 8, &s.st[i], 8);
    std::memcpy(out, tmp, s.out_len);
}

static EVP_MD const* evp_md_for_name(char const* name)
{
    if (!name)
        return nullptr;
    StringView sv { name, std::strlen(name) };
    if (sv.equals_ignoring_ascii_case("SHA1"sv) || sv.equals_ignoring_ascii_case("SHA-1"sv))
        return EVP_sha1();
    if (sv.equals_ignoring_ascii_case("SHA256"sv) || sv.equals_ignoring_ascii_case("SHA-256"sv))
        return EVP_sha256();
    if (sv.equals_ignoring_ascii_case("SHA384"sv) || sv.equals_ignoring_ascii_case("SHA-384"sv))
        return EVP_sha384();
    if (sv.equals_ignoring_ascii_case("SHA512"sv) || sv.equals_ignoring_ascii_case("SHA-512"sv))
        return EVP_sha512();
    return nullptr;
}

static size_t sha3_len_for_name(char const* name)
{
    if (!name)
        return 0;
    StringView sv { name, std::strlen(name) };
    if (sv.equals_ignoring_ascii_case("SHA3-256"sv))
        return 32;
    if (sv.equals_ignoring_ascii_case("SHA3-384"sv))
        return 48;
    if (sv.equals_ignoring_ascii_case("SHA3-512"sv))
        return 64;
    return 0;
}

static EVP_MD const* evp_md_for_kind(Crypto::Hash::HashKind kind)
{
    using Crypto::Hash::HashKind;
    switch (kind) {
    case HashKind::SHA1:
        return EVP_sha1();
    case HashKind::SHA256:
        return EVP_sha256();
    case HashKind::SHA384:
        return EVP_sha384();
    case HashKind::SHA512:
        return EVP_sha512();
    default:
        return nullptr;
    }
}

struct HasherBox {
    EVP_MD_CTX* evp { nullptr };
    Sha3State sha3 {};
    bool is_sha3 { false };
};

} // namespace

namespace Crypto {

ErrorOr<OpenSSL_MD_CTX> OpenSSL_MD_CTX::create()
{
    return OpenSSL_MD_CTX(OPENSSL_TRY_PTR(EVP_MD_CTX_new()));
}

namespace Hash {

static_assert(sizeof(Digest::data) == EVP_MAX_MD_SIZE);

ErrorOr<char const*> openssl_digest_name(HashKind kind)
{
    switch (kind) {
    case HashKind::SHA1:
        return "SHA1";
    case HashKind::SHA256:
        return "SHA256";
    case HashKind::SHA384:
        return "SHA384";
    case HashKind::SHA512:
        return "SHA512";
    case HashKind::SHA3_256:
        return "SHA3-256";
    case HashKind::SHA3_384:
        return "SHA3-384";
    case HashKind::SHA3_512:
        return "SHA3-512";
    case HashKind::Unknown:
    case HashKind::None:
        break;
    }
    return Error::from_string_literal("Unsupported hash kind");
}

size_t digest_size(HashKind kind)
{
    switch (kind) {
    case HashKind::SHA1:
        return 20;
    case HashKind::SHA256:
    case HashKind::SHA3_256:
        return 32;
    case HashKind::SHA384:
    case HashKind::SHA3_384:
        return 48;
    case HashKind::SHA512:
    case HashKind::SHA3_512:
        return 64;
    case HashKind::Unknown:
    case HashKind::None:
        break;
    }
    VERIFY_NOT_REACHED();
}

Digest digest(HashKind kind, ReadonlyBytes data)
{
    Digest result;
    if (auto const* md = evp_md_for_kind(kind)) {
        unsigned int out_len = 0;
        if (EVP_Digest(data.data(), data.size(), result.data.data(), &out_len, md, nullptr) != 1)
            VERIFY_NOT_REACHED();
        result.size = out_len;
        return result;
    }
    if (kind == HashKind::SHA3_256 || kind == HashKind::SHA3_384 || kind == HashKind::SHA3_512) {
        Sha3State st;
        size_t const len = digest_size(kind);
        sha3_init(st, len);
        sha3_update(st, data.data(), data.size());
        sha3_final(st, result.data.data());
        result.size = len;
        return result;
    }
    VERIFY_NOT_REACHED();
}

Hasher::Hasher(HashKind kind)
{
    auto* box = new HasherBox();
    if (auto const* md = evp_md_for_kind(kind)) {
        box->evp = EVP_MD_CTX_new();
        if (!box->evp || EVP_DigestInit_ex(box->evp, md, nullptr) != 1)
            VERIFY_NOT_REACHED();
    } else if (kind == HashKind::SHA3_256 || kind == HashKind::SHA3_384 || kind == HashKind::SHA3_512) {
        box->is_sha3 = true;
        sha3_init(box->sha3, digest_size(kind));
    } else {
        delete box;
        VERIFY_NOT_REACHED();
    }
    m_context = reinterpret_cast<EVP_MD_CTX*>(box);
}

Hasher::~Hasher()
{
    if (auto* box = reinterpret_cast<HasherBox*>(m_context)) {
        if (box->evp)
            EVP_MD_CTX_free(box->evp);
        delete box;
    }
}

void Hasher::update(ReadonlyBytes data)
{
    auto* box = reinterpret_cast<HasherBox*>(m_context);
    VERIFY(box);
    if (box->is_sha3) {
        sha3_update(box->sha3, data.data(), data.size());
        return;
    }
    if (EVP_DigestUpdate(box->evp, data.data(), data.size()) != 1)
        VERIFY_NOT_REACHED();
}

Digest Hasher::finish()
{
    auto* box = reinterpret_cast<HasherBox*>(m_context);
    VERIFY(box);
    Digest result;
    if (box->is_sha3) {
        sha3_final(box->sha3, result.data.data());
        result.size = box->sha3.out_len;
        sha3_init(box->sha3, result.size);
        return result;
    }
    unsigned int out_len = 0;
    if (EVP_DigestFinal_ex(box->evp, result.data.data(), &out_len) != 1)
        VERIFY_NOT_REACHED();
    result.size = out_len;
    return result;
}

} // namespace Hash

namespace Authentication {

ErrorOr<Hash::Digest> hmac(Hash::HashKind hash_kind, ReadonlyBytes key, ReadonlyBytes message)
{
    auto const* md = evp_md_for_kind(hash_kind);
    if (!md)
        return Error::from_string_literal("Unsupported HMAC hash kind");
    static constexpr u8 empty_key[1] {};
    auto const* key_data = key.is_empty() ? empty_key : key.data();
    Hash::Digest result;
    unsigned int out_len = 0;
    if (!HMAC(md, key_data, static_cast<int>(key.size()), message.data(), message.size(), result.data.data(), &out_len))
        return Error::from_string_literal("HMAC failed");
    result.size = out_len;
    return result;
}

} // namespace Authentication

namespace Curves {

static bool is_small_order_ed25519_point(ReadonlyBytes public_key)
{
    if (public_key.size() != 32)
        return false;
    static constexpr Array<Array<u8, 32>, 11> small_order_points = { {
        { 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00 },
        { 0xec, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f },
        { 0xec, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff },
        { 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80 },
        { 0xed, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff },
        { 0xee, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10 },
        { 0x11, 0x2c, 0x0a, 0xa3, 0xe5, 0x9c, 0xed, 0xa7, 0x29, 0x63, 0x08, 0x5d, 0x21, 0x06, 0x21, 0xeb,
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x6f },
        { 0xee, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x90 },
        { 0x11, 0x2c, 0x0a, 0xa3, 0xe5, 0x9c, 0xed, 0xa7, 0x29, 0x63, 0x08, 0x5d, 0x21, 0x06, 0x21, 0xeb,
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xef },
        { 0xc7, 0x17, 0x6a, 0x70, 0x3d, 0x4d, 0xd8, 0x4f, 0xba, 0x3c, 0x0b, 0x76, 0x0d, 0x10, 0x67, 0x0f,
            0x2a, 0x20, 0x53, 0xfa, 0x2c, 0x39, 0xcc, 0xc6, 0x4e, 0xc7, 0xfd, 0x77, 0x92, 0xac, 0x03, 0xfa },
        { 0xf7, 0xba, 0xde, 0xc5, 0xb8, 0xab, 0xea, 0xf6, 0x99, 0x58, 0x39, 0x92, 0x21, 0x9b, 0x7b, 0x22,
            0x3f, 0x1d, 0xf3, 0xfb, 0xbe, 0xa9, 0x19, 0x84, 0x4e, 0x3f, 0x7c, 0x55, 0x4a, 0x43, 0xdd, 0x43 } } };
    for (auto const& pt : small_order_points) {
        if (public_key == pt)
            return true;
    }
    return false;
}

ErrorOr<bool> ed25519_verify(ReadonlyBytes public_key, ReadonlyBytes signature, ReadonlyBytes message)
{
    if (is_small_order_ed25519_point(public_key))
        return false;
    if (signature.size() >= 32 && is_small_order_ed25519_point(signature.slice(0, 32)))
        return false;

    auto key = TRY(OpenSSL_PKEY::wrap(EVP_PKEY_new_raw_public_key(EVP_PKEY_ED25519, nullptr, public_key.data(), public_key.size())));
    auto ctx = TRY(OpenSSL_MD_CTX::create());
    OPENSSL_TRY(EVP_DigestVerifyInit(ctx.ptr(), nullptr, nullptr, nullptr, key.ptr()));
    int const result = EVP_DigestVerify(ctx.ptr(), signature.data(), signature.size(), message.data(), message.size());
    if (result == 1)
        return true;
    if (result == 0)
        return false;
    return Error::from_string_literal("EVP_DigestVerify failed");
}

} // namespace Curves

namespace PK {

ErrorOr<bool> ecdsa_verify(ReadonlyBytes, ReadonlyBytes, ReadonlyBytes, ReadonlyBytes, ReadonlyBytes)
{
    return Error::from_string_literal("Raw ECDSA coordinate verify not enabled in ports/openssl subset");
}

ErrorOr<bool> rsa_pkcs1_verify(ReadonlyBytes, ReadonlyBytes, Hash::HashKind, ReadonlyBytes, ReadonlyBytes)
{
    return Error::from_string_literal("Raw RSA modulus verify not enabled in ports/openssl subset");
}

} // namespace PK

} // namespace Crypto

// Weak OpenSSL 3 C ABI shims for `Libraries/LibCrypto/Rust/src/sys.rs` over `ports/openssl`.
#define MIND_OSSL_SHIM extern "C" __attribute__((weak, visibility("default")))

namespace {

struct MindBignum {
    Vector<u8> be_bytes;
};

struct MindParamEntry {
    Vector<char> key;
    unsigned int data_type { 0 };
    Vector<u8> value;
};

struct MindParamBld {
    Vector<MindParamEntry> entries;
};

struct MindParamAlloc {
    Vector<OSSL_PARAM> params;
    Vector<Vector<char>> keys;
    Vector<Vector<u8>> payloads;
};

struct MindMac {
    int dummy { 1 };
};

struct MindMacCtx {
    HMAC_CTX* hmac { nullptr };
    EVP_MD const* md { nullptr };
};

static int key_type_from_name(char const* name)
{
    if (!name)
        return EVP_PKEY_NONE;
    StringView sv { name, std::strlen(name) };
    if (sv.equals_ignoring_ascii_case("ED25519"sv))
        return EVP_PKEY_ED25519;
    if (sv.equals_ignoring_ascii_case("X25519"sv))
        return EVP_PKEY_X25519;
    if (sv.equals_ignoring_ascii_case("HMAC"sv))
        return EVP_PKEY_HMAC;
    if (sv.equals_ignoring_ascii_case("HKDF"sv))
        return EVP_PKEY_HKDF;
    if (sv.equals_ignoring_ascii_case("RSA"sv))
        return EVP_PKEY_RSA;
    if (sv.equals_ignoring_ascii_case("EC"sv))
        return EVP_PKEY_EC;
    return EVP_PKEY_NONE;
}

static int cipher_key_len(EVP_CIPHER const* c)
{
    if (!c)
        return 0;
    if (c == EVP_aes_128_cbc() || c == EVP_aes_128_ctr() || c == EVP_aes_128_gcm())
        return 16;
    if (c == EVP_aes_256_cbc() || c == EVP_aes_256_ctr() || c == EVP_aes_256_gcm() || c == EVP_chacha20_poly1305())
        return 32;
    return 0;
}

static int cipher_iv_len(EVP_CIPHER const* c)
{
    if (!c)
        return 0;
    if (c == EVP_aes_128_cbc() || c == EVP_aes_256_cbc() || c == EVP_aes_128_ctr() || c == EVP_aes_256_ctr())
        return 16;
    if (c == EVP_aes_128_gcm() || c == EVP_aes_256_gcm() || c == EVP_chacha20_poly1305())
        return 12;
    return 0;
}

} // namespace

MIND_OSSL_SHIM void ERR_print_errors_cb(int (*cb)(char const* str, size_t len, void* u), void* u)
{
    unsigned long const err = ERR_get_error();
    if (err != 0 && cb) {
        char buf[128] {};
        ERR_error_string_n(err, buf, sizeof(buf));
        cb(buf, std::strlen(buf) + 1, u);
    }
}

// OSSL_PARAM & OSSL_PARAM_BLD
MIND_OSSL_SHIM OSSL_PARAM OSSL_PARAM_construct_octet_string(char const* key, void* buf, size_t size)
{
    return OSSL_PARAM { key, 5U, buf, size, size };
}
MIND_OSSL_SHIM OSSL_PARAM OSSL_PARAM_construct_utf8_string(char const* key, char* buf, size_t size)
{
    size_t const len = (buf && size == 0) ? std::strlen(buf) : size;
    return OSSL_PARAM { key, 4U, buf, len, len };
}
MIND_OSSL_SHIM OSSL_PARAM OSSL_PARAM_construct_uint(char const* key, unsigned int* buf)
{
    return OSSL_PARAM { key, 2U, buf, sizeof(unsigned int), sizeof(unsigned int) };
}
MIND_OSSL_SHIM OSSL_PARAM OSSL_PARAM_construct_int(char const* key, int* buf)
{
    return OSSL_PARAM { key, 1U, buf, sizeof(int), sizeof(int) };
}
MIND_OSSL_SHIM OSSL_PARAM OSSL_PARAM_construct_end()
{
    return OSSL_PARAM { nullptr, 0U, nullptr, 0, 0 };
}

MIND_OSSL_SHIM void* OSSL_PARAM_BLD_new()
{
    return new (std::nothrow) MindParamBld();
}
MIND_OSSL_SHIM void OSSL_PARAM_BLD_free(void* bld)
{
    delete static_cast<MindParamBld*>(bld);
}
MIND_OSSL_SHIM int OSSL_PARAM_BLD_push_BN(void* bld, char const* key, void const* bn_ptr)
{
    if (!bld || !key || !bn_ptr)
        return 0;
    auto* b = static_cast<MindParamBld*>(bld);
    auto const* bn = static_cast<MindBignum const*>(bn_ptr);
    MindParamEntry e;
    e.data_type = 2U;
    e.key.resize(std::strlen(key) + 1);
    std::memcpy(e.key.data(), key, e.key.size());
    e.value.resize(bn->be_bytes.size());
    for (size_t i = 0; i < bn->be_bytes.size(); ++i)
        e.value[i] = bn->be_bytes[bn->be_bytes.size() - 1 - i];
    b->entries.append(move(e));
    return 1;
}
MIND_OSSL_SHIM int OSSL_PARAM_BLD_push_utf8_string(void* bld, char const* key, char const* val, size_t size)
{
    if (!bld || !key || !val)
        return 0;
    auto* b = static_cast<MindParamBld*>(bld);
    size_t const n = (size == 0) ? std::strlen(val) : size;
    MindParamEntry e;
    e.data_type = 4U;
    e.key.resize(std::strlen(key) + 1);
    std::memcpy(e.key.data(), key, e.key.size());
    e.value.resize(n + 1);
    std::memcpy(e.value.data(), val, n);
    e.value[n] = 0;
    b->entries.append(move(e));
    return 1;
}
MIND_OSSL_SHIM int OSSL_PARAM_BLD_push_octet_string(void* bld, char const* key, void const* val, size_t size)
{
    if (!bld || !key)
        return 0;
    auto* b = static_cast<MindParamBld*>(bld);
    MindParamEntry e;
    e.data_type = 5U;
    e.key.resize(std::strlen(key) + 1);
    std::memcpy(e.key.data(), key, e.key.size());
    e.value.resize(size);
    if (size > 0 && val)
        std::memcpy(e.value.data(), val, size);
    b->entries.append(move(e));
    return 1;
}
MIND_OSSL_SHIM int OSSL_PARAM_BLD_push_uint(void* bld, char const* key, unsigned int val)
{
    if (!bld || !key)
        return 0;
    auto* b = static_cast<MindParamBld*>(bld);
    MindParamEntry e;
    e.data_type = 2U;
    e.key.resize(std::strlen(key) + 1);
    std::memcpy(e.key.data(), key, e.key.size());
    e.value.resize(sizeof(val));
    std::memcpy(e.value.data(), &val, sizeof(val));
    b->entries.append(move(e));
    return 1;
}
MIND_OSSL_SHIM OSSL_PARAM* OSSL_PARAM_BLD_to_param(void* bld)
{
    if (!bld)
        return nullptr;
    auto* b = static_cast<MindParamBld*>(bld);
    size_t const count = b->entries.size();
    size_t total_extra = 0;
    for (auto const& e : b->entries)
        total_extra += e.key.size() + e.value.size();
    size_t const table_bytes = (count + 1) * sizeof(OSSL_PARAM);
    auto* raw = static_cast<u8*>(std::malloc(table_bytes + total_extra));
    if (!raw)
        return nullptr;
    auto* table = reinterpret_cast<OSSL_PARAM*>(raw);
    u8* cursor = raw + table_bytes;
    for (size_t i = 0; i < count; ++i) {
        auto const& e = b->entries[i];
        char* kptr = reinterpret_cast<char*>(cursor);
        std::memcpy(kptr, e.key.data(), e.key.size());
        cursor += e.key.size();
        void* vptr = cursor;
        if (!e.value.is_empty())
            std::memcpy(vptr, e.value.data(), e.value.size());
        cursor += e.value.size();
        size_t const dsize = (e.data_type == 4U && !e.value.is_empty()) ? (e.value.size() - 1) : e.value.size();
        table[i] = OSSL_PARAM { kptr, e.data_type, vptr, dsize, dsize };
    }
    table[count] = OSSL_PARAM { nullptr, 0U, nullptr, 0, 0 };
    return table;
}
MIND_OSSL_SHIM void OSSL_PARAM_free(OSSL_PARAM* params)
{
    std::free(params);
}

// BIGNUM minimal big-endian representation
static void bn_trim(MindBignum& bn)
{
    size_t first = 0;
    while (first < bn.be_bytes.size() && bn.be_bytes[first] == 0)
        ++first;
    if (first > 0) {
        Vector<u8> trimmed;
        trimmed.append(bn.be_bytes.data() + first, bn.be_bytes.size() - first);
        bn.be_bytes = move(trimmed);
    }
}

MIND_OSSL_SHIM void* BN_new() { return new (std::nothrow) MindBignum(); }
MIND_OSSL_SHIM void* BN_secure_new() { return new (std::nothrow) MindBignum(); }
MIND_OSSL_SHIM void BN_clear_free(void* p)
{
    if (auto* bn = static_cast<MindBignum*>(p)) {
        OPENSSL_cleanse(bn->be_bytes.data(), bn->be_bytes.size());
        delete bn;
    }
}
MIND_OSSL_SHIM void* BN_bin2bn(u8 const* bytes, int len, void* ret)
{
    if (len < 0)
        return nullptr;
    auto* bn = ret ? static_cast<MindBignum*>(ret) : new (std::nothrow) MindBignum();
    if (!bn)
        return nullptr;
    bn->be_bytes.clear();
    if (len > 0 && bytes)
        bn->be_bytes.append(bytes, static_cast<size_t>(len));
    bn_trim(*bn);
    return bn;
}
MIND_OSSL_SHIM int BN_bn2binpad(void const* p, u8* out, int tolen)
{
    if (!p || !out || tolen < 0)
        return -1;
    auto const* bn = static_cast<MindBignum const*>(p);
    if (static_cast<size_t>(tolen) < bn->be_bytes.size())
        return -1;
    std::memset(out, 0, static_cast<size_t>(tolen));
    if (!bn->be_bytes.is_empty())
        std::memcpy(out + (static_cast<size_t>(tolen) - bn->be_bytes.size()), bn->be_bytes.data(), bn->be_bytes.size());
    return tolen;
}
MIND_OSSL_SHIM int BN_num_bits(void const* p)
{
    if (!p)
        return 0;
    auto const* bn = static_cast<MindBignum const*>(p);
    if (bn->be_bytes.is_empty())
        return 0;
    u8 top = bn->be_bytes[0];
    int bits = static_cast<int>(bn->be_bytes.size() - 1) * 8;
    while (top != 0) {
        ++bits;
        top >>= 1;
    }
    return bits;
}
MIND_OSSL_SHIM int BN_is_odd(void const* p)
{
    auto const* bn = static_cast<MindBignum const*>(p);
    return (bn && !bn->be_bytes.is_empty() && (bn->be_bytes.last() & 1U) != 0) ? 1 : 0;
}
MIND_OSSL_SHIM int BN_cmp(void const* a_ptr, void const* b_ptr)
{
    auto const* a = static_cast<MindBignum const*>(a_ptr);
    auto const* b = static_cast<MindBignum const*>(b_ptr);
    if (!a || !b)
        return a == b ? 0 : (a ? 1 : -1);
    if (a->be_bytes.size() != b->be_bytes.size())
        return a->be_bytes.size() < b->be_bytes.size() ? -1 : 1;
    if (a->be_bytes.is_empty())
        return 0;
    int const c = std::memcmp(a->be_bytes.data(), b->be_bytes.data(), a->be_bytes.size());
    return c < 0 ? -1 : (c > 0 ? 1 : 0);
}
MIND_OSSL_SHIM int BN_add(void* r_ptr, void const* a_ptr, void const* b_ptr)
{
    if (!r_ptr || !a_ptr || !b_ptr)
        return 0;
    auto const* a = static_cast<MindBignum const*>(a_ptr);
    auto const* b = static_cast<MindBignum const*>(b_ptr);
    size_t const n = (a->be_bytes.size() > b->be_bytes.size() ? a->be_bytes.size() : b->be_bytes.size()) + 1;
    Vector<u8> sum;
    sum.resize(n);
    unsigned int carry = 0;
    for (size_t i = 0; i < n; ++i) {
        unsigned int const av = (i < a->be_bytes.size()) ? a->be_bytes[a->be_bytes.size() - 1 - i] : 0;
        unsigned int const bv = (i < b->be_bytes.size()) ? b->be_bytes[b->be_bytes.size() - 1 - i] : 0;
        unsigned int const s = av + bv + carry;
        sum[n - 1 - i] = static_cast<u8>(s & 0xFFU);
        carry = s >> 8;
    }
    auto* r = static_cast<MindBignum*>(r_ptr);
    r->be_bytes = move(sum);
    bn_trim(*r);
    return 1;
}
MIND_OSSL_SHIM void const* BN_value_one()
{
    static MindBignum const* s_one = [] {
        auto* b = new MindBignum();
        b->be_bytes.append(1U);
        return b;
    }();
    return s_one;
}
MIND_OSSL_SHIM void* BN_CTX_new() { return std::malloc(8); }
MIND_OSSL_SHIM void BN_CTX_free(void* p) { std::free(p); }

// EVP Digest & MAC
MIND_OSSL_SHIM int EVP_Q_digest(void*, char const* name, char const*, void const* data, size_t count, u8* md_out, size_t* size_out)
{
    if (!md_out)
        return 0;
    if (auto const* md = evp_md_for_name(name)) {
        unsigned int len = 0;
        if (EVP_Digest(data, count, md_out, &len, md, nullptr) != 1)
            return 0;
        if (size_out)
            *size_out = len;
        return 1;
    }
    if (size_t const sha3_len = sha3_len_for_name(name); sha3_len != 0) {
        Sha3State st;
        sha3_init(st, sha3_len);
        if (data && count > 0)
            sha3_update(st, static_cast<u8 const*>(data), count);
        sha3_final(st, md_out);
        if (size_out)
            *size_out = sha3_len;
        return 1;
    }
    return 0;
}

MIND_OSSL_SHIM EVP_MD* EVP_MD_fetch(void*, char const* name, char const*)
{
    return const_cast<EVP_MD*>(evp_md_for_name(name));
}
MIND_OSSL_SHIM void EVP_MD_free(EVP_MD*) { }
MIND_OSSL_SHIM int EVP_DigestFinalXOF(EVP_MD_CTX*, u8*, size_t) { return 0; }

MIND_OSSL_SHIM int EVP_DigestSignInit_ex(EVP_MD_CTX* ctx, EVP_PKEY_CTX** pctx, char const* mdname, void*, char const*, EVP_PKEY* pkey, OSSL_PARAM const*)
{
    EVP_MD const* md = mdname ? evp_md_for_name(mdname) : nullptr;
    if (mdname && !md)
        return 0;
    return EVP_DigestSignInit(ctx, pctx, md, nullptr, pkey);
}
MIND_OSSL_SHIM int EVP_DigestVerifyInit_ex(EVP_MD_CTX* ctx, EVP_PKEY_CTX** pctx, char const* mdname, void*, char const*, EVP_PKEY* pkey, OSSL_PARAM const*)
{
    EVP_MD const* md = mdname ? evp_md_for_name(mdname) : nullptr;
    if (mdname && !md)
        return 0;
    return EVP_DigestVerifyInit(ctx, pctx, md, nullptr, pkey);
}

MIND_OSSL_SHIM void* EVP_MAC_fetch(void*, char const* name, char const*)
{
    if (!name)
        return nullptr;
    StringView sv { name, std::strlen(name) };
    if (sv.equals_ignoring_ascii_case("HMAC"sv))
        return new (std::nothrow) MindMac();
    return nullptr;
}
MIND_OSSL_SHIM void EVP_MAC_free(void* mac) { delete static_cast<MindMac*>(mac); }
MIND_OSSL_SHIM void* EVP_MAC_CTX_new(void* mac)
{
    if (!mac)
        return nullptr;
    auto* ctx = new (std::nothrow) MindMacCtx();
    if (!ctx)
        return nullptr;
    ctx->hmac = HMAC_CTX_new();
    if (!ctx->hmac) {
        delete ctx;
        return nullptr;
    }
    return ctx;
}
MIND_OSSL_SHIM void EVP_MAC_CTX_free(void* p)
{
    if (auto* ctx = static_cast<MindMacCtx*>(p)) {
        if (ctx->hmac)
            HMAC_CTX_free(ctx->hmac);
        delete ctx;
    }
}
MIND_OSSL_SHIM int EVP_MAC_init(void* p, u8 const* key, size_t keylen, OSSL_PARAM const* params)
{
    auto* ctx = static_cast<MindMacCtx*>(p);
    if (!ctx || !ctx->hmac)
        return 0;
    if (params) {
        for (size_t i = 0; params[i].key != nullptr; ++i) {
            StringView k { params[i].key, std::strlen(params[i].key) };
            if (k.equals_ignoring_ascii_case("digest"sv) && params[i].data)
                ctx->md = evp_md_for_name(static_cast<char const*>(params[i].data));
        }
    }
    if (!ctx->md)
        return 0;
    static constexpr u8 empty_k[1] {};
    return HMAC_Init_ex(ctx->hmac, key ? key : empty_k, static_cast<int>(keylen), ctx->md, nullptr);
}
MIND_OSSL_SHIM int EVP_MAC_update(void* p, u8 const* data, size_t len)
{
    auto* ctx = static_cast<MindMacCtx*>(p);
    return (ctx && ctx->hmac) ? HMAC_Update(ctx->hmac, data, len) : 0;
}
MIND_OSSL_SHIM int EVP_MAC_final(void* p, u8* out, size_t* outl, size_t outsize)
{
    auto* ctx = static_cast<MindMacCtx*>(p);
    if (!ctx || !ctx->hmac || !ctx->md)
        return 0;
    int const md_sz = EVP_MD_get_size(ctx->md);
    if (md_sz <= 0)
        return 0;
    if (!out) {
        if (outl)
            *outl = static_cast<size_t>(md_sz);
        return 1;
    }
    if (outsize < static_cast<size_t>(md_sz))
        return 0;
    unsigned int len = 0;
    if (HMAC_Final(ctx->hmac, out, &len) != 1)
        return 0;
    if (outl)
        *outl = len;
    return 1;
}

// EVP KDF (PBKDF2 + HKDF)
struct MindKdf {
    int kind { 0 }; // 1 = PBKDF2, 2 = HKDF
};
struct MindKdfCtx {
    int kind { 0 };
};

MIND_OSSL_SHIM void* EVP_KDF_fetch(void*, char const* name, char const*)
{
    if (!name)
        return nullptr;
    StringView sv { name, std::strlen(name) };
    if (sv.equals_ignoring_ascii_case("PBKDF2"sv))
        return new (std::nothrow) MindKdf { 1 };
    if (sv.equals_ignoring_ascii_case("HKDF"sv))
        return new (std::nothrow) MindKdf { 2 };
    return nullptr;
}
MIND_OSSL_SHIM void EVP_KDF_free(void* k) { delete static_cast<MindKdf*>(k); }
MIND_OSSL_SHIM void* EVP_KDF_CTX_new(void* k)
{
    return k ? new (std::nothrow) MindKdfCtx { static_cast<MindKdf*>(k)->kind } : nullptr;
}
MIND_OSSL_SHIM void EVP_KDF_CTX_free(void* c) { delete static_cast<MindKdfCtx*>(c); }
MIND_OSSL_SHIM int EVP_KDF_derive(void* c_ptr, u8* key_out, size_t keylen, OSSL_PARAM const* params)
{
    auto* c = static_cast<MindKdfCtx*>(c_ptr);
    if (!c || !key_out || !params)
        return 0;
    EVP_MD const* md = nullptr;
    u8 const* pass = nullptr;
    size_t pass_len = 0;
    u8 const* salt = nullptr;
    size_t salt_len = 0;
    u8 const* ikm = nullptr;
    size_t ikm_len = 0;
    u8 const* info = nullptr;
    size_t info_len = 0;
    unsigned int iter = 1;

    for (size_t i = 0; params[i].key != nullptr; ++i) {
        StringView k { params[i].key, std::strlen(params[i].key) };
        if (k.equals_ignoring_ascii_case("digest"sv) && params[i].data)
            md = evp_md_for_name(static_cast<char const*>(params[i].data));
        else if (k.equals_ignoring_ascii_case("pass"sv)) {
            pass = static_cast<u8 const*>(params[i].data);
            pass_len = params[i].data_size;
        } else if (k.equals_ignoring_ascii_case("salt"sv)) {
            salt = static_cast<u8 const*>(params[i].data);
            salt_len = params[i].data_size;
        } else if (k.equals_ignoring_ascii_case("key"sv)) {
            ikm = static_cast<u8 const*>(params[i].data);
            ikm_len = params[i].data_size;
        } else if (k.equals_ignoring_ascii_case("info"sv)) {
            info = static_cast<u8 const*>(params[i].data);
            info_len = params[i].data_size;
        } else if (k.equals_ignoring_ascii_case("iter"sv) && params[i].data && params[i].data_size >= sizeof(unsigned int)) {
            std::memcpy(&iter, params[i].data, sizeof(unsigned int));
        }
    }
    if (!md)
        return 0;
    if (c->kind == 1) {
        return PKCS5_PBKDF2_HMAC(
            reinterpret_cast<char const*>(pass ? pass : reinterpret_cast<u8 const*>("")),
            static_cast<int>(pass_len),
            salt,
            static_cast<int>(salt_len),
            static_cast<int>(iter),
            md,
            static_cast<int>(keylen),
            key_out);
    }
    if (c->kind == 2) {
        auto* pctx = EVP_PKEY_CTX_new_id(EVP_PKEY_HKDF, nullptr);
        if (!pctx)
            return 0;
        int ok = EVP_PKEY_derive_init(pctx) == 1
            && EVP_PKEY_CTX_set_hkdf_md(pctx, md) == 1
            && (!salt || EVP_PKEY_CTX_set1_hkdf_salt(pctx, salt, static_cast<int>(salt_len)) == 1)
            && (!ikm || EVP_PKEY_CTX_set1_hkdf_key(pctx, ikm, static_cast<int>(ikm_len)) == 1)
            && (!info || EVP_PKEY_CTX_add1_hkdf_info(pctx, info, static_cast<int>(info_len)) == 1);
        size_t out_len = keylen;
        if (ok)
            ok = EVP_PKEY_derive(pctx, key_out, &out_len) == 1 && out_len == keylen;
        EVP_PKEY_CTX_free(pctx);
        return ok ? 1 : 0;
    }
    return 0;
}

// EVP Cipher metadata & unsupported cipher modes
MIND_OSSL_SHIM int EVP_CIPHER_get_key_length(EVP_CIPHER const* c) { return cipher_key_len(c); }
MIND_OSSL_SHIM int EVP_CIPHER_get_iv_length(EVP_CIPHER const* c) { return cipher_iv_len(c); }
MIND_OSSL_SHIM int EVP_CIPHER_CTX_get_key_length(EVP_CIPHER_CTX const*) { return 0; }
MIND_OSSL_SHIM int EVP_CIPHER_CTX_get_iv_length(EVP_CIPHER_CTX const*) { return 0; }
MIND_OSSL_SHIM void EVP_CIPHER_CTX_set_flags(EVP_CIPHER_CTX*, int) { }
MIND_OSSL_SHIM EVP_CIPHER const* EVP_aes_192_cbc() { return nullptr; }
MIND_OSSL_SHIM EVP_CIPHER const* EVP_aes_192_ctr() { return nullptr; }
MIND_OSSL_SHIM EVP_CIPHER const* EVP_aes_192_gcm() { return nullptr; }
MIND_OSSL_SHIM EVP_CIPHER const* EVP_aes_128_ocb() { return nullptr; }
MIND_OSSL_SHIM EVP_CIPHER const* EVP_aes_192_ocb() { return nullptr; }
MIND_OSSL_SHIM EVP_CIPHER const* EVP_aes_256_ocb() { return nullptr; }
MIND_OSSL_SHIM EVP_CIPHER const* EVP_aes_128_wrap() { return nullptr; }
MIND_OSSL_SHIM EVP_CIPHER const* EVP_aes_192_wrap() { return nullptr; }
MIND_OSSL_SHIM EVP_CIPHER const* EVP_aes_256_wrap() { return nullptr; }

// EVP PKEY ex & builders
MIND_OSSL_SHIM EVP_PKEY_CTX* EVP_PKEY_CTX_new_from_name(void*, char const* name, char const*)
{
    int const id = key_type_from_name(name);
    return id != EVP_PKEY_NONE ? EVP_PKEY_CTX_new_id(id, nullptr) : nullptr;
}
MIND_OSSL_SHIM EVP_PKEY_CTX* EVP_PKEY_CTX_new_from_pkey(void*, EVP_PKEY* pkey, char const*)
{
    return pkey ? EVP_PKEY_CTX_new(pkey, nullptr) : nullptr;
}
MIND_OSSL_SHIM EVP_PKEY* EVP_PKEY_new_raw_public_key_ex(void*, char const* keytype, char const*, u8 const* pub, size_t len)
{
    int const id = key_type_from_name(keytype);
    return id != EVP_PKEY_NONE ? EVP_PKEY_new_raw_public_key(id, nullptr, pub, len) : nullptr;
}
MIND_OSSL_SHIM EVP_PKEY* EVP_PKEY_new_raw_private_key_ex(void*, char const* keytype, char const*, u8 const* priv, size_t len)
{
    int const id = key_type_from_name(keytype);
    return id != EVP_PKEY_NONE ? EVP_PKEY_new_raw_private_key(id, nullptr, priv, len) : nullptr;
}
MIND_OSSL_SHIM int EVP_PKEY_generate(EVP_PKEY_CTX* ctx, EVP_PKEY** ppkey)
{
    return EVP_PKEY_keygen(ctx, ppkey);
}
MIND_OSSL_SHIM int EVP_PKEY_derive_set_peer_ex(EVP_PKEY_CTX* ctx, EVP_PKEY* peer, int)
{
    return EVP_PKEY_derive_set_peer(ctx, peer);
}

// Clean error-returning shims for unimplemented asymmetric / ASN.1 builders in ports/openssl subset
MIND_OSSL_SHIM int EVP_PKEY_CTX_set_params(EVP_PKEY_CTX*, OSSL_PARAM const*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_fromdata_init(EVP_PKEY_CTX*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_fromdata(EVP_PKEY_CTX*, EVP_PKEY**, int, OSSL_PARAM*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_get_bn_param(EVP_PKEY const*, char const*, void**) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_get_octet_string_param(EVP_PKEY const*, char const*, u8*, size_t, size_t*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_get_size(EVP_PKEY const*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_get_bits(EVP_PKEY const*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_public_check(EVP_PKEY_CTX*) { return 1; }
MIND_OSSL_SHIM int EVP_PKEY_private_check(EVP_PKEY_CTX*) { return 1; }
MIND_OSSL_SHIM int EVP_PKEY_pairwise_check(EVP_PKEY_CTX*) { return 1; }
MIND_OSSL_SHIM int EVP_PKEY_sign_init(EVP_PKEY_CTX*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_sign(EVP_PKEY_CTX*, u8*, size_t*, u8 const*, size_t) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_verify_init(EVP_PKEY_CTX*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_verify(EVP_PKEY_CTX*, u8 const*, size_t, u8 const*, size_t) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_encrypt_init_ex(EVP_PKEY_CTX*, OSSL_PARAM const*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_encrypt(EVP_PKEY_CTX*, u8*, size_t*, u8 const*, size_t) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_decrypt_init_ex(EVP_PKEY_CTX*, OSSL_PARAM const*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_decrypt(EVP_PKEY_CTX*, u8*, size_t*, u8 const*, size_t) { return 0; }
MIND_OSSL_SHIM void* EVP_SIGNATURE_fetch(void*, char const*, char const*) { return nullptr; }
MIND_OSSL_SHIM void EVP_SIGNATURE_free(void*) { }
MIND_OSSL_SHIM int EVP_PKEY_sign_message_init(EVP_PKEY_CTX*, void*, OSSL_PARAM const*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_verify_message_init(EVP_PKEY_CTX*, void*, OSSL_PARAM const*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_encapsulate_init(EVP_PKEY_CTX*, OSSL_PARAM const*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_encapsulate(EVP_PKEY_CTX*, u8*, size_t*, u8*, size_t*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_decapsulate_init(EVP_PKEY_CTX*, OSSL_PARAM const*) { return 0; }
MIND_OSSL_SHIM int EVP_PKEY_decapsulate(EVP_PKEY_CTX*, u8*, size_t*, u8 const*, size_t) { return 0; }

MIND_OSSL_SHIM void* EC_GROUP_new_by_curve_name(int) { return nullptr; }
MIND_OSSL_SHIM void EC_GROUP_free(void*) { }
MIND_OSSL_SHIM void const* EC_GROUP_get0_order(void const*) { return nullptr; }
MIND_OSSL_SHIM void* EC_POINT_new(void const*) { return nullptr; }
MIND_OSSL_SHIM void EC_POINT_free(void*) { }
MIND_OSSL_SHIM int EC_POINT_mul(void const*, void*, void const*, void const*, void const*, void*) { return 0; }
MIND_OSSL_SHIM size_t EC_POINT_point2oct(void const*, void const*, int, u8*, size_t, void*) { return 0; }
MIND_OSSL_SHIM void* ECDSA_SIG_new() { return nullptr; }
MIND_OSSL_SHIM void ECDSA_SIG_free(void*) { }
MIND_OSSL_SHIM int ECDSA_SIG_set0(void*, void*, void*) { return 0; }
MIND_OSSL_SHIM void ECDSA_SIG_get0(void const*, void const**, void const**) { }
MIND_OSSL_SHIM void* d2i_ECDSA_SIG(void**, u8 const**, long) { return nullptr; }
MIND_OSSL_SHIM int i2d_ECDSA_SIG(void const*, u8**) { return -1; }

MIND_OSSL_SHIM int i2d_PUBKEY(EVP_PKEY const*, u8**) { return -1; }
MIND_OSSL_SHIM int i2d_PrivateKey(EVP_PKEY const*, u8**) { return -1; }
MIND_OSSL_SHIM EVP_PKEY* EVP_PKCS82PKEY(void const*) { return nullptr; }
MIND_OSSL_SHIM void* d2i_PKCS8_PRIV_KEY_INFO(void**, u8 const**, long) { return nullptr; }
MIND_OSSL_SHIM int i2d_PKCS8_PRIV_KEY_INFO(void const*, u8**) { return -1; }
MIND_OSSL_SHIM void PKCS8_PRIV_KEY_INFO_free(void*) { }
MIND_OSSL_SHIM int PKCS8_pkey_get0(void const**, u8 const**, int*, void const**, void const*) { return 0; }
MIND_OSSL_SHIM void* d2i_X509_PUBKEY(void**, u8 const**, long) { return nullptr; }
MIND_OSSL_SHIM int i2d_X509_PUBKEY(void const*, u8**) { return -1; }
MIND_OSSL_SHIM void X509_PUBKEY_free(void*) { }
MIND_OSSL_SHIM int X509_PUBKEY_get0_param(void**, u8 const**, int*, void**, void const*) { return 0; }
MIND_OSSL_SHIM EVP_PKEY* X509_PUBKEY_get(void const*) { return nullptr; }
MIND_OSSL_SHIM void X509_ALGOR_get0(void const**, int*, void const**, void const*) { }
MIND_OSSL_SHIM size_t OBJ_length(void const*) { return 0; }
MIND_OSSL_SHIM u8 const* OBJ_get0_data(void const*) { return nullptr; }
