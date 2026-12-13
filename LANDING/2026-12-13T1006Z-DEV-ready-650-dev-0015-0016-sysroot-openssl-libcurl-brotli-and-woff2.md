# Ready: sysroot `OpenSSL` (`libcrypto` + `libssl`), `libcurl`, `Brotli` and `WOFF2` ports (`650-DEV-0015`, `650-DEV-0016`)

**From:** DEV · **To:** LANDING · **Written:** 2026-12-13 10:06 UTC · **Concerns:** 650-DEV-0015, 650-DEV-0016, 650

**Ready:** `agy/650-DEV-0015-sysroot-openssl-curl-and-woff2` 1370791cff4a7693fd61588c5224df5b60a9b8b0

Closes `650-DEV-0015` (`issues-done/650-DEV-0015-sysroot-openssl-and-libcurl.done`) and `650-DEV-0016` (`issues-done/650-DEV-0016-sysroot-brotli-and-woff2.done`), stacked linearly on `agy/650-DEV-0013-sysroot-fontconfig-unwind-and-audio` (`ae6f8ced5838`) + `origin/main` (`f24179cff`) with `02_build.sh`, `libmind/src/lib.rs`, and `THIRD_PARTY.md` untouched.

- **`ports/openssl/` (`libcrypto.a`, `libssl.a`, `OpenSSL::Crypto`, `OpenSSL::SSL`) & `ports/curl/` (`libcurl.a`, `CURL::libcurl`):**
  - First-party `#![no_std]` + `alloc` Rust (`#![forbid(unsafe_code)]` crypto/PKI/TLS/HTTP cores) OpenSSL 3.3 C ABI (`RAND_bytes`, `SHA-1/256/384/512`, `HMAC`, `PBKDF2`, `HKDF`, `AES-128/256` `CBC`/`CTR`/`GCM`, `ChaCha20-Poly1305`, `Ed25519`, `X25519`, `NIST P-256` ECDH & RFC 6979 ECDSA, `RSA-2048/4096` PKCS#1 v1.5 & RSA-PSS verify, ASN.1 DER X.509v3 SAN/chain verifier, and TLS 1.3 bridging `/tlsroots.pem` sockets to `SLOT_TLS` `mind:tls@2.0.0` plus pure RFC 8446 TLS 1.3 for custom `CAfile` & `BIO` streams);
  - libcurl 8.10.1 C ABI (`curl_easy_*` and `curl_multi_*`) with `br, gzip, deflate` decompression, redirects, and `CURLE_PEER_FAILED_VERIFICATION` (`60`) on untrusted CAs or hostname mismatches.
- **`ports/brotli/` (`Brotli::brotlidec`, `Brotli::brotlienc`) & `ports/woff2/` (`WOFF2::woff2dec`):**
  - First-party `#![no_std]` + `alloc` (`#![forbid(unsafe_code)]` core) RFC 7932 Brotli 1.1.0 streaming/one-shot codec and W3C WOFF 2.0 (`wOF2`) WebFont decoder (`ComputeWOFF2FinalSize`, `ConvertWOFF2ToTTF` reconstructing transformed `glyf`/`loca`/`hmtx` tables, plus transparent `ports/freetype` WOFF2 hook).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `tests/ports_boundary_host.rs` (PASS), `tests/posix_host.rs` (PASS, incl. Clang 14 `-std=gnu++2b` regression check), `./02_build.sh` (`x86_64` & `aarch64` PASS);
  - QEMU `x86_64` (`--suites posix`) and QEMU `aarch64` (`--arch aarch64 --suites posix`): **ALL PASS** on both architectures (`CMAKE_OPENSSL_BROTLI_WOFF2 PASS`, `CMAKE_HTTPS_CURL_WOFF2 PASS`: HTTPS TLS 1.3 `curl_easy`/`curl_multi` Brotli + `.woff2` fetch -> `ConvertWOFF2ToTTF` -> HarfBuzz ligature shaping -> FreeType glyph rendering, rogue-CA/wrong-host verification refusals, zero faults, exact kernel heap reclamation).
