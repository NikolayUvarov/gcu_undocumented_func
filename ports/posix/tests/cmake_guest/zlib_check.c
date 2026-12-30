/* C11 static-library target built by CMake + Ninja (`650-DEV-0007`), discovering `<zlib.h>` and `libz.a` strictly
 * through unmodified `find_package(ZLIB REQUIRED)` (`ZLIB::ZLIB`) and `pkg_check_modules(... zlib)`. */
#include "guest_api.h"

#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <zlib.h>

struct custom_alloc_stats {
    uint32_t magic;
    size_t total_allocs;
    size_t live_allocs;
};

static voidpf counted_zalloc(voidpf opaque, uInt items, uInt size) {
    struct custom_alloc_stats *st = (struct custom_alloc_stats *)opaque;
    if (!st || st->magic != 0x5A4C4942U) {
        return Z_NULL;
    }
    void *p = malloc((size_t)items * (size_t)size);
    if (p) {
        st->total_allocs += 1;
        st->live_allocs += 1;
    }
    return p;
}

static void counted_zfree(voidpf opaque, voidpf address) {
    struct custom_alloc_stats *st = (struct custom_alloc_stats *)opaque;
    if (st && st->magic == 0x5A4C4942U && address) {
        st->live_allocs -= 1;
    }
    free(address);
}

static int check_checksums_and_oneshot(void) {
    if (strcmp(zlibVersion(), ZLIB_VERSION) != 0) {
        fprintf(stderr, "zlibVersion mismatch: '%s' != '%s'\n", zlibVersion(), ZLIB_VERSION);
        return 1;
    }

    const Bytef *part1 = (const Bytef *)"MIND-Core-";
    const Bytef *part2 = (const Bytef *)"ports-zlib-1.3.1";
    const Bytef *whole = (const Bytef *)"MIND-Core-ports-zlib-1.3.1";

    uLong a1 = adler32(adler32(0L, Z_NULL, 0), part1, 10);
    uLong a2 = adler32(adler32(0L, Z_NULL, 0), part2, 16);
    uLong aw = adler32(adler32(0L, Z_NULL, 0), whole, 26);
    if (adler32_combine(a1, a2, 16) != aw) {
        fprintf(stderr, "adler32_combine mismatch\n");
        return 1;
    }

    uLong c1 = crc32(crc32(0L, Z_NULL, 0), part1, 10);
    uLong c2 = crc32(crc32(0L, Z_NULL, 0), part2, 16);
    uLong cw = crc32(crc32(0L, Z_NULL, 0), whole, 26);
    if (crc32_combine(c1, c2, 16) != cw) {
        fprintf(stderr, "crc32_combine mismatch\n");
        return 1;
    }

    enum { N = 12288 };
    Bytef *src = (Bytef *)malloc(N);
    uLong bound = compressBound(N);
    Bytef *comp = (Bytef *)malloc(bound);
    Bytef *out = (Bytef *)malloc(N);
    if (!src || !comp || !out) {
        free(src);
        free(comp);
        free(out);
        return 1;
    }
    for (size_t i = 0; i < N; ++i) {
        src[i] = (Bytef)("MIND_ZLIB_DYNAMIC_HUFFMAN_PATTERN_0123456789\n"[i % 45] ^ ((i >> 9) & 7));
    }

    const int levels[3] = { Z_NO_COMPRESSION, Z_BEST_SPEED, Z_BEST_COMPRESSION };
    for (int li = 0; li < 3; ++li) {
        uLong clen = bound;
        if (compress2(comp, &clen, src, N, levels[li]) != Z_OK) {
            fprintf(stderr, "compress2(level=%d) failed\n", levels[li]);
            free(src);
            free(comp);
            free(out);
            return 1;
        }
        if (levels[li] == Z_BEST_COMPRESSION && clen >= N / 2) {
            fprintf(stderr, "expected strong LZ77+Huffman compression, got %lu from %d\n", (unsigned long)clen, N);
            free(src);
            free(comp);
            free(out);
            return 1;
        }
        memset(out, 0, N);
        uLong dlen = N;
        uLong slen = clen;
        if (uncompress2(out, &dlen, comp, &slen) != Z_OK || dlen != N || slen != clen || memcmp(out, src, N) != 0) {
            fprintf(stderr, "uncompress2(level=%d) round-trip mismatch\n", levels[li]);
            free(src);
            free(comp);
            free(out);
            return 1;
        }
    }

    /* Corrupt last Adler-32 trailer byte -> must return Z_DATA_ERROR. */
    uLong clen = bound;
    if (compress2(comp, &clen, src, N, Z_DEFAULT_COMPRESSION) != Z_OK) {
        free(src);
        free(comp);
        free(out);
        return 1;
    }
    comp[clen - 1] ^= 0x55;
    uLong dlen = N;
    if (uncompress(out, &dlen, comp, clen) != Z_DATA_ERROR) {
        fprintf(stderr, "expected Z_DATA_ERROR on corrupted Adler-32 trailer\n");
        free(src);
        free(comp);
        free(out);
        return 1;
    }

    free(src);
    free(comp);
    free(out);
    return 0;
}

static int check_1byte_streaming_sync_flush_and_custom_alloc(void) {
    struct custom_alloc_stats stats = { 0x5A4C4942U, 0, 0 };

    const char *msg_a = "First streaming chunk flushed with Z_SYNC_FLUSH; ";
    const char *msg_b = "second chunk finished in gzip mode with 1-byte avail_in/avail_out! ";
    char full_plain[512];
    snprintf(full_plain, sizeof(full_plain), "%s%s%s%s", msg_a, msg_a, msg_b, msg_b);
    const size_t len_a = strlen(msg_a) * 2;
    const size_t len_total = strlen(full_plain);

    z_stream def;
    memset(&def, 0, sizeof(def));
    def.zalloc = counted_zalloc;
    def.zfree = counted_zfree;
    def.opaque = &stats;
    /* Gzip wrapper (`windowBits = 15 + 16 = 31`). */
    if (deflateInit2(&def, 6, Z_DEFLATED, 31, 8, Z_DEFAULT_STRATEGY) != Z_OK) {
        fprintf(stderr, "deflateInit2(gzip) failed\n");
        return 1;
    }

    z_stream inf;
    memset(&inf, 0, sizeof(inf));
    inf.zalloc = counted_zalloc;
    inf.zfree = counted_zfree;
    inf.opaque = &stats;
    /* Auto zlib/gzip detection (`windowBits = 15 + 32 = 47`). */
    if (inflateInit2(&inf, 47) != Z_OK) {
        deflateEnd(&def);
        fprintf(stderr, "inflateInit2(auto) failed\n");
        return 1;
    }

    Bytef wire[1024];
    size_t wire_len = 0;

    /* Feed first half 1 byte at a time, then Z_SYNC_FLUSH. */
    for (size_t i = 0; i < len_a; ++i) {
        def.next_in = (const Bytef *)&full_plain[i];
        def.avail_in = 1;
        while (def.avail_in > 0) {
            def.next_out = &wire[wire_len];
            def.avail_out = 1;
            if (deflate(&def, Z_NO_FLUSH) != Z_OK) return 1;
            wire_len += 1 - def.avail_out;
        }
    }
    for (;;) {
        def.next_in = Z_NULL;
        def.avail_in = 0;
        def.next_out = &wire[wire_len];
        def.avail_out = (uInt)(sizeof(wire) - wire_len);
        int rc = deflate(&def, Z_SYNC_FLUSH);
        wire_len = sizeof(wire) - def.avail_out;
        if (rc != Z_OK) return 1;
        if (def.avail_out > 0) break;
    }

    /* Receiver must immediately decode all `len_a` bytes from the Z_SYNC_FLUSH prefix! */
    char decoded[512];
    memset(decoded, 0, sizeof(decoded));
    size_t dec_pos = 0;
    size_t wire_read = 0;
    while (wire_read < wire_len) {
        inf.next_in = &wire[wire_read];
        inf.avail_in = 1;
        wire_read += 1;
        while (inf.avail_in > 0 || dec_pos < len_total) {
            inf.next_out = (Bytef *)&decoded[dec_pos];
            inf.avail_out = 1;
            int irc = inflate(&inf, Z_NO_FLUSH);
            size_t got = 1 - inf.avail_out;
            dec_pos += got;
            if (irc == Z_BUF_ERROR || (got == 0 && inf.avail_in == 0)) break;
            if (irc != Z_OK && irc != Z_STREAM_END) {
                fprintf(stderr, "inflate failed during sync-flush prefix: %d\n", irc);
                return 1;
            }
        }
    }
    if (dec_pos != len_a || memcmp(decoded, full_plain, len_a) != 0) {
        fprintf(stderr, "Z_SYNC_FLUSH immediate decode mismatch: got %zu expected %zu\n", dec_pos, len_a);
        return 1;
    }

    /* Feed second half and Z_FINISH 1 byte at a time. */
    def.next_in = (const Bytef *)&full_plain[len_a];
    def.avail_in = (uInt)(len_total - len_a);
    for (;;) {
        def.next_out = &wire[wire_len];
        def.avail_out = 1;
        int rc = deflate(&def, Z_FINISH);
        wire_len += 1 - def.avail_out;
        if (rc == Z_STREAM_END) break;
        if (rc != Z_OK) return 1;
    }

    int last_irc = Z_OK;
    while (wire_read < wire_len && last_irc != Z_STREAM_END) {
        inf.next_in = &wire[wire_read];
        inf.avail_in = 1;
        wire_read += 1;
        for (;;) {
            inf.next_out = (Bytef *)&decoded[dec_pos];
            inf.avail_out = 1;
            last_irc = inflate(&inf, Z_NO_FLUSH);
            size_t got = 1 - inf.avail_out;
            dec_pos += got;
            if (last_irc == Z_STREAM_END) break;
            if (last_irc == Z_BUF_ERROR || (got == 0 && inf.avail_in == 0)) break;
            if (last_irc != Z_OK) return 1;
        }
    }
    if (last_irc != Z_STREAM_END || dec_pos != len_total || memcmp(decoded, full_plain, len_total) != 0) {
        fprintf(stderr, "1-byte streaming gzip finish mismatch: irc=%d pos=%zu/%zu\n", last_irc, dec_pos, len_total);
        return 1;
    }

    if (deflateEnd(&def) != Z_OK || inflateEnd(&inf) != Z_OK) return 1;
    if (stats.total_allocs < 2 || stats.live_allocs != 0) {
        fprintf(stderr, "custom zalloc/zfree accounting mismatch: total=%zu live=%zu\n",
                stats.total_allocs, stats.live_allocs);
        return 1;
    }
    return 0;
}

static int check_gzfile_vfs(void) {
    const char *gz_path = "/ram/cmk_zlib_test.gz";
    (void)unlink(gz_path);

    gzFile wf = gzopen(gz_path, "wb6");
    if (!wf) {
        fprintf(stderr, "gzopen wb6 failed\n");
        return 1;
    }
    if (gzprintf(wf, "HEADER=%d\n", 6507) <= 0 ||
        gzputs(wf, "SECOND-LINE-DATA\n") < 0 ||
        gzwrite(wf, "TAIL1234", 8) != 8 ||
        gzclose(wf) != Z_OK) {
        fprintf(stderr, "gzwrite/gzclose failed\n");
        return 1;
    }

    /* Confirm on-disk file begins with RFC 1952 gzip magic `1F 8B 08`. */
    int raw_fd = open(gz_path, O_RDONLY);
    if (raw_fd < 0) return 1;
    uint8_t magic[3] = { 0, 0, 0 };
    if (read(raw_fd, magic, 3) != 3 || magic[0] != 0x1F || magic[1] != 0x8B || magic[2] != 0x08) {
        close(raw_fd);
        unlink(gz_path);
        fprintf(stderr, "gzopen output missing RFC 1952 magic\n");
        return 1;
    }
    close(raw_fd);

    gzFile rf = gzopen(gz_path, "rb");
    if (!rf) {
        unlink(gz_path);
        return 1;
    }
    char line1[64];
    if (!gzgets(rf, line1, sizeof(line1)) || strcmp(line1, "HEADER=6507\n") != 0) {
        gzclose(rf);
        unlink(gz_path);
        fprintf(stderr, "gzgets line1 mismatch: '%s'\n", line1);
        return 1;
    }
    /* Seek forward past "SECOND-LINE-DATA\n" (17 bytes) to "TAIL1234", then rewind to offset 0. */
    if (gzseek(rf, 17, SEEK_CUR) != 29 || gztell(rf) != 29) {
        gzclose(rf);
        unlink(gz_path);
        fprintf(stderr, "gzseek forward failed\n");
        return 1;
    }
    char tail[16];
    memset(tail, 0, sizeof(tail));
    if (gzread(rf, tail, 8) != 8 || strcmp(tail, "TAIL1234") != 0) {
        gzclose(rf);
        unlink(gz_path);
        fprintf(stderr, "gzread tail mismatch: '%s'\n", tail);
        return 1;
    }
    if (gzseek(rf, 0, SEEK_SET) != 0 || !gzgets(rf, line1, sizeof(line1)) || strcmp(line1, "HEADER=6507\n") != 0) {
        gzclose(rf);
        unlink(gz_path);
        fprintf(stderr, "gzseek SEEK_SET rewind failed\n");
        return 1;
    }
    char drain[64];
    while (gzread(rf, drain, sizeof(drain)) > 0) {}
    if (!gzeof(rf) || gzclose(rf) != Z_OK) {
        unlink(gz_path);
        return 1;
    }
    unlink(gz_path);
    return 0;
}

int run_zlib_sysroot_checks(void) {
    if (check_checksums_and_oneshot() != 0) return 1;
    if (check_1byte_streaming_sync_flush_and_custom_alloc() != 0) return 1;
    if (check_gzfile_vfs() != 0) return 1;
    printf("CMAKE_ZLIB_SYSROOT PASS\n");
    return 0;
}
