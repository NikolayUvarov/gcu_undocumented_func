// C++23 static-library target built by CMake + Ninja (`650-DEV-0009`), discovering `<png.h>` (`PNG::PNG`) and
// `<sqlite3.h>` (`SQLite::SQLite3`) strictly from the MIND sysroot and verifying PNG encoding/decoding + `png_jmpbuf`
// error recovery and persistent transactional SQLite queries on MIND Core.
#include "guest_api.h"

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <iostream>
#include <png.h>
#include <sqlite3.h>
#include <unistd.h>
#include <vector>

namespace {

struct PngMemBuffer {
    std::vector<png_byte> bytes;
    std::size_t read_pos = 0;
};

extern "C" void mem_png_write(png_structp png_ptr, png_bytep data, png_size_t length) {
    auto* buf = static_cast<PngMemBuffer*>(png_get_io_ptr(png_ptr));
    if (!buf) {
        png_error(png_ptr, "null PngMemBuffer in mem_png_write");
    }
    buf->bytes.insert(buf->bytes.end(), data, data + length);
}

extern "C" void mem_png_flush(png_structp) {}

extern "C" void mem_png_read(png_structp png_ptr, png_bytep out, png_size_t length) {
    auto* buf = static_cast<PngMemBuffer*>(png_get_io_ptr(png_ptr));
    if (!buf || buf->read_pos + length > buf->bytes.size()) {
        png_error(png_ptr, "truncated PNG stream in mem_png_read");
    }
    std::memcpy(out, buf->bytes.data() + buf->read_pos, length);
    buf->read_pos += length;
}

int test_png_file_rgba_adam7_and_filters() {
    if (png_access_version_number() != 10643U) {
        std::cerr << "unexpected libpng version: " << png_access_version_number() << std::endl;
        return 1;
    }

    constexpr png_uint_32 W = 17;
    constexpr png_uint_32 H = 13;
    std::vector<png_byte> expected(W * H * 4);
    for (png_uint_32 y = 0; y < H; ++y) {
        for (png_uint_32 x = 0; x < W; ++x) {
            std::size_t off = (static_cast<std::size_t>(y) * W + x) * 4;
            expected[off + 0] = static_cast<png_byte>((x * 19U + y * 7U) & 0xFFU);
            expected[off + 1] = static_cast<png_byte>((x * 5U + y * 29U + 40U) & 0xFFU);
            expected[off + 2] = static_cast<png_byte>((x ^ (y * 17U)) & 0xFFU);
            expected[off + 3] = static_cast<png_byte>(255U - ((x + y) * 6U));
        }
    }

    const char* path = "/ram/cmk_rgba_adam7.png";
    ::unlink(path);

    FILE* wf = std::fopen(path, "wb");
    if (!wf) {
        std::cerr << "fopen write failed for " << path << std::endl;
        return 1;
    }
    png_structp wpng = png_create_write_struct(PNG_LIBPNG_VER_STRING, nullptr, nullptr, nullptr);
    png_infop winfo = png_create_info_struct(wpng);
    if (!wpng || !winfo) {
        std::fclose(wf);
        png_destroy_write_struct(&wpng, &winfo);
        return 1;
    }
    if (setjmp(png_jmpbuf(wpng)) != 0) {
        std::cerr << "unexpected longjmp during PNG Adam7 write" << std::endl;
        png_destroy_write_struct(&wpng, &winfo);
        std::fclose(wf);
        return 1;
    }

    png_init_io(wpng, wf);
    png_set_filter(wpng, PNG_FILTER_TYPE_BASE, PNG_ALL_FILTERS);
    png_set_compression_level(wpng, 6);
    png_set_IHDR(
        wpng,
        winfo,
        W,
        H,
        8,
        PNG_COLOR_TYPE_RGBA,
        PNG_INTERLACE_ADAM7,
        PNG_COMPRESSION_TYPE_DEFAULT,
        PNG_FILTER_TYPE_DEFAULT);
    png_write_info(wpng, winfo);

    std::vector<png_bytep> wrows(H);
    for (png_uint_32 y = 0; y < H; ++y) {
        wrows[y] = expected.data() + static_cast<std::size_t>(y) * W * 4;
    }
    png_write_image(wpng, wrows.data());
    png_write_end(wpng, winfo);
    png_destroy_write_struct(&wpng, &winfo);
    std::fclose(wf);

    // Read back using Adam7 multi-pass `png_set_interlace_handling` + `png_read_row`.
    FILE* rf = std::fopen(path, "rb");
    if (!rf) {
        std::cerr << "fopen read failed for " << path << std::endl;
        return 1;
    }
    png_structp rpng = png_create_read_struct(PNG_LIBPNG_VER_STRING, nullptr, nullptr, nullptr);
    png_infop rinfo = png_create_info_struct(rpng);
    if (!rpng || !rinfo) {
        std::fclose(rf);
        png_destroy_read_struct(&rpng, &rinfo, nullptr);
        return 1;
    }
    if (setjmp(png_jmpbuf(rpng)) != 0) {
        std::cerr << "unexpected longjmp during PNG Adam7 read" << std::endl;
        png_destroy_read_struct(&rpng, &rinfo, nullptr);
        std::fclose(rf);
        return 1;
    }

    png_init_io(rpng, rf);
    png_read_info(rpng, rinfo);

    if (png_get_image_width(rpng, rinfo) != W || png_get_image_height(rpng, rinfo) != H ||
        png_get_color_type(rpng, rinfo) != PNG_COLOR_TYPE_RGBA || png_get_bit_depth(rpng, rinfo) != 8 ||
        png_get_channels(rpng, rinfo) != 4 || png_get_rowbytes(rpng, rinfo) != W * 4) {
        std::cerr << "PNG IHDR accessor mismatch" << std::endl;
        png_destroy_read_struct(&rpng, &rinfo, nullptr);
        std::fclose(rf);
        return 1;
    }

    int passes = png_set_interlace_handling(rpng);
    if (passes != 7) {
        std::cerr << "expected 7 Adam7 passes, got " << passes << std::endl;
        png_destroy_read_struct(&rpng, &rinfo, nullptr);
        std::fclose(rf);
        return 1;
    }
    png_read_update_info(rpng, rinfo);

    std::vector<png_byte> actual(W * H * 4, 0);
    for (int p = 0; p < passes; ++p) {
        for (png_uint_32 y = 0; y < H; ++y) {
            png_read_row(rpng, actual.data() + static_cast<std::size_t>(y) * W * 4, nullptr);
        }
    }
    png_read_end(rpng, rinfo);
    png_destroy_read_struct(&rpng, &rinfo, nullptr);
    std::fclose(rf);
    ::unlink(path);

    if (actual != expected) {
        std::cerr << "PNG Adam7 decoded pixels did not match original RGBA image" << std::endl;
        return 1;
    }
    return 0;
}

int test_png_corrupt_jmpbuf_recovery(const std::vector<png_byte>& valid_png) {
    PngMemBuffer corrupt;
    corrupt.bytes = valid_png;
    // Flip a byte inside the chunk stream (corrupting CRC-32 / zlib stream).
    if (corrupt.bytes.size() < 24) {
        return 1;
    }
    corrupt.bytes[corrupt.bytes.size() - 17] ^= 0x5AU;

    png_structp rpng = png_create_read_struct(PNG_LIBPNG_VER_STRING, nullptr, nullptr, nullptr);
    png_infop rinfo = png_create_info_struct(rpng);
    if (!rpng || !rinfo) {
        png_destroy_read_struct(&rpng, &rinfo, nullptr);
        return 1;
    }

    volatile int jumped = 0;
    if (setjmp(png_jmpbuf(rpng)) != 0) {
        jumped = 1;
    } else {
        png_set_read_fn(rpng, &corrupt, mem_png_read);
        png_read_png(rpng, rinfo, PNG_TRANSFORM_EXPAND, nullptr);
    }

    png_destroy_read_struct(&rpng, &rinfo, nullptr);
    if (jumped != 1) {
        std::cerr << "corrupt PNG failed to trigger png_jmpbuf error recovery" << std::endl;
        return 1;
    }
    return 0;
}

int test_png_palette_trns_and_error_jump() {
    // 4-bit indexed palette image (6x4) with 4 palette colors + 3 tRNS alpha values, expanded to 8-bit RGBA.
    constexpr png_uint_32 W = 6;
    constexpr png_uint_32 H = 4;
    const png_color pal[4] = {
        { 0x10, 0x20, 0x30 },
        { 0xE0, 0x40, 0x15 },
        { 0x25, 0xB0, 0x60 },
        { 0xFA, 0xFB, 0xFC },
    };
    const png_byte trns[3] = { 0x00, 0x80, 0xC0 }; // index 3 defaults to opaque 0xFF.

    // Pack two 4-bit indices per byte (3 bytes per 6-pixel row).
    png_byte packed[H][3];
    for (png_uint_32 y = 0; y < H; ++y) {
        for (png_uint_32 bx = 0; bx < 3; ++bx) {
            png_byte hi = static_cast<png_byte>((y + bx * 2U) & 3U);
            png_byte lo = static_cast<png_byte>((y + bx * 2U + 1U) & 3U);
            packed[y][bx] = static_cast<png_byte>((hi << 4) | lo);
        }
    }

    PngMemBuffer mem;
    png_structp wpng = png_create_write_struct(PNG_LIBPNG_VER_STRING, nullptr, nullptr, nullptr);
    png_infop winfo = png_create_info_struct(wpng);
    if (!wpng || !winfo) {
        png_destroy_write_struct(&wpng, &winfo);
        return 1;
    }
    if (setjmp(png_jmpbuf(wpng)) != 0) {
        png_destroy_write_struct(&wpng, &winfo);
        return 1;
    }
    png_set_write_fn(wpng, &mem, mem_png_write, mem_png_flush);
    png_set_IHDR(
        wpng,
        winfo,
        W,
        H,
        4,
        PNG_COLOR_TYPE_PALETTE,
        PNG_INTERLACE_NONE,
        PNG_COMPRESSION_TYPE_DEFAULT,
        PNG_FILTER_TYPE_DEFAULT);
    png_set_PLTE(wpng, winfo, pal, 4);
    png_set_tRNS(wpng, winfo, trns, 3, nullptr);
    png_write_info(wpng, winfo);
    for (png_uint_32 y = 0; y < H; ++y) {
        png_write_row(wpng, packed[y]);
    }
    png_write_end(wpng, winfo);
    png_destroy_write_struct(&wpng, &winfo);

    if (mem.bytes.size() < 8 || png_sig_cmp(mem.bytes.data(), 0, 8) != 0) {
        std::cerr << "png_sig_cmp failed on memory-encoded PNG" << std::endl;
        return 1;
    }

    png_structp rpng = png_create_read_struct(PNG_LIBPNG_VER_STRING, nullptr, nullptr, nullptr);
    png_infop rinfo = png_create_info_struct(rpng);
    if (!rpng || !rinfo) {
        png_destroy_read_struct(&rpng, &rinfo, nullptr);
        return 1;
    }
    if (setjmp(png_jmpbuf(rpng)) != 0) {
        std::cerr << "unexpected longjmp reading palette PNG" << std::endl;
        png_destroy_read_struct(&rpng, &rinfo, nullptr);
        return 1;
    }
    png_set_read_fn(rpng, &mem, mem_png_read);
    png_read_info(rpng, rinfo);
    if (png_get_valid(rpng, rinfo, PNG_INFO_PLTE | PNG_INFO_tRNS) != (PNG_INFO_PLTE | PNG_INFO_tRNS)) {
        std::cerr << "expected PLTE and tRNS validity flags" << std::endl;
        png_destroy_read_struct(&rpng, &rinfo, nullptr);
        return 1;
    }

    png_set_palette_to_rgb(rpng);
    png_set_tRNS_to_alpha(rpng);
    png_read_update_info(rpng, rinfo);

    if (png_get_color_type(rpng, rinfo) != PNG_COLOR_TYPE_RGBA || png_get_channels(rpng, rinfo) != 4 ||
        png_get_rowbytes(rpng, rinfo) != W * 4) {
        std::cerr << "palette+tRNS -> RGBA update_info mismatch" << std::endl;
        png_destroy_read_struct(&rpng, &rinfo, nullptr);
        return 1;
    }

    std::vector<png_byte> rgba(W * H * 4);
    std::vector<png_bytep> rrows(H);
    for (png_uint_32 y = 0; y < H; ++y) {
        rrows[y] = rgba.data() + static_cast<std::size_t>(y) * W * 4;
    }
    png_read_image(rpng, rrows.data());
    png_read_end(rpng, rinfo);
    png_destroy_read_struct(&rpng, &rinfo, nullptr);

    for (png_uint_32 y = 0; y < H; ++y) {
        for (png_uint_32 x = 0; x < W; ++x) {
            png_byte idx = static_cast<png_byte>((y + x) & 3U);
            png_byte exp_a = (idx < 3) ? trns[idx] : 0xFFU;
            const png_byte* px = rgba.data() + (static_cast<std::size_t>(y) * W + x) * 4;
            if (px[0] != pal[idx].red || px[1] != pal[idx].green || px[2] != pal[idx].blue || px[3] != exp_a) {
                std::cerr << "palette+tRNS pixel mismatch at (" << x << "," << y << ")" << std::endl;
                return 1;
            }
        }
    }

    return test_png_corrupt_jmpbuf_recovery(mem.bytes);
}

int exec_sql(sqlite3* db, const char* sql) {
    char* errmsg = nullptr;
    int rc = sqlite3_exec(db, sql, nullptr, nullptr, &errmsg);
    if (rc != SQLITE_OK) {
        std::cerr << "sqlite3_exec failed (rc=" << rc << "): " << (errmsg ? errmsg : sqlite3_errmsg(db)) << std::endl;
        sqlite3_free(errmsg);
        return 1;
    }
    return 0;
}

int test_sqlite_persistent_transactions_and_joins() {
    if (sqlite3_libversion_number() != 3046001 || std::strcmp(sqlite3_libversion(), "3.46.1") != 0) {
        std::cerr << "sqlite3 version mismatch" << std::endl;
        return 1;
    }

    const char* db_path = "/ram/cmk_test.db";
    const char* jrn_path = "/ram/cmk_test.db-journal";
    ::unlink(db_path);
    ::unlink(jrn_path);

    sqlite3* db = nullptr;
    if (sqlite3_open_v2(db_path, &db, SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE, nullptr) != SQLITE_OK || !db) {
        std::cerr << "sqlite3_open_v2 create failed" << std::endl;
        sqlite3_close(db);
        return 1;
    }
    sqlite3_busy_timeout(db, 250);

    const char* schema_sql =
        "PRAGMA user_version = 42;"
        "PRAGMA journal_mode = DELETE;"
        "CREATE TABLE IF NOT EXISTS departments ("
        "  id INTEGER PRIMARY KEY AUTOINCREMENT,"
        "  code TEXT UNIQUE NOT NULL"
        ");"
        "CREATE TABLE staff ("
        "  id INTEGER PRIMARY KEY AUTOINCREMENT,"
        "  dept_id INTEGER NOT NULL,"
        "  name TEXT NOT NULL,"
        "  salary REAL DEFAULT 100.0,"
        "  badge BLOB"
        ");"
        "CREATE UNIQUE INDEX idx_staff_name ON staff(name);"
        "INSERT INTO departments (code) VALUES ('ENG'), ('OPS'), ('LEGAL');";

    if (exec_sql(db, schema_sql) != 0) {
        sqlite3_close(db);
        return 1;
    }

    // Explicit transaction with named + positional parameter bindings (`:dept`, `:name`, `:sal`, `?4`).
    if (sqlite3_get_autocommit(db) != 1 || exec_sql(db, "BEGIN TRANSACTION;") != 0 || sqlite3_get_autocommit(db) != 0) {
        std::cerr << "sqlite3 autocommit/BEGIN state mismatch" << std::endl;
        sqlite3_close(db);
        return 1;
    }

    sqlite3_stmt* ins = nullptr;
    const char* ins_sql = "INSERT INTO staff (dept_id, name, salary, badge) VALUES (:dept, :name, :sal, ?4)";
    if (sqlite3_prepare_v2(db, ins_sql, -1, &ins, nullptr) != SQLITE_OK || !ins) {
        std::cerr << "sqlite3_prepare_v2 insert failed: " << sqlite3_errmsg(db) << std::endl;
        sqlite3_close(db);
        return 1;
    }
    int idx_dept = sqlite3_bind_parameter_index(ins, ":dept");
    int idx_name = sqlite3_bind_parameter_index(ins, ":name");
    int idx_sal = sqlite3_bind_parameter_index(ins, ":sal");
    if (sqlite3_bind_parameter_count(ins) != 4 || idx_dept != 1 || idx_name != 2 || idx_sal != 3) {
        std::cerr << "sqlite3 parameter index reflection mismatch" << std::endl;
        sqlite3_finalize(ins);
        sqlite3_close(db);
        return 1;
    }

    struct StaffSeed {
        int dept;
        const char* name;
        double sal;
        uint8_t badge[4];
    };
    const StaffSeed seeds[3] = {
        { 1, "Ada", 250.5, { 0xCA, 0xFE, 0x00, 0x01 } },
        { 1, "Grace", 299.5, { 0xCA, 0xFE, 0x00, 0x02 } },
        { 2, "Ken", 210.0, { 0xBE, 0xEF, 0x00, 0x03 } },
    };

    for (const auto& s : seeds) {
        sqlite3_reset(ins);
        sqlite3_clear_bindings(ins);
        sqlite3_bind_int(ins, idx_dept, s.dept);
        sqlite3_bind_text(ins, idx_name, s.name, -1, SQLITE_TRANSIENT);
        sqlite3_bind_double(ins, idx_sal, s.sal);
        sqlite3_bind_blob(ins, 4, s.badge, 4, SQLITE_TRANSIENT);
        if (sqlite3_step(ins) != SQLITE_DONE) {
            std::cerr << "sqlite3_step insert failed: " << sqlite3_errmsg(db) << std::endl;
            sqlite3_finalize(ins);
            sqlite3_close(db);
            return 1;
        }
    }
    sqlite3_finalize(ins);

    if (sqlite3_last_insert_rowid(db) != 3) {
        std::cerr << "expected last_insert_rowid == 3, got " << sqlite3_last_insert_rowid(db) << std::endl;
        sqlite3_close(db);
        return 1;
    }

    // Conflict modes: `INSERT OR IGNORE` skips duplicate unique name, `INSERT OR REPLACE` replaces it.
    if (exec_sql(db, "INSERT OR IGNORE INTO staff (dept_id, name, salary) VALUES (2, 'Ada', 999.0);") != 0 ||
        sqlite3_changes(db) != 0) {
        std::cerr << "INSERT OR IGNORE expected 0 changes" << std::endl;
        sqlite3_close(db);
        return 1;
    }
    if (exec_sql(db, "COMMIT;") != 0 || sqlite3_get_autocommit(db) != 1) {
        std::cerr << "COMMIT failed" << std::endl;
        sqlite3_close(db);
        return 1;
    }

    // Mutate inside a second transaction and `ROLLBACK`, proving atomic state restoration.
    const char* bad_tx =
        "BEGIN;"
        "UPDATE staff SET salary = 999999.0 WHERE dept_id = 1;"
        "DELETE FROM departments WHERE code = 'LEGAL';"
        "INSERT OR REPLACE INTO staff (dept_id, name, salary) VALUES (2, 'Ada', 1.0);"
        "ROLLBACK;";
    if (exec_sql(db, bad_tx) != 0) {
        sqlite3_close(db);
        return 1;
    }

    if (sqlite3_close(db) != SQLITE_OK) {
        std::cerr << "sqlite3_close after COMMIT/ROLLBACK failed" << std::endl;
        return 1;
    }
    db = nullptr;

    // Reopen the database on disk with `SQLITE_OPEN_READONLY` to prove durable persistence and readonly protection.
    if (sqlite3_open_v2(db_path, &db, SQLITE_OPEN_READONLY, nullptr) != SQLITE_OK || !db) {
        std::cerr << "sqlite3_open_v2 READONLY reopen failed" << std::endl;
        sqlite3_close(db);
        return 1;
    }

    if (sqlite3_exec(db, "DELETE FROM staff;", nullptr, nullptr, nullptr) != SQLITE_READONLY) {
        std::cerr << "expected SQLITE_READONLY on write to readonly DB" << std::endl;
        sqlite3_close(db);
        return 1;
    }

    sqlite3_stmt* uv = nullptr;
    if (sqlite3_prepare_v2(db, "PRAGMA user_version;", -1, &uv, nullptr) != SQLITE_OK ||
        sqlite3_step(uv) != SQLITE_ROW || sqlite3_column_int(uv, 0) != 42) {
        std::cerr << "persisted PRAGMA user_version != 42" << std::endl;
        sqlite3_finalize(uv);
        sqlite3_close(db);
        return 1;
    }
    sqlite3_finalize(uv);

    // LEFT JOIN + GROUP BY + ORDER BY alias + COUNT/SUM/AVG aggregates across 3 departments (LEGAL has 0 staff).
    const char* agg_sql =
        "SELECT d.code, COUNT(s.id) AS headcount, COALESCE(SUM(s.salary), 0.0) AS payroll, AVG(s.salary) "
        "FROM departments d "
        "LEFT JOIN staff s ON d.id = s.dept_id "
        "WHERE d.code IN ('ENG', 'OPS', 'LEGAL') AND d.code LIKE '%' "
        "GROUP BY d.code "
        "ORDER BY headcount DESC, d.code ASC "
        "LIMIT 5 OFFSET 0;";
    sqlite3_stmt* q = nullptr;
    if (sqlite3_prepare_v2(db, agg_sql, -1, &q, nullptr) != SQLITE_OK || !q) {
        std::cerr << "aggregate LEFT JOIN prepare failed: " << sqlite3_errmsg(db) << std::endl;
        sqlite3_close(db);
        return 1;
    }

    struct ExpectedAgg {
        const char* code;
        int headcount;
        double payroll;
        bool avg_is_null;
        double avg_val;
    };
    const ExpectedAgg exp_rows[3] = {
        { "ENG", 2, 550.0, false, 275.0 },
        { "OPS", 1, 210.0, false, 210.0 },
        { "LEGAL", 0, 0.0, true, 0.0 },
    };

    for (int r = 0; r < 3; ++r) {
        if (sqlite3_step(q) != SQLITE_ROW) {
            std::cerr << "expected row " << r << " from aggregate LEFT JOIN" << std::endl;
            sqlite3_finalize(q);
            sqlite3_close(db);
            return 1;
        }
        const char* code = reinterpret_cast<const char*>(sqlite3_column_text(q, 0));
        int hc = sqlite3_column_int(q, 1);
        double pay = sqlite3_column_double(q, 2);
        int avg_type = sqlite3_column_type(q, 3);
        double avg_v = sqlite3_column_double(q, 3);
        if (!code || std::strcmp(code, exp_rows[r].code) != 0 || hc != exp_rows[r].headcount ||
            std::fabs(pay - exp_rows[r].payroll) > 1e-6 ||
            (exp_rows[r].avg_is_null && avg_type != SQLITE_NULL) ||
            (!exp_rows[r].avg_is_null && std::fabs(avg_v - exp_rows[r].avg_val) > 1e-6)) {
            std::cerr << "aggregate LEFT JOIN mismatch at row " << r << std::endl;
            sqlite3_finalize(q);
            sqlite3_close(db);
            return 1;
        }
    }
    if (sqlite3_step(q) != SQLITE_DONE) {
        std::cerr << "expected SQLITE_DONE after 3 aggregate rows" << std::endl;
        sqlite3_finalize(q);
        sqlite3_close(db);
        return 1;
    }
    sqlite3_finalize(q);

    // Verify persisted binary BLOB via INNER JOIN.
    sqlite3_stmt* bq = nullptr;
    if (sqlite3_prepare_v2(
            db,
            "SELECT s.badge FROM staff s INNER JOIN departments d ON d.id = s.dept_id "
            "WHERE d.code = 'ENG' AND s.name = 'Ada' AND s.badge IS NOT NULL;",
            -1,
            &bq,
            nullptr) != SQLITE_OK ||
        sqlite3_step(bq) != SQLITE_ROW) {
        std::cerr << "INNER JOIN blob query failed" << std::endl;
        sqlite3_finalize(bq);
        sqlite3_close(db);
        return 1;
    }
    const uint8_t exp_badge[4] = { 0xCA, 0xFE, 0x00, 0x01 };
    const void* blob_ptr = sqlite3_column_blob(bq, 0);
    int blob_len = sqlite3_column_bytes(bq, 0);
    if (!blob_ptr || blob_len != 4 || std::memcmp(blob_ptr, exp_badge, 4) != 0) {
        std::cerr << "persisted BLOB payload mismatch" << std::endl;
        sqlite3_finalize(bq);
        sqlite3_close(db);
        return 1;
    }
    sqlite3_finalize(bq);

    if (sqlite3_close(db) != SQLITE_OK) {
        std::cerr << "readonly sqlite3_close failed" << std::endl;
        return 1;
    }
    ::unlink(db_path);
    ::unlink(jrn_path);
    return 0;
}

} // namespace

extern "C" int run_png_and_sqlite_sysroot_checks(void) {
    if (test_png_file_rgba_adam7_and_filters() != 0) {
        return 1;
    }
    if (test_png_palette_trns_and_error_jump() != 0) {
        return 1;
    }
    if (test_sqlite_persistent_transactions_and_joins() != 0) {
        return 1;
    }
    std::cout << "CMAKE_PNG_SQLITE PASS" << std::endl;
    return 0;
}
