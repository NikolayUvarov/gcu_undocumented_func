/* C11 static-library target built by CMake + Ninja (`650-DEV-0006`): `<wchar.h>`, `<wctype.h>`, `<uchar.h>`,
 * `<sys/utsname.h>`, `ftruncate`, `fdatasync`, `isatty`, `umask`/`chmod`/`fchmod`, and `fcntl` `F_GETLK`/`F_SETLK`. */
#include "guest_api.h"

#include <errno.h>
#include <fcntl.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/utsname.h>
#include <uchar.h>
#include <unistd.h>
#include <wchar.h>
#include <wctype.h>

static int check_wide_and_uchar(void) {
    /* UTF-8 containing ASCII, 2-byte Cyrillic ("Привет"), and 4-byte non-BMP U+1F680 ("🚀"). */
    const char *utf8 = "MIND-\xD0\x9F\xD1\x80\xD0\xB8\xD0\xB2\xD0\xB5\xD1\x82-\xF0\x9F\x9A\x80-42";
    const size_t utf8_len = strlen(utf8);

    if (MB_CUR_MAX != 4) {
        fprintf(stderr, "MB_CUR_MAX expected 4, got %zu\n", MB_CUR_MAX);
        return 1;
    }

    /* 1-byte-at-a-time streaming mbrtowc exercising `(size_t)-2` partial UTF-8 state across multi-byte codepoints. */
    mbstate_t st;
    memset(&st, 0, sizeof(st));
    if (!mbsinit(&st)) return 1;

    wchar_t decoded[32];
    size_t wcount = 0;
    for (size_t i = 0; i <= utf8_len; ++i) {
        wchar_t wc = 0;
        size_t rc = mbrtowc(&wc, &utf8[i], 1, &st);
        if (rc == (size_t)-2) {
            continue;
        }
        if (rc == (size_t)-1) {
            fprintf(stderr, "mbrtowc failed at byte %zu\n", i);
            return 1;
        }
        decoded[wcount++] = wc;
        if (rc == 0) break;
    }
    /* "MIND-" (5) + "Привет" (6) + "-" (1) + U+1F680 (1) + "-42" (3) + NUL (1) = 17 */
    if (wcount != 17 || wcslen(decoded) != 16 || decoded[5] != (wchar_t)0x041F || decoded[12] != (wchar_t)0x1F680) {
        fprintf(stderr, "mbrtowc decoded length/codepoints mismatch: wcount=%zu\n", wcount);
        return 1;
    }

    if (!iswupper((wint_t)decoded[5]) || towlower((wint_t)decoded[5]) != (wint_t)0x043F ||
        towupper((wint_t)0x043F) != (wint_t)0x041F || !iswdigit((wint_t)L'4') || !iswspace((wint_t)L'\t')) {
        fprintf(stderr, "wctype checks failed\n");
        return 1;
    }

    /* Round-trip wide string back to UTF-8 via wcsrtombs. */
    char roundtrip[64];
    memset(roundtrip, 0, sizeof(roundtrip));
    const wchar_t *wsrc = decoded;
    memset(&st, 0, sizeof(st));
    size_t rt_bytes = wcsrtombs(roundtrip, &wsrc, sizeof(roundtrip), &st);
    if (rt_bytes != utf8_len || wsrc != NULL || strcmp(roundtrip, utf8) != 0) {
        fprintf(stderr, "wcsrtombs round-trip mismatch: rt=%zu '%s'\n", rt_bytes, roundtrip);
        return 1;
    }

    /* <uchar.h>: mbrtoc16 surrogate pair emission (`(size_t)-3`) and c16rtomb reassembly for U+1F680. */
    const char *rocket = "\xF0\x9F\x9A\x80";
    memset(&st, 0, sizeof(st));
    char16_t u16_hi = 0, u16_lo = 0;
    size_t r16_a = mbrtoc16(&u16_hi, rocket, 4, &st);
    size_t r16_b = mbrtoc16(&u16_lo, rocket + 4, 0, &st);
    if (r16_a != 4 || u16_hi != 0xD83DU || r16_b != (size_t)-3 || u16_lo != 0xDE80U) {
        fprintf(stderr, "mbrtoc16 surrogate pair failed: r1=%zu hi=%x r2=%zu lo=%x\n",
                r16_a, (unsigned)u16_hi, r16_b, (unsigned)u16_lo);
        return 1;
    }
    char rocket_rt[8];
    memset(rocket_rt, 0, sizeof(rocket_rt));
    memset(&st, 0, sizeof(st));
    size_t c16_a = c16rtomb(rocket_rt, u16_hi, &st);
    size_t c16_b = c16rtomb(rocket_rt, u16_lo, &st);
    if (c16_a != 0 || c16_b != 4 || memcmp(rocket_rt, rocket, 4) != 0) {
        fprintf(stderr, "c16rtomb surrogate pair failed\n");
        return 1;
    }

    /* Overlong UTF-8 refusal (`EILSEQ`). */
    const char bad_overlong[2] = { (char)0xC0, (char)0xAF };
    memset(&st, 0, sizeof(st));
    errno = 0;
    wchar_t bad_wc = 0;
    if (mbrtowc(&bad_wc, bad_overlong, 2, &st) != (size_t)-1 || errno != EILSEQ) {
        fprintf(stderr, "expected EILSEQ on overlong UTF-8\n");
        return 1;
    }

    /* Wide string ops, swprintf, wcstol, wcstod. */
    wchar_t wfmt[64];
    int swn = swprintf(wfmt, 64, L"tag=%ls n=%04d hex=%#x", L"cmake", 42, 0x2a);
    if (swn <= 0 || wcscmp(wfmt, L"tag=cmake n=0042 hex=0x2a") != 0 || wcsstr(wfmt, L"n=0042") == NULL) {
        fprintf(stderr, "swprintf/wcscmp/wcsstr failed\n");
        return 1;
    }
    wchar_t *wend = NULL;
    if (wcstol(L"  -0x2a!", &wend, 0) != -42L || !wend || *wend != L'!') {
        fprintf(stderr, "wcstol failed\n");
        return 1;
    }
    if (fabs(wcstod(L" 3.125ms", &wend) - 3.125) > 1e-9 || !wend || *wend != L'm') {
        fprintf(stderr, "wcstod failed\n");
        return 1;
    }
    return 0;
}

static int check_extended_posix_probes(void) {
    struct utsname uts;
    memset(&uts, 0, sizeof(uts));
    if (uname(&uts) != 0 || strcmp(uts.sysname, "MIND") != 0) {
        fprintf(stderr, "uname sysname mismatch: '%s'\n", uts.sysname);
        return 1;
    }
#if defined(__x86_64__)
    if (strcmp(uts.machine, "x86_64") != 0) return 1;
#elif defined(__aarch64__)
    if (strcmp(uts.machine, "aarch64") != 0) return 1;
#endif

    if (isatty(STDOUT_FILENO) != 1 || getpid() < 1 || getppid() < 1 ||
        getuid() != 0 || geteuid() != 0 || getgid() != 0 || getegid() != 0 ||
        sysconf(_SC_NPROCESSORS_ONLN) < 1) {
        fprintf(stderr, "isatty(stdout)/identity/sysconf check failed\n");
        return 1;
    }

    mode_t prev_mask = umask(0077);
    if (umask(prev_mask) != 0077) {
        fprintf(stderr, "umask round-trip failed\n");
        return 1;
    }

    const char *pfile = "/ram/cmk_posix_probe.bin";
    (void)unlink(pfile);
    int fd = open(pfile, O_CREAT | O_RDWR | O_TRUNC, 0644);
    if (fd < 0) {
        fprintf(stderr, "open %s failed: %s\n", pfile, strerror(errno));
        return 1;
    }

    errno = 0;
    if (isatty(fd) != 0 || errno != ENOTTY) {
        fprintf(stderr, "expected ENOTTY on regular file isatty\n");
        close(fd);
        unlink(pfile);
        return 1;
    }

    /* fcntl F_GETFD / F_SETFD (FD_CLOEXEC) and single-process advisory range locks (F_GETLK / F_SETLK). */
    if (fcntl(fd, F_SETFD, FD_CLOEXEC) != 0 || (fcntl(fd, F_GETFD) & FD_CLOEXEC) != FD_CLOEXEC) {
        fprintf(stderr, "fcntl FD_CLOEXEC failed\n");
        close(fd);
        unlink(pfile);
        return 1;
    }
    struct flock fl;
    memset(&fl, 0, sizeof(fl));
    fl.l_type = F_WRLCK;
    fl.l_whence = SEEK_SET;
    fl.l_start = 0;
    fl.l_len = 32;
    if (fcntl(fd, F_GETLK, &fl) != 0 || fl.l_type != F_UNLCK) {
        fprintf(stderr, "fcntl F_GETLK failed\n");
        close(fd);
        unlink(pfile);
        return 1;
    }
    fl.l_type = F_WRLCK;
    if (fcntl(fd, F_SETLK, &fl) != 0) {
        fprintf(stderr, "fcntl F_SETLK F_WRLCK failed: %s\n", strerror(errno));
        close(fd);
        unlink(pfile);
        return 1;
    }
    fl.l_type = F_UNLCK;
    if (fcntl(fd, F_SETLK, &fl) != 0) {
        fprintf(stderr, "fcntl F_SETLK F_UNLCK failed\n");
        close(fd);
        unlink(pfile);
        return 1;
    }

    /* ftruncate grow (zero-filled) + shrink + fdatasync + fsync + access + chmod/fchmod. */
    if (ftruncate(fd, 128) != 0) {
        fprintf(stderr, "ftruncate(128) failed: %s\n", strerror(errno));
        close(fd);
        unlink(pfile);
        return 1;
    }
    struct stat st;
    if (fstat(fd, &st) != 0 || st.st_size != 128) {
        fprintf(stderr, "fstat after grow expected 128, got %lld\n", (long long)st.st_size);
        close(fd);
        unlink(pfile);
        return 1;
    }
    if (pwrite(fd, "CMAKE-PROBE-DATA", 16, 0) != 16 || fdatasync(fd) != 0 || fsync(fd) != 0) {
        fprintf(stderr, "pwrite/fdatasync/fsync failed\n");
        close(fd);
        unlink(pfile);
        return 1;
    }
    if (ftruncate(fd, 11) != 0 || fstat(fd, &st) != 0 || st.st_size != 11) {
        fprintf(stderr, "ftruncate(11) shrink failed\n");
        close(fd);
        unlink(pfile);
        return 1;
    }
    if (fchmod(fd, 0600) != 0 || chmod(pfile, 0644) != 0 || access(pfile, R_OK | W_OK) != 0) {
        fprintf(stderr, "fchmod/chmod/access failed\n");
        close(fd);
        unlink(pfile);
        return 1;
    }
    close(fd);

    /* Verify F_WRLCK on O_RDONLY descriptor fails with EBADF per POSIX. */
    int ro_fd = open(pfile, O_RDONLY);
    if (ro_fd < 0) {
        unlink(pfile);
        return 1;
    }
    fl.l_type = F_WRLCK;
    errno = 0;
    if (fcntl(ro_fd, F_SETLK, &fl) != -1 || errno != EBADF) {
        fprintf(stderr, "expected EBADF for F_WRLCK on O_RDONLY fd\n");
        close(ro_fd);
        unlink(pfile);
        return 1;
    }
    close(ro_fd);
    unlink(pfile);
    return 0;
}

int run_c11_wide_and_posix_probes(void) {
    if (check_wide_and_uchar() != 0) return 1;
    if (check_extended_posix_probes() != 0) return 1;
    printf("CMAKE_C11_WIDE_POSIX PASS\n");
    return 0;
}
