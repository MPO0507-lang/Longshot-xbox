"""Compile and run the rules of the BC images kept in system memory (gpu/vk/bc_keep.h: the cap, the cap of fewer blocks made,
the bytes, the kept copies, none over a block; no game/GPU) and vk_texture.cpp's keep_give_back, cut out with stand-ins (nothing
asked before the first eviction), and check that vk_texture.cpp still keeps an evicted one before its end, takes it back at a
first upload, takes its cap from the Texture RAM cache setting and the blocks made, makes their memory on a cxx_escape thread
and gives it back under memory pressure."""
import argparse
import subprocess
import tempfile
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from srccut import block

RUN_ALL_ARGS = ["--cxx", "g++"]

ROOT = Path(__file__).resolve().parents[1]


def check_source():
    src = (ROOT / "gpu/vk/vk_texture.cpp").read_text(encoding="utf-8")
    for needle in ('#include "bc_keep.h"',
                   "if (!dirty && !tex.uploaded && keep_take(tex)) return up_route = UP_ASTC, true;",
                   "vkCmdCopyImageToBuffer(cmd, t.image, VK_IMAGE_LAYOUT_GENERAL, k.buffer",
                   "vkCmdCopyBufferToImage(cmd, k.buffer, tex.image, VK_IMAGE_LAYOUT_GENERAL",
                   "keep_frame(completed);",
                   "copied += keep_store(*tex, keep_cmd, true);"):
        if needle not in src:
            raise SystemExit("vk_texture.cpp no longer has: " + needle)
    # (the review of #3183's L1: a kept copy's buffer and its source image wait for keep_value, never the bare rec_value a held
    # present resumes with after the GPU is past it)
    store = block(src, "uint64_t keep_store(Texture& t, VkCommandBuffer& cmd, bool ahead = false) {")
    take = block(src, "bool keep_take(Texture& tex) {")
    if ("k.value = k.stored = keep_value();" not in store or "t.last_value = std::max(t.last_value, k.value);" not in store
            or "found->value = std::max(found->value, keep_value());" not in take or "rec_value" in store + take):
        raise SystemExit("a kept copy waits for rec_value again, not keep_value (a held present's copy freed before it ran)")
    # (L2: both ways through bc_keep::regions, with AMD's Windows driver's one region a layer)
    if "bc_keep::regions(t.width, t.height, t.levels, t.layers, dev.policy.bc_copy_per_layer, total)" not in block(
            src, "std::vector<VkBufferImageCopy> keep_regions(const Texture& t, uint64_t& total) {"):
        raise SystemExit("keep_regions no longer goes through bc_keep::regions with dev.policy.bc_copy_per_layer")
    if store.count("keep_regions(") != 1 or take.count("keep_regions(") != 1:
        raise SystemExit("keep_store and keep_take no longer share keep_regions's copies")
    # (L3: none taken back before its own copy ran)
    if "if (found->stored > keep_completed.load()) {" not in take:
        raise SystemExit("keep_take takes back a copy the GPU has not made yet")
    # (L7, L8: the buffer made through Kept::room, after the cap is lowered to the blocks made)
    lowered = store.find("kept_bc.set_cap(std::min(kept_bc.cap_bytes(), keep_pool_cap.load(")
    if lowered < 0 or not (lowered < store.find("if (!kept_bc.fits(total)) return 0;") < store.find("kept_bc.room(")):
        raise SystemExit("keep_store no longer makes room through Kept::room under the cap lowered to the blocks made")
    if "make_room" in store or "create_buffer_in" in store.split("kept_bc.room(")[0]:
        raise SystemExit("keep_store drops copies by bytes before its buffer is made again")
    # (L4: on Windows the cache's memory freed before the shortfall is counted)
    frame = block(src, "void texture_frame(uint64_t completed) {")
    give_at = frame.find("if (commit_short && keep_give_back()) {")
    if give_at < 0 or not (give_at < frame.find("keep_frame(completed);", give_at)
                           < frame.find("commit_short = commit_headroom(&commit_free) && commit_free < reserve;", give_at)
                           < frame.find("if (commit_short) {", give_at)):
        raise SystemExit("the commit pressure no longer frees the cache's memory and reads the commit again before the cut")
    shape = block(src, "bool keep_shape(const Texture& t) {")
    # (!t.image_empty: an image made again as BC3 (bc_remake) whose upload failed still has the old blocks' hash, and nothing in it)
    for needle in ("t.blocks_hash", "!t.gpu_written", "t.bc", "!t.image_empty", "!t.sparse",
                   "t.format == VK_FORMAT_BC3_UNORM_BLOCK", "t.format == VK_FORMAT_BC7_UNORM_BLOCK"):
        if needle not in shape:
            raise SystemExit("keep_shape no longer checks " + needle)
    cap = block(src, "uint64_t keep_cap() {")
    if "settings_start().texture_ram_cache" not in cap or "getenv" in cap:
        raise SystemExit("keep_cap no longer reads the Texture RAM cache setting (the renderer reads the setting, not the switch)")
    if "keep_gone.load(std::memory_order_acquire) ? 0 : cap" not in cap:
        raise SystemExit("keep_cap still keeps after the memory was given back")
    give = block(src, "bool keep_give_back() {")
    if "kept_bc.clear(dropped);" not in give or "keep_dead.insert" not in give:
        raise SystemExit("keep_give_back no longer drops every kept copy")
    frame = block(src, "void keep_frame(uint64_t completed) {")
    if "none_left && keep_gone.load" not in frame or "destroy_cached_pool(p);" not in frame:
        raise SystemExit("keep_frame no longer frees the copies' memory once they are all gone")
    for needle in ("if (commit_short && keep_give_back()) {", "if (over) keep_give_back();"):
        if needle not in src:
            raise SystemExit("the memory pressure (Windows' commit, Linux's MemAvailable) no longer gives the Texture RAM "
                             "cache's memory back: " + needle)
    evict = src[src.index("keep_store(*tex, keep_cmd);"):]
    if evict.index("keep_store(*tex, keep_cmd);") > evict.index("destroy_later(*tex, completed);"):
        raise SystemExit("an evicted texture's BC image is no longer kept before its end")
    memory = block(src, "VmaPool keep_memory(uint64_t cap) {")
    if "::mkwvk::cxx_escape::spawn(" not in memory or "std::thread(" in memory:
        raise SystemExit("keep_memory's thread is not started through cxx_escape::spawn (an exception in it would end the game "
                         "with no word)")
    for needle in ("bc_keep::pool_blocks(cap, kKeepBlock)", "bc_keep::pool_cap(cap, made, kKeepBlock)",
                   "keep_pool_cap.store(held"):
        if needle not in memory:
            raise SystemExit("keep_memory no longer says what the blocks made hold: " + needle)
    # (L6: pressure that gave the cache back while the blocks were made: they are freed, not handed over)
    gone_at = memory.find("if (p && keep_gone.load(std::memory_order_acquire)) {")
    if gone_at < 0 or gone_at > memory.index("keep_pool.store(p, std::memory_order_release);"):
        raise SystemExit("keep_memory hands over blocks made after the cache was given back")
    if "kept_bc.set_largest(kKeepBlock);" not in store:
        raise SystemExit("keep_store keeps copies over one block of the copies' memory")
    if "keep_pool.load(std::memory_order_acquire) ? keep_ahead_bytes() : 0" not in src:
        raise SystemExit("keep_ahead_bytes (and its keep_cap) is asked before the kept images' memory is there")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cxx", default="g++")
    args = parser.parse_args()
    check_source()
    src = (ROOT / "gpu/vk/vk_texture.cpp").read_text(encoding="utf-8")
    with tempfile.TemporaryDirectory(prefix="bc-keep-") as tmp:
        for name, head in (("keep_give_back", "bool keep_give_back() {"), ("keep_value", "uint64_t keep_value() {"),
                           ("keep_frame", "void keep_frame(uint64_t completed) {")):
            (Path(tmp) / (name + ".inc")).write_text(block(src, head) + "\n", encoding="utf-8")
        exe = Path(tmp) / "bc-keep"
        subprocess.run([args.cxx, "-std=c++20", "-O1", "-Wall", "-Wextra", "-Werror", "-I", tmp,
                        str(ROOT / "tests/test_bc_keep.cpp"), "-o", str(exe)], check=True)
        subprocess.run([str(exe)], check=True)


if __name__ == "__main__":
    main()
