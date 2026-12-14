// Game's own gameplay upscaling path on this GPU (gpu/vk/game_upscale_policy.h): the path the menu's hint reports (Native,
// Software multiplies, Fallback) for each card, resolution and switch; the network the renderer's effective resolution picks
// (Auto under host DRS, Game's own snapping, ascending numerical resolution order); and a kept WMMA16 network that fails the
// fit check still reported as software multiplies on the next launch when saved by either runtime translation or shader
// preparation, and when loaded from a seeded program cache without the key file (vk_shader.cpp cut).
#include "check.h"
#include "std_all.h"
#include "gpu/vk/drs.h"
#include "gpu/vk/game_upscale_policy.h"
#ifdef _WIN32
#include <windows.h>
#endif

namespace gup = mkwvk::game_upscale_policy;
namespace ur = mkwvk::upscaler_rows;
using Path = gup::Path;

// vk_shader.cpp's key file and save/prepare commit paths, over stubs
static std::string g_file;
static std::string left_out_path() { return g_file; }
static struct { void* device = reinterpret_cast<void*>(1); struct { unsigned vendorID = 1; } props; } dev;
static void* host = reinterpret_cast<void*>(1);
static std::unordered_set<uint64_t> g_loaded_software_keys;
static bool loaded_program_wmma16_software(uint64_t key);
#include "cut/game_upscale_key_file.inc"

static bool loaded_program_wmma16_software(uint64_t key) {
  if (!g_loaded_software_keys.count(key)) return false;
  software_remember(key);
  return true;
}

struct MockProgram {
  uint64_t key = 0;
  uint64_t variant = 1;
  bool wmma16_software = false;
};
struct Try {
  std::unique_ptr<MockProgram> p;
  std::vector<std::vector<uint32_t>> spirv;
};
struct SeedResult {
  size_t variants = 0;
};
static size_t g_saved_programs = 0;
static void program_cache_save(const MockProgram&, const std::vector<std::vector<uint32_t>>&) { g_saved_programs++; }

static void run_translate_save(MockProgram& p, std::vector<std::vector<uint32_t>> kept,
                               std::vector<std::vector<uint32_t>>* seed_capture) {
#include "cut/game_upscale_translate_save.inc"
}

static SeedResult run_seed_commit(std::vector<Try>& kept, std::unordered_set<uint64_t>& variants) {
  SeedResult r;
  const std::function<void(MockProgram&)> made;
  const auto drop = [](Try&) {};
#include "cut/game_upscale_seed_commit.inc"
  return r;
}

// (a new run: nothing read yet, as at the start of the process)
static void restart() { left_out_keys.clear(), left_out_loaded = false, g_loaded_software_keys.clear(); }

static Path path(int resolution, const gup::Inputs& in) { return gup::classify(gup::gameplay_key_for_resolution(resolution), in); }
// (a card that runs the game's network where the console does: an RTX; push descriptors, shader float16)
static gup::Inputs rtx() {
  gup::Inputs in;
  in.native_mma = in.shader_f16 = in.push_descriptor = true;
  return in;
}
static gup::Inputs wmma16() { gup::Inputs in = rtx(); in.networks_left_out = in.mma_wmma16 = true; return in; }   // (RDNA 3, 3.5, 4)
static gup::Inputs software() { gup::Inputs in = rtx(); in.networks_left_out = in.mma_software = true; return in; }   // (Steam Deck, RDNA 2)

TEST_CASE("a card with native matrix multiplies runs every gameplay network") {
  for (int r : {1, 9, 2, 3, 4}) CHECK(path(r, rtx()) == Path::Native);
  for (int r : {1, 2, 3}) CHECK(path(r, wmma16()) == Path::Native);
}

TEST_CASE("software multiplies: 100% runs the kept network, 75% is replaced by the stand-in, the rest are left out") {
  CHECK(path(1, software()) == Path::Software);
  CHECK(path(9, software()) == Path::Software);   // (92% snaps to 100%)
  for (int r : {0, 2, 8, 3, 5, 4, 6, 7}) CHECK_MESSAGE(path(r, software()) == Path::Fallback, "resolution ", r);
  gup::Inputs no_stand_in = software();
  no_stand_in.env_taau_keys = "-";
  CHECK(path(2, no_stand_in) == Path::Software);
  CHECK(path(3, no_stand_in) == Path::Fallback);   // (a fixed share's network is left out: not kept)
  gup::Inputs no_push = software();
  no_push.push_descriptor = false;
  CHECK(path(2, no_push) == Path::Software);
  CHECK(path(3, no_push) == Path::Fallback);
}

TEST_CASE("switches and missing features that leave the networks out") {
  gup::Inputs in = rtx();
  in.shader_f16 = false;
  for (int r : {1, 2}) CHECK(path(r, in) == Path::Fallback);
  in = rtx(), in.no_f16 = true;
  for (int r : {1, 2}) CHECK(path(r, in) == Path::Fallback);
  in = rtx(), in.native_mma = false;
  for (int r : {1, 2}) CHECK(path(r, in) == Path::Fallback);
  in = rtx(), in.env_taau_keys = "9dc98871eb7fc101";   // (the 100% network chosen for the stand-in)
  CHECK(path(1, in) == Path::Fallback);
  CHECK(path(2, in) == Path::Native);
  in = software(), in.env_network_keep = "-";
  CHECK(path(1, in) == Path::Fallback);
}

TEST_CASE("a WMMA16 network that fails the fit check: kept ones run the software multiplies, the others are left out") {
  gup::Inputs in = wmma16();
  in.wmma16_fits = false;
  CHECK(path(1, in) == Path::Software);
  CHECK(path(2, in) == Path::Software);
  CHECK(path(3, in) == Path::Fallback);
  in = wmma16(), in.cached_left_out = true;   // (a rejection the left-out file holds)
  CHECK(path(3, in) == Path::Fallback);
  CHECK(path(1, in) == Path::Fallback);
}

TEST_CASE("the network follows the renderer's effective resolution, not the saved row") {
  // (resolution values, upscaler_rows.h kPercent: 0 Auto, 1 100%, 2 75%, 3 67%, 4 50%, 5 58%, 6 33%, 7 42%, 8 83%, 9 92%)
  // Auto under host DRS starts Game's own at 100%: the 100% network, which the software multiplies run (F7)
  mkwvk::drs::State st;
  const int auto_id = mkwvk::drs::effective_resolution(st, 0, ur::GAME, false, true);
  CHECK(ur::percent(auto_id) == 100);
  CHECK(gup::gameplay_key_for_resolution(auto_id) == gup::kGameplay100Key);
  CHECK(path(auto_id, software()) == Path::Software);
  CHECK(path(0, software()) == Path::Fallback);   // (the saved row: Auto, the 75% network: the old, wrong report)
  // Strictly ascending numerical resolution order (33%..100%) snaps monotonically under Game's own
  const int ascending[] = {6, 7, 4, 5, 3, 2, 8, 9, 1};
  const int expected_pct[] = {33, 42, 50, 58, 67, 75, 83, 92, 100};
  int prev_snapped_pct = 0;
  for (size_t i = 0; i < 9; i++) {
    CHECK(ur::percent(ascending[i]) == expected_pct[i]);
    const int snapped_pct = ur::percent(ur::snap_render(ur::GAME, ascending[i]));
    CHECK(snapped_pct >= prev_snapped_pct);
    prev_snapped_pct = snapped_pct;
  }
  // Game's own takes only its steps: a saved 58% runs the 50% network, 33% and 42% too, 92% the 100%, 83% the 75%
  const auto key_of = [](int saved) { return gup::gameplay_key_for_resolution(ur::snap_render(ur::GAME, saved)); };
  CHECK(key_of(6) == gup::kFixedShare50Key);
  CHECK(key_of(7) == gup::kFixedShare50Key);
  CHECK(key_of(4) == gup::kFixedShare50Key);
  CHECK(key_of(5) == gup::kFixedShare50Key);
  CHECK(key_of(3) == gup::kFixedShare67Key);
  CHECK(key_of(2) == gup::kGameplay75Key);
  CHECK(key_of(8) == gup::kGameplay75Key);
  CHECK(key_of(9) == gup::kGameplay100Key);
  CHECK(key_of(1) == gup::kGameplay100Key);
  // (host DRS off, Auto saved: the game's own dynamic size, the 75% network)
  CHECK(gup::gameplay_key_for_resolution(ur::snap_render(ur::GAME, 0)) == gup::kGameplay75Key);
}

TEST_CASE("a kept network's software multiplies are still reported after a restart when saved by runtime translation") {
  const TempDir dir;
  g_file = (dir.path / "left_out.bin").string();
  g_saved_programs = 0;
  restart();
  const uint64_t key = gup::kGameplay100Key;
  const auto status = [&] {   // (what settings/caps.cpp game_upscale_path reads: the keys of this run and the earlier ones)
    gup::Inputs in = wmma16();
    in.wmma16_fits = !program_software_known(key);
    in.cached_left_out = program_left_out_known(key);
    return gup::classify(key, in);
  };
  // first launch: runtime translation fails WMMA16 fit and saves the kept network to the program cache
  CHECK(status() == Path::Native);
  MockProgram p{key, 1, true};
  run_translate_save(p, {{0x07230203u}}, nullptr);
  CHECK(g_saved_programs == 1);
  CHECK(status() == Path::Software);
  // second launch: the program is read from the cache, translate_into does not run, nothing noted in this run
  restart();
  CHECK(status() == Path::Software);
  // an unrelated network, and one this translator or card has no file for, are not reported
  CHECK(!program_software_known(gup::kGameplay75Key));
  CHECK(!program_left_out_known(key));
  g_file = (dir.path / "other_card.bin").string();
  restart();
  CHECK(status() == Path::Native);
}

TEST_CASE("a kept network saved by shader preparation is reported as software multiplies on subsequent launches") {
  const TempDir dir;
  g_file = (dir.path / "prepared_left_out.bin").string();
  g_saved_programs = 0;
  restart();
  const uint64_t key = gup::kGameplay100Key;
  const auto status = [&] {
    gup::Inputs in = wmma16();
    in.wmma16_fits = !program_software_known(key);
    in.cached_left_out = program_left_out_known(key);
    return gup::classify(key, in);
  };
  // Shader preparation (seed_compute): translate_into runs with seed_capture != nullptr (forced != nullptr) so it does not save
  // directly; seed_compute commits the kept variant to program_cache_save and records its software-multiply status.
  CHECK(status() == Path::Native);
  std::vector<std::vector<uint32_t>> captured;
  MockProgram prep{key, 1, true};
  run_translate_save(prep, {{0x07230203u}}, &captured);
  CHECK(g_saved_programs == 0);
  CHECK(!captured.empty());
  std::vector<Try> kept;
  kept.push_back({std::make_unique<MockProgram>(prep), std::move(captured)});
  std::unordered_set<uint64_t> variants;
  const SeedResult sr = run_seed_commit(kept, variants);
  CHECK(sr.variants == 1);
  CHECK(g_saved_programs == 1);
  CHECK(status() == Path::Software);
  // Subsequent launch: the program cache hit skips translate_into, yet the menu still reports Path::Software.
  restart();
  CHECK(status() == Path::Software);
  CHECK(!program_software_known(gup::kGameplay75Key));
  CHECK(!program_left_out_known(key));
  // Re-preparing when the variant is already in longshot_programs.bin (variants already contains it) still heals a missing key file.
  g_file = (dir.path / "healed_left_out.bin").string();
  restart();
  CHECK(status() == Path::Native);
  std::vector<Try> already_cached;
  already_cached.push_back({std::make_unique<MockProgram>(prep), {{0x07230203u}}});
  const SeedResult sr2 = run_seed_commit(already_cached, variants);
  CHECK(sr2.variants == 0);
  CHECK(status() == Path::Software);
  restart();
  CHECK(status() == Path::Software);
  // Seeded program cache copied into a fresh game folder without longshot_left_out_*.bin: once loaded, the fallback check
  // detects the software-multiply program and remembers it for subsequent launches.
  g_file = (dir.path / "seeded_folder_left_out.bin").string();
  restart();
  CHECK(status() == Path::Native);
  g_loaded_software_keys.insert(key);
  CHECK(status() == Path::Software);
  restart();   // clears g_loaded_software_keys too; the remembered key file now answers without the loaded program
  CHECK(status() == Path::Software);
}
