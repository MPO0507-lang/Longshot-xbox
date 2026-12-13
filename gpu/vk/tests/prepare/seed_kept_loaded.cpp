// The seed's prepare counts a program read in already as kept (vk_shader.cpp loaded_variants, cut): with
// RX_VK_PREPARE_BACKGROUND=1 the prepare behind the game translated and kept again every program the start had read in.
#include "check.h"
#include "src_rules.h"
#include "std_all.h"
struct Program {
    std::atomic<bool> ready{false};
    bool failed = false;
    uint64_t variant = 0;
};
std::mutex shader_mu;
std::unordered_map<uint64_t, std::vector<std::unique_ptr<Program>>> programs;
#include "cut/seed_loaded_variants.inc"

struct SeedStage { uint64_t key, end; };
static const SeedStage* seed_compute_stage(size_t i) {
    static constexpr SeedStage stages[] = {{1, 1}, {2, 1}, {2, 0}};
    return i < 3 ? &stages[i] : nullptr;
}
namespace Shader::Optimization {
bool IsSimTurfPoolProducer(uint64_t key) { return key == 2; }
}
static uint64_t turf_program_key(uint64_t key, bool actor) { return actor ? key + 10 : key; }
#include "cut/seed_compute_warm_count.inc"
TEST_CASE("progress counts listed keys only when the seed can produce them") {
    const auto listed = [](uint64_t k) { return k == 1 || k == 2 || k == 11 || k == 12; };
    CHECK(seed_compute_warm_count(0, listed) == 1);
    CHECK(seed_compute_warm_count(1, listed) == 2);
    CHECK(seed_compute_warm_count(1, [](uint64_t k) { return k == 12; }) == 1);
    CHECK(seed_compute_warm_count(2, listed) == 0);
    CHECK(seed_compute_warm_count(3, listed) == 0);
}

TEST_CASE("loaded_variants counts a key's ready programs that did not fail, and makes no entry for another key") {
    auto add = [](uint64_t key, uint64_t variant, bool ready, bool failed) {
        auto p = std::make_unique<Program>();
        p->variant = variant, p->ready = ready, p->failed = failed;
        programs[key].push_back(std::move(p));
    };
    add(7, 0x11, true, false), add(7, 0x22, true, false), add(7, 0x33, false, false), add(7, 0x44, true, true);
    std::unordered_set<uint64_t> v;
    CHECK(loaded_variants(7, &v) == 2);
    CHECK(v == std::unordered_set<uint64_t>{0x11, 0x22});
    CHECK(loaded_variants(8, nullptr) == 0);
    CHECK(!programs.count(8));
}

TEST_CASE("seed_translate and seed_compute ask loaded_variants, and seed_keys is filled only for RX_VK_SEED_CHECK") {
    const std::string src = read_repo_file("gpu/vk/vk_shader.cpp");
    src_has_all(src_block(src, "                                        uint64_t* key_out) {"), {"loaded_variants(key, nullptr)"});
    src_in_order(src_block(src, "SeedVariants seed_compute("), {"turf_program_key(cs->key, actor_turf)",
        "disk_records.find(key)", "loaded_variants(key, &variants)", "const size_t had", "t.p->key = key;",
        "translate_into(*t.p, *blank, nullptr, nullptr, &code, no_types, actor_turf);"});
    // (a seed opened in play filled seed_keys under miss_note's reads, a rehash under a reader: only RX_VK_SEED_CHECK's now)
    const std::string open = src_block(src, "size_t seed_open()");
    int inserts = 0;
    for (size_t at = open.find("seed_keys.insert"); at != std::string::npos; at = open.find("seed_keys.insert", at + 1), inserts++) {
        const size_t line = open.rfind('\n', at) + 1;
        const std::string head = open.substr(line, at - line);
        CHECK_MESSAGE(head.find("if (seed_check)") != std::string::npos, head);
    }
    CHECK(inserts > 0);
    src_has_all(open, {"static const bool seed_check = env_on(\"RX_VK_SEED_CHECK\")"});
}
