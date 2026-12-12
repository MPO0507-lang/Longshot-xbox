// SPDX-License-Identifier: GPL-3.0-or-later
// (longshot) Whether ray tracing position fetch is used by default: not on AMD's Windows driver with the proprietary shader
// compiler (RDNA 1 and 2), where the GI and reflection shaders' rayQueryGetIntersectionTriangleVertexPositionsEXT reads
// invalid memory and the device is lost (#3625). The shaders without it (off-screen hits lose their geometric normals) are used
// there; RX_VK_RT_FETCH=1 still forces it and =0 turns it off. Nothing of Vulkan here: gpu/vk/tests/rt/rt_fetch_rule.cpp.
#pragma once
#include <cstdint>
#include <cstring>

namespace rt_fetch_rule {

/// driver_id: VkPhysicalDeviceDriverProperties::driverID (VK_DRIVER_ID_AMD_PROPRIETARY is 1); driver_info: its driverInfo
inline bool default_on(bool windows, uint32_t driver_id, const char* driver_info) {
    const bool amd_proprietary = driver_id == 1;
    if (windows && amd_proprietary && driver_info && std::strstr(driver_info, "proprietary shader compiler")) return false;
    return true;
}

/// env: RX_VK_RT_FETCH's value as a number, -1 when unset. 0 off, any other set value on, unset the default.
inline bool wanted(int env, bool windows, uint32_t driver_id, const char* driver_info) {
    return env < 0 ? default_on(windows, driver_id, driver_info) : env != 0;
}

}  // namespace rt_fetch_rule
