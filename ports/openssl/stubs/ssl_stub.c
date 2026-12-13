/* Companion archive object for `libssl.a` (`OpenSSL::SSL`, 650-DEV-0015).
 * Core `SSL_*` and `EVP_*` symbols live in `libcrypto.a` (`OpenSSL::Crypto`), which `OpenSSL::SSL`
 * and `libssl.pc` always pull in cleanly without duplicate archive definitions. */
int __mind_openssl_ssl_companion_anchor(void) {
    return 0x03030200;
}
