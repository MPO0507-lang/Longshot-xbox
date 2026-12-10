// (longshot) RX_VK_SKIP_TAIL_UMA: Skip Upscaler Wait (HOS_FRAME_SKIP_TAIL, vk_replay.cpp skip_tail_on) where the buffer pools
// have no VRAM mirror (the Steam Deck, AMD's APUs, buffer_mirrors=Off). Plain functions, no Vulkan
// (tests/test_skip_tail_uma.py).
//
// With no mirror the GPU reads the game's memory itself, so the game's frame limiter could not let the game on while the
// frame before's tail (its upscale, the HUD, the blit) was still on the GPU: the game would write what that tail still
// reads. Here the tail reads copies instead (vk_memory.cpp gpu_buffer_read): from the part that begins at the gameplay
// upscale to the frame's present, a binding the GPU only reads is the bytes as submitted, copied into the recording's
// stream. Whatever else the tail does with the game's memory in place gives the frame up (a Why below), and the limiter
// waits for the whole frame as before.
#pragma once

#include <cstdint>

namespace mkwvk::skip_tail_uma {

/// Why a frame's tail could not read copies alone: the names are the log line's
enum Why : int {
    kGlobalMem,     // a program of the tail follows pointers through the guest page table: no binding to copy
    kGlobalStore,   // a program that stores through the page table is not done on the GPU: no range to keep from a copy
    kSsboWrite,     // the tail binds a range the GPU writes
    kGpuWritten,    // a range a GPU write is pending for: guest memory does not have those bytes yet
    kTexUpload,     // a texture or a texel buffer read from the pool itself (gpu_buffer)
    kOverBudget,    // more than kBudget copied in one tail
    kUbFlush,       // a part of the tail writes its uniform updates into guest memory: GPU copies the limiter must wait for
    kOther,         // any other read in place: a binding not known to be read only, no room in the stream
    kWhys,
};
inline constexpr const char* kWhyNames[kWhys] = {"global_mem",  "global_store",    "ssbo_write", "gpu_written",
                                                 "tex_upload", "budget_exceeded", "ub_flush",   "other"};

/// The most one tail copies (a tail measured small: the HUD's uniforms and vertices). Past it the frame is given up
inline constexpr uint64_t kBudget = 8ull << 20;

/// Why Skip Upscaler Wait cannot run on this device (nullptr: it can). uma: no mirrors, and RX_VK_SKIP_TAIL_UMA not off
constexpr const char* off_reason(bool mirrors, bool uma, bool ub, bool draws_only) {
    // (uma is false wherever ub or draws_only keeps it off, vk_memory.cpp memory_tail_uma: their reasons first)
    return !ub ? "a part's uniform updates are not written at its end (split_ub_flush)"
           : draws_only ? "a part ends only before a plain draw here (split_before_draw)"
           : !mirrors && !uma ? "no VRAM mirrors"
                              : nullptr;
}

/// A binding of n bytes the GPU only reads, in a tail that has copied `copied` bytes so far: kWhys, a copy; else why it is
/// bound in place and the frame given up. write_pending: a GPU write to the range is recorded and not done on the GPU
constexpr int read_verdict(uint64_t n, uint64_t copied, bool write_pending) {
    if (write_pending) return kGpuWritten;
    if (n > kBudget || copied > kBudget - n) return kOverBudget;
    return kWhys;
}

}  // namespace mkwvk::skip_tail_uma
