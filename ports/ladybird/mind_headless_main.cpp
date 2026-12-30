// SPDX-License-Identifier: BSD-2-Clause

#include "mind_webview_embed.h"

#include <mind/request.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

MIND_REQUEST(MIND_REQUEST_CONSOLE | MIND_REQUEST_FILES, 384);
MIND_ABOUT("Ladybird HeadlessWebView HTML/CSS/JS renderer (Milestone 5.2)");

namespace {

void print_usage(char const* argv0)
{
    fprintf(
        stderr,
        "Usage: %s [--viewport WxH] [-o|--screenshot OUT.png] [--dump-png-base64] [--eval-js CODE] [--click X,Y] <url-or-html-path>\n",
        argv0 ? argv0 : "headless-browser.elf");
}

int dump_file_base64(char const* path)
{
    static constexpr char kBase64Table[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    FILE* fp = fopen(path, "rb");
    if (!fp)
        return -1;
    if (fseek(fp, 0, SEEK_END) != 0) {
        fclose(fp);
        return -2;
    }
    long const fsize = ftell(fp);
    if (fsize <= 0 || fseek(fp, 0, SEEK_SET) != 0) {
        fclose(fp);
        return -3;
    }
    size_t const len = static_cast<size_t>(fsize);
    uint8_t* data = static_cast<uint8_t*>(malloc(len));
    if (!data) {
        fclose(fp);
        return -4;
    }
    size_t const got = fread(data, 1, len, fp);
    fclose(fp);
    if (got != len) {
        free(data);
        return -5;
    }

    printf("PNG_BASE64_BEGIN %s %zu\n", path, len);
    char line[80];
    size_t line_len = 0;
    for (size_t i = 0; i < len; i += 3) {
        uint32_t const b0 = data[i];
        uint32_t const b1 = (i + 1 < len) ? data[i + 1] : 0;
        uint32_t const b2 = (i + 2 < len) ? data[i + 2] : 0;
        uint32_t const triple = (b0 << 16) | (b1 << 8) | b2;
        line[line_len++] = kBase64Table[(triple >> 18) & 0x3f];
        line[line_len++] = kBase64Table[(triple >> 12) & 0x3f];
        line[line_len++] = (i + 1 < len) ? kBase64Table[(triple >> 6) & 0x3f] : '=';
        line[line_len++] = (i + 2 < len) ? kBase64Table[triple & 0x3f] : '=';
        if (line_len == 76) {
            line[line_len] = '\0';
            puts(line);
            line_len = 0;
        }
    }
    if (line_len > 0) {
        line[line_len] = '\0';
        puts(line);
    }
    printf("PNG_BASE64_END %s\n", path);
    fflush(stdout);
    free(data);
    return 0;
}

bool parse_pair(char const* s, char sep, int32_t* out_a, int32_t* out_b)
{
    if (!s)
        return false;
    char* end1 = nullptr;
    long const a = strtol(s, &end1, 10);
    if (!end1 || *end1 != sep)
        return false;
    char* end2 = nullptr;
    long const b = strtol(end1 + 1, &end2, 10);
    if (!end2 || *end2 != '\0')
        return false;
    *out_a = static_cast<int32_t>(a);
    *out_b = static_cast<int32_t>(b);
    return true;
}

}

int main(int argc, char** argv)
{
    int32_t width = 800;
    int32_t height = 600;
    char const* screenshot_path = nullptr;
    char const* target = nullptr;
    bool dump_png_base64 = false;

    struct Action {
        enum Kind { EvalJs, EvalJsFile, Click, Screenshot } kind;
        char const* str_arg;
        int32_t x;
        int32_t y;
    };
    Action actions[32] {};
    size_t action_count = 0;

    for (int i = 1; i < argc; ++i) {
        char const* arg = argv[i];
        if (strcmp(arg, "--help") == 0 || strcmp(arg, "-h") == 0) {
            print_usage(argv[0]);
            return 0;
        }
        if (strcmp(arg, "--version") == 0) {
            printf("Ladybird HeadlessWebView on MIND Core (264-LBD-0002)\n");
            return 0;
        }
        if (strcmp(arg, "--dump-png-base64") == 0) {
            dump_png_base64 = true;
            continue;
        }
        if (strcmp(arg, "--viewport") == 0 && i + 1 < argc) {
            if (!parse_pair(argv[++i], 'x', &width, &height) || width <= 0 || height <= 0) {
                fprintf(stderr, "headless-browser: invalid --viewport value\n");
                return 2;
            }
            continue;
        }
        if ((strcmp(arg, "-o") == 0 || strcmp(arg, "--screenshot") == 0) && i + 1 < argc) {
            char const* out = argv[++i];
            screenshot_path = out;
            if (action_count < 32)
                actions[action_count++] = Action { Action::Screenshot, out, 0, 0 };
            continue;
        }
        if (strcmp(arg, "--eval-js") == 0 && i + 1 < argc) {
            if (action_count < 32)
                actions[action_count++] = Action { Action::EvalJs, argv[++i], 0, 0 };
            continue;
        }
        if (strcmp(arg, "--eval-js-file") == 0 && i + 1 < argc) {
            if (action_count < 32)
                actions[action_count++] = Action { Action::EvalJsFile, argv[++i], 0, 0 };
            continue;
        }
        if (strcmp(arg, "--click") == 0 && i + 1 < argc) {
            int32_t cx = 0;
            int32_t cy = 0;
            if (!parse_pair(argv[++i], ',', &cx, &cy)) {
                fprintf(stderr, "headless-browser: invalid --click X,Y value\n");
                return 2;
            }
            if (action_count < 32)
                actions[action_count++] = Action { Action::Click, nullptr, cx, cy };
            continue;
        }
        if (arg[0] == '-') {
            fprintf(stderr, "headless-browser: unknown flag '%s'\n", arg);
            print_usage(argv[0]);
            return 2;
        }
        target = arg;
    }

    if (!target) {
        print_usage(argv[0]);
        return 2;
    }

    MindWebEngine* engine = mind_web_engine_create(width, height, 1);
    if (!engine) {
        fprintf(stderr, "headless-browser: failed to initialize MindWebEngine (%dx%d)\n", width, height);
        return 1;
    }

    int const load_rc = mind_web_engine_load_url(engine, target);
    if (load_rc != 0) {
        fprintf(stderr, "headless-browser: failed to load '%s' (rc=%d)\n", target, load_rc);
        mind_web_engine_destroy(engine);
        return 1;
    }

    mind_web_engine_tick(engine, 16);

    char title_buf[256] {};
    char url_buf[512] {};
    mind_web_engine_page_title(engine, title_buf, sizeof(title_buf));
    mind_web_engine_current_url(engine, url_buf, sizeof(url_buf));
    printf("LOADED url=%s title=%s viewport=%dx%d\n", url_buf, title_buf, width, height);

    bool wrote_screenshot_in_actions = false;
    for (size_t i = 0; i < action_count; ++i) {
        Action const& act = actions[i];
        if (act.kind == Action::EvalJs || act.kind == Action::EvalJsFile) {
            char* heap_script = nullptr;
            char const* script_ptr = act.str_arg;
            size_t script_len = script_ptr ? strlen(script_ptr) : 0;
            if (act.kind == Action::EvalJsFile) {
                FILE* js_fp = fopen(act.str_arg, "rb");
                if (!js_fp || fseek(js_fp, 0, SEEK_END) != 0) {
                    if (js_fp)
                        fclose(js_fp);
                    fprintf(stderr, "headless-browser: failed reading JS file '%s'\n", act.str_arg);
                    mind_web_engine_destroy(engine);
                    return 1;
                }
                long const js_sz = ftell(js_fp);
                if (js_sz < 0 || fseek(js_fp, 0, SEEK_SET) != 0) {
                    fclose(js_fp);
                    mind_web_engine_destroy(engine);
                    return 1;
                }
                heap_script = static_cast<char*>(malloc(static_cast<size_t>(js_sz) + 1));
                if (!heap_script) {
                    fclose(js_fp);
                    mind_web_engine_destroy(engine);
                    return 1;
                }
                size_t const rd = fread(heap_script, 1, static_cast<size_t>(js_sz), js_fp);
                fclose(js_fp);
                heap_script[rd] = '\0';
                script_ptr = heap_script;
                script_len = rd;
            }
            char eval_out[1024] {};
            int const rc = mind_web_engine_eval_js(engine, script_ptr, script_len, eval_out, sizeof(eval_out));
            free(heap_script);
            if (rc != 0) {
                fprintf(stderr, "headless-browser: --eval-js failed (rc=%d): %s\n", rc, eval_out);
                mind_web_engine_destroy(engine);
                return 1;
            }
            printf("EVAL_JS=%s\n", eval_out);
            mind_web_engine_tick(engine, 16);
        } else if (act.kind == Action::Click) {
            mind_web_engine_mouse_move(engine, act.x, act.y, 0, 0);
            mind_web_engine_mouse_button(engine, act.x, act.y, MIND_WEB_MOUSE_LEFT, 1, 0);
            mind_web_engine_mouse_button(engine, act.x, act.y, MIND_WEB_MOUSE_LEFT, 0, 0);
            mind_web_engine_tick(engine, 16);
            printf("CLICK=%d,%d\n", act.x, act.y);
        } else if (act.kind == Action::Screenshot) {
            int const png_rc = mind_web_engine_render_png_file(engine, act.str_arg);
            if (png_rc != 0) {
                fprintf(stderr, "headless-browser: failed writing PNG '%s' (rc=%d)\n", act.str_arg, png_rc);
                mind_web_engine_destroy(engine);
                return 1;
            }
            printf("SCREENSHOT=%s\n", act.str_arg);
            if (dump_png_base64 && dump_file_base64(act.str_arg) != 0) {
                fprintf(stderr, "headless-browser: failed reading back PNG '%s'\n", act.str_arg);
                mind_web_engine_destroy(engine);
                return 1;
            }
            wrote_screenshot_in_actions = true;
        }
    }

    if (screenshot_path && !wrote_screenshot_in_actions) {
        int const png_rc = mind_web_engine_render_png_file(engine, screenshot_path);
        if (png_rc != 0) {
            fprintf(stderr, "headless-browser: failed writing PNG '%s' (rc=%d)\n", screenshot_path, png_rc);
            mind_web_engine_destroy(engine);
            return 1;
        }
        printf("SCREENSHOT=%s\n", screenshot_path);
        if (dump_png_base64 && dump_file_base64(screenshot_path) != 0) {
            fprintf(stderr, "headless-browser: failed reading back PNG '%s'\n", screenshot_path);
            mind_web_engine_destroy(engine);
            return 1;
        }
    }

    mind_web_engine_destroy(engine);
    return 0;
}
