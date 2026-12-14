// A variant's texture answers (vk_shader.cpp, cut, over the real Program and Eden descriptors): a UINT image or a float depth
// sampler accepts what its module reads the same, an instruction-typed slot any dimension; others stay exact. ANSWERS_STRICT
// (RX_VK_CAPTURE=0) keeps every answer raw. One process each: canonical_answer reads the switch once.
#include "check.h"
#include <memory>
#include <span>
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
nvn_pick_key_fn* transfer_pick_key() { return hos_nvn_replay_pick_key; }
nvn_match_pick_fn* transfer_match_pick() { return hos_nvn_replay_match_pick; }
#else
nvn_pick_key_fn* transfer_pick_key() { return nullptr; }
nvn_match_pick_fn* transfer_match_pick() { return nullptr; }
#endif
const Program* program_pick(const NvnState&, ProgramKind, const uint8_t*, bool) {
    ++selections;
    return selected;
}
#include "cut/program_answers.inc"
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
