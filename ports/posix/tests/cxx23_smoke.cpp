// End-to-end freestanding C++23 + POSIX test program on MIND Core (`ports/posix/`, 650-DEV-0002, 650-DEV-0003 & 650-DEV-0005).
#include <algorithm>
#include <bit>
#include <charconv>
#include <cmath>
#include <csetjmp>
#include <csignal>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <condition_variable>
#include <deque>
#include <functional>
#include <map>
#include <mutex>
#include <new>
#include <queue>
#include <set>
#include <shared_mutex>
#include <stack>
#include <string>
#include <string_view>
#include <thread>
#include <tuple>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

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
    std::uint32_t magic;
    GlobalBanner() noexcept : magic(0xC0DE2023U) {
        g_ctor_order = 1;
    }
    ~GlobalBanner() {
        std::printf("CXX23_GLOBAL_DTOR magic=%x PASS\n", magic);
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

int g_tls_dtor_count = 0;
int g_static_init_runs = 0;

struct ThreadLocalTracker {
    int seed = 0x1234;
    int touches = 0;
    ~ThreadLocalTracker() {
        __atomic_fetch_add(&g_tls_dtor_count, 1, __ATOMIC_SEQ_CST);
    }
};

thread_local ThreadLocalTracker t_tracker;

struct GuardedSingleton {
    int value;
    GuardedSingleton() noexcept : value(9001) {
        __atomic_fetch_add(&g_static_init_runs, 1, __ATOMIC_SEQ_CST);
    }
};

int query_threadsafe_local_static() {
    static GuardedSingleton s_instance;
    return s_instance.value;
}

int check_cxx23_threads_and_tls() {
    std::mutex mtx;
    std::condition_variable cv;
    std::shared_mutex rw;
    int ready = 0;
    bool start = false;
    int shared_total = 0;

    std::vector<std::thread> pool;
    pool.reserve(4);
    for (int id = 1; id <= 4; ++id) {
        pool.emplace_back([&, id] {
            if (t_tracker.seed != 0x1234 || t_tracker.touches != 0) {
                std::abort();
            }
            t_tracker.touches = id * 10;
            if (query_threadsafe_local_static() != 9001) {
                std::abort();
            }
            {
                std::unique_lock<std::mutex> lk(mtx);
                ready += 1;
                cv.notify_all();
                cv.wait(lk, [&] { return start; });
            }
            int snap = 0;
            {
                std::shared_lock<std::shared_mutex> rlk(rw);
                snap = t_tracker.touches;
            }
            {
                std::unique_lock<std::shared_mutex> wlk(rw);
                shared_total += snap;
            }
        });
    }
    {
        std::unique_lock<std::mutex> lk(mtx);
        cv.wait(lk, [&] { return ready == 4; });
        start = true;
    }
    cv.notify_all();
    for (auto &t : pool) {
        t.join();
    }

    int jthread_ran = 0;
    {
        std::jthread jt([&] {
            t_tracker.touches = 77;
            jthread_ran = 1;
        });
    }

    int dtors = __atomic_load_n(&g_tls_dtor_count, __ATOMIC_SEQ_CST);
    int inits = __atomic_load_n(&g_static_init_runs, __ATOMIC_SEQ_CST);
    if (shared_total != 100 || jthread_ran != 1 || dtors != 5 || inits != 1 || t_tracker.touches != 0) {
        std::fprintf(stderr, "C++23 threads/TLS failed: total=%d jthread=%d dtors=%d inits=%d main_touches=%d\n",
                     shared_total, jthread_ran, dtors, inits, t_tracker.touches);
        return 1;
    }
    std::printf("CXX23_THREADS_TLS PASS\n");
    return 0;
}

int check_stl_containers_tuple_bit_charconv() {
    // 1. <tuple>: make_tuple, tie, structured bindings, get<T>, apply, tuple_cat.
    auto t1 = std::make_tuple(42, std::string("mind"), 3.5);
    const auto &[tid, tname, tratio] = t1;
    if (tid != 42 || tname != "mind" || std::fabs(tratio - 3.5) > 1e-9 ||
        std::get<std::string>(t1) != "mind") {
        std::fprintf(stderr, "std::tuple structured binding / get<T> failed\n");
        return 1;
    }
    int bound_i = 0;
    double bound_d = 0.0;
    std::tie(bound_i, std::ignore, bound_d) = t1;
    if (bound_i != 42 || std::fabs(bound_d - 3.5) > 1e-9) {
        std::fprintf(stderr, "std::tie / std::ignore failed\n");
        return 1;
    }
    auto combined = std::tuple_cat(std::make_tuple(10, 20), std::make_tuple(30));
    int sum3 = std::apply([](int a, int b, int c) { return a + b + c; }, combined);
    if (sum3 != 60) {
        std::fprintf(stderr, "std::tuple_cat / std::apply failed: %d\n", sum3);
        return 1;
    }

    // 2. <unordered_map> & <unordered_set>: rehash growth, node address stability, try_emplace, insert_or_assign, erase.
    std::unordered_map<std::string, int> umap;
    umap.emplace("anchor", 777);
    const int *anchor_ptr = &umap.at("anchor");
    for (int i = 0; i < 64; ++i) {
        char kbuf[24];
        std::snprintf(kbuf, sizeof(kbuf), "key_%02d", i);
        umap.try_emplace(std::string(kbuf), i * 3);
    }
    if (umap.size() != 65 || &umap.at("anchor") != anchor_ptr || *anchor_ptr != 777) {
        std::fprintf(stderr, "unordered_map rehash or node stability failed\n");
        return 1;
    }
    umap.insert_or_assign("key_10", 9999);
    if (!umap.contains("key_10") || umap["key_10"] != 9999 || umap.erase("key_10") != 1 || umap.contains("key_10")) {
        std::fprintf(stderr, "unordered_map insert_or_assign/erase failed\n");
        return 1;
    }

    std::unordered_set<std::string_view> uset;
    uset.insert("alpha");
    uset.insert("beta");
    uset.insert("alpha");
    if (uset.size() != 2 || !uset.contains("beta") || uset.erase("alpha") != 1) {
        std::fprintf(stderr, "unordered_set failed\n");
        return 1;
    }

    // 3. <map> & <set>: AVL rotations, sorted forward & reverse iteration, lower_bound/upper_bound, multi-case erase.
    std::set<int> oset;
    for (int i = 0; i < 45; ++i) {
        oset.insert((i * 17 + 5) % 45);
    }
    if (oset.size() != 45) {
        std::fprintf(stderr, "std::set size mismatch: %zu\n", oset.size());
        return 1;
    }
    int expected_v = 0;
    for (int v : oset) {
        if (v != expected_v++) {
            std::fprintf(stderr, "std::set forward order broken at %d\n", v);
            return 1;
        }
    }
    int rev_expected = 44;
    for (auto it = oset.rbegin(); it != oset.rend(); ++it) {
        if (*it != rev_expected--) {
            std::fprintf(stderr, "std::set reverse order broken\n");
            return 1;
        }
    }
    if (*oset.lower_bound(20) != 20 || *oset.upper_bound(20) != 21) {
        std::fprintf(stderr, "std::set lower_bound/upper_bound failed\n");
        return 1;
    }

    std::map<int, std::string> omap;
    for (int i = 0; i < 32; ++i) {
        int k = (i * 13 + 7) % 32;
        char vbuf[16];
        std::snprintf(vbuf, sizeof(vbuf), "v%d", k);
        omap.emplace(k, vbuf);
    }
    const std::string *surviving_val = &omap.at(15);
    for (int k = 0; k < 32; k += 2) {
        if (omap.erase(k) != 1) {
            std::fprintf(stderr, "std::map erase(%d) failed\n", k);
            return 1;
        }
    }
    if (omap.size() != 16 || &omap.at(15) != surviving_val || *surviving_val != "v15") {
        std::fprintf(stderr, "std::map AVL erase or node pointer stability failed\n");
        return 1;
    }
    int prev_k = -1;
    for (const auto &[k, val] : omap) {
        if (k <= prev_k || (k % 2) != 1 || val.empty()) {
            std::fprintf(stderr, "std::map post-erase order broken at k=%d\n", k);
            return 1;
        }
        prev_k = k;
    }

    // 4. <deque>, <queue>, <priority_queue>, <stack>.
    std::deque<int> dq;
    for (int i = 0; i < 20; ++i) {
        dq.push_back(100 - i);
        dq.push_front(i * 2);
    }
    std::sort(dq.begin(), dq.end());
    if (dq.size() != 40 || dq.front() != 0 || dq.back() != 100) {
        std::fprintf(stderr, "std::deque push_front/push_back/sort failed\n");
        return 1;
    }
    dq.pop_front();
    dq.pop_back();
    if (dq.size() != 38) return 1;

    std::queue<int> q;
    q.push(11);
    q.push(22);
    if (q.front() != 11 || q.back() != 22) return 1;
    q.pop();
    if (q.front() != 22) return 1;

    std::priority_queue<int> pq;
    pq.push(15);
    pq.push(99);
    pq.push(42);
    if (pq.top() != 99) return 1;
    pq.pop();
    if (pq.top() != 42) return 1;

    std::stack<int> st;
    st.push(7);
    st.push(9);
    if (st.top() != 9) return 1;
    st.pop();
    if (st.top() != 7) return 1;

    // 5. <bit>
    static_assert(std::endian::native == std::endian::little);
    static_assert(std::has_single_bit(64U) && !std::has_single_bit(65U));
    static_assert(std::bit_ceil(17U) == 32U && std::bit_floor(17U) == 16U && std::bit_width(17U) == 5);
    static_assert(std::countl_zero(std::uint32_t{1}) == 31 && std::countr_zero(std::uint32_t{8}) == 3);
    static_assert(std::popcount(std::uint32_t{0b10110101U}) == 5);
    static_assert(std::rotl(std::uint8_t{0x81}, 1) == 0x03 && std::rotr(std::uint8_t{0x03}, 1) == 0x81);
    if (std::bit_cast<std::uint32_t>(1.0f) != 0x3f800000U) {
        std::fprintf(stderr, "std::bit_cast failed\n");
        return 1;
    }

    // 6. <charconv>: integer & floating-point to_chars / from_chars + error conditions.
    char cbuf[32]{};
    auto r1 = std::to_chars(cbuf, cbuf + sizeof(cbuf), static_cast<std::int64_t>(-9876543210LL));
    std::int64_t parsed_i64 = 0;
    auto f1 = std::from_chars(cbuf, r1.ptr, parsed_i64);
    if (r1.ec != std::errc{} || f1.ec != std::errc{} || f1.ptr != r1.ptr || parsed_i64 != -9876543210LL) {
        std::fprintf(stderr, "charconv int64 round-trip failed\n");
        return 1;
    }
    auto r_hex = std::to_chars(cbuf, cbuf + sizeof(cbuf), 0xdeadbeefU, 16);
    std::uint32_t parsed_hex = 0;
    auto f_hex = std::from_chars(cbuf, r_hex.ptr, parsed_hex, 16);
    if (r_hex.ec != std::errc{} || std::string_view(cbuf, static_cast<std::size_t>(r_hex.ptr - cbuf)) != "deadbeef" ||
        f_hex.ec != std::errc{} || parsed_hex != 0xdeadbeefU) {
        std::fprintf(stderr, "charconv hex round-trip failed\n");
        return 1;
    }
    char tiny[2];
    if (std::to_chars(tiny, tiny + 2, 12345).ec != std::errc::value_too_large) {
        std::fprintf(stderr, "charconv expected value_too_large\n");
        return 1;
    }
    std::int8_t small_i8 = 0;
    const char *s_overflow = "200";
    const char *s_invalid = "xyz";
    if (std::from_chars(s_overflow, s_overflow + 3, small_i8).ec != std::errc::result_out_of_range ||
        std::from_chars(s_invalid, s_invalid + 3, small_i8).ec != std::errc::invalid_argument) {
        std::fprintf(stderr, "charconv overflow/invalid_argument checks failed\n");
        return 1;
    }
    auto rf = std::to_chars(cbuf, cbuf + sizeof(cbuf), -123.625, std::chars_format::fixed, 3);
    double parsed_f = 0.0;
    auto ff = std::from_chars(cbuf, rf.ptr, parsed_f);
    if (rf.ec != std::errc{} || ff.ec != std::errc{} || std::fabs(parsed_f - (-123.625)) > 1e-9) {
        std::fprintf(stderr, "charconv double round-trip failed\n");
        return 1;
    }

    std::printf("CXX23_STL_EXT PASS\n");
    return 0;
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

    if (check_stl_containers_tuple_bit_charconv() != 0) {
        return 1;
    }
    if (check_cxx23_threads_and_tls() != 0) {
        return 1;
    }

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
