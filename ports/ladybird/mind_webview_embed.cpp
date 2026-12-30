// SPDX-License-Identifier: BSD-2-Clause

#include "mind_webview_embed.h"

#include <AK/ByteBuffer.h>
#include <AK/ByteString.h>
#include <AK/FlyString.h>
#include <AK/HashMap.h>
#include <AK/NonnullOwnPtr.h>
#include <AK/NonnullRefPtr.h>
#include <AK/Optional.h>
#include <AK/OwnPtr.h>
#include <AK/RefPtr.h>
#include <AK/ScopeGuard.h>
#include <AK/String.h>
#include <AK/StringBuilder.h>
#include <AK/Utf16String.h>
#include <AK/Vector.h>
#include <Compositor/CompositorState.h>
#include <Compositor/ConnectionFromWebContent.h>
#include <LibCompositing/Types.h>
#include <LibCore/AnonymousBuffer.h>
#include <LibCore/Directory.h>
#include <LibCore/ElapsedTimer.h>
#include <LibCore/EventLoop.h>
#include <LibCore/File.h>
#include <LibGC/Function.h>
#include <LibGC/Heap.h>
#include <LibGC/Root.h>
#include <LibGfx/Bitmap.h>
#include <LibGfx/Font/Font.h>
#include <LibGfx/Font/FontDatabase.h>
#include <LibGfx/Font/Typeface.h>
#include <LibGfx/ImageFormats/ImageDecoder.h>
#include <LibGfx/ImageFormats/PNGWriter.h>
#include <LibGfx/Palette.h>
#include <LibGfx/SystemTheme.h>
#include <LibHTTP/HeaderList.h>
#include <LibIPC/Transport.h>
#include <LibIPC/TransportHandle.h>
#include <LibJS/Runtime/Realm.h>
#include <LibJS/Runtime/VM.h>
#include <LibJS/Runtime/Value.h>
#include <LibJS/Script.h>
#include <LibRequests/CacheState.h>
#include <LibRequests/RequestTimingInfo.h>
#include <LibURL/Origin.h>
#include <LibURL/Parser.h>
#include <LibURL/URL.h>
#include <LibWeb/Bindings/AgentType.h>
#include <LibWeb/Bindings/MainThreadVM.h>
#include <LibWeb/CSS/StyleComputer.h>
#include <LibWeb/Compositor/CompositorConnection.h>
#include <LibWeb/Compositor/CompositorHost.h>
#include <LibWeb/DOM/Document.h>
#include <LibWeb/DOM/Element.h>
#include <LibWeb/Fetch/Fetching/FetchEngine.h>
#include <LibWeb/Fetch/Fetching/Fetching.h>
#include <LibWeb/HTML/BrowsingContext.h>
#include <LibWeb/HTML/EventLoop/EventLoop.h>
#include <LibWeb/HTML/HistoryExecutor.h>
#include <LibWeb/HTML/LocalNavigable.h>
#include <LibWeb/HTML/LocalTraversableNavigable.h>
#include <LibWeb/HTML/NavigateParams.h>
#include <LibWeb/HTML/Scripting/Agent.h>
#include <LibWeb/HTML/Scripting/Environments.h>
#include <LibWeb/HTML/Scripting/TemporaryExecutionContext.h>
#include <LibWeb/HTML/Window.h>
#include <LibWeb/Loader/LoadRequest.h>
#include <LibWeb/Loader/ResourceLoader.h>
#include <LibWeb/Page/Page.h>
#include <LibWeb/Platform/EventLoopPlugin.h>
#include <LibWeb/Platform/FontPlugin.h>
#include <LibWeb/Platform/ImageCodecPlugin.h>
#include <LibWebCommon/HTML/NavigationPopulationRequest.h>
#include <LibWebCommon/Loader/FileResponseHeaders.h>
#include <LibWebCommon/UIEvents/KeyCode.h>
#include <LibMedia/FFmpeg/FFmpegAudioConverter.h>
#include <LibMedia/FFmpeg/FFmpegAudioDecoder.h>
#include <LibMedia/FFmpeg/FFmpegAudioEncoder.h>
#include <MindEmbeddedResources.h>

#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <type_traits>

namespace {

struct SyntheticHtmlEntry {
    ByteBuffer bytes;
    ByteString content_type;
};

class MindMemoryFontProvider final : public Gfx::SystemFontProvider {
public:
    AK_ALLOC_WITH_KMALLOC;

    MindMemoryFontProvider()
    {
        (void)add_font_bytes(ReadonlyBytes {
            MindLadybirdResources::SERENITY_SANS_REGULAR_TTF,
            sizeof(MindLadybirdResources::SERENITY_SANS_REGULAR_TTF) });
    }

    bool add_font_bytes(ReadonlyBytes bytes)
    {
        auto tf_or_err = Gfx::Typeface::try_load_from_temporary_memory(bytes);
        if (tf_or_err.is_error())
            return false;
        m_typefaces.append(tf_or_err.release_value());
        return true;
    }

    virtual RefPtr<Gfx::Font> get_font(
        FlyString const& family,
        float point_size,
        unsigned weight,
        unsigned,
        unsigned slope,
        Optional<Gfx::FontVariationSettings> const& font_variation_settings,
        Optional<Gfx::ShapeFeatures> const& shape_features) override
    {
        if (m_typefaces.is_empty())
            return nullptr;
        Gfx::FontVariationSettings const vars = font_variation_settings.value_or(Gfx::FontVariationSettings {});
        Gfx::ShapeFeatures const features = shape_features.value_or(Gfx::ShapeFeatures {});
        Gfx::FontSynthesisRequest synth_req {
            .weight = static_cast<int>(weight),
            .slope = static_cast<int>(slope),
        };
        for (auto const& tf : m_typefaces) {
            if (tf->family().equals_ignoring_ascii_case(family)) {
                auto synth = tf->synthesis_for(synth_req, vars);
                return tf->font(point_size, vars, features, synth);
            }
        }
        auto const& fallback = m_typefaces.first();
        auto synth = fallback->synthesis_for(synth_req, vars);
        return fallback->font(point_size, vars, features, synth);
    }

    virtual void for_each_typeface_with_family_name(FlyString const& family_name, Function<void(Gfx::Typeface const&)> callback) override
    {
        bool matched = false;
        for (auto const& tf : m_typefaces) {
            if (tf->family().equals_ignoring_ascii_case(family_name)) {
                callback(*tf);
                matched = true;
            }
        }
        if (!matched && !m_typefaces.is_empty() && family_name.equals_ignoring_ascii_case("SerenitySans"sv))
            callback(*m_typefaces.first());
    }

    virtual RefPtr<Gfx::Font> get_font_for_code_point(u32 code_point, float point_size, u16 weight, u16, u8 slope, bool) override
    {
        Gfx::FontVariationSettings const vars {};
        Gfx::ShapeFeatures const features {};
        Gfx::FontSynthesisRequest synth_req {
            .weight = static_cast<int>(weight),
            .slope = static_cast<int>(slope),
        };
        for (auto const& tf : m_typefaces) {
            if (tf->glyph_id_for_code_point(code_point) != 0)
                return tf->font(point_size, vars, features, tf->synthesis_for(synth_req, vars));
        }
        if (!m_typefaces.is_empty())
            return m_typefaces.first()->font(point_size, vars, features, m_typefaces.first()->synthesis_for(synth_req, vars));
        return nullptr;
    }

    virtual Optional<FlyString> resolve_generic_family(StringView, u16, u8) override
    {
        if (!m_typefaces.is_empty())
            return m_typefaces.first()->family();
        return "SerenitySans"_fly_string;
    }

private:
    Vector<NonnullRefPtr<Gfx::Typeface>> m_typefaces;
};

struct MindRuntimeSingleton;
static MindRuntimeSingleton* s_runtime = nullptr;
static MindWebEngine* s_active_engine = nullptr;

static ErrorOr<NonnullRefPtr<Gfx::Bitmap>> make_shareable_premul_bitmap_from_rgba(
    uint8_t const* rgba,
    int32_t width,
    int32_t height)
{
    auto bmp = TRY(Gfx::Bitmap::create_shareable(Gfx::BitmapFormat::BGRA8888, Gfx::AlphaType::Premultiplied, { width, height }));
    for (int32_t y = 0; y < height; ++y) {
        auto* dst = reinterpret_cast<uint8_t*>(bmp->scanline_u8(y));
        uint8_t const* src = rgba + static_cast<size_t>(y) * static_cast<size_t>(width) * 4uz;
        for (int32_t x = 0; x < width; ++x) {
            uint8_t const r = src[x * 4 + 0];
            uint8_t const g = src[x * 4 + 1];
            uint8_t const b = src[x * 4 + 2];
            uint8_t const a = src[x * 4 + 3];
            dst[x * 4 + 0] = static_cast<uint8_t>((static_cast<uint32_t>(b) * a + 127u) / 255u);
            dst[x * 4 + 1] = static_cast<uint8_t>((static_cast<uint32_t>(g) * a + 127u) / 255u);
            dst[x * 4 + 2] = static_cast<uint8_t>((static_cast<uint32_t>(r) * a + 127u) / 255u);
            dst[x * 4 + 3] = a;
        }
    }
    return bmp;
}

static ErrorOr<NonnullRefPtr<Gfx::Bitmap>> make_shareable_premul_bitmap_from_gfx(Gfx::Bitmap const& src_bmp)
{
    int const w = src_bmp.width();
    int const h = src_bmp.height();
    auto bmp = TRY(Gfx::Bitmap::create_shareable(Gfx::BitmapFormat::BGRA8888, Gfx::AlphaType::Premultiplied, { w, h }));
    for (int y = 0; y < h; ++y) {
        auto* dst = reinterpret_cast<uint8_t*>(bmp->scanline_u8(y));
        for (int x = 0; x < w; ++x) {
            Gfx::Color const c = src_bmp.get_pixel(x, y);
            uint8_t const a = c.alpha();
            dst[x * 4 + 0] = static_cast<uint8_t>((static_cast<uint32_t>(c.blue()) * a + 127u) / 255u);
            dst[x * 4 + 1] = static_cast<uint8_t>((static_cast<uint32_t>(c.green()) * a + 127u) / 255u);
            dst[x * 4 + 2] = static_cast<uint8_t>((static_cast<uint32_t>(c.red()) * a + 127u) / 255u);
            dst[x * 4 + 3] = a;
        }
    }
    return bmp;
}

class MindImageCodecPlugin final : public Web::Platform::ImageCodecPlugin {
public:
    AK_ALLOC_WITH_KMALLOC;

    virtual ~MindImageCodecPlugin() override = default;

    virtual ErrorOr<Web::Platform::DecodedFirstFrame> decode_first_frame_synchronously(ReadonlyBytes bytes) override;

    virtual NonnullRefPtr<Core::Promise<Web::Platform::DecodedImage>> decode_image(
        ReadonlyBytes bytes,
        Function<ErrorOr<void>(Web::Platform::DecodedImage&)> on_resolved,
        Function<void(Error&)> on_rejected) override
    {
        auto promise = Core::Promise<Web::Platform::DecodedImage>::construct();
        if (on_resolved)
            promise->on_resolution = move(on_resolved);
        if (on_rejected)
            promise->on_rejection = move(on_rejected);

        auto first = decode_first_frame_synchronously(bytes);
        if (first.is_error()) {
            auto err = first.release_error();
            promise->reject(move(err));
            return promise;
        }
        auto frame_data = first.release_value();
        Web::Platform::DecodedImage image;
        image.is_animated = false;
        image.loop_count = 0;
        image.frame_count = 1;
        image.color_space = move(frame_data.color_space);
        image.frames.append(Web::Platform::Frame { .bitmap = frame_data.bitmap, .duration = 0 });
        promise->resolve(move(image));
        return promise;
    }

    virtual void stop_animation_decode(i64) override { }
    virtual void connect_frame_client(IPC::TransportHandle) override { }
    virtual u64 client_generation() const override { return 1; }
};

class MindCompositorHost final : public Web::Compositor::CompositorHost {
public:
    explicit MindCompositorHost(Web::Compositor::CompositorConnection& connection, Compositor::CompositorState& state, Core::EventLoop& compositor_loop)
        : m_connection(connection)
        , m_state(state)
        , m_compositor_loop(compositor_loop)
    {
    }

private:
    virtual Web::Compositor::CompositorConnection* compositor_connection() const override
    {
        return &m_connection;
    }

    virtual void context_was_destroyed(Web::CompositorContextId context_id) override
    {
        NonnullRefPtr<Compositor::CompositorState> state = m_state;
        m_compositor_loop.deferred_invoke([state = move(state), context_id]() mutable {
            state->destroy_context(context_id);
        });
    }

    Web::Compositor::CompositorConnection& m_connection;
    Compositor::CompositorState& m_state;
    Core::EventLoop& m_compositor_loop;
};

struct MindRuntimeSingleton {
    AK_ALLOC_WITH_KMALLOC;

    OwnPtr<Core::EventLoop> event_loop;
    MindMemoryFontProvider* font_provider { nullptr };
    Core::EventLoop* compositor_loop { nullptr };
    RefPtr<Compositor::CompositorState> compositor_state;
    RefPtr<Compositor::ConnectionFromWebContent> compositor_server;
    RefPtr<Web::Compositor::CompositorConnection> compositor_client;
    OwnPtr<MindCompositorHost> compositor_host;
    RefPtr<Gfx::PaletteImpl> default_palette_impl;
    u64 next_page_id { 1 };
    u64 next_context_id { 1 };
};

static void run_on_compositor_sync(Function<void()> task)
{
    if (!s_runtime || !s_runtime->compositor_loop)
        return;
    pthread_mutex_t mtx;
    pthread_cond_t cv;
    pthread_mutex_init(&mtx, nullptr);
    pthread_cond_init(&cv, nullptr);
    bool done = false;

    s_runtime->compositor_loop->deferred_invoke([&] {
        task();
        pthread_mutex_lock(&mtx);
        done = true;
        pthread_cond_signal(&cv);
        pthread_mutex_unlock(&mtx);
    });

    pthread_mutex_lock(&mtx);
    while (!done)
        pthread_cond_wait(&cv, &mtx);
    pthread_mutex_unlock(&mtx);
    pthread_cond_destroy(&cv);
    pthread_mutex_destroy(&mtx);
}

static RefPtr<Gfx::PaletteImpl> build_default_light_palette()
{
    auto buffer_or_err = Core::AnonymousBuffer::create_with_size(sizeof(Gfx::SystemTheme));
    if (buffer_or_err.is_error())
        return nullptr;
    auto buffer = buffer_or_err.release_value();
    auto* theme = buffer.data<Gfx::SystemTheme>();
    memset(theme, 0, sizeof(Gfx::SystemTheme));

    auto set_role = [&](Gfx::ColorRole role, uint8_t r, uint8_t g, uint8_t b) {
        theme->color[static_cast<int>(role)] = Gfx::Color(r, g, b, 255).value();
    };
    for (int i = 0; i < static_cast<int>(Gfx::ColorRole::__Count); ++i)
        theme->color[i] = Gfx::Color(0, 0, 0, 255).value();

    set_role(Gfx::ColorRole::Window, 255, 255, 255);
    set_role(Gfx::ColorRole::Base, 255, 255, 255);
    set_role(Gfx::ColorRole::BaseText, 0, 0, 0);
    set_role(Gfx::ColorRole::ColorSchemeBackground, 255, 255, 255);
    set_role(Gfx::ColorRole::ColorSchemeForeground, 0, 0, 0);
    set_role(Gfx::ColorRole::Button, 239, 239, 239);
    set_role(Gfx::ColorRole::ButtonText, 0, 0, 0);
    set_role(Gfx::ColorRole::Accent, 0, 96, 223);
    set_role(Gfx::ColorRole::Selection, 51, 144, 255);
    set_role(Gfx::ColorRole::InactiveSelection, 192, 192, 192);
    set_role(Gfx::ColorRole::LightSelection, 212, 232, 255);
    set_role(Gfx::ColorRole::DarkSelection, 24, 96, 208);
    set_role(Gfx::ColorRole::Link, 0, 0, 238);
    set_role(Gfx::ColorRole::PlaceholderText, 117, 117, 117);
    set_role(Gfx::ColorRole::ThreedShadow1, 118, 118, 118);
    set_role(Gfx::ColorRole::Tooltip, 255, 255, 225);
    set_role(Gfx::ColorRole::TooltipText, 0, 0, 0);
    set_role(Gfx::ColorRole::White, 255, 255, 255);
    set_role(Gfx::ColorRole::Black, 0, 0, 0);
    set_role(Gfx::ColorRole::Red, 220, 38, 38);
    set_role(Gfx::ColorRole::Green, 22, 163, 74);
    set_role(Gfx::ColorRole::Blue, 37, 99, 235);
    set_role(Gfx::ColorRole::Yellow, 234, 179, 8);
    set_role(Gfx::ColorRole::Cyan, 6, 182, 212);
    set_role(Gfx::ColorRole::Magenta, 217, 70, 239);
    set_role(Gfx::ColorRole::Gutter, 245, 245, 245);
    theme->flag[static_cast<int>(Gfx::FlagRole::IsDark)] = false;

    return Gfx::PaletteImpl::create_with_anonymous_buffer(buffer);
}

class MindPageClient final : public Web::PageClient {
    GC_CELL(MindPageClient, Web::PageClient);
    GC_DECLARE_ALLOCATOR(MindPageClient);

public:
    MindPageClient(MindWebEngine& owner, Web::PageId page_id)
        : m_owner(owner)
        , m_page_id(page_id)
    {
    }

    virtual Web::PageId id() const override { return m_page_id; }
    virtual Web::Page& page() override { return *m_page; }
    virtual Web::Page const& page() const override { return *m_page; }
    virtual bool is_connection_open() const override { return true; }
    virtual Gfx::Palette palette() const override { return Gfx::Palette(*s_runtime->default_palette_impl); }
    virtual Web::DevicePixelRect screen_rect() const override;
    virtual double zoom_level() const override { return 1.0; }
    virtual double device_pixel_ratio() const override { return 1.0; }
    virtual double device_pixels_per_css_pixel() const override { return 1.0; }
    virtual Web::CSS::PreferredColorScheme preferred_color_scheme() const override { return Web::CSS::PreferredColorScheme::Light; }
    virtual Web::CSS::PreferredContrast preferred_contrast() const override { return Web::CSS::PreferredContrast::NoPreference; }
    virtual Web::CSS::PreferredMotion preferred_motion() const override { return Web::CSS::PreferredMotion::NoPreference; }
    virtual size_t screen_count() const override { return 1; }
    virtual Queue<Web::QueuedInputEvent>& input_event_queue() override { return m_input_event_queue; }
    virtual void report_finished_handling_input_event(Web::PageId, u64, Web::EventResult) override { }
    virtual void request_frame() override { m_frame_requested = true; }
    virtual bool is_headless() const override { return true; }
    virtual bool supports_compositor() const override { return true; }
    virtual Web::Compositor::CompositorHost* compositor_host() override { return s_runtime->compositor_host.ptr(); }
    virtual Web::Compositor::CompositorHost const* compositor_host() const override { return s_runtime->compositor_host.ptr(); }

    virtual Web::HTML::CrossProcessId allocate_cross_process_id() override
    {
        return m_id_allocator.allocate();
    }

    virtual Web::CompositorContextId allocate_compositor_context_id(Web::PagePresentationRegistration) override
    {
        Web::CompositorContextId const ctx_id { s_runtime->next_context_id++ };
        u64 const pid = m_page_id.value();
        run_on_compositor_sync([ctx_id, pid] {
            s_runtime->compositor_state->create_context(ctx_id, pid, *s_runtime->compositor_server);
            s_runtime->compositor_state->set_context_visibility(ctx_id, Compositing::ContextVisibility::Visible);
        });
        return ctx_id;
    }

    virtual void request_navigation_start(
        Web::HTML::LocalNavigable& navigable,
        Web::NavigationTarget target,
        URL::URL const& url,
        Utf16String navigation_id,
        Optional<Web::HTML::NavigationStartRequest> start_request) override;

    virtual void navigation_params_creation_finished(
        Web::HTML::LocalNavigable& navigable,
        Web::HTML::NavigationPopulationRequest request,
        Web::HTML::NavigationPopulationResult result) override;

    virtual void page_did_request_history_operation(
        Web::HTML::CrossProcessId operation_id,
        Web::HistoryOperationParameters parameters) override;

    virtual void page_did_change_title(Utf16String const& title) override;
    virtual void page_did_finish_loading(Web::HTML::CrossProcessId, Web::HTML::CrossProcessId) override { m_load_finished = true; }
    virtual void page_did_completely_finish_loading(Web::HTML::CrossProcessId, Web::DOM::Document const&) override { m_load_finished = true; }
    virtual void request_file(Web::FileRequest request) override;

    virtual void visit_edges(JS::Cell::Visitor& visitor) override
    {
        Base::visit_edges(visitor);
        visitor.visit(m_page);
    }

    MindWebEngine& m_owner;
    Web::PageId m_page_id;
    GC::Ptr<Web::Page> m_page;
    Queue<Web::QueuedInputEvent> m_input_event_queue;
    Web::HTML::CrossProcessIdAllocator m_id_allocator { .namespace_id = 1 };
    i32 m_history_step { 0 };
    bool m_frame_requested { false };
    bool m_load_finished { false };
};

GC_DEFINE_ALLOCATOR(MindPageClient);

}

struct MindWebEngine {
    AK_ALLOC_WITH_KMALLOC;

    int32_t width { 800 };
    int32_t height { 600 };
    bool allow_local_files { false };
    MindWebResourceFetchFn resource_fetch_fn { nullptr };
    void* resource_fetch_ctx { nullptr };
    MindWebImageDecodeFn image_decode_fn { nullptr };
    void* image_decode_ctx { nullptr };

    GC::Root<MindPageClient> client;
    GC::Root<Web::Page> page;
    GC::Root<Web::HTML::LocalTraversableNavigable> traversable;

    HashMap<ByteString, SyntheticHtmlEntry> synthetic_html_by_url;
    Vector<ByteString> history_urls;
    size_t history_index { 0 };
    bool in_history_navigation { false };
    ByteString last_title;
    uint32_t pressed_buttons { 0 };
    double next_frame_time_ms { 16.0 };
};

namespace {

ErrorOr<Web::Platform::DecodedFirstFrame> MindImageCodecPlugin::decode_first_frame_synchronously(ReadonlyBytes bytes)
{
    if (s_active_engine && s_active_engine->image_decode_fn) {
        uint8_t* rgba = nullptr;
        int32_t w = 0;
        int32_t h = 0;
        int const rc = s_active_engine->image_decode_fn(
            s_active_engine->image_decode_ctx,
            bytes.data(),
            bytes.size(),
            &rgba,
            &w,
            &h);
        ScopeGuard free_rgba = [&] {
            if (rgba)
                free(rgba);
        };
        if (rc == 0 && rgba && w > 0 && h > 0) {
            auto bmp = TRY(make_shareable_premul_bitmap_from_rgba(rgba, w, h));
            return Web::Platform::DecodedFirstFrame { .bitmap = move(bmp), .color_space = {} };
        }
    }

    auto decoder = TRY(Gfx::ImageDecoder::try_create_for_raw_bytes(bytes));
    if (!decoder)
        return Error::from_string_literal("Unsupported image format");
    auto frame = TRY(decoder->frame(0));
    auto bmp = TRY(make_shareable_premul_bitmap_from_gfx(*frame.image));
    return Web::Platform::DecodedFirstFrame { .bitmap = move(bmp), .color_space = {} };
}

Web::DevicePixelRect MindPageClient::screen_rect() const
{
    return Web::DevicePixelRect { 0, 0, m_owner.width, m_owner.height };
}

void MindPageClient::page_did_change_title(Utf16String const& title)
{
    m_owner.last_title = title.to_utf8_but_should_be_ported_to_utf16().to_byte_string();
}

void MindPageClient::request_file(Web::FileRequest request)
{
    if (!m_owner.allow_local_files) {
        request.on_file_request_finish(Error::from_errno(EACCES));
        return;
    }
    auto file = Core::File::open(request.path(), Core::File::OpenMode::Read);
    if (file.is_error()) {
        request.on_file_request_finish(file.release_error());
        return;
    }
    request.on_file_request_finish(file.value()->leak_fd());
}

static void record_history_url(MindWebEngine& engine, ByteString const& url_str)
{
    if (url_str.is_empty() || url_str == "about:blank"sv)
        return;
    if (engine.in_history_navigation)
        return;
    if (!engine.history_urls.is_empty() && engine.history_urls[engine.history_index] == url_str)
        return;
    if (!engine.history_urls.is_empty() && engine.history_index + 1 < engine.history_urls.size())
        engine.history_urls.shrink(engine.history_index + 1);
    engine.history_urls.append(url_str);
    engine.history_index = engine.history_urls.size() - 1;
}

void MindPageClient::request_navigation_start(
    Web::HTML::LocalNavigable& navigable,
    Web::NavigationTarget target,
    URL::URL const& url,
    Utf16String navigation_id,
    Optional<Web::HTML::NavigationStartRequest> start_request)
{
    if (!start_request.has_value()) {
        if (url.scheme() == "javascript"sv && navigable.active_document()) {
            navigable.navigate_to_a_javascript_url_from_ui_process(
                url,
                Web::HTML::HistoryHandlingBehavior::Replace,
                navigable.active_document()->origin(),
                {},
                Web::HTML::UserNavigationInvolvement::None,
                Web::ContentSecurityPolicy::Directives::Directive::NavigationType::Other,
                navigation_id);
            return;
        }
        navigable.resume_navigation_params_creation(navigation_id, {});
        return;
    }

    ByteString const url_bytes = url.to_byte_string();
    bool const has_synthetic = m_owner.synthetic_html_by_url.contains(url_bytes);
    if (url.scheme() == "file"sv && !m_owner.allow_local_files && !has_synthetic && !m_owner.resource_fetch_fn) {
        navigable.resume_navigation_params_creation(navigation_id, {});
        return;
    }

    if (target == Web::NavigationTarget::TopLevel) {
        m_load_finished = false;
        record_history_url(m_owner, url_bytes);
    }

    auto population_request = Web::HTML::create_navigation_population_request(
        start_request.release_value(),
        allocate_cross_process_id());

    navigable.run_navigation_unload_check(
        navigation_id,
        Web::HTML::UnloadPromptShown::No,
        GC::create_function(
            heap(),
            GC::captures(navigable, navigation_id, move(population_request)),
            [](auto& navigable, auto& navigation_id, auto& population_request, bool allowed) {
                if (!allowed) {
                    navigable.resume_navigation_params_creation(navigation_id, {});
                    return;
                }
                navigable.resume_navigation_params_creation(navigation_id, move(population_request));
            }));
}

void MindPageClient::navigation_params_creation_finished(
    Web::HTML::LocalNavigable& navigable,
    Web::HTML::NavigationPopulationRequest request,
    Web::HTML::NavigationPopulationResult result)
{
    if (auto* nav_params = result.navigation_params.get_pointer<Web::HTML::NavigationParamsDescriptor>()) {
        URL::URL const response_url = nav_params->response.url_list.is_empty()
            ? request.history_entry.url
            : nav_params->response.url_list.last();
        ByteString const url_key = response_url.to_byte_string();

        if (auto synth = m_owner.synthetic_html_by_url.find(url_key); synth != m_owner.synthetic_html_by_url.end()) {
            auto copied = ByteBuffer::copy(synth->value.bytes.bytes());
            if (!copied.is_error()) {
                nav_params->response.status = 200;
                nav_params->response.headers = HTTP::HeaderList::create({ { "Content-Type"sv, synth->value.content_type.view() } })->headers();
                nav_params->response.body = copied.release_value();
            }
            m_owner.synthetic_html_by_url.remove(synth);
        } else if (response_url.scheme() == "file"sv && nav_params->response.body.has<Empty>()) {
            if (m_owner.resource_fetch_fn && !m_owner.allow_local_files) {
                MindWebResourceResponse ext {};
                if (m_owner.resource_fetch_fn(m_owner.resource_fetch_ctx, "GET", url_key.characters(), &ext) == 0 && ext.body) {
                    ScopeGuard free_body = [&] { free(ext.body); };
                    auto copied = ByteBuffer::copy(ReadonlyBytes { ext.body, ext.body_len });
                    if (!copied.is_error()) {
                        ByteString const ct = ext.content_type[0] ? ByteString(ext.content_type) : ByteString("text/html; charset=utf-8"sv);
                        nav_params->response.status = ext.status_code > 0 ? static_cast<u16>(ext.status_code) : 200;
                        nav_params->response.headers = HTTP::HeaderList::create({ { "Content-Type"sv, ct.view() } })->headers();
                        nav_params->response.body = copied.release_value();
                    }
                } else {
                    if (ext.body)
                        free(ext.body);
                    result.navigation_params = Web::HTML::NavigationParamsNullOrError { "File load denied"_utf16 };
                }
            } else if (m_owner.allow_local_files) {
                ByteString const path = response_url.file_path();
                auto file_or_err = Core::File::open(path, Core::File::OpenMode::Read);
                if (file_or_err.is_error()) {
                    result.navigation_params = Web::HTML::NavigationParamsNullOrError {
                        Utf16String::formatted("{}", file_or_err.error())
                    };
                } else {
                    auto file = file_or_err.release_value();
                    auto st_or_err = file->stat();
                    auto bytes_or_err = file->read_until_eof();
                    if (st_or_err.is_error() || bytes_or_err.is_error()) {
                        result.navigation_params = Web::HTML::NavigationParamsNullOrError { "Failed reading local file"_utf16 };
                    } else {
                        auto contents = bytes_or_err.release_value();
                        auto header_list = Web::response_headers_for_file(path, contents.size(), st_or_err.value().st_mtime);
                        nav_params->response.status = 200;
                        nav_params->response.headers = header_list->headers();
                        nav_params->response.body = move(contents);
                    }
                }
            } else {
                result.navigation_params = Web::HTML::NavigationParamsNullOrError { "Local file access disabled"_utf16 };
            }
        }
    }

    Web::HTML::apply_navigation_population_result(request, result);
    if (auto* np = result.navigation_params.get_pointer<Web::HTML::NavigationParamsDescriptor>()) {
        if (!np->reserved_environment.has_value()) {
            np->reserved_environment = Web::HTML::NavigationEnvironmentDescriptor {
                .id = {},
                .creation_url = request.history_entry.url,
                .top_level_creation_url = {},
                .top_level_origin = {},
            };
        }
    }
    result.inline_content_origin = URL::Origin::create_opaque();
    result.document_id = allocate_cross_process_id();
    navigable.continue_navigation_at_population(move(request), move(result));
}

void MindPageClient::page_did_request_history_operation(
    Web::HTML::CrossProcessId operation_id,
    Web::HistoryOperationParameters parameters)
{
    struct PendingHistoryStepBox : public RefCounted<PendingHistoryStepBox> {
        GC_HOLDS_NO_CELL_EDGES;
        AK_ALLOC_WITH_KMALLOC;
        Web::HTML::SessionHistoryEntryIdentity identity;
        Web::HTML::SessionHistoryEntryDescriptor entry_desc;
    };

    if (auto* fin = parameters.get_pointer<Web::FinalizeCrossDocumentNavigationHistoryOperationParameters>()) {
        i32 const step = (fin->history_handling == Web::HTML::HistoryHandlingBehavior::Replace) ? m_history_step : ++m_history_step;
        auto entry_desc = Web::HTML::create_session_history_entry_descriptor(move(fin->history_entry), step);
        auto box = adopt_ref(*new PendingHistoryStepBox);
        box->identity = Web::HTML::session_history_entry_identity(entry_desc);
        box->entry_desc = entry_desc;
        auto const nav_id = fin->navigable_id;
        auto const nav_type = (fin->history_handling == Web::HTML::HistoryHandlingBehavior::Replace)
            ? Web::Bindings::NavigationType::Replace
            : Web::Bindings::NavigationType::Push;

        auto on_job_complete = GC::create_function(
            heap(),
            GC::captures(*this, operation_id, nav_id, move(box), step),
            [](auto& self, auto& operation_id, auto& nav_id, auto& box, auto& step, Web::HTML::ChangingNavigableHistoryStepJobDisposition disp, bool update_only) {
                if (disp != Web::HTML::ChangingNavigableHistoryStepJobDisposition::Ready) {
                    self.page().history_executor().complete_ui_history_operation(operation_id, {});
                    return;
                }
                Vector<Web::HTML::SessionHistoryEntryDescriptor> entries;
                entries.append(box->entry_desc);
                Web::HTML::HistoryObjectLengthAndIndex const len_idx {
                    .script_history_length = static_cast<u64>(max(step + 1, 1)),
                    .script_history_index = static_cast<u64>(max(step, 0)),
                };
                auto on_applied = GC::create_function(
                    self.heap(),
                    GC::captures(self, operation_id, step),
                    [](auto& self, auto& operation_id, auto& step, Optional<Web::HTML::HostedNavigableState>, Optional<Web::HTML::SessionHistoryEntryPersistedState>) {
                        self.page().history_executor().complete_ui_history_operation(operation_id, step);
                    });
                if (update_only) {
                    self.page().history_executor().apply_ui_changing_navigable_continuation(
                        operation_id, nav_id, box->identity, len_idx, move(entries), false, false, on_applied);
                } else {
                    self.page().history_executor().unload_displayed_document_and_apply_ui_changing_navigable_continuation(
                        operation_id, nav_id, box->identity, len_idx, move(entries), false, false, on_applied);
                }
            });

        page().history_executor().run_ui_changing_navigable_history_job(
            operation_id,
            nav_id,
            move(entry_desc),
            fin->user_involvement,
            nav_type,
            fin->navigation_id,
            false,
            false,
            on_job_complete);
        return;
    }

    if (parameters.has<Web::FinalizeSameDocumentNavigationHistoryOperationParameters>()) {
        page().history_executor().complete_ui_history_operation(operation_id, m_history_step);
        return;
    }

    page().history_executor().complete_ui_history_operation(operation_id, {});
}

static bool external_resource_load_hook(
    Web::LoadRequest& request,
    Web::ResourceLoader::OnHeadersReceived& on_headers_received,
    Web::ResourceLoader::OnDataReceived& on_data_received,
    Web::ResourceLoader::OnComplete& on_complete)
{
    if (!request.url().has_value())
        return false;
    URL::URL const& url = request.url().value();
    ByteString const url_str = url.to_byte_string();

    MindWebEngine* engine = s_active_engine;
    if (auto page = request.page()) {
        auto& page_client = static_cast<MindPageClient&>(page->client());
        engine = &page_client.m_owner;
    }
    if (!engine)
        return false;

    if (auto synth = engine->synthetic_html_by_url.find(url_str); synth != engine->synthetic_html_by_url.end()) {
        auto headers = HTTP::HeaderList::create({ { "Content-Type"sv, synth->value.content_type.view() } });
        Requests::RequestTimingInfo timing {};
        on_headers_received(nullptr, *headers, 200, "OK"_string, Requests::CacheState::NotCached);
        on_data_received(nullptr, Requests::ResponseData::from_bytes(synth->value.bytes.bytes()));
        engine->synthetic_html_by_url.remove(synth);
        on_complete(true, timing, {}, {});
        return true;
    }

    StringView const scheme = url.scheme();
    bool const is_http = scheme.is_one_of("http"sv, "https"sv);
    bool const is_delegated_file = (scheme == "file"sv && !engine->allow_local_files && engine->resource_fetch_fn != nullptr);
    if (!is_http && !is_delegated_file)
        return false;

    if (!engine->resource_fetch_fn) {
        Requests::RequestTimingInfo timing {};
        on_complete(false, timing, "External resource loader is not configured"sv, {});
        return true;
    }

    MindWebResourceResponse resp {};
    ByteString const method = request.method();
    int const rc = engine->resource_fetch_fn(
        engine->resource_fetch_ctx,
        method.characters(),
        url_str.characters(),
        &resp);
    ScopeGuard free_resp_body = [&] {
        if (resp.body)
            free(resp.body);
    };

    Requests::RequestTimingInfo timing {};
    if (rc != 0) {
        StringView const err_view = resp.error_message[0]
            ? StringView { resp.error_message, strlen(resp.error_message) }
            : "External resource fetch failed"sv;
        on_complete(false, timing, err_view, {});
        return true;
    }

    u32 const status = resp.status_code > 0 ? static_cast<u32>(resp.status_code) : 200u;
    StringView const ct_view = resp.content_type[0]
        ? StringView { resp.content_type, strlen(resp.content_type) }
        : "application/octet-stream"sv;
    auto headers = HTTP::HeaderList::create({ { "Content-Type"sv, ct_view } });
    on_headers_received(nullptr, *headers, status, {}, Requests::CacheState::NotCached);
    if (resp.body && resp.body_len > 0)
        on_data_received(nullptr, Requests::ResponseData::from_bytes(ReadonlyBytes { resp.body, resp.body_len }));
    on_complete(true, timing, {}, {});
    return true;
}

struct CompositorThreadBoot {
    MindRuntimeSingleton* runtime { nullptr };
    OwnPtr<IPC::Transport> local_transport;
    Optional<IPC::TransportHandle> clock_server_handle;
    pthread_mutex_t mtx;
    pthread_cond_t cv;
    bool ready { false };
    bool ok { false };
};

static void* mind_compositor_thread_main(void* arg)
{
    auto* boot = static_cast<CompositorThreadBoot*>(arg);
    Core::EventLoop compositor_loop;
    auto state = Compositor::CompositorState::create(nullptr, false);
    auto server = Compositor::ConnectionFromWebContent::construct(boot->local_transport.release_nonnull(), *state, 1);
    if (boot->clock_server_handle.has_value())
        server->install_render_clock_channel(boot->clock_server_handle.release_value());

    boot->runtime->compositor_loop = &compositor_loop;
    boot->runtime->compositor_state = state;
    boot->runtime->compositor_server = server;

    pthread_mutex_lock(&boot->mtx);
    boot->ready = true;
    boot->ok = true;
    pthread_cond_signal(&boot->cv);
    pthread_mutex_unlock(&boot->mtx);

    (void)compositor_loop.exec();
    return nullptr;
}

static bool ensure_runtime_initialized()
{
    if (s_runtime)
        return true;

    setenv("LIBWEB_STYLE_THREADS", "1", 0);
    auto event_loop = make<Core::EventLoop>();
    Web::Platform::EventLoopPlugin::install(*new Web::Platform::EventLoopPlugin);

    auto font_provider_own = make<MindMemoryFontProvider>();
    auto* font_provider_raw = font_provider_own.ptr();
    Gfx::FontDatabase::the().install_system_font_provider(move(font_provider_own));
    Web::Platform::FontPlugin::install(*new Web::Platform::FontPlugin(true, font_provider_raw));
    Web::Platform::ImageCodecPlugin::install(*new MindImageCodecPlugin);

    Web::Bindings::initialize_agent(Web::HTML::AgentType::SimilarOriginWindow);
    auto& agent = Web::HTML::surrounding_agent();
    agent.fetch_executor = Web::Fetch::Fetching::create_inline_fetch_executor(agent.network_activity_observers);
    Web::ResourceLoader::initialize(Web::Bindings::main_thread_vm().heap());
    Web::ResourceLoader::set_external_load_hook(external_resource_load_hook);

    auto comp_pair = IPC::Transport::create_paired();
    if (comp_pair.is_error())
        return false;
    auto paired = comp_pair.release_value();
    auto remote_transport = paired.remote_handle.create_transport();
    if (remote_transport.is_error())
        return false;

    Optional<IPC::TransportHandle> clock_server;
    Optional<IPC::TransportHandle> clock_client;
    auto clock_pair = IPC::TransportHandle::create_pair();
    if (!clock_pair.is_error()) {
        auto handles = clock_pair.release_value();
        clock_server = move(handles.first);
        clock_client = move(handles.second);
    }

    auto* runtime = new MindRuntimeSingleton();
    runtime->event_loop = move(event_loop);
    runtime->font_provider = font_provider_raw;

    CompositorThreadBoot boot {};
    boot.runtime = runtime;
    boot.local_transport = move(paired.local);
    boot.clock_server_handle = move(clock_server);
    pthread_mutex_init(&boot.mtx, nullptr);
    pthread_cond_init(&boot.cv, nullptr);

    pthread_attr_t comp_attr;
    pthread_attr_init(&comp_attr);
    pthread_attr_setdetachstate(&comp_attr, PTHREAD_CREATE_DETACHED);
    pthread_attr_setstacksize(&comp_attr, 4 * 1024 * 1024);
    pthread_t comp_tid {};
    int const spawn_rc = pthread_create(&comp_tid, &comp_attr, &mind_compositor_thread_main, &boot);
    pthread_attr_destroy(&comp_attr);
    if (spawn_rc != 0) {
        pthread_cond_destroy(&boot.cv);
        pthread_mutex_destroy(&boot.mtx);
        delete runtime;
        return false;
    }

    pthread_mutex_lock(&boot.mtx);
    while (!boot.ready)
        pthread_cond_wait(&boot.cv, &boot.mtx);
    bool const boot_ok = boot.ok;
    pthread_mutex_unlock(&boot.mtx);
    pthread_cond_destroy(&boot.cv);
    pthread_mutex_destroy(&boot.mtx);
    if (!boot_ok) {
        delete runtime;
        return false;
    }

    runtime->compositor_client = adopt_ref(*new Web::Compositor::CompositorConnection(remote_transport.release_value()));
    if (clock_client.has_value())
        runtime->compositor_client->attach_render_clock(clock_client.release_value());
    runtime->compositor_client->hand_poster_to_paint_thread();
    runtime->compositor_host = make<MindCompositorHost>(*runtime->compositor_client, *runtime->compositor_state, *runtime->compositor_loop);
    runtime->default_palette_impl = build_default_light_palette();
    if (!runtime->default_palette_impl) {
        delete runtime;
        return false;
    }

    s_runtime = runtime;
    return true;
}

static void pump_engine(MindWebEngine& engine, uint32_t max_iterations, bool wait_for_load)
{
    MindWebEngine* prev_active = s_active_engine;
    s_active_engine = &engine;
    ScopeGuard restore_active = [&] { s_active_engine = prev_active; };

    uint32_t const limit = max_iterations == 0 ? 1u : max_iterations;
    for (uint32_t i = 0; i < limit; ++i) {
        (void)Core::EventLoop::current().pump(Core::EventLoop::WaitMode::PollForEvents);
        Web::HTML::main_thread_event_loop().process();
        (void)Core::EventLoop::current().pump(Core::EventLoop::WaitMode::PollForEvents);

        if (wait_for_load) {
            auto doc = engine.traversable->active_document();
            bool const ongoing = !engine.traversable->ongoing_navigation().has<Empty>();
            if (!ongoing && engine.client->m_load_finished && doc && doc->is_completely_loaded()) {
                Web::HTML::main_thread_event_loop().process();
                (void)Core::EventLoop::current().pump(Core::EventLoop::WaitMode::PollForEvents);
                break;
            }
        }
    }
}

static unsigned translate_modifiers(uint32_t modifiers)
{
    unsigned out = Web::UIEvents::KeyModifier::Mod_None;
    if (modifiers & MIND_WEB_MOD_ALT)
        out |= Web::UIEvents::KeyModifier::Mod_Alt;
    if (modifiers & MIND_WEB_MOD_CTRL)
        out |= Web::UIEvents::KeyModifier::Mod_Ctrl;
    if (modifiers & MIND_WEB_MOD_SHIFT)
        out |= Web::UIEvents::KeyModifier::Mod_Shift;
    if (modifiers & MIND_WEB_MOD_SUPER)
        out |= Web::UIEvents::KeyModifier::Mod_Super;
    return out;
}

static Web::UIEvents::KeyCode translate_keycode(uint32_t mind_keycode, uint32_t codepoint)
{
    using namespace Web::UIEvents;
    switch (mind_keycode) {
    case 8:
    case 14: // Linux KEY_BACKSPACE
        return Key_Backspace;
    case 9:
    case 15: // Linux KEY_TAB
        return Key_Tab;
    case 13:
    case 28: // Linux KEY_ENTER
        return Key_Return;
    case 27:
    case 1: // Linux KEY_ESC
        return Key_Escape;
    case 32:
    case 57: // Linux KEY_SPACE
        return Key_Space;
    case 103:
        return Key_Up;
    case 108:
        return Key_Down;
    case 105:
        return Key_Left;
    case 106:
        return Key_Right;
    case 102:
        return Key_Home;
    case 107:
        return Key_End;
    case 104:
        return Key_PageUp;
    case 109:
        return Key_PageDown;
    case 111:
        return Key_Delete;
    default:
        break;
    }
    if (codepoint >= 'a' && codepoint <= 'z')
        return static_cast<KeyCode>(Key_A + (codepoint - 'a'));
    if (codepoint >= 'A' && codepoint <= 'Z')
        return static_cast<KeyCode>(Key_A + (codepoint - 'A'));
    if (codepoint >= '0' && codepoint <= '9')
        return static_cast<KeyCode>(Key_0 + (codepoint - '0'));
    switch (codepoint) {
    case '\b':
        return Key_Backspace;
    case '\t':
        return Key_Tab;
    case '\r':
    case '\n':
        return Key_Return;
    case ' ':
        return Key_Space;
    case '-':
        return Key_Minus;
    case '=':
        return Key_Equal;
    case '/':
        return Key_Slash;
    case '.':
        return Key_Period;
    case ',':
        return Key_Comma;
    case ':':
        return Key_Colon;
    case ';':
        return Key_Semicolon;
    default:
        break;
    }
    if (mind_keycode <= 0xFF)
        return static_cast<KeyCode>(mind_keycode);
    return Key_Invalid;
}

static size_t copy_str_to_c_buf(StringView view, char* buf, size_t cap)
{
    if (buf && cap > 0) {
        size_t const to_copy = min(view.length(), cap - 1);
        if (to_copy > 0)
            memcpy(buf, view.characters_without_null_termination(), to_copy);
        buf[to_copy] = '\0';
    }
    return view.length();
}

static ErrorOr<NonnullRefPtr<Gfx::Bitmap>> capture_page_bitmap(MindWebEngine& engine, int32_t width, int32_t height)
{
    if (width <= 0 || height <= 0)
        return Error::from_string_literal("Invalid render dimensions");

    if (width != engine.width || height != engine.height)
        (void)mind_web_engine_resize(&engine, width, height);

    MindWebEngine* prev_active = s_active_engine;
    s_active_engine = &engine;
    ScopeGuard restore_active = [&] { s_active_engine = prev_active; };

    pump_engine(engine, 16, false);

    engine.next_frame_time_ms += 16.6667;
    (void)Web::HTML::main_thread_event_loop().rendering_opportunity(
        engine.next_frame_time_ms,
        Web::HTML::EventLoop::RenderingOpportunitySource::Manual);
    pump_engine(engine, 8, false);

    if (auto doc = engine.traversable->active_document())
        doc->update_layout(Web::DOM::UpdateLayoutReason::Debugging);

    Gfx::IntSize const target_size { width, height };
    auto bitmap = TRY(Gfx::Bitmap::create_shareable(Gfx::BitmapFormat::BGRA8888, Gfx::AlphaType::Premultiplied, target_size));

    Optional<Web::Compositor::ScreenshotResult> outcome;
    Web::HTML::PaintConfig paint_config { .canvas_fill_rect = Gfx::IntRect { {}, target_size } };
    engine.traversable->render_screenshot(bitmap, paint_config, [&](Web::Compositor::ScreenshotResult res) {
        outcome = res;
    });

    for (uint32_t step = 0; step < 500 && !outcome.has_value(); ++step) {
        (void)Core::EventLoop::current().pump(Core::EventLoop::WaitMode::PollForEvents);
        Web::HTML::main_thread_event_loop().process();
        (void)Core::EventLoop::current().pump(Core::EventLoop::WaitMode::PollForEvents);
        if (!outcome.has_value() && step > 8)
            usleep(2000);
    }

    if (!outcome.has_value() || *outcome != Web::Compositor::ScreenshotResult::Taken)
        return Error::from_string_literal("Compositor screenshot did not complete");

    return bitmap;
}

struct MindEngineWorker {
    pthread_once_t init_once { PTHREAD_ONCE_INIT };
    pthread_mutex_t call_mtx {};
    pthread_mutex_t work_mtx {};
    pthread_cond_t work_cv {};
    pthread_cond_t done_cv {};
    pthread_t thread {};
    bool started { false };
    void (*fn)(void*) { nullptr };
    void* ctx { nullptr };
    bool has_job { false };
    bool job_done { false };
};

static MindEngineWorker s_engine_worker;

static void* mind_engine_worker_main(void*)
{
    pthread_mutex_lock(&s_engine_worker.work_mtx);
    s_engine_worker.started = true;
    pthread_cond_signal(&s_engine_worker.done_cv);
    for (;;) {
        while (!s_engine_worker.has_job)
            pthread_cond_wait(&s_engine_worker.work_cv, &s_engine_worker.work_mtx);
        auto* fn = s_engine_worker.fn;
        void* ctx = s_engine_worker.ctx;
        s_engine_worker.has_job = false;
        pthread_mutex_unlock(&s_engine_worker.work_mtx);

        fn(ctx);

        pthread_mutex_lock(&s_engine_worker.work_mtx);
        s_engine_worker.job_done = true;
        pthread_cond_signal(&s_engine_worker.done_cv);
    }
    return nullptr;
}

static void init_engine_worker_once()
{
    pthread_mutex_init(&s_engine_worker.call_mtx, nullptr);
    pthread_mutex_init(&s_engine_worker.work_mtx, nullptr);
    pthread_cond_init(&s_engine_worker.work_cv, nullptr);
    pthread_cond_init(&s_engine_worker.done_cv, nullptr);

    pthread_attr_t attr;
    pthread_attr_init(&attr);
    pthread_attr_setdetachstate(&attr, PTHREAD_CREATE_DETACHED);
    pthread_attr_setstacksize(&attr, 8 * 1024 * 1024);
    int const rc = pthread_create(&s_engine_worker.thread, &attr, &mind_engine_worker_main, nullptr);
    pthread_attr_destroy(&attr);
    if (rc == 0) {
        pthread_mutex_lock(&s_engine_worker.work_mtx);
        while (!s_engine_worker.started)
            pthread_cond_wait(&s_engine_worker.done_cv, &s_engine_worker.work_mtx);
        pthread_mutex_unlock(&s_engine_worker.work_mtx);
    }
}

template<typename Fn>
static decltype(auto) run_on_engine_thread(Fn&& fn)
{
    pthread_once(&s_engine_worker.init_once, &init_engine_worker_once);
    if (!s_engine_worker.started || pthread_equal(pthread_self(), s_engine_worker.thread))
        return fn();

    using Ret = decltype(fn());
    pthread_mutex_lock(&s_engine_worker.call_mtx);
    if constexpr (std::is_void_v<Ret>) {
        auto tramp = [](void* p) { (*static_cast<std::remove_reference_t<Fn>*>(p))(); };
        pthread_mutex_lock(&s_engine_worker.work_mtx);
        s_engine_worker.fn = tramp;
        s_engine_worker.ctx = &fn;
        s_engine_worker.job_done = false;
        s_engine_worker.has_job = true;
        pthread_cond_signal(&s_engine_worker.work_cv);
        while (!s_engine_worker.job_done)
            pthread_cond_wait(&s_engine_worker.done_cv, &s_engine_worker.work_mtx);
        pthread_mutex_unlock(&s_engine_worker.work_mtx);
        pthread_mutex_unlock(&s_engine_worker.call_mtx);
    } else {
        struct CallSlot {
            std::remove_reference_t<Fn>* fn_ptr;
            Optional<Ret> out;
        } slot { &fn, {} };
        auto tramp = [](void* p) {
            auto* s = static_cast<CallSlot*>(p);
            s->out = (*s->fn_ptr)();
        };
        pthread_mutex_lock(&s_engine_worker.work_mtx);
        s_engine_worker.fn = tramp;
        s_engine_worker.ctx = &slot;
        s_engine_worker.job_done = false;
        s_engine_worker.has_job = true;
        pthread_cond_signal(&s_engine_worker.work_cv);
        while (!s_engine_worker.job_done)
            pthread_cond_wait(&s_engine_worker.done_cv, &s_engine_worker.work_mtx);
        pthread_mutex_unlock(&s_engine_worker.work_mtx);
        pthread_mutex_unlock(&s_engine_worker.call_mtx);
        return slot.out.release_value();
    }
}

}

extern "C" MindWebEngine* mind_web_engine_create(int32_t width, int32_t height, int allow_local_files)
{
    return run_on_engine_thread([&]() -> MindWebEngine* {
        if (width <= 0 || height <= 0 || width > 8192 || height > 8192)
            return nullptr;
        if (!ensure_runtime_initialized())
            return nullptr;

        auto* engine = new MindWebEngine();
        engine->width = width;
        engine->height = height;
        engine->allow_local_files = (allow_local_files != 0);

        s_active_engine = engine;
        auto& vm = Web::Bindings::main_thread_vm();
        Web::PageId const page_id { s_runtime->next_page_id++ };
        auto client = vm.heap().allocate<MindPageClient>(*engine, page_id);
        auto page = Web::Page::create(client);
        client->m_page = page;
        page->set_window_size(Web::DevicePixelSize { width, height });
        page->set_system_visibility_state(Web::HTML::VisibilityState::Visible);
        page->set_content_blocking_policy(false, {});

        auto initial_entry = Web::HTML::create_initial_session_history_entry_descriptor(client->allocate_cross_process_id(), {}, {});
        auto initial_doc_id = client->allocate_cross_process_id();
        auto traversable = Web::HTML::LocalTraversableNavigable::create_a_fresh_top_level_traversable(page, move(initial_entry), initial_doc_id);
        traversable->set_viewport_size(Web::CSSPixelSize { width, height });
        if (traversable->has_compositor_context()) {
            traversable->compositor_context().viewport_size_updated(
                Gfx::IntSize { width, height },
                1.0,
                Compositing::WindowResizingInProgress::No);
        }

        engine->client = GC::make_root(client);
        engine->page = GC::make_root(page);
        engine->traversable = GC::make_root(traversable);

        pump_engine(*engine, 8, false);
        return engine;
    });
}

extern "C" void mind_web_engine_destroy(MindWebEngine* engine)
{
    run_on_engine_thread([&] {
        if (!engine)
            return;
        if (s_active_engine == engine)
            s_active_engine = nullptr;
        delete engine;
    });
}

extern "C" int mind_web_engine_resize(MindWebEngine* engine, int32_t width, int32_t height)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine || width <= 0 || height <= 0 || width > 8192 || height > 8192)
            return -1;
        engine->width = width;
        engine->height = height;
        engine->page->set_window_size(Web::DevicePixelSize { width, height });
        engine->traversable->set_viewport_size(Web::CSSPixelSize { width, height });
        if (engine->traversable->has_compositor_context()) {
            engine->traversable->compositor_context().viewport_size_updated(
                Gfx::IntSize { width, height },
                1.0,
                Compositing::WindowResizingInProgress::No);
        }
        pump_engine(*engine, 4, false);
        return 0;
    });
}

extern "C" void mind_web_engine_set_resource_loader(MindWebEngine* engine, MindWebResourceFetchFn fn, void* user_ctx)
{
    run_on_engine_thread([&] {
        if (!engine)
            return;
        engine->resource_fetch_fn = fn;
        engine->resource_fetch_ctx = user_ctx;
    });
}

extern "C" void mind_web_engine_set_image_decoder(MindWebEngine* engine, MindWebImageDecodeFn fn, void* user_ctx)
{
    run_on_engine_thread([&] {
        if (!engine)
            return;
        engine->image_decode_fn = fn;
        engine->image_decode_ctx = user_ctx;
    });
}

extern "C" int mind_web_engine_add_font_data(MindWebEngine* engine, uint8_t const* ttf_bytes, size_t ttf_len)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine || !ttf_bytes || ttf_len == 0 || !s_runtime || !s_runtime->font_provider)
            return -1;
        return s_runtime->font_provider->add_font_bytes(ReadonlyBytes { ttf_bytes, ttf_len }) ? 0 : -2;
    });
}

extern "C" int mind_web_engine_load_url(MindWebEngine* engine, char const* url_cstr)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine || !url_cstr || url_cstr[0] == '\0')
            return -1;

        StringView const raw_view { url_cstr, strlen(url_cstr) };
        Optional<URL::URL> parsed = URL::Parser::basic_parse(raw_view);
        if (!parsed.has_value() && raw_view.starts_with('/')) {
            ByteString const file_uri = ByteString::formatted("file://{}", raw_view);
            parsed = URL::Parser::basic_parse(file_uri.view());
        }
        if (!parsed.has_value())
            return -2;

        MindWebEngine* prev_active = s_active_engine;
        s_active_engine = engine;
        ScopeGuard restore_active = [&] { s_active_engine = prev_active; };

        engine->client->m_load_finished = false;
        auto nav_res = engine->traversable->navigate({
            .url = parsed.release_value(),
            .source_document = nullptr,
            .user_involvement = Web::HTML::UserNavigationInvolvement::BrowserUI,
        });
        if (nav_res.is_exception())
            return -3;

        pump_engine(*engine, 256, true);
        return 0;
    });
}

extern "C" int mind_web_engine_load_html(MindWebEngine* engine, char const* html_utf8, size_t html_len, char const* base_url)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine || (!html_utf8 && html_len > 0))
            return -1;

        StringView const base_view = (base_url && base_url[0] != '\0')
            ? StringView { base_url, strlen(base_url) }
            : "http://mind.local/"sv;
        Optional<URL::URL> parsed_url = URL::Parser::basic_parse(base_view);
        if (!parsed_url.has_value() && base_view.starts_with('/')) {
            ByteString const file_uri = ByteString::formatted("file://{}", base_view);
            parsed_url = URL::Parser::basic_parse(file_uri.view());
        }
        if (!parsed_url.has_value())
            parsed_url = URL::Parser::basic_parse("http://mind.local/"sv);

        auto buf_or_err = ByteBuffer::copy(ReadonlyBytes { reinterpret_cast<uint8_t const*>(html_utf8 ? html_utf8 : ""), html_len });
        if (buf_or_err.is_error())
            return -2;

        URL::URL target_url = parsed_url.release_value();
        ByteString const url_key = target_url.to_byte_string();
        engine->synthetic_html_by_url.set(url_key, SyntheticHtmlEntry {
            .bytes = buf_or_err.release_value(),
            .content_type = ByteString("text/html; charset=utf-8"sv),
        });

        MindWebEngine* prev_active = s_active_engine;
        s_active_engine = engine;
        ScopeGuard restore_active = [&] { s_active_engine = prev_active; };

        engine->client->m_load_finished = false;
        auto nav_res = engine->traversable->navigate({
            .url = move(target_url),
            .source_document = nullptr,
            .user_involvement = Web::HTML::UserNavigationInvolvement::BrowserUI,
        });
        if (nav_res.is_exception()) {
            engine->synthetic_html_by_url.remove(url_key);
            return -3;
        }

        pump_engine(*engine, 256, true);
        return 0;
    });
}

extern "C" int mind_web_engine_eval_js(
    MindWebEngine* engine,
    char const* js_utf8,
    size_t js_len,
    char* out_utf8,
    size_t out_cap)
{
    return run_on_engine_thread([&]() -> int {
        if (out_utf8 && out_cap > 0)
            out_utf8[0] = '\0';
        if (!engine || (!js_utf8 && js_len > 0))
            return -1;

        auto doc = engine->traversable->active_document();
        if (!doc)
            return -2;

        MindWebEngine* prev_active = s_active_engine;
        s_active_engine = engine;
        ScopeGuard restore_active = [&] { s_active_engine = prev_active; };

        int rc = 0;
        {
            Web::HTML::TemporaryExecutionContext exec_ctx {
                doc->relevant_settings_object(),
                Web::HTML::TemporaryExecutionContext::CallbacksEnabled::Yes
            };

            auto utf16_source = Utf16String::from_utf8_with_replacement_character(
                StringView { js_utf8 ? js_utf8 : "", js_len },
                Utf16String::WithBOMHandling::No);
            auto& realm = Web::HTML::relevant_realm(*doc);
            auto& vm = realm.vm();
            auto script_or_err = JS::Script::parse(utf16_source.utf16_view(), realm, "mind-eval.js"sv);
            if (script_or_err.is_error()) {
                copy_str_to_c_buf("SyntaxError"sv, out_utf8, out_cap);
                return -3;
            }

            auto completion = vm.run(script_or_err.value());
            if (completion.is_throw_completion()) {
                JS::Value thrown = completion.throw_completion().value();
                auto err_str = thrown.to_utf16_string_without_side_effects();
                ByteString const utf8 = err_str.to_utf8_but_should_be_ported_to_utf16().to_byte_string();
                copy_str_to_c_buf(utf8.view(), out_utf8, out_cap);
                rc = -4;
            } else {
                JS::Value val = completion.release_value();
                auto str_or_err = val.to_utf16_string(vm);
                if (!str_or_err.is_error()) {
                    ByteString const utf8 = str_or_err.value().to_utf8_but_should_be_ported_to_utf16().to_byte_string();
                    copy_str_to_c_buf(utf8.view(), out_utf8, out_cap);
                }
            }
        }

        pump_engine(*engine, 16, false);
        return rc;
    });
}

extern "C" int mind_web_engine_tick(MindWebEngine* engine, uint32_t max_iterations)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine)
            return -1;
        pump_engine(*engine, max_iterations == 0 ? 4u : max_iterations, false);
        return 0;
    });
}

extern "C" int mind_web_engine_can_go_back(MindWebEngine const* engine)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine || engine->history_urls.size() <= 1)
            return 0;
        return engine->history_index > 0 ? 1 : 0;
    });
}

extern "C" int mind_web_engine_can_go_forward(MindWebEngine const* engine)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine || engine->history_urls.is_empty())
            return 0;
        return (engine->history_index + 1 < engine->history_urls.size()) ? 1 : 0;
    });
}

extern "C" int mind_web_engine_go_back(MindWebEngine* engine)
{
    return run_on_engine_thread([&]() -> int {
        if (!mind_web_engine_can_go_back(engine))
            return -1;
        engine->history_index--;
        engine->in_history_navigation = true;
        ScopeGuard guard = [&] { engine->in_history_navigation = false; };
        ByteString const target = engine->history_urls[engine->history_index];
        return mind_web_engine_load_url(engine, target.characters());
    });
}

extern "C" int mind_web_engine_go_forward(MindWebEngine* engine)
{
    return run_on_engine_thread([&]() -> int {
        if (!mind_web_engine_can_go_forward(engine))
            return -1;
        engine->history_index++;
        engine->in_history_navigation = true;
        ScopeGuard guard = [&] { engine->in_history_navigation = false; };
        ByteString const target = engine->history_urls[engine->history_index];
        return mind_web_engine_load_url(engine, target.characters());
    });
}

extern "C" int mind_web_engine_reload(MindWebEngine* engine)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine)
            return -1;
        if (!engine->history_urls.is_empty()) {
            engine->in_history_navigation = true;
            ScopeGuard guard = [&] { engine->in_history_navigation = false; };
            ByteString const target = engine->history_urls[engine->history_index];
            return mind_web_engine_load_url(engine, target.characters());
        }
        engine->traversable->reload();
        pump_engine(*engine, 128, true);
        return 0;
    });
}

extern "C" size_t mind_web_engine_current_url(MindWebEngine const* engine, char* buf, size_t cap)
{
    return run_on_engine_thread([&]() -> size_t {
        if (!engine)
            return copy_str_to_c_buf(""sv, buf, cap);
        if (auto doc = engine->traversable->active_document()) {
            ByteString const u = doc->url().to_byte_string();
            return copy_str_to_c_buf(u.view(), buf, cap);
        }
        return copy_str_to_c_buf(""sv, buf, cap);
    });
}

extern "C" size_t mind_web_engine_page_title(MindWebEngine const* engine, char* buf, size_t cap)
{
    return run_on_engine_thread([&]() -> size_t {
        if (!engine)
            return copy_str_to_c_buf(""sv, buf, cap);
        if (auto doc = engine->traversable->active_document()) {
            ByteString const t = doc->title().to_utf8_but_should_be_ported_to_utf16().to_byte_string();
            if (!t.is_empty())
                return copy_str_to_c_buf(t.view(), buf, cap);
        }
        return copy_str_to_c_buf(engine->last_title.view(), buf, cap);
    });
}

extern "C" int32_t mind_web_engine_scroll_y(MindWebEngine const* engine)
{
    return run_on_engine_thread([&]() -> int32_t {
        if (!engine)
            return 0;
        return engine->traversable->viewport_scroll_offset().y().to_int();
    });
}

extern "C" int32_t mind_web_engine_content_height(MindWebEngine const* engine)
{
    return run_on_engine_thread([&]() -> int32_t {
        if (!engine)
            return 0;
        auto doc = engine->traversable->active_document();
        if (!doc)
            return engine->height;
        if (auto* elem = doc->document_element())
            return max<int32_t>(engine->height, elem->scroll_height());
        return engine->height;
    });
}

extern "C" int mind_web_engine_mouse_move(MindWebEngine* engine, int32_t x, int32_t y, uint32_t buttons, uint32_t modifiers)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine)
            return -1;
        Web::DevicePixelPoint const pt { x, y };
        (void)engine->page->handle_mousemove(pt, pt, buttons, translate_modifiers(modifiers));
        pump_engine(*engine, 8, false);
        return 0;
    });
}

extern "C" int mind_web_engine_mouse_button(
    MindWebEngine* engine,
    int32_t x,
    int32_t y,
    uint32_t button,
    int is_down,
    uint32_t modifiers)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine)
            return -1;
        uint32_t const btn = button == 0 ? static_cast<uint32_t>(MIND_WEB_MOUSE_LEFT) : button;
        if (is_down)
            engine->pressed_buttons |= btn;
        else
            engine->pressed_buttons &= ~btn;

        Web::DevicePixelPoint const pt { x, y };
        unsigned const mods = translate_modifiers(modifiers);
        if (is_down)
            (void)engine->page->handle_mousedown(pt, pt, btn, engine->pressed_buttons, mods, 1);
        else
            (void)engine->page->handle_mouseup(pt, pt, btn, engine->pressed_buttons, mods);

        pump_engine(*engine, 32, false);
        return 0;
    });
}

extern "C" int mind_web_engine_mouse_wheel(
    MindWebEngine* engine,
    int32_t x,
    int32_t y,
    int32_t wheel_delta_x,
    int32_t wheel_delta_y,
    uint32_t modifiers)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine)
            return -1;
        Web::DevicePixelPoint const pt { x, y };
        unsigned const mods = translate_modifiers(modifiers);
        auto const res = engine->page->handle_mousewheel(
            pt,
            pt,
            0,
            engine->pressed_buttons,
            mods,
            static_cast<double>(wheel_delta_x),
            static_cast<double>(wheel_delta_y),
            0.0,
            0.0);
        if (res != Web::EventResult::Cancelled) {
            if (auto win = engine->traversable->active_window())
                win->scroll_by(static_cast<double>(wheel_delta_x), static_cast<double>(wheel_delta_y), nullptr);
        }
        pump_engine(*engine, 16, false);
        return 0;
    });
}

extern "C" int mind_web_engine_key_event(
    MindWebEngine* engine,
    uint32_t mind_keycode,
    uint32_t unicode_codepoint,
    uint32_t modifiers,
    int is_down)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine)
            return -1;
        auto const key = translate_keycode(mind_keycode, unicode_codepoint);
        unsigned const mods = translate_modifiers(modifiers);
        if (is_down) {
            bool const insert_text = unicode_codepoint >= 0x20 && !(modifiers & (MIND_WEB_MOD_CTRL | MIND_WEB_MOD_ALT | MIND_WEB_MOD_SUPER));
            (void)engine->page->handle_keydown(key, mods, unicode_codepoint, false, insert_text);
        } else {
            (void)engine->page->handle_keyup(key, mods, unicode_codepoint, false);
        }
        pump_engine(*engine, 16, false);
        return 0;
    });
}

extern "C" int mind_web_engine_render_bgra(
    MindWebEngine* engine,
    uint8_t* dst_bgra,
    size_t dst_stride_bytes,
    int32_t width,
    int32_t height)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine || !dst_bgra || width <= 0 || height <= 0 || dst_stride_bytes < static_cast<size_t>(width) * 4uz)
            return -1;
        auto bmp_or_err = capture_page_bitmap(*engine, width, height);
        if (bmp_or_err.is_error())
            return -2;
        auto const& bmp = *bmp_or_err.value();

        for (int32_t y = 0; y < height; ++y) {
            uint8_t* dst = dst_bgra + static_cast<size_t>(y) * dst_stride_bytes;
            for (int32_t x = 0; x < width; ++x) {
                Gfx::Color const c = bmp.get_pixel(x, y);
                dst[x * 4 + 0] = c.blue();
                dst[x * 4 + 1] = c.green();
                dst[x * 4 + 2] = c.red();
                dst[x * 4 + 3] = 255;
            }
        }
        return 0;
    });
}

extern "C" int mind_web_engine_render_rgba(
    MindWebEngine* engine,
    uint8_t* dst_rgba,
    size_t dst_stride_bytes,
    int32_t width,
    int32_t height)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine || !dst_rgba || width <= 0 || height <= 0 || dst_stride_bytes < static_cast<size_t>(width) * 4uz)
            return -1;
        auto bmp_or_err = capture_page_bitmap(*engine, width, height);
        if (bmp_or_err.is_error())
            return -2;
        auto const& bmp = *bmp_or_err.value();

        for (int32_t y = 0; y < height; ++y) {
            uint8_t* dst = dst_rgba + static_cast<size_t>(y) * dst_stride_bytes;
            for (int32_t x = 0; x < width; ++x) {
                Gfx::Color const c = bmp.get_pixel(x, y);
                dst[x * 4 + 0] = c.red();
                dst[x * 4 + 1] = c.green();
                dst[x * 4 + 2] = c.blue();
                dst[x * 4 + 3] = 255;
            }
        }
        return 0;
    });
}

extern "C" int mind_web_engine_render_png_buffer(
    MindWebEngine* engine,
    uint8_t** out_png_malloc,
    size_t* out_png_len)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine || !out_png_malloc || !out_png_len)
            return -1;
        *out_png_malloc = nullptr;
        *out_png_len = 0;

        auto bmp_or_err = capture_page_bitmap(*engine, engine->width, engine->height);
        if (bmp_or_err.is_error())
            return -2;
        auto png_or_err = Gfx::PNGWriter::encode(*bmp_or_err.value());
        if (png_or_err.is_error() || png_or_err.value().is_empty())
            return -3;

        auto const& png = png_or_err.value();
        auto* buf = static_cast<uint8_t*>(malloc(png.size()));
        if (!buf)
            return -4;
        memcpy(buf, png.data(), png.size());
        *out_png_malloc = buf;
        *out_png_len = png.size();
        return 0;
    });
}

extern "C" int mind_web_engine_render_png_file(MindWebEngine* engine, char const* output_path)
{
    return run_on_engine_thread([&]() -> int {
        if (!engine || !output_path || output_path[0] == '\0')
            return -1;
        uint8_t* png_bytes = nullptr;
        size_t png_len = 0;
        int const rc = mind_web_engine_render_png_buffer(engine, &png_bytes, &png_len);
        if (rc != 0 || !png_bytes)
            return rc != 0 ? rc : -2;
        ScopeGuard free_png = [&] { free(png_bytes); };

        FILE* fp = fopen(output_path, "wb");
        if (!fp)
            return -5;
        size_t const written = fwrite(png_bytes, 1, png_len, fp);
        int const close_rc = fclose(fp);
        if (written != png_len || close_rc != 0)
            return -6;
        return 0;
    });
}

namespace Media::FFmpeg {

ErrorOr<NonnullOwnPtr<FFmpegAudioConverter>> FFmpegAudioConverter::try_create()
{
    return Error::from_string_literal("FFmpeg audio converter disabled on MIND Core");
}

ErrorOr<void> FFmpegAudioConverter::set_output_sample_specification(Audio::SampleSpecification)
{
    return Error::from_string_literal("FFmpeg audio converter disabled on MIND Core");
}

ErrorOr<void> FFmpegAudioConverter::push_block(AudioBlock const&)
{
    return Error::from_string_literal("FFmpeg audio converter disabled on MIND Core");
}

DecoderErrorOr<void> FFmpegAudioConverter::retrieve_block(AudioBlock&)
{
    return DecoderError::with_description(DecoderErrorCategory::NotImplemented, "FFmpeg audio converter disabled on MIND Core"sv);
}

void FFmpegAudioConverter::signal_end_of_stream() { }
void FFmpegAudioConverter::flush() { }
FFmpegAudioConverter::~FFmpegAudioConverter() = default;

DecoderErrorOr<NonnullOwnPtr<FFmpegAudioDecoder>> FFmpegAudioDecoder::try_create(
    CodecID,
    Audio::SampleSpecification const&,
    ReadonlyBytes)
{
    return DecoderError::with_description(DecoderErrorCategory::NotImplemented, "FFmpeg audio decoder disabled on MIND Core"sv);
}

FFmpegAudioDecoder::~FFmpegAudioDecoder() = default;
DecoderErrorOr<void> FFmpegAudioDecoder::receive_coded_data(CodedFrame const&)
{
    return DecoderError::with_description(DecoderErrorCategory::NotImplemented, "FFmpeg audio decoder disabled on MIND Core"sv);
}
void FFmpegAudioDecoder::signal_end_of_stream() { }
DecoderErrorOr<void> FFmpegAudioDecoder::write_next_block(AudioBlock&)
{
    return DecoderError::with_description(DecoderErrorCategory::NotImplemented, "FFmpeg audio decoder disabled on MIND Core"sv);
}
void FFmpegAudioDecoder::flush() { }

DecoderErrorOr<NonnullOwnPtr<FFmpegAudioEncoder>> FFmpegAudioEncoder::try_create(
    CodecID,
    Audio::SampleSpecification const&,
    int)
{
    return DecoderError::with_description(DecoderErrorCategory::NotImplemented, "FFmpeg audio encoder disabled on MIND Core"sv);
}

FFmpegAudioEncoder::~FFmpegAudioEncoder() = default;

DecoderErrorOr<void> FFmpegAudioEncoder::receive_pcm_data(AK::Duration, AudioBlock const&)
{
    return DecoderError::with_description(DecoderErrorCategory::NotImplemented, "FFmpeg audio encoder disabled on MIND Core"sv);
}

DecoderErrorOr<bool> FFmpegAudioEncoder::write_next_packet(Packet&)
{
    return DecoderError::with_description(DecoderErrorCategory::NotImplemented, "FFmpeg audio encoder disabled on MIND Core"sv);
}

} // namespace Media::FFmpeg
