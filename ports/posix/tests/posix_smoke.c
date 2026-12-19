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
#include <sys/mind_helper.h>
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

static _Thread_local int g_c11_tdata = 0x5150;
static _Thread_local uint64_t g_c11_tbss;

struct PosixWorkerCtx {
    pthread_mutex_t *mtx;
    pthread_cond_t *cv;
    pthread_rwlock_t *rw;
    int *ready_count;
    int *go_flag;
    uint64_t *sum_out;
    int worker_id;
};

static void *posix_worker_entry(void * raw) {
    struct PosixWorkerCtx *ctx = (struct PosixWorkerCtx *)raw;
    if (g_c11_tdata != 0x5150 || g_c11_tbss != 0) {
        return (void *)(uintptr_t)1;
    }
    g_c11_tdata += ctx->worker_id * 17;
    g_c11_tbss = (uint64_t)(0xABCD0000U + (unsigned)ctx->worker_id);
    errno = 100 + ctx->worker_id;

    pthread_once(&g_once, once_init);
    pthread_setspecific(g_tls_key, (void *)(uintptr_t)(700U + (unsigned)ctx->worker_id));

    pthread_mutex_lock(ctx->mtx);
    *ctx->ready_count += 1;
    pthread_cond_broadcast(ctx->cv);
    while (*ctx->go_flag == 0) {
        pthread_cond_wait(ctx->cv, ctx->mtx);
    }
    pthread_mutex_unlock(ctx->mtx);

    uint64_t local_read = 0;
    pthread_rwlock_rdlock(ctx->rw);
    local_read = g_c11_tbss;
    pthread_rwlock_unlock(ctx->rw);

    pthread_rwlock_wrlock(ctx->rw);
    *ctx->sum_out += (uint64_t)g_c11_tdata + (local_read & 0xFFU);
    pthread_rwlock_unlock(ctx->rw);

    if (errno != 100 + ctx->worker_id) {
        return (void *)(uintptr_t)2;
    }
    return (void *)(uintptr_t)0;
}

static void *detached_noop_worker(void *arg) {
    volatile int *flag = (volatile int *)arg;
    __atomic_store_n(flag, 1, __ATOMIC_RELEASE);
    return NULL;
}

static int check_abi54_cow_shm_scm_and_mprotect(void) {
    /* 1. Hardware CoW writable MAP_PRIVATE file mmap leaves VFS file and read-only view untouched. */
    int cfd = open("/ram/cow_check.bin", O_CREAT | O_RDWR | O_TRUNC, 0644);
    if (cfd < 0) {
        fprintf(stderr, "open cow_check.bin failed\n");
        return 1;
    }
    char seed[4096];
    memset(seed, 'A', sizeof(seed));
    memcpy(seed, "ORIGINAL-HEADER!", 16);
    if (write(cfd, seed, sizeof(seed)) != (ssize_t)sizeof(seed)) {
        close(cfd);
        return 1;
    }
    char *priv = (char *)mmap(NULL, sizeof(seed), PROT_READ | PROT_WRITE, MAP_PRIVATE, cfd, 0);
    const char *ro_view = (const char *)mmap(NULL, sizeof(seed), PROT_READ, MAP_PRIVATE, cfd, 0);
    if (priv == MAP_FAILED || ro_view == MAP_FAILED) {
        fprintf(stderr, "CoW MAP_PRIVATE file mmap failed: %s\n", strerror(errno));
        close(cfd);
        return 1;
    }
    memcpy(priv, "PRIVATE-MUTATED!", 16);
    char disk_hdr[16];
    memset(disk_hdr, 0, sizeof(disk_hdr));
    if (pread(cfd, disk_hdr, 16, 0) != 16 ||
        memcmp(priv, "PRIVATE-MUTATED!", 16) != 0 ||
        memcmp(ro_view, "ORIGINAL-HEADER!", 16) != 0 ||
        memcmp(disk_hdr, "ORIGINAL-HEADER!", 16) != 0) {
        fprintf(stderr, "CoW MAP_PRIVATE isolation failed\n");
        return 1;
    }
    munmap(priv, sizeof(seed));
    munmap((void *)ro_view, sizeof(seed));
    close(cfd);
    unlink("/ram/cow_check.bin");

    /* 2. shm_open + ftruncate + MAP_SHARED + socketpair SCM_RIGHTS FD passing. */
    (void)shm_unlink("/mind_psmoke_shm");
    int sfd = shm_open("/mind_psmoke_shm", O_CREAT | O_EXCL | O_RDWR, 0600);
    if (sfd < 0 || ftruncate(sfd, 4096) != 0) {
        fprintf(stderr, "shm_open/ftruncate failed: %s\n", strerror(errno));
        return 1;
    }
    char *sh_a = (char *)mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, sfd, 0);
    if (sh_a == MAP_FAILED) {
        fprintf(stderr, "MAP_SHARED shm mmap failed: %s\n", strerror(errno));
        close(sfd);
        return 1;
    }
    strcpy(sh_a, "SHARED-VIA-SCM-RIGHTS");

    int sv[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv) != 0) {
        fprintf(stderr, "socketpair failed: %s\n", strerror(errno));
        return 1;
    }
    int sndbuf = 32768;
    if (setsockopt(sv[0], SOL_SOCKET, SO_SNDBUF, &sndbuf, sizeof(sndbuf)) != 0) {
        fprintf(stderr, "setsockopt(SO_SNDBUF) on AF_UNIX failed\n");
        return 1;
    }
    char tag_byte = 'S';
    struct iovec siov = { &tag_byte, 1 };
    union {
        struct cmsghdr hdr;
        unsigned char buf[CMSG_SPACE(sizeof(int))];
    } cmsg_out;
    memset(&cmsg_out, 0, sizeof(cmsg_out));
    struct msghdr smsg;
    memset(&smsg, 0, sizeof(smsg));
    smsg.msg_iov = &siov;
    smsg.msg_iovlen = 1;
    smsg.msg_control = cmsg_out.buf;
    smsg.msg_controllen = sizeof(cmsg_out.buf);
    struct cmsghdr *ch = CMSG_FIRSTHDR(&smsg);
    ch->cmsg_level = SOL_SOCKET;
    ch->cmsg_type = SCM_RIGHTS;
    ch->cmsg_len = CMSG_LEN(sizeof(int));
    memcpy(CMSG_DATA(ch), &sfd, sizeof(int));

    if (sendmsg(sv[0], &smsg, MSG_NOSIGNAL) != 1) {
        fprintf(stderr, "sendmsg(SCM_RIGHTS) failed: %s\n", strerror(errno));
        return 1;
    }
    close(sfd);
    shm_unlink("/mind_psmoke_shm");

    char got_tag = 0;
    struct iovec riov = { &got_tag, 1 };
    union {
        struct cmsghdr hdr;
        unsigned char buf[CMSG_SPACE(sizeof(int))];
    } cmsg_in;
    memset(&cmsg_in, 0, sizeof(cmsg_in));
    struct msghdr rmsg;
    memset(&rmsg, 0, sizeof(rmsg));
    rmsg.msg_iov = &riov;
    rmsg.msg_iovlen = 1;
    rmsg.msg_control = cmsg_in.buf;
    rmsg.msg_controllen = sizeof(cmsg_in.buf);

    if (recvmsg(sv[1], &rmsg, MSG_CMSG_CLOEXEC) != 1 || got_tag != 'S') {
        fprintf(stderr, "recvmsg(SCM_RIGHTS) failed: %s\n", strerror(errno));
        return 1;
    }
    struct cmsghdr *rch = CMSG_FIRSTHDR(&rmsg);
    int recv_sfd = -1;
    if (!rch || rch->cmsg_level != SOL_SOCKET || rch->cmsg_type != SCM_RIGHTS) {
        fprintf(stderr, "recvmsg missing SCM_RIGHTS cmsghdr\n");
        return 1;
    }
    memcpy(&recv_sfd, CMSG_DATA(rch), sizeof(int));
    close(sv[0]);
    close(sv[1]);

    char *sh_b = (char *)mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, recv_sfd, 0);
    close(recv_sfd);
    if (sh_b == MAP_FAILED || strcmp(sh_b, "SHARED-VIA-SCM-RIGHTS") != 0) {
        fprintf(stderr, "received SCM_RIGHTS shm content mismatch\n");
        return 1;
    }
    sh_b[0] = 'M';
    if (sh_a[0] != 'M') {
        fprintf(stderr, "MAP_SHARED live coherence check failed\n");
        return 1;
    }
    munmap(sh_a, 4096);
    munmap(sh_b, 4096);

    /* 3. W^X mprotect: W+X refused with EACCES; RW -> RX executes machine code -> NONE -> RW -> munmap. */
    uint8_t *jit = (uint8_t *)mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (jit == MAP_FAILED) {
        fprintf(stderr, "jit mmap failed\n");
        return 1;
    }
    errno = 0;
    if (mprotect(jit, 4096, PROT_READ | PROT_WRITE | PROT_EXEC) != -1 || errno != EACCES) {
        fprintf(stderr, "expected EACCES on W+X mprotect, got errno=%d\n", errno);
        return 1;
    }
#if defined(__x86_64__)
    /* mov eax, 42; ret */
    const uint8_t code[] = { 0xB8, 0x2A, 0x00, 0x00, 0x00, 0xC3 };
    memcpy(jit, code, sizeof(code));
#elif defined(__aarch64__)
    /* mov w0, #42 (0x52800540); ret (0xD65F03C0) */
    const uint32_t code[] = { 0x52800540U, 0xD65F03C0U };
    memcpy(jit, code, sizeof(code));
#endif
    if (mprotect(jit, 4096, PROT_READ | PROT_EXEC) != 0) {
        fprintf(stderr, "mprotect(PROT_READ|PROT_EXEC) failed: %s\n", strerror(errno));
        return 1;
    }
    int (*jit_fn)(void) = (int (*)(void))(uintptr_t)jit;
    if (jit_fn() != 42) {
        fprintf(stderr, "RX jit stub returned wrong value\n");
        return 1;
    }
    if (mprotect(jit, 4096, PROT_NONE) != 0 ||
        mprotect(jit, 4096, PROT_READ | PROT_WRITE) != 0 ||
        munmap(jit, 4096) != 0) {
        fprintf(stderr, "mprotect PROT_NONE -> RW -> munmap failed\n");
        return 1;
    }

    /* 4. Non-package program calling mind_spawn_helper must be refused with EACCES (`264-KRN-0358`). */
    mind_helper_spawn_t bad_spec;
    memset(&bad_spec, 0, sizeof(bad_spec));
    bad_spec.helper_path = "psmoke.elf";
    uint64_t bad_pid = 0;
    errno = 0;
    if (mind_spawn_helper(&bad_spec, &bad_pid) != -1 || errno != EACCES) {
        fprintf(stderr, "expected EACCES on non-package mind_spawn_helper, got errno=%d\n", errno);
        return 1;
    }

    printf("POSIX_ABI54_MMAP_SHM_WX PASS\n");
    return 0;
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

    if (pthread_key_create(&g_tls_key, key_dtor) != 0 ||
        pthread_setspecific(g_tls_key, (void *)(uintptr_t)777U) != 0 ||
        (uintptr_t)pthread_getspecific(g_tls_key) != 777U) {
        fprintf(stderr, "pthread_key failed\n");
        return 1;
    }

    /* Preemptive ABI-54 pthreads + C11 _Thread_local (.tdata/.tbss) + futex condvar/rwlock + per-thread errno. */
    pthread_mutex_t w_mtx = PTHREAD_MUTEX_INITIALIZER;
    pthread_cond_t w_cv = PTHREAD_COND_INITIALIZER;
    pthread_rwlock_t w_rw = PTHREAD_RWLOCK_INITIALIZER;
    int ready_count = 0;
    int go_flag = 0;
    uint64_t worker_sum = 0;
    pthread_t workers[4];
    struct PosixWorkerCtx ctxs[4];
    errno = 77;
    for (int i = 0; i < 4; ++i) {
        ctxs[i].mtx = &w_mtx;
        ctxs[i].cv = &w_cv;
        ctxs[i].rw = &w_rw;
        ctxs[i].ready_count = &ready_count;
        ctxs[i].go_flag = &go_flag;
        ctxs[i].sum_out = &worker_sum;
        ctxs[i].worker_id = i + 1;
        if (pthread_create(&workers[i], NULL, posix_worker_entry, &ctxs[i]) != 0) {
            fprintf(stderr, "pthread_create #%d failed\n", i);
            return 1;
        }
    }
    pthread_mutex_lock(&w_mtx);
    while (ready_count < 4) {
        pthread_cond_wait(&w_cv, &w_mtx);
    }
    go_flag = 1;
    pthread_cond_broadcast(&w_cv);
    pthread_mutex_unlock(&w_mtx);

    for (int i = 0; i < 4; ++i) {
        void *wret = (void *)(uintptr_t)99;
        if (pthread_join(workers[i], &wret) != 0 || wret != NULL) {
            fprintf(stderr, "pthread_join #%d failed (ret=%p)\n", i, wret);
            return 1;
        }
    }
    /* Expected sum: sum_{id=1..4} ((0x5150 + 17*id) + id) = 4*0x5150 + 18*10 = 83264 + 180 = 83444 */
    if (worker_sum != 83444ULL || g_c11_tdata != 0x5150 || g_c11_tbss != 0 || errno != 77 || g_once_counter != 1) {
        fprintf(stderr, "C11 _Thread_local / pthread sum mismatch: sum=%" PRIu64 " tdata=%x errno=%d once=%d\n",
                worker_sum, g_c11_tdata, errno, g_once_counter);
        return 1;
    }

    volatile int det_done = 0;
    pthread_attr_t dattr;
    pthread_attr_init(&dattr);
    pthread_attr_setdetachstate(&dattr, PTHREAD_CREATE_DETACHED);
    pthread_t det_th;
    if (pthread_create(&det_th, &dattr, detached_noop_worker, (void *)&det_done) != 0) {
        fprintf(stderr, "detached pthread_create failed\n");
        return 1;
    }
    pthread_attr_destroy(&dattr);
    while (__atomic_load_n(&det_done, __ATOMIC_ACQUIRE) == 0) {
        sched_yield();
    }

    if (fork() != -1 || errno != ENOSYS) {
        fprintf(stderr, "expected ENOSYS from fork\n");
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
    if (check_abi54_cow_shm_scm_and_mprotect() != 0) return 1;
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
