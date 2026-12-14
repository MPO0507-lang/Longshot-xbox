// The pipeline state list's version 2 records are the same on every GPU (vk_draw.cpp, vk_texture.cpp, vk_shader.cpp,
// vk_formats.cpp, cut) on two made-up GPUs: A samples ASTC and has mesh shaders, B decodes ASTC and runs mesh programs as
// the compute fallback. Targets mapped as a draw maps them; mesh records equal; v1 and v2 lists read (HOS_SCENE_RGBA16F).

#define VK_NO_PROTOTYPES
#include <vulkan/vulkan_core.h>
#include "check.h"
#include "gpu/render/rx_nvn.h"
#include "gpu/vk/draw_key.h"
#include "std_all.h"
#include <iterator>
#include <mutex>
#include "gpu/vk/compat/longshot_env.h"
#include "settings_stand_in.h"
bool gpu_b = false;
bool supports_555 = true;
static unsigned format_queries, r5_queries, storage_decodes, view_requests;
static unsigned defaults_requests;
static bool reject_storage;
struct { void* physical = (void*)1; bool maintenance5 = false; } dev;
static void vkGetPhysicalDeviceFormatProperties(void*, VkFormat f, VkFormatProperties* p) {
    ++format_queries;
    *p = {};
    if (f == VK_FORMAT_R5G5B5A1_UNORM_PACK16 && !supports_555) return;
    const bool astc = f >= VK_FORMAT_ASTC_4x4_UNORM_BLOCK && f <= VK_FORMAT_ASTC_12x12_SRGB_BLOCK;
    if (astc) { if (!gpu_b) p->optimalTilingFeatures = VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT; return; }
    p->optimalTilingFeatures = VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT | VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BIT |
                               VK_FORMAT_FEATURE_DEPTH_STENCIL_ATTACHMENT_BIT | VK_FORMAT_FEATURE_STORAGE_IMAGE_BIT;
}
static VkFormatProperties format_props(VkFormat f) {
    VkFormatProperties p;
    vkGetPhysicalDeviceFormatProperties(nullptr, f, &p);
    if (reject_storage) p.optimalTilingFeatures &= ~VK_FORMAT_FEATURE_STORAGE_IMAGE_BIT;
    return p;
}
struct VkFormatInfo { VkFormat format; bool astc; int block_w, block_h; };
static unsigned astc_queries;
namespace { int astc_native() { ++astc_queries; VkFormatProperties p; vkGetPhysicalDeviceFormatProperties(nullptr, VK_FORMAT_ASTC_4x4_UNORM_BLOCK, &p);
    return p.optimalTilingFeatures & VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT; } }
enum class ViewUse { Sample, Attachment, Storage };
struct Texture {
    int nvn_format = 0;
    nvn_texdesc d{};
    VkFormat format = VK_FORMAT_UNDEFINED;
    VkFormat sampled_format = VK_FORMAT_UNDEFINED;
    bool astc = false, bc = false;
    uint8_t widened_from = UINT8_MAX;
    uint32_t widened_alpha = 0;
};
struct Stage { VkShaderStageFlagBits vk_stage; };
struct Program {
    bool mesh = false, fallback = false;
    VkPrimitiveTopology fallback_topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST;
    std::vector<Stage> stages;
    struct Answer { uint16_t stage, desc; uint8_t type; bool image = false; };
    std::vector<Answer> answers;
    uint64_t variant = 0;
};
namespace Shader { enum class AttributeType : uint8_t { Float, SignedInt, UnsignedInt, Disabled }; }
#include "cut/portable_astc.inc"
namespace {
#include "cut/portable_r5g5.inc"
}
#ifdef LS_NVN_PARITY
extern "C" nvn_vk_format_fn hos_nvn_replay_format;
extern "C" nvn_view_format_fn hos_nvn_replay_view_format;
extern "C" nvn_image_storage_fn hos_nvn_image_storage;
extern "C" const nvn_view_defaults hos_nvn_replay_view_defaults;
extern "C" nvn_texture_answer_fn hos_nvn_replay_texture_answer;
extern "C" nvn_portable_answers_fn hos_nvn_portable_answers;
static bool rust = true;
static const nvn_view_defaults* transfer_view_defaults() {
    ++defaults_requests;
    return rust ? &hos_nvn_replay_view_defaults : nullptr;
}
static nvn_portable_answers_fn* transfer_portable_answers() { return rust ? hos_nvn_portable_answers : nullptr; }
static nvn_texture_answer_fn* transfer_texture_answer() { return rust ? hos_nvn_replay_texture_answer : nullptr; }
static nvn_vk_format_fn* transfer_format() { return rust ? hos_nvn_replay_format : nullptr; }
static nvn_view_format_fn* transfer_view_format() { ++view_requests; return rust ? hos_nvn_replay_view_format : nullptr; }
static nvn_image_storage_fn* transfer_image_storage() {
    if (!rust) return nullptr;
    ++storage_decodes;
    return hos_nvn_image_storage;
}
#else
static const nvn_view_defaults* transfer_view_defaults() { ++defaults_requests; return nullptr; }
static nvn_image_storage_fn* transfer_image_storage() { return nullptr; }
static nvn_portable_answers_fn* transfer_portable_answers() { return nullptr; }
static nvn_vk_format_fn* transfer_format() { return nullptr; }
static nvn_texture_answer_fn* transfer_texture_answer() { return nullptr; }
static nvn_view_format_fn* transfer_view_format() { ++view_requests; return nullptr; }
#endif
#include "cut/portable_formats.inc"
namespace Shader {
enum class TextureType { Color1D, ColorArray1D, Color2D, ColorArray2D, Color3D, ColorCube, ColorArrayCube, Buffer, Color2DRect };
}
namespace {
uint32_t slot_version = 1, lookups;
bool replace_after_read;
nvn_texture_slot current_slot{};
auto& current_texture = current_slot.t;
auto& current_view = current_slot.v;
uint32_t texture_slot_version(int) { return slot_version; }
nvn_texture_slot* texture_slot(int id, const uint64_t*) {
    ++lookups;
    return id == 65 ? &current_slot : nullptr;
}
// Model the registration changing as soon as the reader releases reg_mu.
struct RegistrationLock {
    void lock() {}
    void unlock() {
        if (!replace_after_read) return;
        replace_after_read = false;
        current_view.set_format = current_view.set_target = 1;
        current_view.format = NVN_FORMAT_R32UI;
        current_view.target = NVN_TEXTURE_TARGET_BUFFER;
        ++slot_version;
    }
} reg_mu;
#include "cut/portable_answer_source.inc"
#include "cut/portable_texture_answers.inc"

TEST_CASE("a shader answer selects the same fields as a full registration snapshot") {
    current_slot = {};
    current_slot.ok = 1;
    current_texture.d.target = NVN_TEXTURE_TARGET_3D;
    current_texture.d.format = NVN_FORMAT_RGBA8;
    current_view.target = NVN_TEXTURE_TARGET_BUFFER;
    current_view.format = NVN_FORMAT_R32UI;
    unsigned full_lookups = 0, compact_lookups = 0;
    size_t full_bytes = 0, compact_bytes = 0;
    for (unsigned flags = 0; flags < 8; ++flags) {
        current_slot.has_view = flags & 1;
        current_view.set_target = (flags >> 1) & 1;
        current_view.set_format = (flags >> 2) & 1;
        nvn_tex t;
        nvn_view v;
        bool has_view = false;
        lookups = 0;
        REQUIRE(texture_of(65, &t, &v, &has_view));
        full_lookups += lookups;
        full_bytes += sizeof t + sizeof v + sizeof has_view;
        int target, format;
        lookups = 0;
        REQUIRE(texture_answer_source(65, &target, &format));
        compact_lookups += lookups;
        compact_bytes += sizeof target + sizeof format;
        CHECK(target == (has_view && v.set_target ? v.target : t.d.target));
        CHECK(format == (has_view && v.set_format ? v.format : t.d.format));
    }
    CHECK((full_lookups == 8 && compact_lookups == 8));
    CHECK((full_bytes == 8 * 145 && compact_bytes == 8 * 8));
    std::printf("texture answer lookups %u -> %u, requested output bytes %zu -> %zu\n",
                full_lookups, compact_lookups, full_bytes, compact_bytes);
}

TEST_CASE("a shader answer tracks one slot across a re-registration") {
    using T = Shader::TextureType;
    constexpr uint32_t handle = 0x9a000041;
    current_slot.ok = current_slot.has_view = 1;
    current_texture.d.target = NVN_TEXTURE_TARGET_3D;
    current_texture.d.format = NVN_FORMAT_RGBA8;
    current_view = {};
    ++slot_version;
    replace_after_read = true;
    lookups = 0;
    const auto first = texture_answer(handle);
    CHECK(first == uint8_t(T::Color3D));
    CHECK(lookups == 1);
    CHECK(texture_answer(handle) == (uint8_t(T::Buffer) | 0x80));
    CHECK(lookups == 2);
    CHECK(texture_answer(65) == (uint8_t(T::Buffer) | 0x80));
    CHECK(texture_answer(0) == 0xff);
    CHECK(lookups == 2);
    CHECK(texture_answer(11) == uint8_t(T::Color2D));
    CHECK(!handle_is_integer(11));
    CHECK(handle_texture_type(0) == T::Color2D);
    astc_queries = 0;
    current_view.format = 0x79;
    CHECK(handle_texture_type(handle) == T::Buffer);
    CHECK(astc_queries == 0);
    CHECK(!handle_is_integer(handle));
    CHECK(astc_queries == 1);
}

#ifdef LS_NVN_PARITY
TEST_CASE("shader types and integer bits match the C++ rule including independent view overrides") {
    current_slot.ok = current_slot.has_view = 1;
    for (int target = -1; target <= 11; ++target) {
        for (int vk = 0; vk < 256; ++vk) {
            const int expected = uint8_t(texture_type(target)) | (texture_integer(VkFormat(vk)) ? 0x80 : 0);
            CHECK(hos_nvn_replay_texture_answer(target, vk) == expected);
        }
    }
    for (unsigned flags = 0; flags < 8; ++flags) {
        gpu_b = flags & 1;
        current_texture.d.target = NVN_TEXTURE_TARGET_3D;
        current_texture.d.format = NVN_FORMAT_RGBA8;
        current_view.set_target = (flags >> 1) & 1;
        current_view.set_format = (flags >> 2) & 1;
        for (int id = 0; id < 256; ++id) {
            current_view.target = id % 12;
            current_view.format = id;
            rust = false;
            ++slot_version;
            const auto cpp = texture_answer(65);
            rust = true;
            ++slot_version;
            CHECK(texture_answer(65) == cpp);
        }
    }
    gpu_b = false;
}
#endif
} // namespace
#include "cut/portable_scene_view.inc"
#include "cut/portable_texture.inc"
static unsigned answer_copies;
#include "cut/portable_answers.inc"
namespace {
#include "cut/portable_generated.inc"
}
#include "cut/portable_shaders.inc"
#include "cut/key_targets.inc"
;
#include "cut/portable_types.inc"
constexpr VkPrimitiveTopology kMeshDrawTopology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST;
#include "cut/portable_topology.inc"
#include "cut/state_targets_ok.inc"
#include "cut/state_recs.inc"
#include "cut/portable_states.inc"
#include "cut/state_list_read.inc"
static VkFormat drawn(int tex_nvn, int view_nvn) {
    const VkFormatInfo fi = vk_format(tex_nvn);
    if (fi.format == VK_FORMAT_UNDEFINED) return VK_FORMAT_UNDEFINED;
    int from = 0;
    const VkFormat image = image_format_of(widened(fi.format, &from), fi.astc);
    return view_format_of(image, fi.astc, false, view_nvn, ViewUse::Attachment, VK_FORMAT_UNDEFINED);
}
static Program mesh_program(bool fallback) {
    Program p;
    p.mesh = !fallback, p.fallback = fallback, p.fallback_topology = VK_PRIMITIVE_TOPOLOGY_POINT_LIST;
    p.stages = fallback ? std::vector<Stage>{{VK_SHADER_STAGE_COMPUTE_BIT}, {VK_SHADER_STAGE_COMPUTE_BIT}, {VK_SHADER_STAGE_VERTEX_BIT},
                                             {VK_SHADER_STAGE_FRAGMENT_BIT}}
                        : std::vector<Stage>{{VK_SHADER_STAGE_TASK_BIT_EXT}, {VK_SHADER_STAGE_MESH_BIT_EXT}, {VK_SHADER_STAGE_FRAGMENT_BIT}};
    const uint16_t frag = fallback ? 3 : 2;
    p.answers = {{1, 0, 1}, {frag, 0, 2}, {frag, 1, 0x81}, {frag, 2, 0, true}};
    p.variant = answers_hash(p);
    return p;
}
static uint32_t pack(const Program::Answer& a) { return (uint32_t)a.stage << 28 | (uint32_t)a.desc << 12 | (a.image ? 1u : 0u) << 8 | a.type; }
static StateRec2 record2(const Program& p) {
    StateRec2 r{};
    r.code[0] = 0x11, r.code[1] = 0x22, r.code[2] = 0x33;
    r.mesh = 1, r.topo = kMeshDrawTopology, r.n = 2, r.samples = 1, r.has_depth = 1, r.depth_nvn = NVN_FORMAT_DEPTH24_STENCIL8;
    r.color_nvn[0] = r.view_nvn[0] = NVN_FORMAT_R11G11B10F;
    r.color_nvn[1] = r.view_nvn[1] = 0x79;
    r.nanswers = (uint32_t)p.answers.size();
    r.variant = portable_variant_words(p, r.answers);
    return r;
}
static Program a, b;
static StateRec2 ra;
static StateRec v1, native;

TEST_CASE("portable shader answers preserve the native key and renumber only after a generated vertex stage") {
#ifdef LS_NVN_PARITY
    rust = true;
#endif
    for (int vertex : {-2, -1, 0, 1, 2}) {
        Program p;
        p.fallback = vertex != -2;
        p.stages.resize(4);
        if (!p.fallback) p.stages[0].vk_stage = VK_SHADER_STAGE_VERTEX_BIT;
        if (vertex >= 0) p.stages[vertex].vk_stage = VK_SHADER_STAGE_VERTEX_BIT;
        p.variant = 0x1234567887654321ull;   // native and a fallback without a generated vertex keep the stored key
        for (unsigned count : {0u, 1u, 8u, 24u, 25u, 257u}) {
            p.answers.clear();
            for (unsigned i = 0; i < count; ++i) {
                const auto stage = uint16_t(i == 7 ? 0xffffu : i % 19);
                p.answers.push_back({stage, uint16_t(0xffffu - i), uint8_t(137 * i + 193), (i & 1) != 0});
            }
            const auto prior = answers_portable(p);
#ifdef LS_NVN_PARITY
            rust = false;
            const auto native_key = answers_hash(p);
#endif
            const auto want = vertex < 0 ? p.variant : answers_hash_of(prior);
#ifdef LS_NVN_PARITY
            rust = true;
            CHECK(answers_hash(p) == native_key);
            CHECK(answers_hash_of(p.answers) == native_key);
#endif
            CHECK(portable_variant(p) == want);
            if (count > 24) continue;
            uint32_t words[26];
            std::fill_n(words, 26, 0xccccccccu);
            CHECK(portable_variant_words(p, words + 1) == want);
            CHECK(words[0] == 0xccccccccu);
            for (unsigned i = 0; i < count; ++i) CHECK(words[i + 1] == pack(prior[i]));
            for (unsigned i = count + 1; i < 26; ++i) CHECK(words[i] == 0xccccccccu);
        }
    }
}

// The old vector overload made a temporary Program just to call answers_hash.
static uint64_t previous_answers_hash(const std::vector<Program::Answer>& answers) {
    Program q;
    ++answer_copies;
    q.answers = answers;
    return answers_hash(q);
}

TEST_CASE("a fallback pipeline key and its packed answers share one translation") {
#ifdef LS_NVN_PARITY
    rust = false;
#endif
    const auto p = mesh_program(true);
    answer_copies = 0;
    const auto key = previous_answers_hash(answers_portable(p));
    const auto prior = answers_portable(p);
    const unsigned before = answer_copies;
    answer_copies = 0;
#ifdef LS_NVN_PARITY
    rust = true;
#endif
    const auto rec = record2(p);
    CHECK(rec.variant == key);
    for (size_t i = 0; i < prior.size(); ++i) CHECK(rec.answers[i] == pack(prior[i]));
    std::printf("fallback answer vector copies: %u before, %u now\n", before, answer_copies);
    CHECK(before == 3);
#ifdef LS_NVN_PARITY
    CHECK(answer_copies == 0);
#else
    CHECK(answer_copies == 1);
#endif
}

TEST_CASE("image storage preserves normalized formats and the alpha bytes of all widened RGB formats") {
#ifdef LS_NVN_PARITY
    rust = true;
#endif
    unsigned widened_formats = 0;
    for (unsigned id = 0; id <= 256; ++id) {
        const auto raw = id == 256 ? VK_FORMAT_A1B5G5R5_UNORM_PACK16_KHR : VkFormat(id);
        int from = 0;
        const auto wide = widened(raw, &from);
        for (bool decoded : {false, true}) {
            Texture tex;
            tex.d.format = tex.nvn_format = NVN_FORMAT_RGBA8;
            storage_decodes = 0;
            init_image_storage(tex, raw, decoded);
            CHECK(tex.format == image_format_of(wide, decoded));
            const auto expansion = texel_expansion(tex);
            REQUIRE(expansion.from == from);
            CHECK(expansion.alpha == widen_alpha(raw));
#ifdef LS_NVN_PARITY
            CHECK(storage_decodes == 1);
#endif
            if (!from || decoded) continue;
            ++widened_formats;
            const int to = from * 4 / 3;
            uint8_t src[24], actual[33]{}, expected[33]{};
            for (int i = 0; i < 2 * from; ++i) src[i] = uint8_t(137 * i + 193);
            widen_rows(expected, src, 2, from, to, widen_alpha(raw));
            widen_rows(actual, src, 2, expansion.from, to, expansion.alpha);
            CHECK(std::memcmp(expected, actual, sizeof expected) == 0);
        }
    }
    CHECK(widened_formats == 12);
}

TEST_CASE("storage fallback preserves the capability check and the original format class") {
    unsigned queried = 0, selected = 0;
    for (bool reject : {false, true}) {
        reject_storage = reject;
        for (unsigned i = 0; i <= 256; ++i) {
            const auto f = i == 256 ? VK_FORMAT_A1B5G5R5_UNORM_PACK16_KHR : VkFormat(i);
#ifdef LS_NVN_PARITY
            rust = false;
#endif
            const auto ref = storage_view_format(f);
            const auto linear = linear_twin(f);
            const bool supported = format_props(linear).optimalTilingFeatures & VK_FORMAT_FEATURE_STORAGE_IMAGE_BIT;
#ifdef LS_NVN_PARITY
            rust = true;
#endif
            format_queries = defaults_requests = 0;
            CHECK(storage_view_format(f) == ref);
            CHECK(format_queries == 1);
            CHECK(defaults_requests == unsigned(!supported && uint32_t(linear) < 256));
            queried += format_queries;
            selected += defaults_requests;
        }
    }
    defaults_requests = 0;
    CHECK(view_format_of(VK_FORMAT_UNDEFINED, false, false, NVN_FORMAT_RGBA8, ViewUse::Storage,
                         VK_FORMAT_R16_UINT) == VK_FORMAT_R16_UINT);
    CHECK(view_format_of(VK_FORMAT_BC3_UNORM_BLOCK, true, true, NVN_FORMAT_RGBA8, ViewUse::Storage,
                         VK_FORMAT_R16_UINT) == VK_FORMAT_UNDEFINED);
    CHECK(defaults_requests == 0);
    reject_storage = false;
    std::printf("storage feature checks %u, fallback table requests %u\n", queried, selected);
}

#ifdef LS_NVN_PARITY
TEST_CASE("override views preserve the guest swizzle and the original format's missing channels") {
    for (int channels : {-1, 0, 1, 2, 3, 4, 5}) {
        for (unsigned a = 0; a <= 255; ++a) {
            const unsigned sw[4]{a, a ^ 1u, a % 6, UINT32_MAX};
            rust = false;
            const auto ref = pack_components(sw, channels);
            rust = true;
            defaults_requests = 0;
            const auto got = pack_components(sw, channels);
            CHECK((got.r == ref.r && got.g == ref.g && got.b == ref.b && got.a == ref.a));
            CHECK(defaults_requests == unsigned(unsigned(channels) <= 4));
        }
    }
}
#endif

TEST_CASE("same-format samples retain sRGB and RGB type while aliases use the requested view") {
#ifdef LS_NVN_PARITY
    rust = true;
#endif
    unsigned old_views = 0, cached_views = 0, old_probes = 0, cached_probes = 0;
    for (unsigned flags = 0; flags < 8; ++flags) {
        gpu_b = flags & 1;
        dev.maintenance5 = flags & 2;
        supports_555 = flags & 4;
        dev.physical = supports_555 ? (void*)1 : (void*)2;
        for (int id = 1; id <= 257; ++id) {
            const auto source = vk_format(id);
            if (source.format == VK_FORMAT_UNDEFINED) continue;
            Texture tex;
            tex.d.format = tex.nvn_format = id;
            tex.astc = source.astc;
            init_image_storage(tex, source.format, tex.astc);
            view_requests = astc_queries = r5_queries = 0;
            const auto original = view_format_of(tex.format, tex.astc, false, id, ViewUse::Sample, VK_FORMAT_UNDEFINED);
            old_views += view_requests;
            old_probes += astc_queries + r5_queries;
            view_requests = astc_queries = r5_queries = 0;
            CHECK(texture_view_format(tex, id, ViewUse::Sample, VK_FORMAT_UNDEFINED) == original);
            cached_views += view_requests;
            cached_probes += astc_queries + r5_queries;
            const auto compare = [&](int nf, ViewUse use) {
                const auto ref = view_format_of(tex.format, tex.astc, tex.bc, nf, use, VK_FORMAT_UNDEFINED);
                view_requests = 0;
                CHECK(texture_view_format(tex, nf, use, VK_FORMAT_UNDEFINED) == ref);
                CHECK(view_requests == 1);
            };
            compare(id ^ 1, ViewUse::Sample);
            compare(id, ViewUse::Attachment);
            compare(id, ViewUse::Storage);
            if (tex.astc) {
                tex.bc = true;
                for (auto bc : {VK_FORMAT_BC1_RGBA_UNORM_BLOCK, VK_FORMAT_BC5_UNORM_BLOCK,
                                VK_FORMAT_BC3_UNORM_BLOCK, VK_FORMAT_BC7_UNORM_BLOCK}) {
                    tex.format = bc;
                    compare(id, ViewUse::Sample);
                }
            }
        }
    }
    gpu_b = false, supports_555 = true, dev.maintenance5 = false, dev.physical = (void*)1;
    std::printf("same-format sample decoder requests %u -> %u, capability requests %u -> %u\n",
                old_views, cached_views, old_probes, cached_probes);
    CHECK((old_views && old_probes && !cached_views && !cached_probes));
}

TEST_CASE("raw upload and writeback reuse creation metadata without new format probes") {
#ifdef LS_NVN_PARITY
    rust = true;
#endif
    // Prime the real cached 555 query on the first device.
    REQUIRE(vk_format(NVN_FORMAT_A1BGR5).format == VK_FORMAT_R5G5B5A1_UNORM_PACK16);
    unsigned old_probes = 0, cached_probes = 0;
    for (unsigned flags = 0; flags < 8; ++flags) {
        gpu_b = flags & 1;
        dev.maintenance5 = flags & 2;
        supports_555 = flags & 4;
        dev.physical = supports_555 ? (void*)1 : (void*)2;
        for (int id = -2; id <= 257; ++id) {
            Texture tex;
            tex.format = VK_FORMAT_R8G8B8_UINT;
            tex.d.format = tex.nvn_format = id;
            format_queries = astc_queries = r5_queries = storage_decodes = 0;
            int from = 0;
            const auto source = tex.d.format ? vk_format_cpp(id).format : tex.format;
            widened(source, &from);
            const auto format = format_queries, astc = astc_queries, r5 = r5_queries;
            format_queries = astc_queries = r5_queries = 0;
            const auto uncached = texel_expansion(tex);
            CHECK((uncached.from == from && uncached.alpha == widen_alpha(source)));
            CHECK((format_queries == format && astc_queries == astc && r5_queries == r5));
            CHECK(storage_decodes == 0);
            if (!id || source == VK_FORMAT_UNDEFINED) continue;
            astc_queries = r5_queries = 0;
            for (int read = 0; read < 3; ++read) {
                int width = 0;
                widened(vk_format_cpp(id).format, &width);
                CHECK(width == from);
            }
            old_probes += astc_queries + r5_queries;
            format_queries = astc_queries = r5_queries = 0;
            init_image_storage(tex, source, false);
            // An image's backing format may change, its guest RGB encoding may not.
            tex.format = VK_FORMAT_BC3_UNORM_BLOCK;
            for (int read = 0; read < 3; ++read) {
                const auto cached = texel_expansion(tex);
                CHECK((cached.from == from && cached.alpha == uncached.alpha));
            }
            cached_probes += astc_queries + r5_queries;
            CHECK(format_queries == 0);
#ifdef LS_NVN_PARITY
            CHECK(storage_decodes == 1);
#endif
        }
    }
    std::printf("capability requests for three source-width lookups per created texture: %u -> %u\n", old_probes, cached_probes);
    CHECK((old_probes > 0 && !cached_probes));
    // Without a guest format the renderer uses the supplied Vulkan format.
    Texture tex;
    tex.d.format = 0;
    tex.nvn_format = 0x79;
    format_queries = astc_queries = r5_queries = storage_decodes = 0;
    for (unsigned vk = 0; vk < 256; ++vk) {
        tex.format = VkFormat(vk);
        int from = 0;
        widened(tex.format, &from);
        const auto expansion = texel_expansion(tex);
        CHECK((expansion.from == from && expansion.alpha == widen_alpha(tex.format)));
    }
    CHECK((!format_queries && !astc_queries && !r5_queries && !storage_decodes));
    gpu_b = false, supports_555 = true, dev.maintenance5 = false, dev.physical = (void*)1;
}

#ifdef LS_NVN_PARITY
TEST_CASE("NVN image formats match the renderer for all device choices") {
    // Prime the real cached 555 query on the first device.
    REQUIRE(vk_format(NVN_FORMAT_A1BGR5).format == VK_FORMAT_R5G5B5A1_UNORM_PACK16);
    for (unsigned flags = 0; flags < 8; ++flags) {
        gpu_b = flags & 1;
        dev.maintenance5 = flags & 2;
        supports_555 = flags & 4;
        dev.physical = supports_555 ? (void*)1 : (void*)2;
        for (int id = -1; id < 256; ++id) {
            INFO("NVN format " << id << " device flags " << flags);
            const auto cpp = vk_format_cpp(id), rust = vk_format(id);
            CHECK(cpp.format == rust.format);
            CHECK(cpp.astc == rust.astc);
            CHECK(cpp.block_w == rust.block_w);
            CHECK(cpp.block_h == rust.block_h);
        }
        CHECK((vk_format(NVN_FORMAT_A1BGR5).format != VK_FORMAT_UNDEFINED) == supports_555);
    }
    gpu_b = false;
    dev.maintenance5 = false;
}
#endif

TEST_CASE("pipeline attachment decisions on repeated ASTC formats") {
    for (bool decoded : {false, true}) {
        gpu_b = decoded;
        astc_queries = 0;
        for (int id = 0x79; id <= 0x94; ++id) {
            const auto expected = !decoded ? VK_FORMAT_UNDEFINED :
                id >= 0x87 ? VK_FORMAT_R8G8B8A8_SRGB : VK_FORMAT_R8G8B8A8_UNORM;
            CHECK(attachment_format(id, id) == expected);
        }
        CHECK(astc_queries == (transfer_view_format() ? 28u : 56u));
    }
    gpu_b = false;
}

#ifdef LS_NVN_PARITY
TEST_CASE("live views and prepared targets agree with the C++ format decisions") {
    for (unsigned flags = 0; flags < 8; ++flags) {
        gpu_b = flags & 1;
        dev.maintenance5 = flags & 2;
        supports_555 = flags & 4;
        dev.physical = supports_555 ? (void*)1 : (void*)2;
        for (int view = -1; view <= 0x9d; ++view) {
            INFO("view " << view << " flags " << flags);
            for (int tex = -1; tex <= 0x9d; ++tex) {
                INFO("texture " << tex);
                rust = false;
                const auto ref = attachment_format(tex, view);
                rust = true;
                CHECK(attachment_format(tex, view) == ref);
            }
            for (auto image : {VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_D24_UNORM_S8_UINT,
                               VK_FORMAT_BC1_RGBA_SRGB_BLOCK, VK_FORMAT_BC3_UNORM_BLOCK,
                               VK_FORMAT_BC5_UNORM_BLOCK, VK_FORMAT_BC7_SRGB_BLOCK, VK_FORMAT_ASTC_4x4_UNORM_BLOCK}) {
                for (auto use : {ViewUse::Sample, ViewUse::Attachment, ViewUse::Storage}) {
                    for (int kind = 0; kind < 4; ++kind) {
                        INFO("image " << image << " use " << int(use) << " kind " << kind);
                        const bool decoded = kind & 1, bc = kind & 2;
                        const auto force = (view & 1) ? VK_FORMAT_R32_UINT : VK_FORMAT_UNDEFINED;
                        rust = false;
                        const auto ref = view_choice(image, decoded, bc, view, use);
                        const auto format = view_format_of(image, decoded, bc, view, use, force);
                        rust = true;
                        const auto got = view_choice(image, decoded, bc, view, use);
                        CHECK(got.vk == ref.vk);
                        CHECK(got.widened_from == ref.widened_from);
                        CHECK(view_format_of(image, decoded, bc, view, use, force) == format);
                    }
                }
            }
        }
    }
    gpu_b = false;
    dev.maintenance5 = false;
}
#endif

TEST_CASE("targets, mesh records and v1 records are the same on both GPUs") {
    for (int b = 0; b < 2; b++) {
        gpu_b = b;
        for (int f = 0; f < 0x100; f++) CHECK(drawn(f, f) == attachment_format(f, f));
        CHECK(attachment_format(NVN_FORMAT_RGBA8, NVN_FORMAT_RGBA8_SRGB) == VK_FORMAT_R8G8B8A8_SRGB);
        CHECK(attachment_format(NVN_FORMAT_RGB8, NVN_FORMAT_RGB8) == VK_FORMAT_R8G8B8A8_UNORM);   // (widened)
        CHECK(attachment_format(NVN_FORMAT_DEPTH24_STENCIL8, NVN_FORMAT_DEPTH24_STENCIL8) == VK_FORMAT_D24_UNORM_S8_UINT);
    }
    gpu_b = false; CHECK(attachment_format(0x79, 0x79) == VK_FORMAT_UNDEFINED);
    gpu_b = true; CHECK(attachment_format(0x79, 0x79) == VK_FORMAT_R8G8B8A8_UNORM);
    a = mesh_program(false), b = mesh_program(true);
    CHECK(a.variant != b.variant);   // (each GPU's own variants differ: the stages are numbered differently)
    CHECK((portable_variant(a) == portable_variant(b) && portable_variant(a) == a.variant));
    ra = record2(a);
    const StateRec2 rb = record2(b);
    CHECK(std::memcmp(&ra, &rb, sizeof ra) == 0);
    for (const Program* p : {&a, &b}) {
        const std::vector<Program::Answer> here = answers_here(*p, answers_portable(*p));
        CHECK(here.size() == p->answers.size());
        for (size_t i = 0; i < here.size(); i++) CHECK((here[i].stage == p->answers[i].stage && here[i].desc == p->answers[i].desc));
        CHECK(answers_hash_of(here) == p->variant);
    }
    CHECK(pipeline_topology(a, (VkPrimitiveTopology)ra.topo) == VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST);
    CHECK(pipeline_topology(b, (VkPrimitiveTopology)ra.topo) == VK_PRIMITIVE_TOPOLOGY_POINT_LIST);
    for (int g = 0; g < 2; g++) {
        gpu_b = g;
        StateRec r{};
        CHECK(state_v2_resolve(ra, r));
        CHECK(r.color_format[0] == VK_FORMAT_B10G11R11_UFLOAT_PACK32);
        CHECK(r.color_format[1] == (g ? VK_FORMAT_R8G8B8A8_UNORM : VK_FORMAT_UNDEFINED));
        CHECK((r.depth_format == VK_FORMAT_D24_UNORM_S8_UINT && r.has_depth == 1 && r.n == 2));
        CHECK((r.variant == ra.variant && r.mesh == 1 && r.nanswers == 4));
        CHECK(r.color_types[0] == (uint8_t)Shader::AttributeType::Float);
    }
    { StateRec2 v = ra; v.n = 1; v.color_nvn[0] = v.view_nvn[0] = NVN_FORMAT_RGBA8UI; StateRec r{};
      CHECK((state_v2_resolve(v, r) && r.color_types[0] == (uint8_t)Shader::AttributeType::UnsignedInt)); }
    { StateRec2 v = ra; v.nanswers = 25; StateRec r; CHECK(!state_v2_resolve(v, r)); v = ra; v.n = 9; CHECK(!state_v2_resolve(v, r)); }
    v1 = {};
    v1.code[0] = 0x11, v1.code[1] = 0x22, v1.code[2] = 0x33, v1.mesh = 1, v1.topo = VK_PRIMITIVE_TOPOLOGY_POINT_LIST, v1.samples = 1;
    v1.variant = b.variant, v1.nanswers = 4;
    for (size_t i = 0; i < 4; i++) v1.answers[i] = pack(b.answers[i]);
    native = v1;
    native.topo = kMeshDrawTopology, native.variant = a.variant;
    for (size_t i = 0; i < 4; i++) native.answers[i] = pack(a.answers[i]);
    { StateRec r = v1; CHECK((state_v1_portable(r) && std::memcmp(&r, &native, sizeof r) == 0)); }
    { StateRec r = native; CHECK((state_v1_portable(r) && std::memcmp(&r, &native, sizeof r) == 0)); }   // (A's: as it is)
    { StateRec r = v1; r.nanswers = 0; CHECK(!state_v1_portable(r)); }   // (its answers left out: cannot be told)
}

TEST_CASE("lists of each version through the reader") {
    TempDir tmp;
    const std::string dir = tmp.path.string();
    const struct { const char* env; int hdr, tone; bool promoted; } runs[] = {{nullptr, 2, 1, true}, {"on", 2, 1, true}, {"0", 2, 1, false},
        {"false", 2, 1, false}, {" OFF ", 2, 1, false}, {"no", 2, 1, false}, {nullptr, 1, 1, false}, {nullptr, 2, 0, false}};
    for (const auto& [env, hdr, tone, promoted] : runs) {
    CAPTURE(env);
    CAPTURE(hdr);
    CAPTURE(tone);
    ScopedEnv scene("HOS_SCENE_RGBA16F", env);
    {
        FILE* f = std::fopen((dir + "/v2.bin").c_str(), "wb");
        const uint32_t size = sizeof(StateRec2);
        std::fwrite(kStateMagic2, 8, 1, f), std::fwrite(&size, 4, 1, f), std::fwrite(&ra, sizeof ra, 1, f);
        StateRec2 bad = ra; bad.nquestions = 99; std::fwrite(&bad, sizeof bad, 1, f);
        std::fclose(f);
        int version = 0;
        gpu_b = true;
        mkwvk::test_settings().hdr = hdr, mkwvk::test_settings().hdr_tone_mapper = tone;
        const std::vector<StateRec> got = state_list_read(dir + "/v2.bin", &version);
        CHECK((version == 2 && got.size() == (promoted ? 2u : 1u)));
        StateRec packed{};
        CHECK(state_v2_resolve(ra, packed));
        CHECK(std::memcmp(&got[0], &packed, sizeof packed) == 0);
        if (promoted) {
            StateRec2 live = ra;
            live.color_nvn[0] = NVN_FORMAT_RGBX16F;
            StateRec wide{};
            CHECK(state_v2_resolve(live, wide));
            CHECK(wide.color_format[0] == VK_FORMAT_R16G16B16A16_SFLOAT);
            CHECK(std::memcmp(&got[1], &wide, sizeof wide) == 0);
            const auto key = [](const StateRec& r) {
                mkwvk::KeyInputs k{};
                k.prog = r.code[0], k.variant = r.variant, k.samples = r.samples, k.n = r.n;
                k.depth_format = r.depth_format;
                for (uint32_t i = 0; i < r.n; ++i) k.color_format[i] = r.color_format[i];
                return mkwvk::pipeline_key(k);
            };
            CHECK((key(got[1]) == key(wide) && key(got[0]) != key(wide)));
        }
        StateRec2 ms = ra; ms.samples = 4;
        f = std::fopen((dir + "/ms.bin").c_str(), "wb");
        std::fwrite(kStateMagic2, 8, 1, f), std::fwrite(&size, 4, 1, f), std::fwrite(&ms, sizeof ms, 1, f);
        std::fclose(f);
        const auto multisampled = state_list_read(dir + "/ms.bin");
        CHECK((multisampled.size() == 1 && multisampled[0].samples == 4));
        StateRec2 other = ra; other.n = 1; other.color_nvn[0] = other.view_nvn[0] = NVN_FORMAT_RGBA8;
        f = std::fopen((dir + "/other.bin").c_str(), "wb");
        std::fwrite(kStateMagic2, 8, 1, f), std::fwrite(&size, 4, 1, f), std::fwrite(&other, sizeof other, 1, f);
        std::fclose(f);
        StateRec unchanged{};
        CHECK(state_v2_resolve(other, unchanged));
        const auto unpromoted = state_list_read(dir + "/other.bin");
        CHECK((unpromoted.size() == 1 && std::memcmp(&unpromoted[0], &unchanged, sizeof unchanged) == 0));
    }
    {
        FILE* f = std::fopen((dir + "/v1.bin").c_str(), "wb");
        const uint32_t size = sizeof(StateRec);
        std::fwrite(kStateMagic, 8, 1, f), std::fwrite(&size, 4, 1, f), std::fwrite(&v1, sizeof v1, 1, f);
        std::fclose(f);
        int version = 0;
        const std::vector<StateRec> got = state_list_read(dir + "/v1.bin", &version);
        CHECK((version == 1 && got.size() == 1 && std::memcmp(&got[0], &native, sizeof native) == 0));
    }
    }
}
