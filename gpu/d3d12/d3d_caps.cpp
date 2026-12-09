// (longshot) What only the renderer knows, for the game's settings pages (game/settings_caps.h): what this PC can run
// (MkwVkRenderer.capabilities) and what the back end does now (renderer_status), as gpu/vk/settings/caps.cpp answers them
// for Vulkan, and the display's refresh (display_refresh_mhz). Plain facts and reason codes; the words are the game's.
// Here: the card, its memory, the display's refresh, Intel XeSS (its library found and a context made: d3d_temporal.cpp)
// and Intel XeSS-FG's frame generation; the other upscalers are Vulkan's alone. Not answered yet: the lists the Vulkan
// back end fills itself (the ReShade presets, the menu's languages), its locks, Auto (this PC)'s tier.
#include "d3d_internal.h"
#include "d3d_options.h"
#include "d3d_temporal.h"
#include "d3d_ui.h"
#include "d3d_xefg.h"

#include "../../game/settings_caps.h"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <string>

namespace d3d {

namespace {

void put(char* out, size_t cap, const std::string& s) { snprintf(out, cap, "%s", s.c_str()); }

uint32_t vram_mb() {
    DXGI_ADAPTER_DESC1 ad{};
    return dev.adapter && SUCCEEDED(dev.adapter->GetDesc1(&ad)) ? (uint32_t)(ad.DedicatedVideoMemory >> 20) : 0;
}

}  // namespace

/// The refresh rate of the window's display in mHz, asked again once a second at most (as #2040's d3d_menu.cpp and the
/// Vulkan back end's vk_main.cpp have it)
int display_mhz() {
    static std::atomic<int> cached{0};
    static std::atomic<int64_t> asked_at{0};
    const int64_t now =
        std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now().time_since_epoch()).count();
    const int64_t last = asked_at.load(std::memory_order_relaxed);
    if (last && now - last < 1000) return cached.load(std::memory_order_relaxed);
    asked_at.store(now, std::memory_order_relaxed);
    int mhz = 0;
    MONITORINFOEXW mi{};
    mi.cbSize = sizeof mi;
    DEVMODEW dm{};
    dm.dmSize = sizeof dm;
    if (const HWND w = present_window(); w && GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mi) &&
                                         EnumDisplaySettingsW(mi.szDevice, ENUM_CURRENT_SETTINGS, &dm) && dm.dmDisplayFrequency > 1)
        mhz = (dm.dmDisplayFrequency + 1) % 6 == 0 ? (int)((dm.dmDisplayFrequency + 1) * 1000000ull / 1001)
                                                    : (int)dm.dmDisplayFrequency * 1000;
    cached.store(mhz, std::memory_order_relaxed);
    return mhz;
}

int caps_fill(LsCapabilities* out) {
    if (!out) return 0;
    *out = LsCapabilities{};
    out->size = sizeof(LsCapabilities);
    out->layout = LS_CAPS_LAYOUT;
    if (!dev.vendor) return 0;   // (the card not chosen yet)
    uint32_t bits = LS_CAP_PRESENT_QUEUE | LS_CAP_MICROPHONE;
    if (temporal_xess_runs()) bits |= LS_CAP_XESS | LS_CAP_XESS_AA;
    if (xefg_state() == 1) bits |= LS_CAP_FRAMEGEN;
    if (dev.vendor == 0x8086) bits |= LS_CAP_INTEL;
    D3D12_FEATURE_DATA_ARCHITECTURE arch{};
    if (SUCCEEDED(dev.dev->CheckFeatureSupport(D3D12_FEATURE_ARCHITECTURE, &arch, sizeof arch)) && arch.UMA) bits |= LS_CAP_LAPTOP;
    out->has = bits;
    out->vendor = dev.vendor;
    out->vram_mb = vram_mb();
    out->refresh_mhz = (uint32_t)std::max(0, display_mhz());
    out->framegen_most = xefg_state() == 1 ? (uint8_t)std::clamp(xefg_most() + 1, 2, 8) : 0;   // (XeSS-FG: its made frames and the game's)
    put(out->gpus[0], LS_CAPS_NAME_BYTES, dev.name);
    out->n_gpus = 1;
    // (why the upscalers that are not offered are not: DLSS, FSR and XeSS, the renderer's reason codes)
    put(out->upscaler_why[0], LS_CAPS_WHY_BYTES, "not_in_build");
    put(out->upscaler_why[1], LS_CAPS_WHY_BYTES, "not_in_build");
    put(out->upscaler_why[2], LS_CAPS_WHY_BYTES, temporal_xess_runs() ? "" : "not_in_build");
    out->generation = ((uint64_t)out->has << 32) ^ out->refresh_mhz ^ ((uint64_t)out->vendor << 16) ^ 1;
    return 1;
}

int status_fill(LsRendererStatus* out) {
    if (!out) return 0;
    *out = LsRendererStatus{};
    out->size = sizeof(LsRendererStatus);
    out->layout = LS_CAPS_LAYOUT;
    out->upscaler = options_xess() && temporal_xess_runs() ? LS_RUNNING_XESS : LS_RUNNING_NONE;
    out->menu_open = ui_modal() ? 1 : 0;
    out->input_held = ui_modal() ? 1 : 0;
    out->dynres_scale = 10000;
    out->fg_running = (uint8_t)std::clamp(xefg_making() ? options_framegen() + 1 : 0, 0, 8);
    return 1;
}

}  // namespace d3d
