#pragma once

#include <cstddef>

#include "psycho_fit_coverage.h"
#include "psycho_fit_submit.h"
#include "vk_loader.h"

namespace mkwvk::psycho_fit {

inline void ordered_image_dependency(VkCommandBuffer cmd, VkImage image, VkPipelineStageFlags2 source, VkAccessFlags2 access) {
    VkImageMemoryBarrier2 dep{VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
    dep.srcStageMask = source;
    dep.srcAccessMask = access;
    dep.dstStageMask = VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT;
    dep.dstAccessMask = VK_ACCESS_2_SHADER_SAMPLED_READ_BIT;
    dep.oldLayout = dep.newLayout = VK_IMAGE_LAYOUT_GENERAL;
    dep.srcQueueFamilyIndex = dep.dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
    dep.image = image;
    dep.subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
    VkDependencyInfo dependency{VK_STRUCTURE_TYPE_DEPENDENCY_INFO};
    dependency.imageMemoryBarrierCount = 1;
    dependency.pImageMemoryBarriers = &dep;
    (::vkx::vkCmdPipelineBarrier2)(cmd, &dependency);
}

inline VkWriteDescriptorSet image_write(uint32_t index, VkDescriptorType type, const VkDescriptorImageInfo* data) {
    return {VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, nullptr, VK_NULL_HANDLE, index, 0, 1, type, data, nullptr, nullptr};
}
inline VkWriteDescriptorSet buffer_write(uint32_t index, VkDescriptorType type, const VkDescriptorBufferInfo* data) {
    return {VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, nullptr, VK_NULL_HANDLE, index, 0, 1, type, nullptr, data, nullptr};
}

// The enclosing consumer recording retains both images and the ordinary AA descriptor resources.
// All handles and descriptor contents are copied into the recorder's packet before replay continues.
struct OrderedAa {
    VkCommandBuffer cmd;
    VkPipelineLayout aa_layout, reducer_layout;
    VkPipeline aa_pipeline, reducer;
    VkImage fit_image, aa_image;
    VkDescriptorBufferInfo constants;
    VkDescriptorImageInfo original_input, weights, original_output;
    VkImageView fit_view, aa_view;
    VkBuffer certificate_buffer;
    Certificate certificate;
    const OrderedWrite* fit_submit;
    OrderedWrite* aa_submit;
    bool crossed;
    uint32_t groups_x, groups_y;

    void operator()() const {
        if (!fit_submit->ready(crossed)) return;
        ordered_image_dependency(cmd, fit_image, VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT,
                                 VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT);
        (::vkx::vkCmdBindPipeline)(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, aa_pipeline);
        VkDescriptorImageInfo wide_input = original_input;
        wide_input.imageView = fit_view;
        VkDescriptorImageInfo wide_output = original_output;
        wide_output.imageView = aa_view;
        VkWriteDescriptorSet writes[] = {
            buffer_write(0, VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER, &constants),
            image_write(1, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, &wide_input),
            image_write(2, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, &weights),
            image_write(3, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, &wide_output),
        };
        (::vkx::vkCmdPushDescriptorSetKHR)(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, aa_layout, 0, 4, writes);
        (::vkx::vkCmdDispatch)(cmd, groups_x, groups_y, 1);
        writes[1].pImageInfo = &original_input;
        writes[3].pImageInfo = &original_output;
        (::vkx::vkCmdPushDescriptorSetKHR)(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, aa_layout, 0, 4, writes);
        ordered_image_dependency(cmd, aa_image, VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT, VK_ACCESS_2_SHADER_STORAGE_WRITE_BIT);

        (::vkx::vkCmdUpdateBuffer)(cmd, certificate_buffer, 0, sizeof(certificate), &certificate);
        auto barrier = certificate_barrier(certificate_buffer, true);
        VkDependencyInfo dependency{VK_STRUCTURE_TYPE_DEPENDENCY_INFO};
        dependency.bufferMemoryBarrierCount = 1;
        dependency.pBufferMemoryBarriers = &barrier;
        (::vkx::vkCmdPipelineBarrier2)(cmd, &dependency);
        const VkDescriptorBufferInfo record{certificate_buffer, 0, sizeof(certificate)};
        const VkWriteDescriptorSet reduce_writes[] = {
            image_write(0, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, &wide_input),
            buffer_write(1, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, &record),
        };
        (::vkx::vkCmdBindPipeline)(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, reducer);
        (::vkx::vkCmdPushDescriptorSetKHR)(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, reducer_layout, 0, 2, reduce_writes);
        (::vkx::vkCmdDispatch)(cmd, (certificate.width + 7) / 8, (certificate.height + 7) / 8, 1);
        barrier = certificate_barrier(certificate_buffer, false);
        (::vkx::vkCmdPipelineBarrier2)(cmd, &dependency);
        aa_submit->recorded();
    }
};

struct PrepPush {
    float reproject[16];
    float jitter[2];
    int32_t size[2];
    int32_t flags;
    alignas(8) uint32_t fit_generation[2];
};
static_assert(offsetof(PrepPush, fit_generation) == 88 && sizeof(PrepPush) == 96);
inline constexpr uint32_t stock_prep_bytes = offsetof(PrepPush, flags) + sizeof(int32_t);

struct OrderedPrep {
    VkCommandBuffer cmd;
    VkPipeline wide, stock;
    VkPipelineLayout wide_layout, stock_layout;
    VkDescriptorImageInfo images[6];
    VkBuffer certificate;
    uint64_t generation;
    PrepPush constants;
    const OrderedWrite* aa_submit;
    bool crossed;
    uint32_t groups_x, groups_y;

    void operator()() const {
        const bool wide_ready = aa_submit->ready(crossed);
        auto push = constants;
        push.fit_generation[0] = uint32_t(generation);
        push.fit_generation[1] = uint32_t(generation >> 32);
        const VkDescriptorBufferInfo record{certificate, 0, sizeof(Certificate)};
        const VkWriteDescriptorSet writes[] = {
            image_write(0, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, &images[0]),
            image_write(1, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, &images[1]),
            image_write(2, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, &images[2]),
            image_write(3, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, &images[3]),
            image_write(4, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, &images[4]),
            image_write(5, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, &images[5]),
            buffer_write(6, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, &record),
        };
        const VkPipelineLayout layout = wide_ready ? wide_layout : stock_layout;
        (::vkx::vkCmdBindPipeline)(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, wide_ready ? wide : stock);
        (::vkx::vkCmdPushDescriptorSetKHR)(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, wide_ready ? 7 : 5, writes);
        (::vkx::vkCmdPushConstants)(cmd, layout, VK_SHADER_STAGE_COMPUTE_BIT, 0,
                                   wide_ready ? uint32_t(sizeof(push)) : stock_prep_bytes, &push);
        (::vkx::vkCmdDispatch)(cmd, groups_x, groups_y, 1);
    }
};

}  // namespace mkwvk::psycho_fit
