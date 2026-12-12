#pragma once

#include <cstdint>
#include <vulkan/vulkan_core.h>

namespace mkwvk::psycho_fit {

struct Certificate {
    uint32_t generation_lo, generation_hi, width, height, covered;
};
static_assert(sizeof(Certificate) == 20);

struct Binding {
    VkBuffer buffer = VK_NULL_HANDLE;
    uint64_t generation = 0;
};

inline constexpr VkBufferMemoryBarrier2 certificate_barrier(VkBuffer buffer, bool initialized) {
    VkBufferMemoryBarrier2 dep{};
    dep.sType = VK_STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER_2;
    dep.srcStageMask = initialized ? VK_PIPELINE_STAGE_2_TRANSFER_BIT : VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT;
    dep.srcAccessMask = initialized ? VK_ACCESS_2_TRANSFER_WRITE_BIT : VK_ACCESS_2_SHADER_STORAGE_WRITE_BIT;
    dep.dstStageMask = VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT;
    dep.dstAccessMask = VK_ACCESS_2_SHADER_STORAGE_READ_BIT | (initialized ? VK_ACCESS_2_SHADER_STORAGE_WRITE_BIT : 0);
    dep.srcQueueFamilyIndex = dep.dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
    dep.buffer = buffer;
    dep.size = sizeof(Certificate);
    return dep;
}

}  // namespace mkwvk::psycho_fit
