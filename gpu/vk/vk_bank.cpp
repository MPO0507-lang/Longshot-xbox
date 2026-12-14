// Texture / sampler registrations and the driver's constant banks (from the WebGPU renderer's gpu/render/rx_nvn.cpp,
// whose comments explain the layouts: measured on TOTK by the MIT-licensed reference layer, NVN2 compute's packed c0
// found from MKW's programs).
#include <algorithm>
#include <atomic>
#include <bit>
#include <cstring>
#include <memory>
#include <mutex>
#include <optional>
#include <unordered_map>
#include <vector>

#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include "vk_internal.h"
#include "vk_state.h"
#ifndef LONGSHOT_ENV_H   // (env_on: the switches' one rule)
#include "longshot_env.h"
#endif

namespace mkwvk {
int kept_control(uint64_t serial, uint16_t stage, uint8_t* ctl);   // (vk_shader.cpp: a released program's kept control section)
namespace {

std::mutex reg_mu;
std::vector<nvn_texture_slot> tex_regs;
std::vector<nvn_sampler_slot> samp_regs;
std::unordered_map<uint64_t, std::vector<int>> regs_by_serial;
std::atomic<uint64_t> reg_gen{1};   // (bumped by every texture registration: resolved handles go stale)
std::atomic<uint64_t> samp_gen{1};  // (bumped when a sampler registration's contents change: sampler_for's cache, vk_draw.cpp)
// (and a version a slot: caches of what a slot resolves to check theirs, not every registration's)
// The order of the two bumps is part of what their readers rely on: a writer changes the slot, bumps the slot's version,
// and bumps reg_gen LAST, all under reg_mu. The readers (program_for in vk_shader.cpp, the descriptor reuse in vk_draw.cpp)
// read reg_gen first, without the lock, then check or resolve the slots, and keep the result under the reg_gen they read.
// So a reader that saw the new reg_gen finds every slot version already new and resolves the new contents, and one that
// saw the old reg_gen looks again once it changes. With reg_gen bumped first, a reader between the two bumps would read
// the new reg_gen and the slot's old version, take what it had cached for that version (texture_answer, a pick's handles)
// as checked, and keep it under the new reg_gen: nothing would make it look again until the next registration.
constexpr int kSlotVersions = 1 << 20;
std::unique_ptr<std::atomic<uint32_t>[]> slot_versions{new std::atomic<uint32_t>[kSlotVersions]()};
// (longshot, RX_VK_SAMPLER_CACHE: the same for sampler ids, so what a sampler id resolves to can be cached and checked
// without taking reg_mu, and descriptor reuse can tell that a sampler was registered anew)
constexpr int kSampVersions = 1 << 12;
std::unique_ptr<std::atomic<uint32_t>[]> samp_versions{new std::atomic<uint32_t>[kSampVersions]()};

// NVN2 compute's c0: the workgroup counts at 0, then the uniform buffer table, the storage buffer table, texture
// handles and image handles, as many slots of each as the control section says (+0xb1, +0xb2, +0xb3, +0xb6)
// (longshot) with push constants first, right after the counts: +0xa9 is their size in words (the game's NV12 -> RGBA
// shader: 15, reading 0x10..0x4b; its upscaler's last pass: 21), the area rounded to 16 bytes; +0xba is the whole
// bank's size (0x10 + push area + the tables), which this matches for every program the game dispatches.
struct CsLayout {
    uint32_t ubo = 0, ssbo = 0, tex = 0, img = 0, push = 0;
    uint32_t ubo_at() const { return 0x10 + push; }
    uint32_t ssbo_at() const { return ubo_at() + 16 * ubo; }
    uint32_t tex_at() const { return ssbo_at() + 16 * ssbo; }
    uint32_t img_at() const { return tex_at() + 8 * tex; }
    uint32_t end() const { return img_at() + 8 * img; }
};
CsLayout cs_layout_of(const uint8_t* c, nvn_cs_pointers* pointers = nullptr) {   // control from +0x58
    if (const auto decode = transfer_control_layout()) {
        const auto l = decode(c, pointers);
        return {l.ubo, l.ssbo, l.tex, l.img, l.push};
    }
    CsLayout l;
    l.ubo = c[0xb1 - 0x58], l.ssbo = c[0xb2 - 0x58], l.tex = c[0xb3 - 0x58], l.img = c[0xb6 - 0x58];
    l.push = ((uint32_t)c[0xa9 - 0x58] * 4 + 15) & ~15u;
    if (pointers)
        *pointers = {l.ubo_at(), l.ubo_at() + 16 * std::min(l.ubo, 16u),
                     l.ssbo_at(), l.ssbo_at() + 16 * std::min(l.ssbo, 16u)};
    return l;
}
// A seed has no bound program. Keep the decoded layout for this translation only.
struct SeedCsLayout {
    CsLayout layout;
    nvn_cs_pointers pointers;
};
thread_local std::optional<SeedCsLayout> seed_layout;
std::mutex cs_mu;   // (cs_layout's layouts by program serial; a kept program's let go at the replay's turn for its release)
std::unordered_map<uint64_t, CsLayout> cs_by_serial;
CsLayout cs_layout(const NvnState& s) {
    if (seed_layout) return seed_layout->layout;
    std::lock_guard lk(cs_mu);
    if (auto it = cs_by_serial.find(s.prog.serial); it != cs_by_serial.end()) return it->second;
    CsLayout l;
    uint8_t kc[0xd8];   // (released after a recording bound it: the control section read at the release, as its code)
    int kept = kept_control(s.prog.serial, 5, kc);
    for (uint32_t i = 0; kept < 0 && i < s.prog.nstage && i < 6; i++) {
        uint8_t c[0x60];
        uint32_t magic = 0;
        uint16_t st = 0;
        if (!s.prog.sd[i].control || !host->gpu_read(s.prog.sd[i].control + 0x58, c, sizeof c)) continue;
        host->gpu_read(s.prog.sd[i].control, &magic, 4);
        host->gpu_read(s.prog.sd[i].control + 0x56, &st, 2);
        if (magic != 0x98761234 || st != 5) continue;
        l = cs_layout_of(c);
        static const bool log_cs = env_on("RX_VK_LOG_CS");   // (longshot) the control bytes 0xb0..0xbf
        if (log_cs) {
            char hex[700];
            int k = 0;
            uint8_t wide[0xc0]{};
            host->gpu_read(s.prog.sd[i].control + 0x58, wide, sizeof wide);
            for (int j = 0; j < 0xc0; j++) k += snprintf(hex + k, sizeof hex - k, "%s%02x", j % 16 ? "" : " |", wide[j]);
            logf("vk: compute control %#llx: %s(ubo %u ssbo %u tex %u img %u; push constants %u bytes)",
                 (unsigned long long)s.prog.sd[i].control, hex, l.ubo, l.ssbo, l.tex, l.img, s.cs_push_n);
        }
        break;
    }
    if (kept < 0) kept = kept_control(s.prog.serial, 5, kc);   // (released during that read: the release's bytes)
    if (kept >= 0) l = kept ? cs_layout_of(kc + 0x58) : CsLayout{};
    if (cs_by_serial.size() > 4096) cs_by_serial.clear();
    cs_by_serial[s.prog.serial] = l;
    return l;
}

} // namespace

/// (longshot) A kept program's layout let go, at the replay's turn for its release (vk_shader.cpp's program_released): a look
/// before that turn found the release's bytes, or a live read of a control section the game wrote before the release; from
/// that turn on, a dispatch runs the code kept_control gives the control section of
void cs_layout_forget(uint64_t serial) {
    std::lock_guard lk(cs_mu);
    cs_by_serial.erase(serial);
}

/// (EvilOOT) where the bound compute program's storage buffer table is in c0, and how many slots it has (vk_shader.cpp gives
/// them to the translator: Eden's Maxwell layout had it at 0x310, NVN2 compute right after the uniform buffer table)
uint32_t compute_ssbo_table(const NvnState& s, uint32_t* count, uint32_t* layout_end) {
    const CsLayout l = cs_layout(s);
    if (count) *count = l.ssbo;
    if (layout_end) *layout_end = l.end();
    return l.ssbo_at();
}

void set_seed_cs_control(const uint8_t* control) {
    if (!control) return seed_layout.reset();
    auto& seed = seed_layout.emplace();
    seed.layout = cs_layout_of(control + 0x58, &seed.pointers);
}
bool has_seed_cs_control() { return seed_layout.has_value(); }

/// (longshot) For the seed's compute programs (vk_shader.cpp seed_compute), whether c0+offset holds a buffer's address in play:
/// the address word of an entry of the uniform or storage buffer table its control section lays out. Nothing is bound before the
/// game, so the storage buffer pass's port (EDEN_NX2_GM_LEGACY=0), which binds an access to a pointer only when that pointer is
/// mapped (Env::IsCbufStorageBufferPointer), would find none and leave every access to the run-time search, under the key play then
/// uses the program by. Answered from the layout, the prepared program comes out as play translates it
bool seed_cs_buffer_word(uint32_t offset) {
    if (!seed_layout || (offset & 15)) return false;
    const auto& p = seed_layout->pointers;
    return (offset >= p.ubo_begin && offset < p.ubo_end) || (offset >= p.ssbo_begin && offset < p.ssbo_end);
}

// The v2 slot writers also work with the standalone renderer's vectors.
// Choose storage once, before the first write. Switching a live registry
// would lose the slots behind already published versions.
static const nvn_registry_ops* registry_ops;
static std::unique_ptr<nvn_registry, void (*)(nvn_registry*)> registry{nullptr, nullptr};

extern "C"
#ifdef _WIN32
__declspec(dllexport)
#else
__attribute__((visibility("default")))
#endif
int mkwvk_nvn_registry_v1(const nvn_registry_ops* ops, size_t size) {
    std::lock_guard lk(reg_mu);
    if (!ops || size != sizeof *ops || !ops->create || !ops->destroy ||
        !ops->texture || !ops->sampler || !ops->release) return 0;
    if (registry) return ops == registry_ops;
    if (!tex_regs.empty() || !samp_regs.empty()) return 0;
    registry = {ops->create(), ops->destroy};
    if (!registry) return 0;
    registry_ops = ops;
    return 1;
}

static nvn_texture_slot* texture_slot(int id, const uint64_t* serial) {
    if (registry) return registry_ops->texture(registry.get(), id, serial);
    if ((size_t)id >= tex_regs.size()) {
        if (!serial) return nullptr;
        tex_regs.resize((size_t)id + 1024);
    }
    return &tex_regs[id];
}

static nvn_sampler_slot* sampler_slot(int id, bool reserve) {
    if (registry) return registry_ops->sampler(registry.get(), id, reserve);
    if ((size_t)id >= samp_regs.size()) {
        if (!reserve) return nullptr;
        samp_regs.resize((size_t)id + 256);
    }
    return &samp_regs[id];
}

const void* descriptor_ok(const void* p, size_t n) {
    if (!p) return nullptr;
    const uintptr_t q = (uintptr_t)p, base = (uintptr_t)host->guest_base();
    if (q >= base && q + n <= base + host->guest_size()) return p;
    // (the host's own copies: registrations made before the renderer started, kept by host/rx_backend.c. A registration's
    // pointer is a host pointer, never a GPU address: asked as one (host->gpu_ptr), a heap address between 16 MB and 512 GB,
    // as Windows gives them, names guest memory, and the registration would be copied from there, all zero: blocky halos)
    MEMORY_BASIC_INFORMATION mi{};
    if (VirtualQuery(p, &mi, sizeof mi) == sizeof mi && mi.State == MEM_COMMIT &&
        (mi.Protect & (PAGE_READONLY | PAGE_READWRITE | PAGE_WRITECOPY)) && !(mi.Protect & PAGE_GUARD) &&
        q + n <= (uintptr_t)mi.BaseAddress + mi.RegionSize)
        return p;
    static int logged;
    if (logged++ < 8) logf("vk: descriptor outside guest memory: refused");
    return nullptr;
}
void register_texture(int id, const nvn_tex* t, const nvn_view* v) {
    if (id < 0 || id >= (1 << 20) || !t) return;
    t = (const nvn_tex*)descriptor_ok(t, sizeof(nvn_tex));
    if (!t) return;
    v = (const nvn_view*)descriptor_ok(v, sizeof(nvn_view));   // a bad view only loses the view
    register_texture_copy(id, *t, v);
}
void register_texture_copy(int id, const nvn_tex& tex, const nvn_view* v) {
    if (id < 0 || id >= (1 << 20)) return;
    const nvn_tex* t = &tex;
    std::lock_guard lk(reg_mu);
    auto& r = *texture_slot(id, &t->serial);
    {   // (slots registered again at another size: the dynamic resolution's steps, counted and logged now and then)
        static int64_t resized, all;
        all++;
        if (r.ok && (r.t.d.width != t->d.width || r.t.d.height != t->d.height)) {
            resized++;
            static int64_t logged_at = 0;
            if (resized - logged_at >= 200000) {
                logged_at = resized;
                logf("vk: texture slots registered again at another size: %lld (of %lld registrations; slot %d %ux%u -> %ux%u)",
                     (long long)resized, (long long)all, id, r.t.d.width, r.t.d.height, t->d.width, t->d.height);
            }
        }
    }
    const auto store = transfer_texture_store();
    // Under reg_mu the last registration is still at its serial's tail.
    // Release marks slots but leaves the list intact.
    static int last_id = -1;
    const bool repeat = registry || (store && id == last_id && r.t.serial == t->serial);
    auto it = !repeat && r.ok ? regs_by_serial.find(r.t.serial) : regs_by_serial.end();
    bool reindex = true;
    if (store) {
        const bool at_tail = repeat || (it != regs_by_serial.end() && !it->second.empty() && it->second.back() == id);
        reindex = store(&r, t, v, at_tail);
    } else {
        r.t = *t;
        r.has_view = v != nullptr;
        r.v = v ? *v : nvn_view{};
        r.ok = true;
        r.released = false;
    }
    if (reindex && it != regs_by_serial.end()) {
        std::erase(it->second, id);
        if (store && it->first == t->serial) {
            // Same serial, different tail. Reuse this list without a second lookup.
            it->second.push_back(id);
            reindex = false;
        } else if (it->second.empty()) {
            regs_by_serial.erase(it);
        }
    }
    if (!registry && reindex) {
        regs_by_serial[t->serial].push_back(id);
    }
    last_id = id;
    slot_versions[id].fetch_add(1, std::memory_order_acq_rel);
    reg_gen++;   // (after the slot's version: the note at reg_gen)
}
uint32_t texture_slot_version(int id) {
    return id >= 0 && id < kSlotVersions ? slot_versions[id].load(std::memory_order_acquire) : 0;
}
uint64_t registrations_generation() {
    return reg_gen.load(std::memory_order_acquire);
}
void register_sampler(int id, const nvn_samp_par* p) {
    if (id < 0 || id >= (1 << 12) || !p) return;
    p = (const nvn_samp_par*)descriptor_ok(p, sizeof(nvn_samp_par));
    if (!p) return;
    register_sampler_copy(id, *p);
}
void register_sampler_copy(int id, const nvn_samp_par& par) {
    if (id < 0 || id >= (1 << 12)) return;
    std::lock_guard lk(reg_mu);
    auto& slot = *sampler_slot(id, true);
    bool changed;
    if (const auto store = transfer_sampler_store()) {
        changed = store(&slot, &par);
    } else {
        changed = !slot.ok || std::memcmp(&slot.p, &par, sizeof par);
        slot.p = par;
        slot.ok = 1;
    }
    // sampler_for reads the generation before sampler_make checks the slot.
    // Publish the slot first so a new generation cannot cache old parameters.
    samp_versions[id].fetch_add(1, std::memory_order_acq_rel);
    if (changed) samp_gen.fetch_add(1, std::memory_order_acq_rel);
}
uint32_t sampler_slot_version(int id) {
    return id >= 0 && id < kSampVersions ? samp_versions[id].load(std::memory_order_acquire) : 0;
}
uint64_t sampler_registrations_generation() {
    return samp_gen.load(std::memory_order_acquire);
}
void samplers_changed() {
    samp_gen.fetch_add(1, std::memory_order_acq_rel);
}
void texture_released(uint64_t serial) {
    std::lock_guard lk(reg_mu);
    const auto publish = [](int id) { slot_versions[id].fetch_add(1); };
    if (registry) {
        if (!registry_ops->release(registry.get(), serial, publish)) return;
    } else {
        auto it = regs_by_serial.find(serial);
        if (it == regs_by_serial.end()) return;
        for (int id : it->second)
            if (id >= 0 && (size_t)id < tex_regs.size()) tex_regs[id].released = true, publish(id);
    }
    reg_gen++;   // (after the slots' versions: the note at reg_gen)
}
bool texture_of(int id, nvn_tex* t, nvn_view* v, bool* has_view) {
    std::lock_guard lk(reg_mu);
    const auto* r = texture_slot(id, nullptr);
    if (!r || !r->ok) return false;
    *t = r->t, *v = r->v, *has_view = r->has_view;
    return true;
}
// Shader answers only need these two fields from the same registration.
bool texture_answer_source(int id, int* target, int* format) {
    std::lock_guard lk(reg_mu);
    const auto* r = texture_slot(id, nullptr);
    if (!r || !r->ok) return false;
    *target = r->has_view && r->v.set_target ? r->v.target : r->t.d.target;
    *format = r->has_view && r->v.set_format ? r->v.format : r->t.d.format;
    return true;
}
bool sampler_of(int id, nvn_samp_par* p) {
    std::lock_guard lk(reg_mu);
    const auto* slot = sampler_slot(id, false);
    if (!slot || !slot->ok) return false;
    *p = slot->p;
    return true;
}

void driver_bank(const NvnState& s, int bank, int stage, uint8_t d[0xA00]) {
    driver_bank_fill(s, bank, stage, d, 0xA00);
}

// (longshot) What task and mesh programs read through pointers: the words of their small storage buffers that are GPU addresses
// outside every binding, gathered into up to three regions of one pool each. c0 from 0x880 (after the mesh table, which nothing else
// uses) gives them to the programs as a table of storage buffers (translate_program.cpp AddGlobalTables). Without it those reads
// gave 0: skinned and instanced models lost their bones and collapsed into spikes.
constexpr uint32_t kPointerEntries = 3;
const PointerEntry* pointer_table(const NvnState& s, int stage) {
    thread_local nvn_pointer_table cached{};
    auto& e = cached.entries;
    static_assert(sizeof e == kPointerEntries * sizeof(PointerEntry));
    thread_local uint64_t for_gen = ~0ull;
    thread_local const NvnState* for_state = nullptr;
    thread_local int for_stage = -1;
    if (for_gen == s.bind_gen && for_state == &s && for_stage == stage) return e;
    for_gen = s.bind_gen, for_state = &s, for_stage = stage;
    std::memset(e, 0, sizeof e);
    if (const auto decode = transfer_pointer_table()) {
        cached = decode(s.ssbo[stage], stage, dev.props.limits.maxStorageBufferRange,
                        [](uint64_t a, void* dst, uint64_t n) -> int { return memory_read_as_submitted(a, dst, n); },
                        host->gpu_guest, gpu_pool_bounds);
        return e;
    }
    uint64_t found[32];
    uint32_t n = 0;
    const auto bound = [&](uint64_t v) {
        for (const nvn_p_bind_buf& b : s.ssbo[stage])
            if (b.addr && v >= b.addr && v < b.addr + b.size) return true;
        return false;
    };
    for (const nvn_p_bind_buf& b : s.ssbo[stage]) {
        if (!b.addr || !b.size || b.size > 0x100) continue;
        uint64_t w[32]{};
        const uint32_t words = (uint32_t)std::min<uint64_t>(b.size / 8, 32);
        if (!memory_read_as_submitted(b.addr, w, (uint64_t)words * 8)) continue;
        for (uint32_t i = 0; i < words && n < 32; i++) {
            const uint64_t v = w[i];
            if ((v & 3) || v < (1ull << 32) || v >= (1ull << 40) || !host->gpu_guest(v) || bound(v)) continue;
            bool have = false;
            for (uint32_t k = 0; k < n; k++) have |= found[k] == v;
            if (!have) found[n++] = v;
        }
    }
    std::sort(found, found + n);
    uint32_t regions = 0;
    if (stage == 5 || stage == 6 || stage == 7) {   // (EvilOOT) compute, task and mesh: whole pools
        // (mesh programs too: once the game's foliage draws were given work they read their instances through the same kind of
        // pointers, and with 1 MB regions every primitive was clipped away: positions read as 0)
        // The game's culling passes follow pointers found in their records into lists that hold more pointers, spread over one
        // ~100 MB pool: regions of 1 MB past the first pointers missed them, the reads gave 0 and every object was culled.
        // The pools that hold the pointers are bound whole (read by the shader's search; GPU-only, never copied back, as
        // vk_draw.cpp binds the table), as far as a storage buffer reaches.
        const uint64_t most = std::min<uint64_t>(dev.props.limits.maxStorageBufferRange, 0xFFFFFF00ull) & ~0xFFull;
        for (uint32_t i = 0; i < n && regions < kPointerEntries; i++) {
            const uint64_t lo = gpu_pool_start(found[i]), hi = gpu_pool_end(found[i]);
            if (!hi || hi <= lo) continue;
            bool have = false;
            for (uint32_t k = 0; k < regions; k++) have |= e[k].addr == lo;
            if (have) continue;
            e[regions++] = {lo, std::min<uint64_t>(hi - lo, most)};
        }
        return e;
    }
    for (uint32_t i = 0; i < n && regions < kPointerEntries; regions++) {
        const uint64_t first = found[i], end = gpu_pool_end(first);
        if (!end) {
            i++, regions--;
            continue;
        }
        while (i + 1 < n && found[i + 1] < end && found[i + 1] - first < (64ull << 20)) i++;
        // (past the last pointer: what is left of the pool, 1 MB at most)
        e[regions] = {first, std::min<uint64_t>(found[i] + (1ull << 20), end) - first};
        i++;
    }
    return e;
}

static nvn_bank_source bank_source(const NvnState& s, int bank, int stage, bool touches_table) {
    const CsLayout l = bank == 0 && stage == 5 ? cs_layout(s) : CsLayout{};
    const bool table = touches_table && (stage == 6 || stage == 7 || (stage == 5 && l.end() <= kPointerTable));
    return {s.ubo[stage], s.ssbo[stage], s.tex[stage], s.img[stage], s.grid, s.cs_push,
            table ? pointer_table(s, stage) : nullptr, s.cs_push_n, {l.ubo, l.ssbo, l.tex, l.img, l.push}};
}

// Keep driver_bank_word independent for RX_VK_CHECK_BANKS and as the C++ fallback.
uint32_t shader_bank_word(const NvnState& s, int bank, int stage, uint32_t offset) {
    if (stage < 0 || stage >= kNvnStages || offset >= 0xA00 || (offset & 3)) return 0;
    if (const auto decode = transfer_bank_word()) {
        const bool table = bank == 0 && offset >= kPointerTable && offset < kPointerTable + 16 * kPointerEntries;
        const auto src = bank_source(s, bank, stage, table);
        return decode(bank, stage, offset, &src, s.samp[stage]);
    }
    return driver_bank_word(s, bank, stage, offset);
}

bool try_shader_bank_range(const NvnState& s, int stage, uint32_t offset, nvn_bank_range& result) {
    // Only aligned slots stay in one table. Preserve individual word bounds for all other reads.
    if (stage >= 0 && stage < kNvnStages && offset < 0xA00 && !(offset & 15)) {
        if (const auto decode = transfer_bank_range()) {
            const auto src = bank_source(s, 0, stage, offset >= kPointerTable && offset < kPointerTable + 16 * kPointerEntries);
            result = decode(stage, offset, &src);
            return true;
        }
    }
    return false;
}

nvn_bank_range shader_bank_range(const NvnState& s, int stage, uint32_t offset) {
    nvn_bank_range result;
    if (try_shader_bank_range(s, stage, offset, result)) return result;
    const uint64_t addr = shader_bank_word(s, 0, stage, offset) | uint64_t{shader_bank_word(s, 0, stage, offset + 4)} << 32;
    return {addr, shader_bank_word(s, 0, stage, offset + 8)};
}

void driver_bank_fill(const NvnState& s, int bank, int stage, uint8_t* d, uint32_t n) {
    if (stage >= 0 && stage < kNvnStages) {
        if (bank == 2) {
            if (const auto decode = transfer_handle_bank())
                return decode(d, n, s.tex[stage], s.img[stage], s.samp[stage]);
        } else if (bank == 0) {
            if (const auto decode = transfer_constant_bank()) {
                const auto src = bank_source(s, bank, stage, n > kPointerTable);
                return decode(d, n, stage, &src);
            }
        }
    }
    std::memset(d, 0, n);
    if (stage < 0 || stage >= kNvnStages) return;
    auto put = [&](uint32_t off, uint32_t v) {
        if (off + 4 <= n) std::memcpy(d + off, &v, 4);
    };
    auto entry = [&](uint32_t off, const nvn_p_bind_buf& e) {
        put(off, (uint32_t)e.addr), put(off + 4, (uint32_t)(e.addr >> 32)), put(off + 8, (uint32_t)e.size);
    };
    if (bank == 2) {   // (driver_bank_word's layout: handles' low words, 8 bytes a slot)
        for (uint32_t i = 0; i < 32 && 0x20 + 8 * i < n; i++) put(0x20 + 8 * i, (uint32_t)s.tex[stage][i]);
        for (uint32_t i = 0; i < 9 && 0x120 + 8 * i < n; i++) put(0x120 + 8 * i, (uint32_t)s.img[stage][i]);
        for (uint32_t i = 0; i < 128 && 0x168 + 8 * i < n; i++) put(0x168 + 8 * i, (uint32_t)s.tex[stage][i]);
        for (uint32_t i = 0; i < 128 && 0x568 + 8 * i < n; i++) put(0x568 + 8 * i, (uint32_t)s.samp[stage][i]);
        return;
    }
    if (bank != 0) return;
    if (stage == 5) {
        const CsLayout l = cs_layout(s);
        for (uint32_t i = 0; i < 3; i++) put(4 * i, s.grid[i]);
        for (uint32_t o = 0; o + 4 <= l.push && 0x10 + o + 4 <= n; o += 4) {   // (longshot) the push area
            uint32_t v = 0;
            if (o + 4 <= s.cs_push_n) std::memcpy(&v, s.cs_push + o, 4);
            put(0x10 + o, v);
        }
        for (uint32_t i = 0; i < std::min(l.ubo, 16u); i++) entry(l.ubo_at() + 16 * i, s.ubo[5][i]);
        for (uint32_t i = 0; i < std::min(l.ssbo, 16u); i++) entry(l.ssbo_at() + 16 * i, s.ssbo[5][i]);
        for (uint32_t i = 0; i < l.tex && l.tex_at() + 8 * i < n; i++) put(l.tex_at() + 8 * i, (uint32_t)s.tex[5][std::min(i, 127u)]);
        for (uint32_t i = 0; i < l.img && l.img_at() + 8 * i < n; i++) put(l.img_at() + 8 * i, (uint32_t)s.img[5][std::min(i, 31u)]);
        // (EvilOOT) compute programs read through pointers kept in their small storage buffers too (the game's culling passes:
        // their object lists, reached through the setup pass's records): the same table as task and mesh programs get, at
        // 0x880, past the layout (translate_program.cpp AddGlobalTables gives it to compute programs whose layout ends before)
        if (l.end() <= kPointerTable && n > kPointerTable) {
            const PointerEntry* e = pointer_table(s, 5);
            for (uint32_t i = 0; i < kPointerEntries; i++) {
                const uint32_t off = kPointerTable + 16 * i;
                put(off, (uint32_t)e[i].addr), put(off + 4, (uint32_t)(e[i].addr >> 32)), put(off + 8, (uint32_t)e[i].size);
            }
        }
        return;
    }
    static constexpr uint32_t kSsboTable[kNvnStages] = {0x110, 0x510, 0x410, 0x210, 0x310, 0, 0x670, 0x770};
    if (const uint32_t base = kSsboTable[stage])
        for (uint32_t i = 0; i < 16 && base + 16 * i < n; i++) entry(base + 16 * i, s.ssbo[stage][i]);
    if ((stage == 6 || stage == 7) && n > kPointerTable) {
        const PointerEntry* e = pointer_table(s, stage);
        for (uint32_t i = 0; i < kPointerEntries; i++) {
            const uint32_t off = kPointerTable + 16 * i;
            put(off, (uint32_t)e[i].addr), put(off + 4, (uint32_t)(e[i].addr >> 32)), put(off + 8, (uint32_t)e[i].size);
        }
    }
    if (stage == 0) put(0x610, std::bit_cast<uint32_t>(2047.9375f));
}

/// (longshot) the bound compute program's texture and image slot counts (its control section's)
void cs_slot_counts(const NvnState& s, uint32_t* tex, uint32_t* img) {
    const CsLayout l = cs_layout(s);
    *tex = l.tex, *img = l.img;
}

uint32_t driver_bank_word(const NvnState& s, int bank, int stage, uint32_t offset) {
    if (stage < 0 || stage >= kNvnStages || offset + 4 > 0xA00 || (offset & 3)) return 0;
    auto lo = [](uint64_t v) { return (uint32_t)v; };
    auto hi = [](uint64_t v) { return (uint32_t)(v >> 32); };
    if (bank == 2) {
        if (offset & 7) return 0;
        if (offset >= 0x568 && offset < 0x568 + 8 * 128) return lo(s.samp[stage][(offset - 0x568) / 8]);
        if (offset >= 0x168 && offset < 0x168 + 8 * 128) return lo(s.tex[stage][(offset - 0x168) / 8]);
        if (offset >= 0x120 && offset < 0x120 + 8 * 9) return lo(s.img[stage][(offset - 0x120) / 8]);
        if (offset >= 0x20 && offset < 0x20 + 8 * 32) return lo(s.tex[stage][(offset - 0x20) / 8]);
        return 0;
    }
    if (bank != 0) return 0;
    if (stage == 5) {
        const CsLayout l = cs_layout(s);
        if (offset < 0x10) return offset < sizeof s.grid ? s.grid[offset / 4] : 0;
        auto entry = [&](const nvn_p_bind_buf& e, uint32_t in) -> uint32_t {
            return in == 0 ? lo(e.addr) : in == 4 ? hi(e.addr) : in == 8 ? (uint32_t)e.size : 0;
        };
        if (offset < l.ubo_at()) {   // (longshot) the push area
            uint32_t v = 0;
            if (offset - 0x10 + 4 <= s.cs_push_n) std::memcpy(&v, s.cs_push + (offset - 0x10), 4);
            return v;
        }
        if (offset < l.ssbo_at())
            return (offset - l.ubo_at()) / 16 < 16 ? entry(s.ubo[5][(offset - l.ubo_at()) / 16], (offset - l.ubo_at()) % 16) : 0;
        if (offset < l.tex_at())
            return (offset - l.ssbo_at()) / 16 < 16 ? entry(s.ssbo[5][(offset - l.ssbo_at()) / 16], (offset - l.ssbo_at()) % 16) : 0;
        if (offset < l.img_at()) return (offset & 7) ? 0 : lo(s.tex[5][std::min<uint32_t>((offset - l.tex_at()) / 8, 127)]);
        if (offset < l.end()) return (offset & 7) ? 0 : lo(s.img[5][std::min<uint32_t>((offset - l.img_at()) / 8, 31)]);
        // (EvilOOT) compute's pointer table, as task and mesh programs' (translate_program.cpp AddGlobalTables): past the
        // layout's end only
        if (l.end() <= kPointerTable && offset >= kPointerTable && offset < kPointerTable + 16 * kPointerEntries) {
            const PointerEntry& e = pointer_table(s, 5)[(offset - kPointerTable) / 16];
            const uint32_t in = (offset - kPointerTable) % 16;
            return in == 0 ? lo(e.addr) : in == 4 ? hi(e.addr) : in == 8 ? (uint32_t)e.size : 0;
        }
        return 0;
    }
    // (the storage buffer tables: 0x110 + 0x100 a hardware stage: vertex 0x110, tessellation control 0x210 and
    // evaluation 0x310, geometry 0x410, fragment 0x510; NVN2's task and mesh stages at 0x670 and 0x770: the game binds index 0 to
    // both and its programs read those addresses. Taken for slot 6 of tables at 0x610 and 0x710, every task program read a null
    // buffer, found nothing to draw and made no primitives: the door, the fences and all else drawn this way never showed)
    static constexpr uint32_t kSsboTable[kNvnStages] = {0x110, 0x510, 0x410, 0x210, 0x310, 0, 0x670, 0x770};
    const uint32_t base = kSsboTable[stage];
    auto table = [&](const nvn_p_bind_buf* t, uint32_t at) -> uint32_t {
        const nvn_p_bind_buf& e = t[(offset - at) / 16];
        switch ((offset - at) % 16) {
        case 0: return lo(e.addr);
        case 4: return hi(e.addr);
        case 8: return (uint32_t)e.size;
        default: return 0;
        }
    };
    if (base && offset >= base && offset < base + 16 * 16) return table(s.ssbo[stage], base);
    if ((stage == 6 || stage == 7) && offset >= kPointerTable && offset < kPointerTable + 16 * kPointerEntries) {
        const PointerEntry& e = pointer_table(s, stage)[(offset - kPointerTable) / 16];
        const uint32_t in = (offset - kPointerTable) % 16;
        return in == 0 ? lo(e.addr) : in == 4 ? hi(e.addr) : in == 8 ? (uint32_t)e.size : 0;
    }
    if (stage == 0 && offset == 0x610) return std::bit_cast<uint32_t>(2047.9375f);
    return 0;
}

} // namespace mkwvk
