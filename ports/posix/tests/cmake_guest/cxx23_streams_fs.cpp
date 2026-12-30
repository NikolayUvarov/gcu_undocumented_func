// C++23 static-library target built by CMake + Ninja (`650-DEV-0006`): `<chrono>`, `<iostream>`, `<sstream>`,
// `<fstream>`, `<filesystem>`, and `<system_error>` under `-fno-exceptions -fno-rtti -fno-threadsafe-statics`.
#include "guest_api.h"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <ctime>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <sstream>
#include <string>
#include <system_error>
#include <vector>

extern "C" int run_cxx23_chrono_streams_filesystem() {
    namespace fs = std::filesystem;
    using namespace std::chrono;
    using namespace std::chrono_literals;

    // 1. <chrono>: duration math, literals, steady_clock & system_clock.
    constexpr auto span = 15ms + 250us;
    static_assert(duration_cast<microseconds>(span).count() == 15250);

    auto t0 = steady_clock::now();
    ::timespec req{ 0, 10 * 1000 * 1000 };
    ::nanosleep(&req, nullptr);
    auto t1 = steady_clock::now();
    if ((t1 - t0) <= 0ns) {
        std::cerr << "steady_clock did not advance" << std::endl;
        return 1;
    }
    auto wall = system_clock::now();
    if (system_clock::to_time_t(wall) < 946684800) {
        std::cerr << "system_clock::to_time_t before year 2000" << std::endl;
        return 1;
    }

    // 2. <sstream> / <istream> / <ostream>: formatting, manipulators, extraction, std::getline.
    std::stringstream ss;
    ss.precision(2);
    ss << std::hex << std::showbase << 42 << ' '
       << std::dec << -105 << ' '
       << std::boolalpha << true << ' '
       << std::fixed << 3.25 << "\nsecond line\n";
    if (ss.str() != "0x2a -105 true 3.25\nsecond line\n") {
        std::cerr << "stringstream formatted mismatch: '" << ss.str() << "'" << std::endl;
        return 1;
    }

    int hex_v = 0;
    int dec_v = 0;
    bool bool_v = false;
    double dbl_v = 0.0;
    ss >> std::hex >> hex_v >> std::dec >> dec_v >> std::boolalpha >> bool_v >> dbl_v;
    std::string tail_empty;
    std::string second_line;
    std::getline(ss, tail_empty);
    std::getline(ss, second_line);
    if (ss.fail() || hex_v != 42 || dec_v != -105 || !bool_v || std::fabs(dbl_v - 3.25) > 1e-9 ||
        second_line != "second line") {
        std::cerr << "stringstream extraction failed" << std::endl;
        return 1;
    }

    // 3. <filesystem> & <fstream>: path manipulation, create_directories, ofstream/ifstream, rename, directory_iterator, remove_all.
    std::error_code ec;
    fs::path root = fs::temp_directory_path(ec) / "cmk_fs_tree";
    (void)fs::remove_all(root, ec);

    fs::path messy = root / "nested" / ".." / "leaf";
    fs::path leaf = messy.lexically_normal();
    if (leaf.string() != "/ram/cmk_fs_tree/leaf" || leaf.parent_path().filename().string() != "cmk_fs_tree") {
        std::cerr << "fs::path::lexically_normal mismatch: " << leaf << std::endl;
        return 1;
    }

    if (!fs::create_directories(leaf, ec) || ec || !fs::is_directory(leaf)) {
        std::cerr << "fs::create_directories failed: " << ec.message() << std::endl;
        return 1;
    }

    fs::path file_a = leaf / "alpha.txt";
    fs::path file_b = leaf / "beta.tmp";
    {
        std::ofstream oa(file_a);
        if (!oa.is_open()) {
            std::cerr << "ofstream open alpha.txt failed" << std::endl;
            return 1;
        }
        oa << "alpha=100\n" << "line2=ok\n";
    }
    {
        std::ofstream ob(file_b);
        ob << "beta";
    }

    if (!fs::exists(file_a) || !fs::is_regular_file(file_a) || fs::file_size(file_a, ec) != 19 || ec) {
        std::cerr << "fs::file_size alpha.txt mismatch" << std::endl;
        return 1;
    }

    fs::path file_b_renamed = file_b;
    file_b_renamed.replace_extension(".log");
    if (file_b_renamed.filename().string() != "beta.log" || file_b_renamed.stem().string() != "beta" ||
        file_b_renamed.extension().string() != ".log") {
        std::cerr << "fs::path stem/extension/replace_extension failed" << std::endl;
        return 1;
    }
    fs::rename(file_b, file_b_renamed, ec);
    if (ec || fs::exists(file_b) || !fs::is_regular_file(file_b_renamed)) {
        std::cerr << "fs::rename failed" << std::endl;
        return 1;
    }

    {
        std::ifstream ia(file_a);
        std::string l1, l2;
        if (!std::getline(ia, l1) || !std::getline(ia, l2) || l1 != "alpha=100" || l2 != "line2=ok") {
            std::cerr << "ifstream getline failed" << std::endl;
            return 1;
        }
    }

    std::vector<std::string> names;
    for (const auto &entry : fs::directory_iterator(leaf, ec)) {
        if (entry.is_regular_file()) {
            names.push_back(entry.path().filename().string());
        }
    }
    std::sort(names.begin(), names.end());
    if (ec || names.size() != 2 || names[0] != "alpha.txt" || names[1] != "beta.log") {
        std::cerr << "fs::directory_iterator mismatch" << std::endl;
        return 1;
    }

    fs::path cwd = fs::current_path(ec);
    if (ec || cwd.empty()) {
        std::cerr << "fs::current_path failed" << std::endl;
        return 1;
    }

    std::uintmax_t removed = fs::remove_all(root, ec);
    if (ec || removed < 4 || fs::exists(root)) {
        std::cerr << "fs::remove_all failed: removed=" << removed << std::endl;
        return 1;
    }

    std::cout << "CMAKE_CXX23_STREAMS_FS PASS" << std::endl;
    return 0;
}
