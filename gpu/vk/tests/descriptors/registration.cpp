// Observe slot versions immediately after each generation is published.
#include "check.h"
#include "std_all.h"
#include "gpu/render/rx_nvn.h"

namespace {
std::mutex reg_mu;
std::vector<nvn_sampler_slot> samp_regs;
constexpr int kSampVersions = 1 << 12;
std::atomic<uint32_t> samp_versions[kSampVersions]{};
std::atomic<uint64_t> samp_gen{1};
uint32_t published, copies;
uint32_t sampler_slot_version(int id);
#ifdef LS_NVN_PARITY
extern "C" nvn_sampler_store_fn hos_nvn_replay_sampler_store;
nvn_sampler_store_fn* transfer_sampler_store() {
    return [](nvn_sampler_slot* slot, const nvn_samp_par* p) {
        const int changed = hos_nvn_replay_sampler_store(slot, p);
        copies += changed;
        return changed;
    };
}
#else
nvn_sampler_store_fn* transfer_sampler_store() { return nullptr; }
#endif
#include "cut/sampler_registration.inc"

TEST_CASE("a repeated sampler advances the slot, a changed sampler also invalidates cached handles") {
    nvn_samp_par p{}, out{};
    const int id = kSampVersions - 1;
    register_sampler_copy(-1, p);
    register_sampler_copy(kSampVersions, p);
    CHECK(samp_regs.empty());
    CHECK(!sampler_of(id, &out));
    register_sampler_copy(id, p);
    CHECK(!sampler_of(id - 1, &out));
    CHECK(sampler_registrations_generation() == 2);
    CHECK(sampler_slot_version(id) == 1);
    for (int i = 0; i < 128; ++i) register_sampler_copy(id, p);
    CHECK(copies == (transfer_sampler_store() ? 1u : 129u));
    CHECK(sampler_registrations_generation() == 2);
    CHECK(sampler_slot_version(id) == 129);
    p.lod_bias = -0.0f;
    register_sampler_copy(id, p);
    CHECK(sampler_registrations_generation() == 3);
    CHECK(published == 130);
    CHECK(sampler_slot_version(id) == 130);
    REQUIRE(sampler_of(id, &out));
    CHECK(std::memcmp(&out, &p, sizeof p) == 0);
    p.border[2] = std::bit_cast<float>(0x7fc01234u);
    register_sampler_copy(id, p);
    register_sampler_copy(id, p);
    CHECK(sampler_registrations_generation() == 4);
    p.border[2] = std::bit_cast<float>(0x7fc01235u);
    register_sampler_copy(id, p);
    CHECK(sampler_registrations_generation() == 5);
    samplers_changed();
    CHECK(sampler_registrations_generation() == 6);
    CHECK(sampler_slot_version(id) == 133);
    for (size_t byte = 0; byte < sizeof p; ++byte) {
        const uint64_t gen = sampler_registrations_generation();
        reinterpret_cast<uint8_t*>(&p)[byte] ^= 1;
        register_sampler_copy(id, p);
        CHECK(published == sampler_slot_version(id));
        register_sampler_copy(id, p);
        CHECK(sampler_registrations_generation() == gen + 1);
        REQUIRE(sampler_of(id, &out));
        CHECK(std::memcmp(&out, &p, sizeof p) == 0);
    }
}

std::vector<nvn_texture_slot> tex_regs;
std::unordered_map<uint64_t, std::vector<int>> regs_by_serial;
constexpr int kSlotVersions = 1 << 20;
std::atomic<uint32_t> slot_versions[kSlotVersions]{};
std::atomic<uint64_t> reg_gen{1};
unsigned erases, inserts, visible3, visible9;
void logf(const char*, ...) {}
#ifdef LS_NVN_PARITY
extern "C" nvn_texture_store_fn hos_nvn_replay_texture_store;
nvn_texture_store_fn* transfer_texture_store() { return hos_nvn_replay_texture_store; }
#else
nvn_texture_store_fn* transfer_texture_store() { return nullptr; }
#endif
#include "cut/texture_registration.inc"

TEST_CASE("texture aliases survive release and follow re-registration by full serial") {
    nvn_tex t{}, out{};
    nvn_view v{}, got{};
    bool has_view = false;
    register_texture_copy(-1, t, nullptr);
    register_texture_copy(kSlotVersions, t, nullptr);
    CHECK(tex_regs.empty());
    CHECK(!texture_of(3, &out, &got, &has_view));
    t.serial = 17;
    t.d.width = 64;
    v.set_levels = 1;
    v.base_level = 5;
    for (unsigned i = 0; i <= 128; ++i) {
        t.gpu = 0x400000000ull + i;
        register_texture_copy(3, t, &v);
    }
    CHECK(erases == (transfer_texture_store() ? 0u : 128u));
    CHECK(inserts == (transfer_texture_store() ? 1u : 129u));
    CHECK(visible3 == 129);
    CHECK(registrations_generation() == 130);
    REQUIRE(texture_of(3, &out, &got, &has_view));
    CHECK(out.gpu == t.gpu);
    CHECK((has_view && got.set_levels && got.base_level == 5));
    register_texture_copy(9, t, nullptr);
    t.d.width = 128;
    register_texture_copy(3, t, nullptr);
    CHECK((regs_by_serial.at(17) == std::vector<int>{9, 3}));
    REQUIRE(texture_of(3, &out, &got, &has_view));
    CHECK(out.d.width == 128);
    CHECK((!has_view && !got.set_levels && !got.base_level));
    texture_released(17);
    CHECK((visible3 == 131 && visible9 == 2));
    CHECK((tex_regs[3].released && tex_regs[9].released));
    CHECK(texture_of(9, &out, &got, &has_view));
    t.serial += 1ull << 32;
    register_texture_copy(3, t, &v);
    CHECK(!tex_regs[3].released);
    texture_released(17);
    CHECK((visible3 == 132 && visible9 == 3));
    register_texture_copy(9, t, nullptr);
    CHECK(!regs_by_serial.contains(17));
    const auto gen = registrations_generation();
    texture_released(17);
    CHECK(registrations_generation() == gen);
    texture_released(t.serial);
    CHECK((visible3 == 133 && visible9 == 5));
    CHECK(texture_slot_version(3) == visible3);
    register_texture_copy(9, t, &v);
    CHECK(!tex_regs[9].released);
    CHECK((regs_by_serial.at(t.serial) == std::vector<int>{3, 9}));

    // Alternate aliases of one serial. Each update moves the older slot
    // to the tail and publishes its own snapshot before the new generation.
    const auto before = inserts;
    const auto generation = registrations_generation();
    const auto version3 = texture_slot_version(3), version9 = texture_slot_version(9);
    for (unsigned i = 0; i < 128; ++i) {
        const int id = i % 2 ? 9 : 3;
        t.gpu = 0x800000000ull + i;
        register_texture_copy(id, t, id == 3 ? &v : nullptr);
        REQUIRE(texture_of(id, &out, &got, &has_view));
        CHECK(out.gpu == t.gpu);
        CHECK(has_view == (id == 3));
        CHECK((regs_by_serial.at(t.serial) == std::vector<int>{id == 3 ? 9 : 3, id}));
    }
    CHECK(registrations_generation() == generation + 128);
    CHECK(texture_slot_version(3) == version3 + 64);
    CHECK(texture_slot_version(9) == version9 + 64);
    CHECK(inserts - before == (transfer_texture_store() ? 0u : 128u));
}
} // namespace
