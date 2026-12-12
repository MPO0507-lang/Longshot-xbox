// Game's own gameplay upscaling path on this GPU (gpu/vk/game_upscale_policy.h): the path the menu's hint reports (Native,
// Software multiplies, Fallback) for each card, resolution and switch; the network the renderer's effective resolution picks
// (Auto under host DRS, Game's own snapping); and a kept WMMA16 network that fails the fit check still reported as software
// multiplies on the next launch, when the program cache's hit never translates it (vk_shader.cpp's key file, cut).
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

// vk_shader.cpp's key file, over stubs: where it is, and whether the device is up
static std::string g_file;
static std::string left_out_path() { return g_file; }
static struct { void* device = reinterpret_cast<void*>(1); struct { unsigned vendorID = 1; } props; } dev;
static void* host = reinterpret_cast<void*>(1);
#include "cut/game_upscale_key_file.inc"

// (a new run: nothing read yet, as at the start of the process)
static void restart() { left_out_keys.clear(), left_out_loaded = false; }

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
  // Game's own takes only its steps: a saved 58% runs the 50% network, 33% and 42% too, 92% the 100%, 83% the 75%
  const auto key_of = [](int saved) { return gup::gameplay_key_for_resolution(ur::snap_render(ur::GAME, saved)); };
  CHECK(key_of(5) == gup::kFixedShare50Key);
  CHECK(key_of(6) == gup::kFixedShare50Key);
  CHECK(key_of(7) == gup::kFixedShare50Key);
  CHECK(key_of(9) == gup::kGameplay100Key);
  CHECK(key_of(8) == gup::kGameplay75Key);
  CHECK(key_of(3) == gup::kFixedShare67Key);
  // (host DRS off, Auto saved: the game's own dynamic size, the 75% network)
  CHECK(gup::gameplay_key_for_resolution(ur::snap_render(ur::GAME, 0)) == gup::kGameplay75Key);
}

TEST_CASE("a kept network's software multiplies are still reported after a restart, when the program cache's hit skips the fit check") {
  const TempDir dir;
  g_file = (dir.path / "left_out.bin").string();
  restart();
  const uint64_t key = gup::kGameplay100Key;
  const auto status = [&] {   // (what settings/caps.cpp game_upscale_path reads: the keys of this run and the earlier ones)
    gup::Inputs in = wmma16();
    in.wmma16_fits = !program_software_known(key);
    in.cached_left_out = program_left_out_known(key);
    return gup::classify(key, in);
  };
  // first launch: the program is translated, its fit check fails, the kept network is made with the software multiplies
  CHECK(status() == Path::Native);
  software_remember(key);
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
