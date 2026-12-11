// End-to-end freestanding C++23 + POSIX test program on MIND Core (`ports/posix/`, 650-DEV-0002 & 650-DEV-0003 Phase A).
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <new>
#include <utility>

#include <mind/request.h>
#include <netdb.h>
#include <poll.h>
#include <sys/socket.h>
#include <unistd.h>

MIND_REQUEST(MIND_REQUEST_CONSOLE | MIND_REQUEST_FILES | MIND_REQUEST_NETWORK, 64);
MIND_ABOUT("cxx23_smoke — C++23 runtime & POSIX check over libmind_posix (650-DEV-0003)");

namespace {

int g_ctor_order = 0;

struct GlobalBanner {
    int magic;
    GlobalBanner() noexcept : magic(0xC0DE2023) {
        g_ctor_order = 1;
    }
    ~GlobalBanner() {
        std::printf("CXX23_GLOBAL_DTOR magic=%x PASS\n", static_cast<unsigned>(magic));
    }
};

GlobalBanner g_banner;

struct alignas(64) CacheAlignedBlock {
    std::uint64_t lanes[8];
    explicit CacheAlignedBlock(std::uint64_t seed) noexcept {
        for (std::size_t i = 0; i < 8; ++i) {
            lanes[i] = seed + i * 17ULL;
        }
    }
};

struct Shape {
    virtual ~Shape() = default;
    [[nodiscard]] virtual double area() const noexcept = 0;
};

struct Circle final : Shape {
    double r;
    explicit Circle(double radius) noexcept : r(radius) {}
    [[nodiscard]] double area() const noexcept override {
        return 3.14159265358979323846 * r * r;
    }
};

template <typename T, std::size_t N>
consteval T compile_time_dot(const T (&a)[N], const T (&b)[N]) {
    T sum = 0;
    for (std::size_t i = 0; i < N; ++i) {
        sum += a[i] * b[i];
    }
    return sum;
}

int local_static_counter() noexcept {
    static int counter = 40;
    counter += 1;
    return counter;
}

int check_tcp_cxx(const char *host, const char *port) {
    addrinfo hints{};
    hints.ai_family = AF_INET;
    hints.ai_socktype = SOCK_STREAM;
    addrinfo *res = nullptr;
    if (getaddrinfo(host, port, &hints, &res) != 0 || !res) {
        std::fprintf(stderr, "cxx getaddrinfo failed\n");
        return 1;
    }
    int fd = socket(res->ai_family, res->ai_socktype, res->ai_protocol);
    if (fd < 0 || connect(fd, res->ai_addr, res->ai_addrlen) != 0) {
        std::fprintf(stderr, "cxx connect failed\n");
        if (fd >= 0) close(fd);
        freeaddrinfo(res);
        return 1;
    }
    freeaddrinfo(res);

    const char *msg = "PING cxx23\n";
    if (send(fd, msg, std::strlen(msg), 0) != static_cast<ssize_t>(std::strlen(msg))) {
        close(fd);
        return 1;
    }
    pollfd pfd{ fd, POLLIN, 0 };
    if (poll(&pfd, 1, 5000) != 1) {
        close(fd);
        return 1;
    }
    char buf[64]{};
    ssize_t got = recv(fd, buf, sizeof(buf) - 1, 0);
    close(fd);
    if (got <= 0 || std::strncmp(buf, "PONG cxx23\n", 11) != 0) {
        std::fprintf(stderr, "cxx tcp reply mismatch: '%s'\n", buf);
        return 1;
    }
    std::printf("CXX23_TCP PASS\n");
    return 0;
}

} // namespace

int main(int argc, char **argv, char **) {
    if (g_ctor_order != 1 || g_banner.magic != 0xC0DE2023) {
        std::fprintf(stderr, "global .init_array constructor did not run\n");
        return 1;
    }
    if (local_static_counter() != 41 || local_static_counter() != 42) {
        std::fprintf(stderr, "__cxa_guard local static failed\n");
        return 1;
    }

    constexpr int v1[4] = { 1, 2, 3, 4 };
    constexpr int v2[4] = { 5, 6, 7, 8 };
    static_assert(compile_time_dot(v1, v2) == 70);

    Shape *shape = new Circle(2.0);
    double a = shape->area();
    delete shape;
    if (std::fabs(a - 12.566370614359172) > 1e-6) {
        std::fprintf(stderr, "virtual Circle::area mismatch\n");
        return 1;
    }

    auto *aligned = new CacheAlignedBlock(100);
    if ((reinterpret_cast<std::uintptr_t>(aligned) & 63U) != 0 || aligned->lanes[3] != 151ULL) {
        std::fprintf(stderr, "over-aligned operator new failed\n");
        delete aligned;
        return 1;
    }
    delete aligned;

    alignas(Circle) unsigned char storage[sizeof(Circle)];
    auto *placed = new (storage) Circle(3.0);
    auto scale = []<typename T>(T x, T factor) constexpr { return x * factor; };
    if (std::fabs(scale(placed->area(), 2.0) - 56.548667764616276) > 1e-5) {
        std::fprintf(stderr, "placement new / C++23 template lambda mismatch\n");
        return 1;
    }
    placed->~Circle();

    std::FILE *fp = std::fopen("/ram/cxx23_note.txt", "w+");
    if (!fp) {
        std::fprintf(stderr, "fopen /ram/cxx23_note.txt failed\n");
        return 1;
    }
    std::fprintf(fp, "dot=%d\n", compile_time_dot(v1, v2));
    std::fflush(fp);
    std::fseek(fp, 0, SEEK_SET);
    char line[32]{};
    if (!std::fgets(line, sizeof(line), fp) || std::strncmp(line, "dot=70", 6) != 0) {
        std::fclose(fp);
        std::fprintf(stderr, "cxx23 stdio readback mismatch\n");
        return 1;
    }
    std::fclose(fp);
    std::remove("/ram/cxx23_note.txt");

    for (int i = 1; i + 2 < argc; ++i) {
        if (std::strcmp(argv[i], "--tcp") == 0) {
            if (check_tcp_cxx(argv[i + 1], argv[i + 2]) != 0) {
                return 1;
            }
            i += 2;
        }
    }

    std::printf("CXX23_SMOKE PASS\n");
    return 0;
}
