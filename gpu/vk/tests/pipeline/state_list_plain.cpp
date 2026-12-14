// A state list record with variant 0 and no answers or questions stands for the variant nothing bound makes: state_list_prepare
// prepares it with seed_plain_of, only when its own variant is not found, and finds it loaded by its answers (#2134).
#include "check.h"
#include "src_rules.h"

TEST_CASE("sampled and storage descriptors share the build's view rules") {
    const auto build = repo_block("gpu/vk/vk_draw.cpp", "void build_descriptors(");
    CHECK(src_count(build, "transfer_answer_maps()") == 1);
    CHECK(src_at(build, "nimg ? transfer_answer_maps()") < src_at(build, "for (const auto& d : info.texture_descriptors)"));
    CHECK(src_count(build, "view_type(d.type, answer_maps)") == 2);
    CHECK(src_count(build, "image_format(") == 1);
    const size_t storage = src_at(build, "for (const auto& d : info.image_descriptors)");
    CHECK(src_at(build, "storage_format = image_format(d.format, answer_maps)", storage) <
          src_at(build, "for (uint32_t k = 0; k < d.count; k++)", storage));
    CHECK(src_has(build, "texture_view_of(handle, vt, ViewUse::Storage, storage_format,"));
}

TEST_CASE("plain records are prepared with the variant nothing bound makes, after their own, and once") {
    const std::string shader = read_repo_file("gpu/vk/vk_shader.cpp");
    src_has_all(src_block(shader, "static const Program* seed_variant_made("), {"if (questions) questions_in = questions"});
    src_has_all(src_block(shader, "const Program* seed_plain_of("), {"nullptr, nullptr"});
    src_has_all(src_block(shader, "const Program* seed_variant_of("), {"&questions, &answers"});
    const auto plain = src_block(shader, "const Program* program_find_plain(");
    src_has_all(plain, {"p->answers.size() == slots", "canonical_answer(*p, a, declared_answer(*p, a.stage, a.desc, a.image), maps)"});
    CHECK(src_at(plain, "const auto* maps = transfer_answer_maps();") < src_at(plain, "for (auto& p : it->second)"));
    CHECK(src_count(plain, "transfer_answer_maps()") == 1);
    CHECK(src_count(src_block(shader, "void record_answers(Program& p, const NvnState& s) {"), "declared_answer(p, k, i,") == 2);
    const std::string prep = repo_block("gpu/vk/vk_draw.cpp", "void state_list_prepare(");
    src_has_all(prep, {"!r.variant && !r.nanswers && !r.nquestions", "seed_plain_of("});
    const size_t found = src_at(prep, "const Program* p = program_find_portable(key, r.variant);", src_at(prep, "plain_of.emplace"));
    CHECK(src_at(prep, "if (!p && plain(r))", found) - found <= 120);
    CHECK(src_has(prep.substr(found), "program_find_plain(key)"));
    const size_t q = src_at(prep, "std::vector<size_t> variant_of;");
    src_has_all(prep.substr(q, src_at(prep, "total = want.size() + variant_of.size();", q) - q), {"!(plain(r) && program_find_plain(key))"});
}
