/* End-to-end C11 + POSIX verification program for MIND Core (`ports/posix/`, 650-DEV-0002, 650-DEV-0003 & 650-DEV-0005). */
#include <arpa/inet.h>
#include <assert.h>
#include <ctype.h>
#include <dirent.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <fnmatch.h>
#include <getopt.h>
#include <inttypes.h>
#include <limits.h>
#include <math.h>
#include <mind/request.h>
#include <netdb.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <pthread.h>
#include <setjmp.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/random.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/uio.h>
#include <time.h>
#include <unistd.h>

MIND_REQUEST(MIND_REQUEST_CONSOLE | MIND_REQUEST_FILES | MIND_REQUEST_NETWORK, 64);
MIND_ABOUT("posix_smoke — C11/POSIX end-to-end test over libmind_posix (650-DEV-0002)");

static int g_once_counter = 0;
static pthread_once_t g_once = PTHREAD_ONCE_INIT;
static pthread_key_t g_tls_key;

static void once_init(void) {
    g_once_counter += 1;
}

static void key_dtor(void *val) {
    uintptr_t tag = (uintptr_t)val;
    printf("POSIX_KEY_DTOR tag=%" PRIuPTR " PASS\n", tag);
}

static void atexit_hook(void) {
    printf("POSIX_ATEXIT PASS\n");
}

static int cmp_ints(const void *a, const void *b) {
    int va = *(const int *)a;
    int vb = *(const int *)b;
    return (va > vb) - (va < vb);
}

static void *dummy_thread(void *arg) {
    return arg;
}

static int check_allocator_and_arena_mmap(void) {
    int vals[8] = { 42, -7, 19, 0, 100, 3, 19, -1 };
    qsort(vals, 8, sizeof(int), cmp_ints);
    if (vals[0] != -7 || vals[1] != -1 || vals[7] != 100) {
        fprintf(stderr, "qsort failed\n");
        return 1;
    }
    int target = 42;
    int *found = (int *)bsearch(&target, vals, 8, sizeof(int), cmp_ints);
    if (!found || *found != 42) {
        fprintf(stderr, "bsearch failed\n");
        return 1;
    }

    void *aligned_ptr = NULL;
    if (posix_memalign(&aligned_ptr, 256, 1024) != 0 || !aligned_ptr || ((uintptr_t)aligned_ptr & 255U) != 0) {
        fprintf(stderr, "posix_memalign failed\n");
        return 1;
    }
    memset(aligned_ptr, 0x5A, 1024);
    free(aligned_ptr);

    /* Allocate 80 distinct anonymous mappings simultaneously: exceeds HEAP_MAX_BLOCKS (64) unless ArenaManager works. */
    enum { N_MAPS = 80 };
    uint8_t *maps[N_MAPS];
    for (int i = 0; i < N_MAPS; ++i) {
        void *p = mmap(NULL, 8192, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (p == MAP_FAILED) {
            fprintf(stderr, "mmap #%d failed: errno=%d (%s)\n", i, errno, strerror(errno));
            return 1;
        }
        maps[i] = (uint8_t *)p;
        maps[i][0] = (uint8_t)(i ^ 0xA5);
        maps[i][4097] = (uint8_t)((i * 7) & 0xFF);
    }
    for (int i = 0; i < N_MAPS; ++i) {
        if (maps[i][0] != (uint8_t)(i ^ 0xA5) || maps[i][4097] != (uint8_t)((i * 7) & 0xFF)) {
            fprintf(stderr, "mmap #%d data mismatch\n", i);
            return 1;
        }
        if (munmap(maps[i], 8192) != 0) {
            fprintf(stderr, "munmap #%d failed\n", i);
            return 1;
        }
    }
    return 0;
}

static int check_vfs_and_file_mmap(void) {
    (void)unlink("/ram/pdir/renamed.txt");
    (void)unlink("/ram/pdir/sample.txt");
    (void)rmdir("/ram/pdir");

    if (mkdir("/ram/pdir", 0755) != 0) {
        fprintf(stderr, "mkdir /ram/pdir failed: %s\n", strerror(errno));
        return 1;
    }
    if (chdir("/ram/pdir") != 0) {
        fprintf(stderr, "chdir /ram/pdir failed: %s\n", strerror(errno));
        return 1;
    }
    char cwd[128];
    if (!getcwd(cwd, sizeof(cwd)) || strcmp(cwd, "/ram/pdir") != 0) {
        fprintf(stderr, "getcwd mismatch: got '%s'\n", cwd);
        return 1;
    }

    int fd = open("sample.txt", O_CREAT | O_RDWR | O_TRUNC, 0644);
    if (fd < 0) {
        fprintf(stderr, "open sample.txt failed: %s\n", strerror(errno));
        return 1;
    }
    const char *msg1 = "MIND-POSIX-VFS-";
    const char *msg2 = "FILE-MMAP-OK\n";
    struct iovec iov[2] = {
        { (void *)msg1, strlen(msg1) },
        { (void *)msg2, strlen(msg2) },
    };
    ssize_t written = writev(fd, iov, 2);
    size_t expected_len = strlen(msg1) + strlen(msg2);
    if (written != (ssize_t)expected_len) {
        fprintf(stderr, "writev failed: %zd != %zu\n", written, expected_len);
        return 1;
    }

    struct stat st;
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode) || st.st_size != (int64_t)expected_len) {
        fprintf(stderr, "fstat mismatch: size=%" PRId64 "\n", st.st_size);
        return 1;
    }

    char pread_buf[32];
    memset(pread_buf, 0, sizeof(pread_buf));
    if (pread(fd, pread_buf, 12, 15) != 12 || strncmp(pread_buf, "FILE-MMAP-OK", 12) != 0) {
        fprintf(stderr, "pread mismatch: '%s'\n", pread_buf);
        return 1;
    }

    /* Hardware read-only file mmap via CAP_READ memory capability. */
    void *ro = mmap(NULL, expected_len, PROT_READ, MAP_PRIVATE, fd, 0);
    if (ro == MAP_FAILED) {
        fprintf(stderr, "PROT_READ file mmap failed: %s\n", strerror(errno));
        return 1;
    }
    if (memcmp(ro, "MIND-POSIX-VFS-FILE-MMAP-OK\n", expected_len) != 0) {
        fprintf(stderr, "PROT_READ file mmap contents mismatch\n");
        return 1;
    }
    if (munmap(ro, expected_len) != 0) {
        fprintf(stderr, "file munmap failed\n");
        return 1;
    }
    close(fd);

    if (rename("sample.txt", "renamed.txt") != 0) {
        fprintf(stderr, "rename failed: %s\n", strerror(errno));
        return 1;
    }

    DIR *dir = opendir(".");
    if (!dir) {
        fprintf(stderr, "opendir failed: %s\n", strerror(errno));
        return 1;
    }
    bool saw_renamed = false;
    struct dirent *ent;
    while ((ent = readdir(dir)) != NULL) {
        if (strcmp(ent->d_name, "renamed.txt") == 0) {
            saw_renamed = true;
        }
    }
    closedir(dir);
    if (!saw_renamed) {
        fprintf(stderr, "readdir did not find renamed.txt\n");
        return 1;
    }

    FILE *fp = fopen("renamed.txt", "a+");
    if (!fp) {
        fprintf(stderr, "fopen a+ failed\n");
        return 1;
    }
    fprintf(fp, "VAL=%d\n", 2026);
    fflush(fp);
    fseek(fp, 0, SEEK_SET);
    char line1[64];
    char line2[64];
    if (!fgets(line1, sizeof(line1), fp) || !fgets(line2, sizeof(line2), fp)) {
        fprintf(stderr, "fgets failed\n");
        return 1;
    }
    fclose(fp);
    int parsed_val = 0;
    if (sscanf(line2, "VAL=%d", &parsed_val) != 1 || parsed_val != 2026) {
        fprintf(stderr, "sscanf failed: line2='%s' val=%d\n", line2, parsed_val);
        return 1;
    }

    if (chdir("/ram") != 0 || unlink("/ram/pdir/renamed.txt") != 0 || rmdir("/ram/pdir") != 0) {
        fprintf(stderr, "cleanup unlink/rmdir failed: %s\n", strerror(errno));
        return 1;
    }
    return 0;
}

static int check_pipe_poll_math_clock_pthread(void) {
    int pfd[2];
    if (pipe2(pfd, O_NONBLOCK) != 0) {
        fprintf(stderr, "pipe2 failed\n");
        return 1;
    }
    char tmp[16];
    errno = 0;
    if (read(pfd[0], tmp, sizeof(tmp)) != -1 || errno != EAGAIN) {
        fprintf(stderr, "expected EAGAIN on empty nonblocking pipe, got errno=%d\n", errno);
        return 1;
    }
    if (write(pfd[1], "PIPEOK", 6) != 6) {
        fprintf(stderr, "pipe write failed\n");
        return 1;
    }
    struct pollfd pf = { .fd = pfd[0], .events = POLLIN, .revents = 0 };
    if (poll(&pf, 1, 50) != 1 || (pf.revents & POLLIN) == 0) {
        fprintf(stderr, "poll on readable pipe failed: revents=%d\n", pf.revents);
        return 1;
    }
    fd_set rfds;
    FD_ZERO(&rfds);
    FD_SET(pfd[0], &rfds);
    struct timeval tv = { 0, 10000 };
    if (select(pfd[0] + 1, &rfds, NULL, NULL, &tv) != 1 || !FD_ISSET(pfd[0], &rfds)) {
        fprintf(stderr, "select on readable pipe failed\n");
        return 1;
    }
    memset(tmp, 0, sizeof(tmp));
    if (read(pfd[0], tmp, 6) != 6 || strcmp(tmp, "PIPEOK") != 0) {
        fprintf(stderr, "pipe read mismatch\n");
        return 1;
    }
    close(pfd[1]);
    if (read(pfd[0], tmp, sizeof(tmp)) != 0) {
        fprintf(stderr, "expected EOF after writer close\n");
        return 1;
    }
    close(pfd[0]);

    double h = hypot(3.0, 4.0);
    double trig = sin(0.5) * sin(0.5) + cos(0.5) * cos(0.5);
    char fmtbuf[64];
    snprintf(fmtbuf, sizeof(fmtbuf), "%.2f:%.4f", h, trig);
    if (strcmp(fmtbuf, "5.00:1.0000") != 0) {
        fprintf(stderr, "math/snprintf mismatch: '%s'\n", fmtbuf);
        return 1;
    }

    struct timespec t0, t1, req = { 0, 15 * 1000 * 1000 };
    if (clock_gettime(CLOCK_MONOTONIC, &t0) != 0 || nanosleep(&req, NULL) != 0 || clock_gettime(CLOCK_MONOTONIC, &t1) != 0) {
        fprintf(stderr, "clock_gettime/nanosleep failed\n");
        return 1;
    }
    int64_t dt_ns = (t1.tv_sec - t0.tv_sec) * 1000000000LL + (t1.tv_nsec - t0.tv_nsec);
    if (dt_ns <= 0) {
        fprintf(stderr, "monotonic clock did not advance: dt=%" PRId64 "\n", dt_ns);
        return 1;
    }
    struct timespec rt;
    struct tm utc;
    if (clock_gettime(CLOCK_REALTIME, &rt) != 0 || rt.tv_sec < 946684800LL || !gmtime_r(&rt.tv_sec, &utc)) {
        fprintf(stderr, "CLOCK_REALTIME/gmtime_r failed\n");
        return 1;
    }

    uint8_t rnd[32];
    memset(rnd, 0, sizeof(rnd));
    if (getrandom(rnd, sizeof(rnd), 0) != (ssize_t)sizeof(rnd)) {
        fprintf(stderr, "getrandom failed\n");
        return 1;
    }
    unsigned acc = 0;
    for (size_t i = 0; i < sizeof(rnd); ++i) {
        acc |= rnd[i];
    }
    if (acc == 0) {
        fprintf(stderr, "getrandom returned all zeros\n");
        return 1;
    }

    pthread_once(&g_once, once_init);
    pthread_once(&g_once, once_init);
    if (g_once_counter != 1) {
        fprintf(stderr, "pthread_once ran %d times\n", g_once_counter);
        return 1;
    }

    pthread_mutexattr_t mattr;
    pthread_mutex_t mtx;
    pthread_mutexattr_init(&mattr);
    pthread_mutexattr_settype(&mattr, PTHREAD_MUTEX_RECURSIVE);
    pthread_mutex_init(&mtx, &mattr);
    pthread_mutexattr_destroy(&mattr);
    if (pthread_mutex_lock(&mtx) != 0 || pthread_mutex_lock(&mtx) != 0 ||
        pthread_mutex_unlock(&mtx) != 0 || pthread_mutex_unlock(&mtx) != 0) {
        fprintf(stderr, "recursive pthread_mutex failed\n");
        return 1;
    }
    pthread_mutex_destroy(&mtx);

    pthread_t th;
    if (pthread_create(&th, NULL, dummy_thread, NULL) != ENOSYS) {
        fprintf(stderr, "expected ENOSYS from Phase A pthread_create\n");
        return 1;
    }
    if (fork() != -1 || errno != ENOSYS) {
        fprintf(stderr, "expected ENOSYS from Phase A fork\n");
        return 1;
    }

    if ( pthread_key_create(&g_tls_key, key_dtor) != 0 ||
        pthread_setspecific(g_tls_key, (void *)(uintptr_t)777U) != 0 ||
        (uintptr_t)pthread_getspecific(g_tls_key) != 777U) {
        fprintf(stderr, "pthread_key failed\n");
        return 1;
    }
    return 0;
}

static volatile sig_atomic_t g_usr1_hits = 0;
static volatile sig_atomic_t g_usr2_hits = 0;
static sigjmp_buf g_abrt_jmp;

static void on_sigusr1(int sig) {
    if (sig == SIGUSR1) {
        g_usr1_hits += 1;
    }
}

static void on_sigusr2(int sig) {
    if (sig == SIGUSR2) {
        g_usr2_hits += 10;
    }
}

static void on_sigabrt_catch(int sig) {
    if (sig == SIGABRT) {
        siglongjmp(g_abrt_jmp, 91);
    }
}

__attribute__((noinline))
static uint64_t opaque_u64(uint64_t x) {
    volatile uint64_t v = x;
    return v;
}

__attribute__((noinline))
static double opaque_f64(double x) {
    volatile double v = x;
    return v;
}

__attribute__((noinline))
static void clobber_callee_regs_and_longjmp(jmp_buf env, int code) {
    /* Force live values into callee-saved GP (rbx, r12..r15 / x19..x28) and FP (d8..d15) across a call,
     * then jump directly out via longjmp without running this frame's epilogue. */
    uint64_t g0 = opaque_u64(0x1111222233334444ULL);
    uint64_t g1 = opaque_u64(0x5555666677778888ULL);
    uint64_t g2 = opaque_u64(0x9999AAAABBBBCCCCULL);
    uint64_t g3 = opaque_u64(0xDDDDEEEEFFFF0001ULL);
    uint64_t g4 = opaque_u64(0x123456789ABCDEF0ULL);
    uint64_t g5 = opaque_u64(0x0FEDCBA987654321ULL);
    double d0 = opaque_f64(-901.5);
    double d1 = opaque_f64(-902.5);
    double d2 = opaque_f64(-903.5);
    double d3 = opaque_f64(-904.5);
    double d4 = opaque_f64(-905.5);
    double d5 = opaque_f64(-906.5);
    double d6 = opaque_f64(-907.5);
    double d7 = opaque_f64(-908.5);
    uint64_t sink_g = opaque_u64(g0 ^ g1 ^ g2 ^ g3 ^ g4 ^ g5);
    double sink_d = opaque_f64(d0 + d1 + d2 + d3 + d4 + d5 + d6 + d7);
    if (sink_g == 42ULL && sink_d == 42.0) {
        return;
    }
    longjmp(env, code);
}

__attribute__((noinline))
static int middle_setjmp_trampoline(int jump_code, int *nested_out) {
    jmp_buf outer_env;
    jmp_buf inner_env;
    volatile int stage = 0;

    int rc = setjmp(outer_env);
    if (rc != 0) {
        *nested_out = stage;
        return rc;
    }
    stage = 10;
    int irc = setjmp(inner_env);
    if (irc == 0) {
        stage = 20;
        clobber_callee_regs_and_longjmp(inner_env, 33);
        return -100;
    }
    if (irc != 33 || stage != 20) {
        return -200;
    }
    stage = 30;
    clobber_callee_regs_and_longjmp(outer_env, jump_code);
    return -300;
}

__attribute__((noinline))
static int verify_setjmp_preserves_caller_gp_and_fp(int jump_code, int expected_ret) {
    uint64_t r0 = opaque_u64(101);
    uint64_t r1 = opaque_u64(202);
    uint64_t r2 = opaque_u64(303);
    uint64_t r3 = opaque_u64(404);
    uint64_t r4 = opaque_u64(505);
    uint64_t r5 = opaque_u64(606);
    double f0 = opaque_f64(1.25);
    double f1 = opaque_f64(2.50);
    double f2 = opaque_f64(3.75);
    double f3 = opaque_f64(5.00);
    double f4 = opaque_f64(6.25);
    double f5 = opaque_f64(7.50);
    double f6 = opaque_f64(8.75);
    double f7 = opaque_f64(10.00);

    int nested_stage = 0;
    int got = middle_setjmp_trampoline(jump_code, &nested_stage);
    uint64_t rsum = r0 + r1 + r2 + r3 + r4 + r5;
    double fsum = f0 + f1 + f2 + f3 + f4 + f5 + f6 + f7;
    if (got != expected_ret || nested_stage != 30) {
        fprintf(stderr, "setjmp return/stage mismatch: got=%d expected=%d stage=%d\n", got, expected_ret, nested_stage);
        return 1;
    }
    if (rsum != 2121ULL || fabs(fsum - 45.0) > 1e-9) {
        fprintf(stderr, "setjmp callee-saved GP/FP corrupted: rsum=%" PRIu64 " fsum=%.6f\n", rsum, fsum);
        return 1;
    }
    return 0;
}

static int check_setjmp_signal_getopt_fnmatch_fs_time(void) {
    /* 1. setjmp/longjmp: longjmp(env, 0) must yield 1, plus nonzero value & GP/FP preservation across clobber. */
    if (verify_setjmp_preserves_caller_gp_and_fp(0, 1) != 0) return 1;
    if (verify_setjmp_preserves_caller_gp_and_fp(42, 42) != 0) return 1;

    /* 2. <signal.h>, sigprocmask, sigsetjmp/siglongjmp mask restoration, and abort() -> SIGABRT. */
    g_usr1_hits = 0;
    g_usr2_hits = 0;
    if (signal(SIGUSR1, on_sigusr1) == SIG_ERR) {
        fprintf(stderr, "signal(SIGUSR1) failed\n");
        return 1;
    }
    struct sigaction sa;
    memset(&sa, 0, sizeof(sa));
    sa.sa_handler = on_sigusr2;
    if (sigemptyset(&sa.sa_mask) != 0 || sigaction(SIGUSR2, &sa, NULL) != 0) {
        fprintf(stderr, "sigaction(SIGUSR2) failed\n");
        return 1;
    }
    if (raise(SIGUSR1) != 0 || kill(getpid(), SIGUSR2) != 0 || g_usr1_hits != 1 || g_usr2_hits != 10) {
        fprintf(stderr, "raise/kill self failed: usr1=%d usr2=%d\n", (int)g_usr1_hits, (int)g_usr2_hits);
        return 1;
    }
    errno = 0;
    if (kill(99999, SIGUSR1) != -1 || errno != ENOSYS) {
        fprintf(stderr, "expected ENOSYS for cross-PID kill, got errno=%d\n", errno);
        return 1;
    }

    sigjmp_buf senv;
    int sret = sigsetjmp(senv, 1);
    if (sret == 0) {
        sigset_t block_usr1;
        sigemptyset(&block_usr1);
        sigaddset(&block_usr1, SIGUSR1);
        sigprocmask(SIG_BLOCK, &block_usr1, NULL);
        /* Masked SIGUSR1 does not fire while blocked. */
        raise(SIGUSR1);
        if (g_usr1_hits != 1) {
            fprintf(stderr, "blocked SIGUSR1 fired unexpectedly\n");
            return 1;
        }
        siglongjmp(senv, 7);
    }
    if (sret != 7) {
        fprintf(stderr, "sigsetjmp returned %d != 7\n", sret);
        return 1;
    }
    /* siglongjmp must have restored the unblocked signal mask. */
    raise(SIGUSR1);
    if (g_usr1_hits != 2) {
        fprintf(stderr, "siglongjmp did not restore signal mask: hits=%d\n", (int)g_usr1_hits);
        return 1;
    }

    if (signal(SIGABRT, on_sigabrt_catch) == SIG_ERR) {
        fprintf(stderr, "signal(SIGABRT) failed\n");
        return 1;
    }
    int abrt_rc = sigsetjmp(g_abrt_jmp, 1);
    if (abrt_rc == 0) {
        abort();
    }
    signal(SIGABRT, SIG_DFL);
    if (abrt_rc != 91) {
        fprintf(stderr, "abort() -> SIGABRT catch mismatch: %d\n", abrt_rc);
        return 1;
    }

    /* 3. <getopt.h>: getopt_long short, attached, separate, --long=val, flag pointer, -- terminator. */
    char a0[] = "psmoke";
    char a1[] = "-vn12";
    char a2[] = "-k";
    char a3[] = "alpha";
    char a4[] = "--output=ram.out";
    char a5[] = "--flag";
    char a6[] = "--";
    char a7[] = "pos1";
    char *gargv[] = { a0, a1, a2, a3, a4, a5, a6, a7, NULL };
    int gargc = 8;
    int flag_box = 0;
    const struct option lopts[] = {
        { "output", required_argument, NULL, 'o' },
        { "flag",   no_argument,       &flag_box, 99 },
        { NULL,     0,                 NULL, 0 },
    };
    optind = 0;
    opterr = 0;
    bool saw_v = false;
    int n_val = 0;
    const char *k_val = NULL;
    const char *o_val = NULL;
    int opt_ch;
    while ((opt_ch = getopt_long(gargc, gargv, "vn:k:o:", lopts, NULL)) != -1) {
        switch (opt_ch) {
            case 'v': saw_v = true; break;
            case 'n': n_val = atoi(optarg); break;
            case 'k': k_val = optarg; break;
            case 'o': o_val = optarg; break;
            case 0: break;
            default:
                fprintf(stderr, "unexpected getopt_long return: %d\n", opt_ch);
                return 1;
        }
    }
    if (!saw_v || n_val != 12 || !k_val || strcmp(k_val, "alpha") != 0 ||
        !o_val || strcmp(o_val, "ram.out") != 0 || flag_box != 99 ||
        optind != 7 || strcmp(gargv[optind], "pos1") != 0) {
        fprintf(stderr, "getopt_long verification failed (optind=%d)\n", optind);
        return 1;
    }

    /* 4. <fnmatch.h> */
    if (fnmatch("*.c", "posix_smoke.c", 0) != 0 ||
        fnmatch("a/*/c", "a/b/c", FNM_PATHNAME) != 0 ||
        fnmatch("a/*/c", "a/b/d/c", FNM_PATHNAME) != FNM_NOMATCH ||
        fnmatch(".*", ".hidden", FNM_PERIOD) != 0 ||
        fnmatch("*", ".hidden", FNM_PERIOD) != FNM_NOMATCH ||
        fnmatch("src_[!0-9]?.RS", "src_ab.rs", FNM_CASEFOLD) != 0) {
        fprintf(stderr, "fnmatch checks failed\n");
        return 1;
    }

    /* 5. <time.h>: mktime, gmtime_r, localtime_r, difftime, strftime. */
    struct tm t_in;
    memset(&t_in, 0, sizeof(t_in));
    t_in.tm_year = 2026 - 1900;
    t_in.tm_mon = 11; /* December */
    t_in.tm_mday = 11;
    t_in.tm_hour = 23;
    t_in.tm_min = 30;
    t_in.tm_sec = 45;
    time_t epoch = mktime(&t_in);
    struct tm t_out;
    if (epoch <= 0 || !localtime_r(&epoch, &t_out) ||
        t_out.tm_year != 126 || t_out.tm_mon != 11 || t_out.tm_mday != 11 ||
        t_out.tm_hour != 23 || t_out.tm_min != 30 || t_out.tm_sec != 45) {
        fprintf(stderr, "mktime/localtime_r round-trip failed: epoch=%" PRId64 "\n", (int64_t)epoch);
        return 1;
    }
    if (fabs(difftime(epoch + 90, epoch) - 90.0) > 1e-9) {
        fprintf(stderr, "difftime mismatch\n");
        return 1;
    }
    char tbuf[64];
    if (strftime(tbuf, sizeof(tbuf), "%F %T %Z", &t_out) == 0 ||
        strcmp(tbuf, "2026-12-11 23:30:45 UTC") != 0) {
        fprintf(stderr, "strftime mismatch: '%s'\n", tbuf);
        return 1;
    }

    /* 6. mkdtemp, mkstemp, realpath, tmpfile. */
    char dtpl[] = "/ram/td_XXXXXX";
    if (!mkdtemp(dtpl)) {
        fprintf(stderr, "mkdtemp failed: %s\n", strerror(errno));
        return 1;
    }
    char ftpl[64];
    snprintf(ftpl, sizeof(ftpl), "%s/tf_XXXXXX", dtpl);
    int tfd = mkstemp(ftpl);
    if (tfd < 0) {
        fprintf(stderr, "mkstemp failed: %s\n", strerror(errno));
        rmdir(dtpl);
        return 1;
    }
    if (write(tfd, "MKSTEMP", 7) != 7) {
        close(tfd);
        unlink(ftpl);
        rmdir(dtpl);
        return 1;
    }
    close(tfd);

    char messy[128];
    const char *base_dir = dtpl + 5; /* after "/ram/" */
    const char *base_file = strrchr(ftpl, '/') + 1;
    snprintf(messy, sizeof(messy), "/ram/../ram/%s/./%s", base_dir, base_file);
    char resolved[128];
    if (!realpath(messy, resolved) || strcmp(resolved, ftpl) != 0) {
        fprintf(stderr, "realpath mismatch: got '%s', expected '%s'\n", resolved, ftpl);
        unlink(ftpl);
        rmdir(dtpl);
        return 1;
    }
    char *alloc_rp = realpath(messy, NULL);
    if (!alloc_rp || strcmp(alloc_rp, ftpl) != 0) {
        fprintf(stderr, "realpath(NULL) mismatch\n");
        free(alloc_rp);
        unlink(ftpl);
        rmdir(dtpl);
        return 1;
    }
    free(alloc_rp);
    unlink(ftpl);
    rmdir(dtpl);

    FILE *tf = tmpfile();
    if (!tf) {
        fprintf(stderr, "tmpfile() failed: %s\n", strerror(errno));
        return 1;
    }
    fprintf(tf, "TMP-OK-%d\n", 6505);
    fflush(tf);
    fseek(tf, 0, SEEK_SET);
    char tf_line[32];
    memset(tf_line, 0, sizeof(tf_line));
    if (!fgets(tf_line, sizeof(tf_line), tf) || strcmp(tf_line, "TMP-OK-6505\n") != 0) {
        fprintf(stderr, "tmpfile readback failed: '%s'\n", tf_line);
        fclose(tf);
        return 1;
    }
    fclose(tf);

    /* Verify tmpfile() unlinked its backing file in /ram on fclose. */
    DIR *ram_dir = opendir("/ram");
    if (!ram_dir) {
        fprintf(stderr, "opendir /ram failed\n");
        return 1;
    }
    struct dirent *rent;
    while ((rent = readdir(ram_dir)) != NULL) {
        if (strncmp(rent->d_name, ".tmp_", 5) == 0) {
            fprintf(stderr, "tmpfile left unlinked file behind: %s\n", rent->d_name);
            closedir(ram_dir);
            return 1;
        }
    }
    closedir(ram_dir);

    /* 7. <dlfcn.h>: honest static-PIE refusal (MC-12.3). */
    (void)dlerror();
    if (dlopen("libplugin.so", RTLD_NOW) != NULL) {
        fprintf(stderr, "expected NULL from dlopen on static-PIE MIND Core\n");
        return 1;
    }
    const char *dl_msg = dlerror();
    if (!dl_msg || !strstr(dl_msg, "unsupported on static-PIE MIND Core") || dlerror() != NULL) {
        fprintf(stderr, "dlerror contract mismatch\n");
        return 1;
    }

    printf("POSIX_SETJMP_HELPERS PASS\n");
    return 0;
}

static int check_tcp(const char *host, const char *port_str) {
    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_INET;
    hints.ai_socktype = SOCK_STREAM;

    struct addrinfo *res = NULL;
    int gai = getaddrinfo(host, port_str, &hints, &res);
    if (gai != 0 || !res) {
        fprintf(stderr, "getaddrinfo(%s, %s) failed: %s\n", host, port_str, gai_strerror(gai));
        return 1;
    }

    int s = socket(res->ai_family, res->ai_socktype, res->ai_protocol);
    if (s < 0) {
        fprintf(stderr, "socket failed: %s\n", strerror(errno));
        freeaddrinfo(res);
        return 1;
    }
    int one = 1;
    (void)setsockopt(s, IPPROTO_TCP, TCP_NODELAY, &one, sizeof(one));

    if (connect(s, res->ai_addr, res->ai_addrlen) != 0) {
        fprintf(stderr, "connect(%s:%s) failed: %s\n", host, port_str, strerror(errno));
        close(s);
        freeaddrinfo(res);
        return 1;
    }
    freeaddrinfo(res);

    const char *req = "PING posix_c11\n";
    if (send(s, req, strlen(req), 0) != (ssize_t)strlen(req)) {
        fprintf(stderr, "send failed: %s\n", strerror(errno));
        close(s);
        return 1;
    }

    struct pollfd pfd = { .fd = s, .events = POLLIN, .revents = 0 };
    if (poll(&pfd, 1, 5000) != 1 || (pfd.revents & POLLIN) == 0) {
        fprintf(stderr, "TCP poll(POLLIN) timed out: revents=%d\n", pfd.revents);
        close(s);
        return 1;
    }

    char reply[64];
    memset(reply, 0, sizeof(reply));
    ssize_t n = recv(s, reply, sizeof(reply) - 1, 0);
    if (n <= 0 || strncmp(reply, "PONG posix_c11\n", 15) != 0) {
        fprintf(stderr, "TCP recv mismatch (n=%zd): '%s'\n", n, reply);
        close(s);
        return 1;
    }
    shutdown(s, SHUT_RDWR);
    close(s);
    printf("POSIX_TCP PASS\n");
    return 0;
}

int main(int argc, char **argv, char **envp) {
    (void)envp;
    if (atexit(atexit_hook) != 0) {
        fprintf(stderr, "atexit failed\n");
        return 1;
    }
    if (!getenv("HOME") || setenv("MIND_POSIX_CHECK", "ok", 1) != 0 ||
        strcmp(getenv("MIND_POSIX_CHECK"), "ok") != 0 || unsetenv("MIND_POSIX_CHECK") != 0 ||
        getenv("MIND_POSIX_CHECK") != NULL) {
        fprintf(stderr, "env table check failed\n");
        return 1;
    }
    if (sysconf(_SC_PAGESIZE) != 4096) {
        fprintf(stderr, "sysconf(_SC_PAGESIZE) failed\n");
        return 1;
    }

    if (check_allocator_and_arena_mmap() != 0) return 1;
    if (check_vfs_and_file_mmap() != 0) return 1;
    if (check_pipe_poll_math_clock_pthread() != 0) return 1;
    if (check_setjmp_signal_getopt_fnmatch_fs_time() != 0) return 1;

    for (int i = 1; i + 2 < argc; ++i) {
        if (strcmp(argv[i], "--tcp") == 0) {
            if (check_tcp(argv[i + 1], argv[i + 2]) != 0) {
                return 1;
            }
            i += 2;
        }
    }

    printf("POSIX_SMOKE PASS\n");
    return 0;
}
