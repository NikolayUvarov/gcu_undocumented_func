// End-to-end mixed C++23 STL + Rust `staticlib` (`rust_ffi_guest` over `mind_std`) verification binary on MIND Core
// (650-DEV-0004). Exercises C++23 standard containers/vocabulary types (`<vector>`, `<string>`, `<string_view>`,
// `<span>`, `<array>`, `<memory>`, `<optional>`, `<variant>`, `<algorithm>`, `<functional>`, `<clocale>`), 64x arena
// `mmap`, hardware `PROT_READ` file `mmap`, bidirectional C++23 <-> Rust FFI over one shared heap, and TCP sockets.

#include <algorithm>
#include <array>
#include <clocale>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <functional>
#include <memory>
#include <numeric>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <variant>
#include <vector>

#include <fcntl.h>
#include <mind/request.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

MIND_REQUEST(MIND_REQUEST_CONSOLE | MIND_REQUEST_FILES | MIND_REQUEST_NETWORK, 64);
MIND_ABOUT("mixffi — C++23 STL + Rust mind_std staticlib mixed FFI test (650-DEV-0004)");

extern "C" {
int rust_guest_process_kv(
    const char *in_path,
    const char *out_path,
    std::uint32_t (*cb)(const char *key, std::int64_t value, void *ctx),
    void *cb_ctx,
    char **summary_out);

int rust_guest_tcp_ping(const char *host, std::uint16_t port);
}

namespace {

using namespace std::string_view_literals;

struct CallbackCollector {
    std::vector<std::pair<std::string, std::uint32_t>> items;
};

extern "C" std::uint32_t on_rust_kv(const char *key, std::int64_t value, void *ctx) {
    auto *col = static_cast<CallbackCollector *>(ctx);
    std::string k(key);
    auto score = static_cast<std::uint32_t>(k.size() * 10 + static_cast<std::size_t>(value));
    col->items.emplace_back(std::move(k), score);
    return score;
}

int check_cxx23_stl_containers() {
    if (!std::setlocale(LC_ALL, "C") || std::strcmp(std::localeconv()->decimal_point, ".") != 0) {
        std::fprintf(stderr, "clocale check failed\n");
        return 1;
    }

    // <vector>, <string>, <string_view>, ranges::sort, erase_if
    std::vector<std::string> words = {
        "zeta",
        "alpha_long_heap_allocated_string_exceeding_sso_capacity_12345",
        "beta",
        "drop_me",
        "delta",
    };
    std::erase_if(words, [](std::string_view sv) { return sv.contains("drop"sv); });
    std::ranges::sort(words);
    if (words.size() != 4 || !words[0].starts_with("alpha_long") || words[1] != "beta" || words[3] != "zeta") {
        std::fprintf(stderr, "vector<string> sort/erase_if failed\n");
        return 1;
    }

    std::string joined = words[1] + ":" + std::to_string(2026);
    joined.replace(0, 4, "MIND");
    if (joined != "MIND:2026" || !joined.contains("2026") || std::stoi(joined.substr(5)) != 2026) {
        std::fprintf(stderr, "string ops failed: '%s'\n", joined.c_str());
        return 1;
    }

    // <array>, <span>, <numeric>
    std::array<int, 6> arr = { 10, 20, 30, 40, 50, 60 };
    std::span<const int> sp(arr);
    auto mid = sp.subspan(1, 4);
    int sum = std::accumulate(mid.begin(), mid.end(), 0);
    if (sum != 140 || mid.front() != 20 || mid.back() != 50) {
        std::fprintf(stderr, "array/span/accumulate failed: sum=%d\n", sum);
        return 1;
    }

    // <memory>: unique_ptr & shared_ptr
    auto up = std::make_unique<std::string>("unique_payload_exceeding_sso_buffer_size");
    auto sp1 = std::make_shared<std::vector<int>>(std::initializer_list<int>{ 3, 1, 4, 1, 5 });
    std::shared_ptr<std::vector<int>> sp2 = sp1;
    if (!up || !up->ends_with("size") || sp1.use_count() != 2 || sp2->size() != 5) {
        std::fprintf(stderr, "unique_ptr/shared_ptr failed\n");
        return 1;
    }
    sp2.reset();
    if (sp1.use_count() != 1) {
        std::fprintf(stderr, "shared_ptr refcount decrement failed\n");
        return 1;
    }

    // <optional> with C++23 monadic transform / and_then / or_else
    std::optional<int> opt = 21;
    auto doubled = opt
        .transform([](int x) { return x * 2; })
        .and_then([](int x) -> std::optional<std::string> { return std::string("val=") + std::to_string(x); });
    std::optional<int> empty_opt;
    int fallback = empty_opt.or_else([] { return std::optional<int>(99); }).value_or(0);
    if (!doubled.has_value() || *doubled != "val=42" || fallback != 99) {
        std::fprintf(stderr, "optional monadic ops failed\n");
        return 1;
    }

    // <variant> + std::visit
    using Token = std::variant<std::monostate, int, std::string>;
    std::vector<Token> tokens;
    tokens.emplace_back(std::monostate{});
    tokens.emplace_back(7);
    tokens.emplace_back(std::string("seven"));

    int visit_score = 0;
    for (const auto &tok : tokens) {
        visit_score += std::visit([](const auto &v) -> int {
            using V = std::remove_cvref_t<decltype(v)>;
            if constexpr (std::is_same_v<V, std::monostate>) return 1;
            else if constexpr (std::is_same_v<V, int>) return v * 10;
            else return static_cast<int>(v.size() * 100);
        }, tok);
    }
    if (visit_score != 571 || !std::holds_alternative<std::string>(tokens[2])) {
        std::fprintf(stderr, "variant/visit failed: score=%d\n", visit_score);
        return 1;
    }

    // <functional>: std::function (both SBO and large heap capture)
    std::function<int(int)> fn_small = [](int x) { return x + 5; };
    std::array<int, 16> big_capture{};
    big_capture.fill(3);
    std::function<int(int)> fn_large = [big_capture](int x) { return x + big_capture[0] + big_capture[15]; };
    if (fn_small(10) != 15 || fn_large(10) != 16) {
        std::fprintf(stderr, "std::function failed\n");
        return 1;
    }
    return 0;
}

int check_mixed_rust_ffi_and_mmap() {
    // 64 anonymous arena mmaps alongside C++ and Rust heap traffic.
    std::vector<void *> mappings;
    mappings.reserve(64);
    for (int i = 0; i < 64; ++i) {
        void *p = mmap(nullptr, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (p == MAP_FAILED) {
            std::fprintf(stderr, "arena mmap #%d failed\n", i);
            return 1;
        }
        *static_cast<int *>(p) = i * 13;
        mappings.push_back(p);
    }

    (void)unlink("/ram/mix_dir/input.kv");
    (void)unlink("/ram/mix_dir/rust_out.txt");
    (void)rmdir("/ram/mix_dir");
    if (mkdir("/ram/mix_dir", 0755) != 0) {
        std::fprintf(stderr, "mkdir /ram/mix_dir failed\n");
        return 1;
    }

    const char *kv_payload = "# mixed C++23 -> Rust FFI input\ncores = 6\nslabs = 4\nport = 80\n";
    int wfd = open("/ram/mix_dir/input.kv", O_CREAT | O_WRONLY | O_TRUNC, 0644);
    if (wfd < 0 || write(wfd, kv_payload, std::strlen(kv_payload)) != static_cast<ssize_t>(std::strlen(kv_payload))) {
        std::fprintf(stderr, "write input.kv failed\n");
        if (wfd >= 0) close(wfd);
        return 1;
    }
    close(wfd);

    CallbackCollector collector;
    char *summary_cstr = nullptr;
    int rc = rust_guest_process_kv(
        "/ram/mix_dir/input.kv",
        "/ram/mix_dir/rust_out.txt",
        &on_rust_kv,
        &collector,
        &summary_cstr);
    if (rc != 0 || !summary_cstr) {
        std::fprintf(stderr, "rust_guest_process_kv failed: rc=%d\n", rc);
        return 1;
    }
    // cores(5*10+6=56) + port(4*10+80=120) + slabs(5*10+4=54) = 230
    std::string summary(summary_cstr);
    std::free(summary_cstr); // Allocated by Rust guest, freed by C++ over shared libmind_posix heap!
    if (summary != "OK:3:230" || collector.items.size() != 3 ||
        collector.items[0].first != "cores" || collector.items[1].first != "port" || collector.items[2].first != "slabs") {
        std::fprintf(stderr, "FFI summary/callback mismatch: '%s' items=%zu\n", summary.c_str(), collector.items.size());
        return 1;
    }

    // Read Rust's output file via hardware PROT_READ mmap in C++23!
    int rfd = open("/ram/mix_dir/rust_out.txt", O_RDONLY);
    struct stat st{};
    if (rfd < 0 || fstat(rfd, &st) != 0 || st.st_size <= 0) {
        std::fprintf(stderr, "open/fstat rust_out.txt failed\n");
        if (rfd >= 0) close(rfd);
        return 1;
    }
    void *ro = mmap(nullptr, static_cast<std::size_t>(st.st_size), PROT_READ, MAP_PRIVATE, rfd, 0);
    close(rfd);
    if (ro == MAP_FAILED) {
        std::fprintf(stderr, "PROT_READ mmap of rust_out.txt failed\n");
        return 1;
    }
    std::string_view mapped_view(static_cast<const char *>(ro), static_cast<std::size_t>(st.st_size));
    bool ok_view = mapped_view.starts_with("ENTRIES=3 SCORE=230 ELAPSED_NS=");
    munmap(ro, static_cast<std::size_t>(st.st_size));
    if (!ok_view) {
        std::fprintf(stderr, "mapped rust_out.txt mismatch\n");
        return 1;
    }

    for (std::size_t i = 0; i < mappings.size(); ++i) {
        if (*static_cast<int *>(mappings[i]) != static_cast<int>(i * 13) || munmap(mappings[i], 4096) != 0) {
            std::fprintf(stderr, "arena verify/munmap failed at %zu\n", i);
            return 1;
        }
    }
    unlink("/ram/mix_dir/input.kv");
    unlink("/ram/mix_dir/rust_out.txt");
    rmdir("/ram/mix_dir");
    return 0;
}

} // namespace

int main(int argc, char **argv, char **) {
    if (check_cxx23_stl_containers() != 0) return 1;
    if (check_mixed_rust_ffi_and_mmap() != 0) return 1;

    for (int i = 1; i + 2 < argc; ++i) {
        if (std::strcmp(argv[i], "--tcp") == 0) {
            auto port = static_cast<std::uint16_t>(std::strtoul(argv[i + 2], nullptr, 10));
            if (rust_guest_tcp_ping(argv[i + 1], port) != 0) {
                std::fprintf(stderr, "rust_guest_tcp_ping failed\n");
                return 1;
            }
            std::printf("MIXED_FFI_TCP PASS\n");
            i += 2;
        }
    }

    std::printf("MIXED_FFI_SMOKE PASS\n");
    return 0;
}
