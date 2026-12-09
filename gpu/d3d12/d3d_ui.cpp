// (longshot) What the back end draws over the game: in 4.x the game's UI (the Insert menu, the mods' windows, the start-up
// screen) comes as a draw list each present (gpu/vk/ui_draw.h, docs/dev/reference/ui-draw-list.md), which the Vulkan back
// end draws in gpu/vk/vk_ui.cpp. PORTING: this back end does not draw it yet: menu_frame takes the swapchain's buffer and
// draws nothing over the game. 3.x's d3d_ui.cpp and d3d_menu.cpp drew the old Insert menu with Dear ImGui (#2040).
#include "d3d_ui.h"

#include <atomic>

namespace d3d {
namespace {

ID3D12Resource* ui_buffer = nullptr;
D3D12_CPU_DESCRIPTOR_HANDLE ui_rtv{};
DXGI_FORMAT ui_format = DXGI_FORMAT_UNKNOWN;
std::atomic<int64_t> prepare_logged{-1};

}  // namespace

void ui_target(ID3D12Resource* buffer, D3D12_CPU_DESCRIPTOR_HANDLE view, DXGI_FORMAT format) {
    ui_buffer = buffer, ui_rtv = view, ui_format = format;
}

void ui_sent(uint64_t) {}

void menu_start() {}

void menu_window_known() {}

void menu_swapchain_made() {}

void menu_frame(ID3D12Resource*, D3D12_CPU_DESCRIPTOR_HANDLE, DXGI_FORMAT, uint32_t, uint32_t, uint32_t, uint32_t) {}

// (the shader preparation's progress: a log line at its start and end until the UI is drawn here)
void menu_prepare_progress(int64_t done, int64_t total, bool finished) {
    if (finished || (done == 0 && total > 0 && prepare_logged.exchange(total) != total))
        logf("d3d12: shader preparation %lld of %lld%s", (long long)done, (long long)total, finished ? ": done" : "");
}

}  // namespace d3d
