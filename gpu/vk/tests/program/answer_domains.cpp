// A variant's texture answers (vk_shader.cpp, cut, over the real Program and Eden descriptors): a UINT image or a float depth
// sampler accepts what its module reads the same, an instruction-typed slot any dimension; others stay exact. ANSWERS_STRICT
// (RX_VK_CAPTURE=0) keeps every answer raw. One process each: canonical_answer reads the switch once.
#include "check.h"
#include <memory>
#include <mutex>
#include <span>
#include <unordered_map>
#include "flat_map.h"
#include "vk_shader.h"
namespace mkwvk {
static uint32_t handles[3]{};
static unsigned reads;
static uint8_t answers[4]{0, 2, 2, 2};
uint32_t driver_bank_word(const NvnState&, int, int, uint32_t offset) { return handles[offset / 8]; }
uint32_t stage_cbuf_word(const NvnState&, const Stage&, uint32_t, uint32_t offset) { ++reads; return handles[offset / 8]; }
uint32_t stage_c2_pair(const NvnState& s, const Stage& st, uint32_t a, uint32_t b, uint32_t left, uint32_t right) {
    return (stage_cbuf_word(s, st, 2, a) << left) | (stage_cbuf_word(s, st, 2, b) << right);
}
uint32_t stage_handle(const NvnState&, const Stage&, uint32_t program, uint32_t) {
    if (program != 7) std::abort();
    ++reads;
    return handles[0];
}
uint8_t texture_answer(uint32_t h) { return h ? answers[h & 0xfffff] : 0xff; }
uint32_t texture_slot_version(int id) { return 10 + id; }
static unsigned classifications, selections;
static unsigned fit_calls, temporary_lists;
static unsigned answer_map_requests;
static std::mutex shader_mu;
static std::unordered_map<uint64_t, std::vector<std::unique_ptr<Program>>> programs;
static const Program* selected;
void logf(const char*, ...) {}
const program_hooks::Table* program_hooks_now() { return nullptr; }
const Program* mesh_program_for(const NvnState&, const uint8_t*, bool) { std::abort(); }
uint64_t registrations_generation() { return 0; }
uint64_t ub_generation() { return 0; }
uint64_t turf_program_key(uint64_t key, bool actor) { return key ^ uint64_t(actor); }
#ifdef LS_NVN_PARITY
extern "C" nvn_pick_key_fn hos_nvn_replay_pick_key;
extern "C" nvn_match_pick_fn hos_nvn_replay_match_pick;
extern "C" nvn_portable_answers_fn hos_nvn_portable_answers;
extern "C" const nvn_answer_maps hos_nvn_answer_maps;
const nvn_answer_maps* transfer_answer_maps() { ++answer_map_requests; return &hos_nvn_answer_maps; }
nvn_portable_answers_fn* transfer_portable_answers() { return hos_nvn_portable_answers; }
nvn_pick_key_fn* transfer_pick_key() { return hos_nvn_replay_pick_key; }
nvn_match_pick_fn* transfer_match_pick() { return hos_nvn_replay_match_pick; }
#else
const nvn_answer_maps* transfer_answer_maps() { ++answer_map_requests; return nullptr; }
nvn_portable_answers_fn* transfer_portable_answers() { return nullptr; }
nvn_pick_key_fn* transfer_pick_key() { return nullptr; }
nvn_match_pick_fn* transfer_match_pick() { return nullptr; }
#endif
const Program* program_pick(const NvnState&, ProgramKind, const uint8_t*, bool) {
    ++selections;
    return selected;
}
#include "cut/program_answers.inc"
#include "cut/descriptor_views.inc"
static unsigned storage_probes, candidate_probes;
#include "cut/storage_pointer.inc"
}   // namespace mkwvk
using namespace mkwvk;
using Shader::ImageFormat;

static void unbind() { handles[0] = handles[1] = handles[2] = 0, answers[1] = answers[2] = answers[3] = 2; }
static void bind() { handles[0] = 1, handles[1] = 2, handles[2] = 3; }
static std::unique_ptr<Program> image(ImageFormat fmt, bool integer = true) {
    auto p = std::make_unique<Program>();
    auto& info = p->stages.emplace_back().info;
    for (unsigned i = 0; i < 2; i++) {
        Shader::TextureDescriptor d{};
        d.type = Shader::TextureType::Color2D, d.count = 1, d.cbuf_index = 2, d.cbuf_offset = 8 * i;
        info.texture_descriptors.push_back(d);
    }
    Shader::ImageDescriptor d{};
    d.type = Shader::TextureType::Color2D, d.count = 1, d.cbuf_index = 2, d.cbuf_offset = 16, d.format = fmt, d.is_integer = integer;
    info.image_descriptors.push_back(d);
    return p;
}
static std::unique_ptr<Program> sampled(bool depth, bool integer = false, bool fixed = false) {
    auto p = std::make_unique<Program>();
    Shader::TextureDescriptor d{};
    d.type = Shader::TextureType::ColorArray2D, d.count = 1, d.cbuf_index = 2, d.is_depth = depth, d.is_integer = integer, d.type_fixed = fixed;
    p->stages.emplace_back().info.texture_descriptors.push_back(d);
    return p;
}
static NvnState s{};
static void record(Program& p) { record_answers(p, s); }

TEST_CASE("descriptor views use a single answer table for all image slots") {
    auto request = [](size_t nimg) {
#include "cut/descriptor_answer_request.inc"
        return answer_maps;
    };
    answer_map_requests = 0;
    CHECK(request(0) == nullptr);
    CHECK(answer_map_requests == 0);
    const auto* maps = request(257);
#ifdef LS_NVN_PARITY
    REQUIRE(maps == &hos_nvn_answer_maps);
#else
    REQUIRE(maps == nullptr);
#endif
    auto compare = [&](unsigned index) {
        const auto texture = Shader::TextureType(index);
        const auto format = ImageFormat(index);
        CHECK(view_type(texture, maps) == view_type(texture, nullptr));
        CHECK(image_format(format, maps) == image_format(format));
        if (index >= 9) CHECK(view_type(texture, maps) == VK_IMAGE_VIEW_TYPE_2D);
        if (index >= 8) CHECK(image_format(format, maps) == VK_FORMAT_UNDEFINED);
    };
    for (unsigned index = 0; index < 256; ++index) compare(index);
    compare(~0u);
    CHECK(answer_map_requests == 1);
    // Detect a path that skips the table and happens to return the same values.
    nvn_answer_maps changed{};
    changed.view_type[2] = VK_IMAGE_VIEW_TYPE_CUBE;
    changed.image_format[5] = VK_FORMAT_R8_SINT;
    CHECK(view_type(Shader::TextureType::Color2D, &changed) == VK_IMAGE_VIEW_TYPE_CUBE);
    CHECK(image_format(ImageFormat::R32_UINT, &changed) == VK_FORMAT_R8_SINT);
}

TEST_CASE("variant groups request the answer rules once, even across candidate programs") {
    unbind();
    auto& variants = programs[74];
    auto& bad = variants.emplace_back(image(ImageFormat::R32_UINT));
    record(*bad);
    REQUIRE(bad->answers.size() == 3);
    bad->ready = true;
    bad->answers.front().type ^= 0x80;
    auto& good = variants.emplace_back(image(ImageFormat::R32_UINT));
    answer_map_requests = 0;
    CHECK(still_valid(s, *good));
    CHECK(answer_map_requests == 0);
    record(*good);
    good->ready = true;
    REQUIRE(good->answers.size() == 3);
    CHECK(answer_map_requests == 1);
    bind();
    answers[3] = 0x82;
    CHECK(still_valid(s, *good));
    CHECK(answer_map_requests == 2);
    CHECK(program_find_plain(74) == good.get());
    CHECK(answer_map_requests == 3);
    std::printf("answer rule requests for record, validate and two-candidate search: %u\n", answer_map_requests);
    programs.erase(74);
    unbind();
}

#ifdef LS_NVN_PARITY
TEST_CASE("every sampled and storage answer byte matches the native rules") {
    const auto* maps = transfer_answer_maps();
    REQUIRE(maps);
    auto p = image(ImageFormat::Typeless);
    auto& info = p->stages[0].info;
    auto compare = [&](bool storage) {
        const Program::Answer a{0, 0, 0, storage};
        for (unsigned value = 0; value < 256; ++value) {
            const auto type = uint8_t(value);
            CHECK(canonical_answer(*p, a, type, maps) == canonical_answer(*p, a, type, nullptr));
        }
    };
    auto& tex = info.texture_descriptors[0];
    auto& img = info.image_descriptors[0];
    for (unsigned kind : {0u, 1u, 2u, 3u, 4u, 5u, 6u, 7u, 8u, ~0u}) {
        CAPTURE(kind);
        img.format = ImageFormat(kind);
        for (bool integer : {false, true}) {
            img.is_integer = integer;
            compare(true);
            tex.type = Shader::TextureType(kind);
            tex.is_integer = integer;
            for (bool depth : {false, true}) {
                tex.is_depth = depth;
                for (bool fixed : {false, true}) {
                    tex.type_fixed = fixed;
                    compare(false);
                }
            }
        }
    }
}
#endif

TEST_CASE("fragment handle suppression agrees with the original storage record walk") {
    auto p = sampled(false);
    auto& info = p->stages[0].info;
    auto& d = info.texture_descriptors[0];
    auto& buffers = info.storage_buffers_descriptors;
    unsigned old_descriptors = 0, old_records = 0;
    auto old_pointer = [&](uint32_t k) {
        if (d.handle_program != ~0u) return false;
        if (d.handle_is_pointer_word) return true;
        const uint32_t at = d.cbuf_offset + (k << d.size_shift);
        for (const auto& sb : buffers) {
            ++old_descriptors;
            if (sb.cbuf_index != d.cbuf_index) continue;
            for (uint32_t j = 0; j < sb.count; ++j) {
                ++old_records;
                const uint32_t a = sb.cbuf_offset + j * 16;
                if (at >= a && at < a + 8) return true;
            }
        }
        return false;
    };
    auto compare = [&](uint32_t k, bool fragment = true) {
        const bool direct = fragment && old_pointer(k);
        const bool memo = fragment && (d.handle_is_pointer_word || (!buffers.empty() && old_pointer(k)));
        const auto got = storage_pointer_suppression(info, d, k, fragment);
        CHECK(got.direct == direct);
        CHECK(got.memo == memo);
        return got;
    };
    d.cbuf_index = 0, d.cbuf_offset = 0x520, d.count = 64, d.size_shift = 4;
    buffers.push_back(Shader::StorageBufferDescriptor{0, 0x520, 64, false});
    storage_probes = candidate_probes = 0;
    for (unsigned k = 0; k < d.count; ++k) CHECK(compare(k).direct);
    std::printf("64 fragment entries, descriptor probes %u -> %u, record probes %u -> %u\n",
                old_descriptors, storage_probes, old_records, candidate_probes);
    CHECK(old_descriptors == 128);
    CHECK(storage_probes == 64);
    CHECK(old_records == 4160);
    CHECK(candidate_probes == 64);

    // A translated pointer may be marked even with no storage descriptors.
    // Handle programs take precedence only for the direct lookup.
    buffers.clear();
    d.handle_is_pointer_word = true;
    CHECK(compare(0).direct);
    d.handle_program = 7;
    const auto computed = compare(0);
    CHECK((!computed.direct && computed.memo));
    CHECK_FALSE(compare(0, false).memo);
    d.handle_is_pointer_word = false;
    CHECK_FALSE(compare(0).memo);
    d.handle_program = ~0u;
    CHECK_FALSE(compare(0).direct);

    buffers.push_back(Shader::StorageBufferDescriptor{1, 0, 16, false});
    buffers.push_back(Shader::StorageBufferDescriptor{0, 0, 0, true});
    auto& sb = buffers.back();
    for (uint32_t base : {0u, 3u, 0x520u, 0xffffffe3u, 0xfffffff0u, 0xfffffff7u, 0xfffffff8u, 0xfffffffdu}) {
        sb.cbuf_offset = base;
        for (uint32_t count : {0u, 1u, 2u, 7u}) {
            sb.count = count;
            for (uint32_t shift : {0u, 2u, 4u, 31u}) {
                d.size_shift = shift;
                for (uint32_t offset : {0u, 1u, 4u, 7u, 8u, 15u, 16u, 31u, 96u, UINT32_MAX}) {
                    d.cbuf_offset = base + offset;
                    for (uint32_t k : {0u, 1u, 2u, 7u, 0x80000000u, UINT32_MAX}) compare(k);
                }
            }
        }
    }
    sb.cbuf_offset = 0xfffffff8u, sb.count = 2;
    d.cbuf_offset = 0xfffffffcu, d.size_shift = 2;
    CHECK_FALSE(compare(0).direct);   // a + 8 wraps, unlike the last record before it
    CHECK(compare(3).direct);         // next record starts at byte 8
    CHECK_FALSE(compare(3, false).direct);
}

TEST_CASE("a plain variant validates the complete borrowed descriptor list before use") {
    unbind();
    auto& p = programs[73].emplace_back(image(ImageFormat::R32_UINT));
    record(*p);
    REQUIRE(p->answers.size() == 3);
    CHECK(program_find_plain(73) == nullptr);
    p->ready = true;
    fit_calls = temporary_lists = 0;
    for (const auto& a : p->answers) REQUIRE(answers_fit(*p, {a}));
    const unsigned before = temporary_lists;
    CHECK(before == 3);
    fit_calls = temporary_lists = 0;
    CHECK(program_find_plain(73) == p.get());
    CHECK(fit_calls == 1);
    CHECK(temporary_lists == 0);
    std::printf("plain answer temporary lists: %u before, %u now\n", before, temporary_lists);
    const auto last = p->answers.back();
    p->answers.back().desc = 1;   // only one image descriptor
    CHECK(program_find_plain(73) == nullptr);
    p->answers.back() = last;
    p->answers.back().stage = 1;
    CHECK(program_find_plain(73) == nullptr);
    p->answers.back() = last;
    p->answers.front().type ^= 0x80;
    CHECK(program_find_plain(73) == nullptr);
    p->answers.front().type ^= 0x80;
    p->answers.pop_back();
    CHECK(program_find_plain(73) == nullptr);
    p->answers.push_back(last);
    CHECK(program_find_plain(73) == p.get());
    programs.erase(73);
}

TEST_CASE("changing bindings reuse a ready variant until its answers change") {
    unbind();
    bind();
    auto a = image(ImageFormat::Typeless, false);
    record(*a);
    a->ready = true;
    selected = a.get();
    NvnState draw{};
    draw.has_prog = true;
    uint8_t colors[8]{};
    classifications = selections = reads = 0;
    auto pick = [&] {
        ++draw.bind_gen;
        ++draw.tex_gen[0];
        return program_for(draw, ProgramKind::Graphics, colors);
    };
    for (unsigned i = 0; i < 128; ++i) {
        handles[0] = 1 + (i & 1);
        REQUIRE(pick() == a.get());
    }
    std::printf("128 picks: %u slow, %u descriptor reads, %u classifications\n", selections, reads, classifications);
    CHECK(selections == 1);
    CHECK(reads == 3 * 128);
    CHECK(classifications == 3);
    reads = 0;
    ++draw.bind_gen;
    CHECK(program_for(draw, ProgramKind::Graphics, colors) == a.get());
    CHECK(reads == 0);
    handles[0] = 0;
    CHECK(pick() == a.get());
    CHECK(reads == 4);   // slot zero still needs the original sampler bits
    auto b = sampled(false);
    b->stages[0].info.texture_descriptors[0].cbuf_index = 3;
    handles[0] = 1;
    answers[1] = 131;
    record(*b);
    b->ready = true;
    selected = b.get();
    CHECK(pick() == b.get());
    CHECK(selections == 2);
    reads = 0;
    ++draw.bind_gen;
    CHECK(program_for(draw, ProgramKind::Graphics, colors) == b.get());
    CHECK(reads == 1);
    reads = 0;
    handles[0] = 2;
    answers[2] = 131;
    CHECK(pick() == b.get());
    CHECK(reads == 2);   // a user bank must be read again during validation
    CHECK(selections == 2);
    picks.clear();
    prog_fast[0] = prog_fast[1] = {};
    selected = nullptr;
    unbind();
}

TEST_CASE("alternating graphics variants keep both direct-bank masks across rebinds") {
    unbind();
    bind();
    auto a = image(ImageFormat::Typeless, false);
    auto b = image(ImageFormat::Typeless, false);
    b->stages[0].nvn_stage = 1;
    record(*a);
    record(*b);
    a->ready = true;
    b->ready = true;
    NvnState draw{};
    draw.has_prog = true;
    uint8_t colors[8]{};
    classifications = selections = reads = 0;
    for (unsigned i = 0; i < 128; ++i) {
        const unsigned stage = i & 1;
        draw.prog.serial = stage + 1;
        selected = stage ? b.get() : a.get();
        handles[0] = 1 + ((i >> 1) & 1);
        ++draw.bind_gen;
        ++draw.tex_gen[stage];
        REQUIRE(program_for(draw, ProgramKind::Graphics, colors) == selected);
        CHECK(prog_fast[prog_first].inputs.amask == (1u << stage));
    }
    CHECK(selections == 2);
    CHECK(reads == 3 * 128);
    CHECK(classifications == 6);
    picks.clear();
    prog_fast[0] = prog_fast[1] = {};
    selected = nullptr;
    unbind();
}

TEST_CASE("a changed pick uses each direct c2 answer once") {
    unbind();
    bind();
    auto p = image(ImageFormat::Typeless, false);
    record(*p);
    std::vector<uint32_t> now;
    handles[0] = 0x300002;
    reads = 0;
    answer_handles(s, *p, now);
    CHECK(still_valid(s, *p, now));
    CHECK(reads == 3);
    answers[2] = 131;
    CHECK_FALSE(still_valid(s, *p, now));
    CHECK(reads == 3);
    answers[2] = 2;
    reads = 0;
    CHECK(still_valid(s, *p, std::span{now}.first(5)));
    CHECK(reads == 1);

    // At slot zero the sampler bits still distinguish a bound handle from none.
    for (uint32_t h : {0u, 0x300000u}) {
        handles[0] = h;
        answer_handles(s, *p, now);
        reads = 0;
        CHECK(still_valid(s, *p, now) == (h == 0));
        CHECK(reads == 1);
    }
    // Only the directly bound pair may use the saved ID. A user word can change.
    auto& d = p->stages[0].info.texture_descriptors[0];
    d.has_secondary = true;
    d.secondary_cbuf_index = 2;
    d.secondary_cbuf_offset = 8;
    d.secondary_shift_left = 20;
    handles[0] = 1;
    answer_handles(s, *p, now);
    reads = 0;
    CHECK(still_valid(s, *p, now));
    CHECK(reads == 0);
    d.secondary_cbuf_index = 3;
    answer_handles(s, *p, now);
    reads = 0;
    CHECK(still_valid(s, *p, now));
    CHECK(reads == 2);
    d.has_secondary = false;
    d.cbuf_index = 3;
    answer_handles(s, *p, now);
    handles[0] = 2;
    answers[2] = 131;
    CHECK_FALSE(still_valid(s, *p, now));
    d.cbuf_index = 2;
    d.handle_program = 7;
    handles[0] = 1;
    answer_handles(s, *p, now);
    reads = 0;
    handles[0] = 2;
    CHECK_FALSE(still_valid(s, *p, now));
    CHECK(reads == 1);
    unbind();
}

#ifdef ANSWERS_STRICT   // (not STRICT: Windows' headers define that one)
TEST_CASE("RX_VK_CAPTURE=0: every answer compared and recorded raw") {
    unbind();
    auto p = image(ImageFormat::R32_UINT);
    record(*p);
    auto hash = p->variant;
    CHECK(p->answers[2].type == 128);
    bind();
    CHECK_FALSE(still_valid(s, *p));
    record(*p);
    CHECK((p->answers[2].type == 0 && p->variant != hash));
    answers[3] = 130;
    CHECK_FALSE(still_valid(s, *p));
    unbind();
    auto d = sampled(true);
    record(*d);
    hash = d->variant;
    CHECK(d->answers[0].type == 3);
    bind(), answers[1] = 131;
    CHECK_FALSE(still_valid(s, *d));
    record(*d);
    CHECK((d->answers[0].type == 131 && d->variant != hash));
    answers[1] = 3;
    CHECK_FALSE(still_valid(s, *d));
    unbind();
    auto f = sampled(false, false, true);
    record(*f);
    bind(), answers[1] = 2;
    CHECK_FALSE(still_valid(s, *f));
}
#else
TEST_CASE("UINT images and float depth samplers take answers their module reads the same") {
    for (auto fmt : {ImageFormat::R8_UINT, ImageFormat::R16_UINT, ImageFormat::R32_UINT, ImageFormat::R32G32_UINT, ImageFormat::R32G32B32A32_UINT}) {
        CAPTURE((int)fmt);
        unbind();
        auto p = image(fmt);
        record(*p);
        const auto hash = p->variant;
        CHECK((p->answers.size() == 3 && p->answers[2].type == 128));
        bind();
        std::vector<uint32_t> before, after;
        answer_handles(s, *p, before);
        const auto mask = answer_stage_mask(*p);
        CHECK(still_valid(s, *p));   // float-base integer bit
        record(*p);
        CHECK((p->answers[2].type == 128 && p->variant == hash));
        answers[3] = 130;
        CHECK(still_valid(s, *p));   // integer-base bit
        record(*p);
        CHECK(p->variant == hash);
        answer_handles(s, *p, after);
        CHECK((before == after && before == std::vector<uint32_t>{1, 11, 2, 12, 3, 13}));
        CHECK((answer_stage_mask(*p) == mask && mask == 1));
        answers[1] = 130;
        CHECK_FALSE(still_valid(s, *p));   // the sampled integer dependency beside it
    }
    unbind();
    auto depth = sampled(true);
    record(*depth);
    const auto hash = depth->variant;
    CHECK(depth->answers[0].type == 3);
    bind(), answers[1] = 131;
    CHECK(still_valid(s, *depth));
    record(*depth);
    CHECK((depth->answers[0].type == 3 && depth->variant == hash));
    answers[1] = 130;
    CHECK_FALSE(still_valid(s, *depth));   // the dimension still counts
    unbind();
    auto wrong_depth = sampled(true, true);
    record(*wrong_depth);
    bind(), answers[1] = 3;
    CHECK_FALSE(still_valid(s, *wrong_depth));
    unbind();
    auto wrong_uint = image(ImageFormat::R32_UINT, false);
    record(*wrong_uint);
    bind(), answers[3] = 130;
    CHECK_FALSE(still_valid(s, *wrong_uint));
}

TEST_CASE("other answers stay exact") {
    for (auto fmt : {ImageFormat::Typeless, ImageFormat::R8_SINT, ImageFormat::R16_SINT})
        for (bool integer : {false, true}) {
            unbind();
            auto p = image(fmt, integer);
            record(*p);
            const auto old = p->variant;
            bind(), answers[3] = integer ? 2 : 130;
            CHECK_FALSE(still_valid(s, *p));
            record(*p);
            CHECK(p->variant != old);
        }
    unbind();
    auto ordinary = sampled(false);
    record(*ordinary);
    bind(), answers[1] = 131;
    CHECK_FALSE(still_valid(s, *ordinary));
    answers[1] = 2;
    CHECK_FALSE(still_valid(s, *ordinary));
    handles[0] = 0;
    CHECK(still_valid(s, *ordinary));   // unbound
    unbind();
    auto counted = image(ImageFormat::R32_UINT);
    for (auto& d : counted->stages[0].info.texture_descriptors) d.count = 2;
    counted->stages[0].info.image_descriptors[0].count = 2;
    record(*counted);
    CHECK((counted->answers.empty() && counted->variant == 0));
    Program hash_only;   // (the seed's and census's readers: no stage metadata)
    hash_only.answers = {{0, 0, 2, false}, {0, 1, 2, false}, {0, 0, 128, true}};
    CHECK(answers_hash(hash_only) != 0);
}

TEST_CASE("an instruction-typed slot (TextureDescriptor::type_fixed) takes any dimension") {
    unbind();
    auto fixed = sampled(false, false, true);
    record(*fixed);
    const auto hash = fixed->variant;
    bind(), answers[1] = 2;
    CHECK(still_valid(s, *fixed));
    record(*fixed);
    CHECK((fixed->answers[0].type == 3 && fixed->variant == hash));
    for (uint8_t other : {131, 130, 8, 7}) {   // the integer bit, a rectangle, a buffer: still another module
        answers[1] = other;
        CHECK_FALSE(still_valid(s, *fixed));
    }
    unbind();
    auto fixed_depth = sampled(true, false, true);
    record(*fixed_depth);
    bind(), answers[1] = 130;
    CHECK(still_valid(s, *fixed_depth));
    const std::string pass = read_repo_file("gpu/vk/eden/shader_recompiler/ir_opt/texture_pass.cpp");
    CHECK(pass.find(".type_fixed = !type_asked,") != std::string::npos);
    CHECK(pass.find("].type_fixed &= desc.type_fixed;") != std::string::npos);
}
#endif
