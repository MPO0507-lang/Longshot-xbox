// (longshot) The player's settings on Direct3D 12: the game's settings snapshot (game/settings_abi.h), handed over through
// MkwVkRenderer.settings_apply as the Vulkan back end takes it (gpu/vk/settings), read where a value is used. The game owns
// every setting and every rule; this back end writes nothing back. d3d_settings.cpp.
#pragma once

#include <cstdint>
#include <string>

#include "../../game/game.h"   // (LsSettings)

namespace d3d {

/// MkwVkRenderer.settings_apply: the game's latest snapshot and the run's first, each kept by the game for the run. 1 taken,
/// 0 refused (a snapshot of another size). Any thread
int settings_take(const LsSettings* now, const LsSettings* at_start);
/// The latest snapshot; before the first, every field 0. Any thread
const LsSettings& settings_now();
std::string options_summary();
bool options_xess();
bool options_xess_native();
bool options_upscaler_off();
int options_framegen();
void options_vsync_present(int row, const char* env, bool tearing, unsigned* sync, bool* tear);
void options_vsync_now(bool tearing, unsigned* sync, bool* tear);
bool options_xell();
bool options_framegen_env();
bool options_menu_open();
void options_note_made_frames(int n);

}  // namespace d3d
