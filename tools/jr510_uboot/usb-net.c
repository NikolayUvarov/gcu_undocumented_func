// POCO C40 bench only. Ethernet v1 over the MIND ACM, one IPv4 destination, TLS stays on MIND.
#define _DEFAULT_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <libslirp.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>
#include <zlib.h>

enum { MAX = 1514, FLAG = 126, ESC = 125, VERSION = 1, CAP = 262144 };
static unsigned char out[CAP], raw[MAX + 5];
static size_t head, used, n;
static bool started, escape_next;
static unsigned long tx, rx, invalid, refused, dhcp, tcp, overflow;
static struct pollfd fds[128];
static int count;

static uint32_t be(const unsigned char *p) {
    return (uint32_t)p[0] << 24 | (uint32_t)p[1] << 16 | p[2] << 8 | p[3];
}
static int word(const unsigned char *p) { return p[0] << 8 | p[1]; }

static bool allowed(const unsigned char *p, size_t len) {
    const unsigned char mac[] = { 2, 0x4d, 0x43, 0x50, 0x4f, 1 };
    const uint32_t me = 0x0a00020f, gw = 0x0a000202, server = 0x258cd834;
    if (len < 14 || len > MAX || memcmp(p + 6, mac, 6)) return false;
    int type = word(p + 12);
    p += 14;
    len -= 14;
    if (type == 0x806)
        return len >= 28 && be(p) == 0x00010800 && word(p + 4) == 0x0604 &&
            (word(p + 6) == 1 || word(p + 6) == 2) && !memcmp(p + 8, mac, 6) &&
            be(p + 14) == me && be(p + 24) == gw;
    if (type != 0x800 || len < 28 || p[0] != 0x45 || (word(p + 6) & 0xbfff) ||
        word(p + 2) < 28 || (size_t)word(p + 2) > len) return false;
    uint32_t src = be(p + 12), dst = be(p + 16);
    if (p[9] == 17 && (!src || src == me) && (dst == UINT32_MAX || dst == gw) &&
        word(p + 20) == 68 && word(p + 22) == 67 && word(p + 24) == word(p + 2) - 20) {
        dhcp++;
        return true;
    }
    if (p[9] == 6 && src == me && dst == server && word(p + 22) == 443 && word(p + 2) >= 40 &&
        (p[32] >> 4) >= 5 && 20 + (p[32] >> 4) * 4 <= word(p + 2)) {
        tcp++;
        return true;
    }
    return false;
}

static void put(unsigned char b) { out[(head + used++) % CAP] = b; }
static void stuff(unsigned char b) {
    if (b == FLAG || b == ESC) { put(ESC); b ^= 32; }
    put(b);
}
static ssize_t send_frame(const void *buf, size_t len, void *ctx) {
    (void)ctx;
    const unsigned char *p = buf, v = VERSION;
    if (len < 14 || len > MAX || CAP - used < (len + 5) * 2 + 2) { overflow++; return 0; }
    uint32_t crc = crc32(crc32(0, &v, 1), p, len);
    put(FLAG);
    stuff(v);
    for (size_t i = 0; i < len; ++i) stuff(p[i]);
    for (int i = 0; i < 4; ++i) stuff(crc >> (i * 8));
    put(FLAG);
    tx++;
    return len;
}

static void feed(Slirp *s, unsigned char b) {
    if (b == FLAG) {
        if (escape_next) invalid++;
        else if (n) {
            if (n < 19 || raw[0] != VERSION || crc32(0, raw, n - 4) !=
                (raw[n - 4] | (uint32_t)raw[n - 3] << 8 | (uint32_t)raw[n - 2] << 16 | (uint32_t)raw[n - 1] << 24))
                invalid++;
            else if (allowed(raw + 1, n - 5)) { rx++; slirp_input(s, raw + 1, n - 5); }
            else refused++;
        }
        n = 0;
        escape_next = false;
        started = true;
    } else if (started) {
        if (n == sizeof raw || (escape_next && (b ^ 32) != ESC && (b ^ 32) != FLAG)) {
            started = escape_next = false;
            n = 0;
            invalid++;
        } else if (!escape_next && b == ESC) escape_next = true;
        else { raw[n++] = escape_next ? b ^ 32 : b; escape_next = false; }
    }
}

static int64_t now(void *ctx) {
    (void)ctx;
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * 1000000000 + ts.tv_nsec;
}
static void fd_change(int fd, void *ctx) { (void)fd; (void)ctx; }
static void notify(void *ctx) { (void)ctx; }
static void error_cb(const char *msg, void *ctx) { (void)msg; (void)ctx; invalid++; }
static int add(int fd, int events, void *ctx) {
    (void)ctx;
    if (count >= (int)(sizeof fds / sizeof *fds)) exit(2);
    short mask = (events & SLIRP_POLL_IN ? POLLIN : 0) | (events & SLIRP_POLL_OUT ? POLLOUT : 0)
        | (events & SLIRP_POLL_PRI ? POLLPRI : 0);
    fds[count] = (struct pollfd){fd, mask, 0};
    return count++;
}
static int result(int idx, void *ctx) {
    (void)ctx;
    short r = fds[idx].revents;
    return (r & POLLIN ? SLIRP_POLL_IN : 0) | (r & POLLOUT ? SLIRP_POLL_OUT : 0) |
        (r & POLLPRI ? SLIRP_POLL_PRI : 0) | (r & POLLERR ? SLIRP_POLL_ERR : 0) | (r & POLLHUP ? SLIRP_POLL_HUP : 0);
}
static void stats(void) {
    fprintf(stderr, "from_phone=%lu to_phone=%lu dhcp=%lu https=%lu invalid=%lu refused=%lu overflow=%lu\n",
        rx, tx, dhcp, tcp, invalid, refused, overflow);
}

static int open_acm(const char *path) {
    int fd = open(path, O_RDWR | O_NONBLOCK | O_NOCTTY | O_CLOEXEC | O_NOFOLLOW);
    struct termios attr;
    if (fd < 0 || ioctl(fd, TIOCEXCL) || tcgetattr(fd, &attr)) { perror("ACM"); return -1; }
    cfmakeraw(&attr);
    attr.c_cflag |= CLOCAL | CREAD;
    attr.c_cflag &= ~CRTSCTS;
    if (tcsetattr(fd, TCSANOW, &attr)) { perror("raw"); return -1; }
    int lines = TIOCM_DTR | TIOCM_RTS;
    if (ioctl(fd, TIOCMBIS, &lines)) { perror("DTR"); return -1; }
    return fd;
}

static int local_stream(void) {
    int type;
    struct sockaddr_storage addr;
    socklen_t len = sizeof addr, size = sizeof type;
    if (getsockopt(STDIN_FILENO, SOL_SOCKET, SO_TYPE, &type, &size) || type != SOCK_STREAM ||
        getpeername(STDIN_FILENO, (struct sockaddr *)&addr, &len) || addr.ss_family != AF_UNIX ||
        fcntl(STDIN_FILENO, F_SETFL, O_NONBLOCK) < 0) return -1;
    return STDIN_FILENO;
}

int main(int argc, char **argv) {
    if (argc != 2 || getuid() == 0) return 2;
    bool stream = !strcmp(argv[1], "--local-stream");
    if (!stream && (strncmp(argv[1], "/dev/ttyACM", 11) || !argv[1][11] ||
        strspn(argv[1] + 11, "0123456789") != strlen(argv[1] + 11))) return 2;
    int fd = stream ? local_stream() : open_acm(argv[1]);
    if (fd < 0) return 1;
    SlirpConfig cfg = { .version = 4, .in_enabled = true, .disable_host_loopback = true, .disable_dns = true,
        .vnetwork.s_addr = inet_addr("10.0.2.0"), .vnetmask.s_addr = inet_addr("255.255.255.0"),
        .vhost.s_addr = inet_addr("10.0.2.2"), .vdhcp_start.s_addr = inet_addr("10.0.2.15"),
        .vnameserver.s_addr = inet_addr("10.0.2.3") };
    SlirpCb cb = { .send_packet = send_frame, .clock_get_ns = now, .guest_error = error_cb,
        .register_poll_fd = fd_change, .unregister_poll_fd = fd_change, .notify = notify };
    Slirp *s = slirp_new(&cfg, &cb, NULL);
    if (!s) return 1;
    int64_t next = 0;
    int status = 0;
    for (;;) {
        unsigned char data[8192];
        count = 1;
        fds[0] = (struct pollfd){fd, POLLIN | (used ? POLLOUT : 0), 0};
        uint32_t ms = 50;
        slirp_pollfds_fill(s, &ms, add, NULL);
        int ready = poll(fds, count, ms);
        if (ready < 0 && errno == EINTR) continue;
        if (ready < 0) { status = 1; break; }
        slirp_pollfds_poll(s, 0, result, NULL);
        if (fds[0].revents & (POLLERR | POLLHUP | POLLNVAL)) break;
        if (fds[0].revents & POLLIN) {
            ssize_t got = read(fd, data, sizeof data);
            if (!got) break;
            if (got < 0 && errno != EAGAIN && errno != EINTR) { status = 1; break; }
            for (ssize_t i = 0; i < got; i++) feed(s, data[i]);
        }
        if (used) {
            ssize_t done = write(fd, out + head, used < CAP - head ? used : CAP - head);
            if (done < 0 && errno != EAGAIN && errno != EINTR) { status = 1; break; }
            if (done > 0) { head = (head + done) % CAP; used -= done; }
        }
        if (now(NULL) >= next) { stats(); next = now(NULL) + 5000000000; }
    }
    stats();
    slirp_cleanup(s);
    close(fd);
    return status;
}
