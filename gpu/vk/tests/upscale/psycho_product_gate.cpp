// The shipping wide route admits only Native HDR Quality and keeps the original vendor-refusal path.
#include "check.h"
#include "source_text.h"
#include <initializer_list>
#include <string_view>

static bool has(std::string_view source, std::string_view value) {
    return source.find(value) != std::string_view::npos;
}

static std::string_view region(std::string_view source, std::string_view start, std::string_view end) {
    const auto first = source.find(start);
    REQUIRE_MESSAGE(first != source.npos, start);
    const auto last = source.find(end, first + start.size());
    REQUIRE_MESSAGE(last != source.npos, end);
    return source.substr(first, last - first);
}

static void ordered(std::string_view source, std::initializer_list<std::string_view> markers) {
    size_t start = 0;
    for (auto marker : markers) {
        const auto at = source.find(marker, start);
        REQUIRE_MESSAGE(at != source.npos, marker);
        start = at + marker.size();
    }
}

TEST_CASE("the product opt-in reserves the ordinary path when Quality or a protected input is absent") {
    const auto draw = read_repo_file("gpu/vk/vk_draw.cpp");
    const auto replay = read_repo_file("gpu/vk/vk_replay.cpp");
    const auto temporal = read_repo_file("gpu/vk/vk_temporal.cpp");
    const auto packet = read_repo_file("gpu/vk/wide_fit_ordered.h");
    const auto switches = read_repo_file("gpu/vk/switches.def");
    const auto route = region(draw, "static bool wide_fixed_basis_requested()", "static bool wide_fit_requested()");
    for (const std::string_view gate : {"private_wide_dlss_on()", "settings.game_aa == 0", "opts.hdr == 2",
            "upscaler_rows::DLSS", "== 67", "settings.frame_generation == 0", "framegen_running() == 0", "!dlssg_active()",
            "rec::parts_wanted()", "private_fit_recording_part()"})
        CHECK_MESSAGE(has(route, gate), gate);
    CHECK_FALSE(has(route, "RX_VK_DLSS_GAME_AA"));
    const auto hdr = read_repo_file("game/mods/hdr/src/psychov35.rs");
    CHECK(has(hdr, "WIDE_DLSS_SWITCH: &str = \"HOS_WIDE_SCENE_DLSS\""));
    CHECK(has(switches, "SW(HOS_WIDE_SCENE_DLSS, attempt, bool, \"off\""));
    CHECK_FALSE(has(draw, "HOS_WIDE_SCENE_DLSS"));
    CHECK_FALSE(has(temporal, "HOS_WIDE_SCENE_DLSS"));
    CHECK_FALSE(has(switches, "RX_VK_PSYCHOV35_CERT_DIAG"));
    for (const std::string_view probe : {"psycho_fit_diagnostic.h", "diagnostic_mode()", "ForceRefusal",
            "ordered_refusal", "fit_observation", "observe_fit_certificate"}) {
        CHECK_FALSE(has(draw, probe));
        CHECK_FALSE(has(temporal, probe));
        CHECK_FALSE(has(packet, probe));
    }
    const auto fit = region(draw, "const bool fit_eligible =", "Program& p = const_cast<Program&>(*cp);");
    CHECK(has(fit, "wide_fit_requested()"));
    CHECK(has(fit, "fit_stock_compatible("));
    CHECK_FALSE(has(fit, "wait_for("));
    const auto producer = region(draw, "void draw(VkCommandBuffer cmd, NvnState& s, const DrawArgs& d) {",
                                 "bool temporal_stand_in(");
    ordered(producer, {"wide_fit_requested()", "fit_draw_shape(", "fit_coverage_target(cmd, coverage_at)"});

    const auto engine = region(temporal, "bool draw_engine(", "bool temporal_fit_coverage_pipeline(");
    CHECK(has(engine, "const bool fixed_basis = compatible_wide && make_wide_output(s) && make_wide_prep(s, false);"));
    ordered(engine, {"engine.e->prepare(", "if (ready == 0) return no(", "const bool compatible_wide ="});
    ordered(engine, {"fixed_basis != s.history_bt2020", "const uint64_t last = s.last_frame"});
    const auto refusal = region(engine, "if (!engine.e->evaluate(cmd, f))", "const int32_t opc[2]");
    CHECK(has(refusal, "return false;"));
    CHECK(has(refusal, "return no("));
    const auto shader = read_repo_file("gpu/vk/shaders/dlss_prep.comp");
    CHECK(has(shader, "wide_fit_complete(fit"));
    CHECK(has(shader, "else e = textureLod(scene, uv, 0.0).rgb;"));
}

TEST_CASE("private writes are carried after the split and accepted only after submission") {
    const auto draw = read_repo_file("gpu/vk/vk_draw.cpp");
    const auto replay = read_repo_file("gpu/vk/vk_replay.cpp");
    const auto temporal = read_repo_file("gpu/vk/vk_temporal.cpp");
    const auto packet = read_repo_file("gpu/vk/wide_fit_ordered.h");
    const auto recorder = read_repo_file("gpu/vk/vk_recorder.h");
    const auto split = region(replay, "void split_part(VkCommandBuffer& cmd) {", "draw_carry_private_wide_aa(producer_slot");
    ordered(split, {"submit_recording(*rec_cur, false)", "begin_recording(rec_cur_value)",
                    "full_barrier(r.cmd, \"barrier (recording start)\")",
                    "if (recorder_parts && !batch_on()) "});
    const auto begin = region(draw, "void draw_begin_recording(", "retire_private_colour(r)");
    CHECK(has(begin, "VkCommandBuffer cmd, uint64_t value)"));
    const auto post = region(recorder, "inline bool post_private_work(", "///");
    CHECK(has(post, "OP_PRIVATE_WORK"));
    CHECK_FALSE(has(post, "wait_idle"));
    CHECK_FALSE(has(post, "wait_part"));
    const auto submission = region(replay, "void part_submit(const PartSubmit& s) {", "void post_part_submit(");
    ordered(submission, {"submit_or_retry(si, r.fence)", "s.private_writes.finish(ends_ok && r.submitted && !r.batch)"});
    CHECK(has(draw, "rec::post_private_work(packet)"));
    CHECK(has(draw, "fit_submit"));
    CHECK(has(temporal, "if (rec::post_private_work(packet))"));
    const auto finish = region(recorder, "inline bool part_finished(", "inline bool wait_part(");
    CHECK(has(finish, "parts_done.load(std::memory_order_acquire) >= ticket"));
    CHECK_FALSE(has(finish, "wait_until"));
    const auto retire = region(draw, "static void retire_completed_private_colour(", "static WideAaImage*");
    CHECK(has(retire, "slot.private_colour_seq <= reached && vk_part_recorder_finished((int)i)"));
    const auto aa = region(packet, "struct OrderedAa", "struct PrepPush");
    ordered(aa, {"fit_submit->ready(crossed)", "fit_image, VK_PIPELINE_STAGE",
                 "vkCmdUpdateBuffer", "certificate_barrier(certificate_buffer, false)", "aa_submit->recorded()"});
    ordered(region(packet, "struct OrderedPrep", "}  // namespace"),
            {"aa_submit->ready(crossed)", "wide_ready ? wide : stock"});
}

TEST_CASE("the coverage, fixed-basis and stock-in-wide shader recipes compile and validate") {
    const auto recipes = read_repo_file("gpu/vk/shaders/recipes.toml");
    TempDir dir;
    struct Variant { const char* name; const char* file; const char* define; };
    for (const Variant variant : {Variant{"wide_fit_coverage_comp", "wide_fit_coverage.comp", ""},
             {"dlss_prep_wide_fit_comp", "dlss_prep.comp", "-DDLSS_PREP_WIDE_FIT=1 "},
             {"dlss_prep_wide_fit_stock_comp", "dlss_prep.comp", "-DDLSS_PREP_WIDE_FIT_STOCK=1 "},
             {"dlss_out_wide_fit_comp", "dlss_out_wide_fit.comp", ""}}) {
        CAPTURE(variant.name);
        const auto recipe = region(recipes, std::string("name = \"") + variant.name + '"', "}");
        CHECK(has(recipe, variant.file));
        CHECK(has(recipe, "target = \"vulkan1.3\""));
        if (*variant.define) {
            const std::string_view define(variant.define);
            CHECK(has(recipe, define.substr(2, define.size() - 3)));
        }
        const std::string command = std::string("\"") + LS_GLSLANG + "\" -V --spirv-val --target-env vulkan1.3 " +
                                    variant.define + "-o \"" + (dir / "psycho.spv") + "\" \"" +
                                    repo_path(std::string("gpu/vk/shaders/") + variant.file) + "\"";
        CHECK(run_command(command) == 0);
    }
}
