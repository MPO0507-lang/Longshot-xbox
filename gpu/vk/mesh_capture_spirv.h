// SPDX-License-Identifier: GPL-3.0-or-later
// (longshot, #1449) The mesh capture's way into a mesh program of the game (vk_draw.cpp mesh_capture_after): a task and a
// mesh module's SPIR-V changed so that a draw of the program writes the corners it makes into a buffer of ours, by a
// slot that names the mesh workgroup. Nothing of Vulkan here, so that tests/mesh_capture_spirv.cpp can run it alone on
// modules pulled out of a local program cache, and spirv-val can check what it makes.
//
// Why: the decorative short blades (program 8a8304edb7bdf4bf) are drawn by a task and a mesh stage whose wind and push
// are worked out IN the mesh stage each frame, from its constant buffers c4 and c5. Their motion is their corners of this
// frame against the same corners with the frame before's c4 and c5. So the program is drawn twice more after the game's
// draw, nothing rasterized: run A with this frame's c4 and c5, run B with the frame before's, both through copies of ours
// (set kSet, bindings kC4 and kC5), both with this frame's camera, list and task stage, so a mesh workgroup of run A
// has the same blades, in the same order, as the one of run B with the same key.
//
// The task module: before OpEmitMeshTasksEXT its workgroup's number goes into payload word kTaskWord (the game's payload
// is 800 words and its last words are not used: dlss_meshcap.h).
// The mesh module, after its one OpSetMeshOutputsEXT: the subgroup's elected lane takes a slot from the run's counter
// (one atomic; the other lanes add 0 and read the elected lane's by OpGroupNonUniformBroadcastFirst, so no branch is
// added; the workgroup is one subgroup), and every lane writes the slot's
// header (the key, the vertex and primitive counts), every Position store again into the slot's corners, and (run A)
// every triangle's indices packed in a word. A workgroup with no slot (no vertices, a task past the table, the arena
// full) writes into the arena's trash words instead. Run B also writes key -> slot + 1 into the map, which the upscale
// reads (dlss_meshcap.h, shaders/dlss_meshcap.vert). Where things go is in the run's parameters (set kSet, binding
// kParams: dlss_meshcap.h Params), so one module serves both runs.
// The copies must not write the game's memory a second and a third time: the short blades' mesh stage adds to a counter
// of the game's (an atomic on a storage buffer), and with the two runs counting too the moss on the rocks was drawn three
// times (PM, 2026-12-13: "the rocks and dividers duped"). So every atomic of the game's on a storage buffer or memory by
// its address gets the value that leaves the memory as it is (0 for an add, all ones for an and ...), and a module whose
// code that runs stores into the game's memory, or has an atomic that cannot be made harmless, is not patched.
#pragma once

#include <cstdint>
#include <cstring>
#include <string>
#include <unordered_map>
#include <unordered_set>
#include <vector>

namespace mesh_capture_spirv {

constexpr uint32_t kSet = 1;          // (the descriptor set of ours: the program's own are all in set 0)
constexpr uint32_t kArena = 0, kC4 = 1, kC5 = 2, kParams = 3;   // (its bindings)
constexpr uint32_t kTaskWord = 799;   // (the payload word the task's number goes in)
constexpr uint32_t kMeshPerTask = 32; // (the mesh workgroups a task launches at most: the game's EmitMeshTasks min(n, 32))
constexpr uint32_t kSlotHead = 4, kCorners = 96;   // (a slot: its header, then 96 corners of 4 words; run A then 96 words of indices)
constexpr uint32_t kVersion = 3;   // (2: the arena's writes are atomic stores; a workgroup must fit one subgroup. 3: the
                                     // slot is taken by the elected lane and broadcast from it)

namespace detail {
enum : uint32_t {
    OpName = 5, OpEntryPoint = 15, OpExecutionMode = 16, OpCapability = 17, OpTypeVoid = 19, OpTypeBool = 20, OpTypeInt = 21, OpTypeFloat = 22, OpTypeVector = 23,
    OpTypeArray = 28, OpTypeRuntimeArray = 29, OpTypeStruct = 30, OpTypePointer = 32, OpConstant = 43, OpFunction = 54,
    OpVariable = 59, OpLoad = 61, OpStore = 62, OpAccessChain = 65, OpDecorate = 71, OpMemberDecorate = 72,
    OpCompositeExtract = 81, OpBitcast = 124, OpIAdd = 128, OpIMul = 132, OpLogicalAnd = 167, OpSelect = 169, OpIEqual = 170,
    OpINotEqual = 171, OpULessThan = 176, OpShiftLeftLogical = 196, OpBitwiseOr = 197, OpAtomicIAdd = 234,
    OpGroupNonUniformElect = 333, OpGroupNonUniformBroadcastFirst = 338, OpEmitMeshTasksEXT = 5294, OpSetMeshOutputsEXT = 5295,
    OpFunctionEnd = 56, OpFunctionCall = 57, OpInBoundsAccessChain = 66, OpPtrAccessChain = 67, OpImageWrite = 99,
    OpConvertUToPtr = 120, OpCopyMemory = 63, OpAtomicStore = 228, OpAtomicExchange = 229, OpAtomicCompareExchange = 230,
    OpAtomicCompareExchangeWeak = 231, OpAtomicIIncrement = 232, OpAtomicIDecrement = 233, OpAtomicISub = 235,
    OpAtomicSMin = 236, OpAtomicUMin = 237, OpAtomicSMax = 238, OpAtomicUMax = 239, OpAtomicAnd = 240, OpAtomicOr = 241,
    OpAtomicXor = 242,
};
constexpr uint32_t kMagic = 0x07230203, kMeshExt = 5365, kTaskExt = 5364, kBuiltIn = 11, kBinding = 33, kDescriptorSet = 34,
                   kBlock = 2, kArrayStride = 6, kOffset = 35, kPosition = 0, kWorkgroupId = 26, kLocalInvocationId = 27,
                   kTriangleIndices = 5296, kInput = 1, kUniform = 2, kStorageBuffer = 12, kPayload = 5402, kScopeDevice = 1,
                   kScopeSubgroup = 3, kPhysicalStorageBuffer = 5349, kImage = 11, kLocalSize = 17, kGroupNonUniformBallot = 64,
                   kVersion13 = 0x10300, kOutputVertices = 26, kOutputPrimitives = 5270;

struct Out {
    std::vector<uint32_t>& w;
    void op(uint32_t code, std::initializer_list<uint32_t> operands) {
        w.push_back((uint32_t)(operands.size() + 1) << 16 | code);
        w.insert(w.end(), operands);
    }
};

/// What both patches read of a module
struct Scan {
    uint32_t bound = 0, version = 0;
    uint32_t lanes = 0;     // (its workgroup's invocations, LocalSize x * y * z; 0: none given)
    uint32_t max_vertices = 0, max_primitives = 0;   // (its OutputVertices and OutputPrimitivesEXT; 0: none given)
    bool ballot = false;    // (it declares GroupNonUniformBallot, which OpGroupNonUniformBroadcast needs)
    size_t entry_at = 0, first_function = 0, last_decorate_end = 0;
    uint32_t model = 0;
    uint32_t u32 = 0, f32 = 0, boolean = 0, u32x3 = 0;
    uint32_t position = 0, indices = 0, workgroup_id = 0, local_id = 0, payload = 0, payload_u32 = 0;
    std::unordered_map<uint32_t, uint32_t> builtins;      // (variable -> builtin)
    std::unordered_map<uint32_t, uint32_t> u32_constant;  // (value -> id)
    std::unordered_map<uint32_t, std::string> names;
    std::unordered_map<uint32_t, uint32_t> pointer_class; // (pointer type -> storage class)
    std::unordered_map<uint32_t, uint32_t> pointer_type;  // (pointer type -> pointee)
    struct Chain { uint32_t base; std::vector<uint32_t> indices; };
    std::unordered_map<uint32_t, Chain> chains;
    std::vector<size_t> set_mesh_outputs, emit_mesh_tasks;
    // (the game's writes to memory: the atomics on it, by place, and whether code that runs stores into it otherwise)
    std::unordered_map<size_t, uint32_t> harmless;   // (an atomic's place -> the value operand's place's new value; ~0u: 0)
    std::vector<std::pair<uint32_t, size_t>> writes; // (a store or an atomic that cannot be made harmless: its function, place)
    std::unordered_map<uint32_t, std::vector<uint32_t>> calls;   // (function -> the functions it calls)
    uint32_t main = 0;
};

inline bool scan(const std::vector<uint32_t>& in, Scan& s, const char*& why) {
    const size_t n = in.size();
    if (n < 6 || in[0] != kMagic) return why = "not SPIR-V", false;
    s.bound = in[3], s.version = in[1];
    std::unordered_map<uint32_t, uint32_t> variable_type;   // (variable -> its pointer type)
    std::unordered_map<uint32_t, uint32_t> ptr_type;        // (a pointer's id -> its type: variables, chains, by address)
    std::unordered_map<uint32_t, uint32_t> int_width;       // (an integer type -> its width; signed in bit 8)
    uint32_t function = 0;
    std::vector<std::tuple<size_t, uint32_t, uint32_t, uint32_t>> atomics;   // (place, opcode, function, pointer)
    const auto memory_class = [&](uint32_t pointer) {
        const auto t = ptr_type.find(pointer);
        if (t == ptr_type.end()) return false;
        const auto c = s.pointer_class.find(t->second);
        return c != s.pointer_class.end() && (c->second == kStorageBuffer || c->second == kPhysicalStorageBuffer || c->second == kImage);
    };
    for (size_t at = 5; at < n;) {
        const uint32_t count = in[at] >> 16, code = in[at] & 0xffff;
        if (!count || at + count > n) return why = "a broken instruction", false;
        const uint32_t* a = &in[at];
        switch (code) {
        case OpName:
            if (count >= 3) s.names[a[1]] = std::string(reinterpret_cast<const char*>(&a[2]), strnlen(reinterpret_cast<const char*>(&a[2]), (count - 2) * 4));
            break;
        case OpCapability:
            if (count == 2 && a[1] == kGroupNonUniformBallot) s.ballot = true;
            break;
        case OpExecutionMode:
            if (count == 6 && a[2] == kLocalSize) s.lanes = a[3] * a[4] * a[5];
            if (count == 4 && a[2] == kOutputVertices) s.max_vertices = a[3];
            if (count == 4 && a[2] == kOutputPrimitives) s.max_primitives = a[3];
            break;
        case OpEntryPoint:
            if (s.entry_at) return why = "more than one entry point", false;
            s.entry_at = at, s.model = a[1], s.main = a[2];
            break;
        case OpDecorate:
            if (count == 4 && a[2] == kBuiltIn) s.builtins[a[1]] = a[3];
            s.last_decorate_end = at + count;
            break;
        case OpMemberDecorate: s.last_decorate_end = at + count; break;
        case OpTypeBool: s.boolean = a[1]; break;
        case OpTypeInt:
            if (a[2] == 32 && a[3] == 0 && !s.u32) s.u32 = a[1];
            int_width[a[1]] = a[2] | (a[3] ? 0x100u : 0u);
            break;
        case OpTypeFloat:
            if (a[2] == 32 && !s.f32) s.f32 = a[1];
            break;
        case OpTypeVector:
            if (s.u32 && a[2] == s.u32 && a[3] == 3 && !s.u32x3) s.u32x3 = a[1];
            break;
        case OpTypePointer:
            s.pointer_class[a[1]] = a[2], s.pointer_type[a[1]] = a[3];
            if (a[2] == kPayload && s.u32 && a[3] == s.u32 && !s.payload_u32) s.payload_u32 = a[1];
            break;
        case OpConstant:
            if (count == 4 && s.u32 && a[1] == s.u32 && !s.u32_constant.count(a[3])) s.u32_constant[a[3]] = a[2];
            break;
        case OpVariable:
            variable_type[a[2]] = a[1], ptr_type[a[2]] = a[1];
            if (a[3] == kPayload) s.payload = a[2];
            break;
        case OpFunction:
            if (!s.first_function) s.first_function = at;
            function = a[2];
            break;
        case OpFunctionEnd: function = 0; break;
        case OpFunctionCall: s.calls[function].push_back(a[3]); break;
        case OpAccessChain:
            if (count >= 5) s.chains[a[2]] = {a[3], std::vector<uint32_t>(a + 4, a + count)};
            ptr_type[a[2]] = a[1];
            break;
        case OpInBoundsAccessChain:
        case OpPtrAccessChain:
        case OpConvertUToPtr: ptr_type[a[2]] = a[1]; break;
        case OpStore:
        case OpAtomicStore:
            if (memory_class(a[1])) s.writes.push_back({function, at});
            break;
        case OpCopyMemory:
            if (memory_class(a[1])) s.writes.push_back({function, at});
            break;
        case OpImageWrite: s.writes.push_back({function, at}); break;
        case OpAtomicExchange: case OpAtomicCompareExchange: case OpAtomicCompareExchangeWeak: case OpAtomicIIncrement:
        case OpAtomicIDecrement: case OpAtomicIAdd: case OpAtomicISub: case OpAtomicSMin: case OpAtomicUMin: case OpAtomicSMax:
        case OpAtomicUMax: case OpAtomicAnd: case OpAtomicOr: case OpAtomicXor:
            if (memory_class(a[3])) atomics.push_back({at, code, function, a[1]});
            break;
        case OpSetMeshOutputsEXT: s.set_mesh_outputs.push_back(at); break;
        case OpEmitMeshTasksEXT: s.emit_mesh_tasks.push_back(at); break;
        }
        at += count;
    }
    for (const auto& [var, b] : s.builtins) {
        if (b == kPosition) s.position = var;
        if (b == kTriangleIndices) s.indices = var;
        if (b == kWorkgroupId) s.workgroup_id = var;
        if (b == kLocalInvocationId) s.local_id = var;
    }
    if (!s.entry_at || !s.first_function || !s.last_decorate_end) return why = "no entry point, function or decoration", false;
    if (!s.u32 || !s.u32x3) return why = "no 32-bit unsigned type", false;
    // (an atomic of the game's on its memory: the value that leaves it as it is, as a 32-bit constant; one with none (an
    // exchange, a compare, an increment, a 64-bit one) is a write that cannot be made harmless)
    for (const auto& [at, code, fn, type] : atomics) {
        const auto w = int_width.find(type);
        const bool is32 = w != int_width.end() && (w->second & 0xff) == 32, sgn = w != int_width.end() && (w->second & 0x100);
        uint32_t v = 0;
        bool ok = is32;
        switch (code) {
        case OpAtomicIAdd: case OpAtomicISub: case OpAtomicOr: case OpAtomicXor: case OpAtomicUMax: v = 0; break;
        case OpAtomicAnd: case OpAtomicUMin: v = ~0u; break;
        case OpAtomicSMax: v = 0x80000000u; break;
        case OpAtomicSMin: v = 0x7fffffffu; break;
        default: ok = false;
        }
        (void)sgn;
        if (ok) s.harmless[at] = v;
        else s.writes.push_back({fn, at});
    }
    return true;
}

inline uint32_t constant(Scan& s, Out& types, uint32_t v);

/// Whether code that runs (the entry point and the functions it calls) has a write of the game's memory left
inline bool writes_left(const Scan& s) {
    std::unordered_set<uint32_t> runs{s.main};
    std::vector<uint32_t> todo{s.main};
    while (!todo.empty()) {
        const uint32_t f = todo.back();
        todo.pop_back();
        if (const auto c = s.calls.find(f); c != s.calls.end())
            for (const uint32_t g : c->second)
                if (runs.insert(g).second) todo.push_back(g);
    }
    for (const auto& [fn, at] : s.writes)
        if (runs.count(fn)) return true;
    return false;
}

/// An instruction as it is, or (an atomic of the game's on its memory) with the value that leaves the memory as it is
inline void copy_instruction(const std::vector<uint32_t>& in, size_t at, Scan& s, Out& types, std::vector<uint32_t>& out) {
    const uint32_t count = in[at] >> 16;
    const size_t first = out.size();
    out.insert(out.end(), in.begin() + at, in.begin() + at + count);
    if (const auto h = s.harmless.find(at); h != s.harmless.end()) out[first + 6] = constant(s, types, h->second);
}

/// The entry point at `at` with the ids `add` put at the end of its interface: those the patch adds (always), and,
/// from SPIR-V 1.4 on, where the interface must name every global the entry point uses, the ones the patch reads that
/// the module's own code may not use (`if_used`: each one not named there yet)
inline void entry_with(const std::vector<uint32_t>& in, size_t at, const Scan& s, std::initializer_list<uint32_t> add,
                       std::initializer_list<uint32_t> if_used, std::vector<uint32_t>& out) {
    const uint32_t count = in[at] >> 16;
    std::vector<uint32_t> more(add);
    if (s.version >= 0x10400)
        for (const uint32_t v : if_used) {
            bool named = false;
            for (uint32_t k = 3; k < count; k++) named |= in[at + k] == v;
            if (v && !named) more.push_back(v);
        }
    out.push_back((count + (uint32_t)more.size()) << 16 | (in[at] & 0xffffu));
    out.insert(out.end(), in.begin() + (ptrdiff_t)at + 1, in.begin() + (ptrdiff_t)(at + count));
    out.insert(out.end(), more.begin(), more.end());
}

/// The id of a u32 constant, made in `types` when the module has none
inline uint32_t constant(Scan& s, Out& types, uint32_t v) {
    if (const auto it = s.u32_constant.find(v); it != s.u32_constant.end()) return it->second;
    const uint32_t id = s.bound++;
    types.op(OpConstant, {s.u32, id, v});
    s.u32_constant[v] = id;
    return id;
}
}   // namespace detail

/// in: a task module. out: the same, its workgroup's number stored in payload word kTaskWord before it launches the mesh
/// workgroups (true). Else out is left alone and *why says what was missing
inline bool patch_task(const std::vector<uint32_t>& in, std::vector<uint32_t>& out, const char** why = nullptr) {
    using namespace detail;
    const char* dummy;
    const char*& reason = why ? *why : dummy;
    Scan s;
    if (!scan(in, s, reason)) return false;
    if (s.model != kTaskExt) return reason = "not a task module", false;
    if (s.emit_mesh_tasks.size() != 1) return reason = "not one OpEmitMeshTasksEXT", false;
    if (!s.payload || !s.payload_u32 || !s.workgroup_id) return reason = "no payload or no workgroup id", false;
    if (writes_left(s)) return reason = "its code writes the game's memory otherwise than by a harmless atomic", false;
    std::vector<uint32_t> types;
    Out ty{types};
    const uint32_t word = constant(s, ty, kTaskWord), zero = constant(s, ty, 0), ones = constant(s, ty, ~0u);
    const uint32_t smin = constant(s, ty, 0x80000000u), smax = constant(s, ty, 0x7fffffffu);
    (void)zero, (void)ones, (void)smin, (void)smax;
    out.clear();
    out.reserve(in.size() + types.size() + 32);
    Out o{out};
    out.insert(out.end(), in.begin(), in.begin() + 5);
    const size_t n = in.size();
    for (size_t at = 5; at < n;) {
        const uint32_t count = in[at] >> 16;
        if (at == s.first_function) out.insert(out.end(), types.begin(), types.end());
        if (at == s.emit_mesh_tasks[0]) {
            const uint32_t v = s.bound++, x = s.bound++, p = s.bound++;
            o.op(OpLoad, {s.u32x3, v, s.workgroup_id});
            o.op(OpCompositeExtract, {s.u32, x, v, 0});
            o.op(OpAccessChain, {s.payload_u32, p, s.payload, word});
            o.op(OpStore, {p, x});
        }
        if (at == s.entry_at) entry_with(in, at, s, {}, {s.workgroup_id, s.payload}, out);   // (what the store reads)
        else copy_instruction(in, at, s, ty, out);
        at += count;
    }
    out[3] = s.bound;
    return true;
}

/// in: a mesh module (the translator's: its outputs through Position and PrimitiveTriangleIndicesEXT arrays indexed by the
/// vertex or primitive, its constant buffers named c0, c3, c4 ...). out: the same with c4 and c5 read from our set, and
/// what it draws copied into the arena (true). Else out is left alone and *why says what was missing.
/// subgroup_lanes: the lanes the device's subgroups are known to hold in a mesh stage (vk_draw.cpp mesh_capture_variant:
/// 32 where the stage is pinned to 32, the fixed size where the device has one, else 0). The workgroup's slot is taken
/// by its lane 0 and handed to the others by a subgroup broadcast, so a workgroup with more lanes than one subgroup holds
/// is refused: its later subgroups would write into another workgroup's slot
inline bool patch_mesh(const std::vector<uint32_t>& in, std::vector<uint32_t>& out, const char** why = nullptr,
                       uint32_t subgroup_lanes = 32) {
    using namespace detail;
    const char* dummy;
    const char*& reason = why ? *why : dummy;
    Scan s;
    if (!scan(in, s, reason)) return false;
    if (s.model != kMeshExt) return reason = "not a mesh module", false;
    if (s.set_mesh_outputs.size() != 1) return reason = "not one OpSetMeshOutputsEXT", false;
    if (!s.lanes || s.lanes > subgroup_lanes) return reason = "its workgroup may be more than one subgroup", false;
    // (a slot holds kCorners corners and kCorners triangles: a module that may write more would write past its slot,
    // its copies indexed by the game's own vertex and primitive numbers)
    if (!s.max_vertices || s.max_vertices > kCorners || !s.max_primitives || s.max_primitives > kCorners)
        return reason = "its outputs are more than a slot holds", false;
    if (s.version < kVersion13) return reason = "SPIR-V before 1.3: no subgroup operations", false;
    if (!s.position || !s.indices || !s.workgroup_id || !s.payload || !s.payload_u32 || !s.f32 || !s.boolean)
        return reason = "no Position, triangle indices, workgroup id, payload, float or bool", false;
    std::unordered_set<uint32_t> c4, c5;
    for (const auto& [id, name] : s.names) {
        if (name == "c4") c4.insert(id);
        if (name == "c5") c5.insert(id);
    }
    if (c4.empty() || c5.empty()) return reason = "no constant buffers named c4 and c5", false;
    if (writes_left(s)) return reason = "its code writes the game's memory otherwise than by a harmless atomic", false;
    const size_t after = s.set_mesh_outputs[0] + (in[s.set_mesh_outputs[0]] >> 16);
    const uint32_t vertices = in[s.set_mesh_outputs[0] + 1], primitives = in[s.set_mesh_outputs[0] + 2];
    // (every store of a corner or a triangle after the outputs are set, none before)
    const size_t n = in.size();
    std::unordered_map<size_t, uint32_t> copies;   // (a store's place -> 1 a corner's component, 2 a triangle's indices)
    for (size_t at = 5; at < n;) {
        const uint32_t count = in[at] >> 16, code = in[at] & 0xffff;
        if (code == OpStore) {
            const auto c = s.chains.find(in[at + 1]);
            if (c != s.chains.end() && (c->second.base == s.position || c->second.base == s.indices)) {
                const bool corner = c->second.base == s.position;
                if (at < after) return reason = "an output written before OpSetMeshOutputsEXT", false;
                if (c->second.indices.size() != (corner ? 2u : 1u)) return reason = "an output written in another shape", false;
                copies[at] = corner ? 1 : 2;
            }
        }
        at += count;
    }
    if (copies.empty()) return reason = "no Position stores", false;

    // ---- types, constants and variables of ours, before the first function ----
    std::vector<uint32_t> types;
    Out ty{types};
    const uint32_t c0 = constant(s, ty, 0), c1 = constant(s, ty, 1), c4w = constant(s, ty, 4), c8 = constant(s, ty, 8),
                   c16 = constant(s, ty, 16), c32 = constant(s, ty, kMeshPerTask), cword = constant(s, ty, kTaskWord),
                   cdevice = constant(s, ty, kScopeDevice), csub = constant(s, ty, kScopeSubgroup),
                   cindices = constant(s, ty, kSlotHead + kCorners * 4);
    uint32_t cparam[9];
    for (uint32_t i = 0; i < 9; i++) cparam[i] = constant(s, ty, i);
    for (const uint32_t v : {~0u, 0x80000000u, 0x7fffffffu}) constant(s, ty, v);   // (the harmless atomics' values)
    const uint32_t runtime = s.bound++, arena_struct = s.bound++, arena_ptr = s.bound++, sb_u32 = s.bound++, arena = s.bound++;
    ty.op(OpTypeRuntimeArray, {runtime, s.u32});
    ty.op(OpTypeStruct, {arena_struct, runtime});
    ty.op(OpTypePointer, {arena_ptr, kStorageBuffer, arena_struct});
    ty.op(OpTypePointer, {sb_u32, kStorageBuffer, s.u32});
    ty.op(OpVariable, {arena_ptr, arena, kStorageBuffer});
    const uint32_t params_struct = s.bound++, params_ptr = s.bound++, uni_u32 = s.bound++, params = s.bound++;
    types.push_back((9u + 2) << 16 | OpTypeStruct);
    types.push_back(params_struct);
    for (int i = 0; i < 9; i++) types.push_back(s.u32);
    ty.op(OpTypePointer, {params_ptr, kUniform, params_struct});
    ty.op(OpTypePointer, {uni_u32, kUniform, s.u32});
    ty.op(OpVariable, {params_ptr, params, kUniform});

    out.clear();
    out.reserve(n + types.size() + copies.size() * 12 + 256);
    Out o{out};
    out.insert(out.end(), in.begin(), in.begin() + 5);
    if (!s.ballot) o.op(OpCapability, {kGroupNonUniformBallot});   // (the broadcast's; capabilities come first)
    // (every write into the arena is an atomic store, relaxed: the header and the map are written alike by all the
    // workgroup's lanes, and a workgroup with no slot writes into the trash beside others. Atomic stores do not race,
    // and the game's code gets no branch)
    const auto store = [&](uint32_t pointer, uint32_t value) { o.op(OpAtomicStore, {pointer, cdevice, c0, value}); };
    uint32_t pos_base = 0, idx_base = 0;
    for (size_t at = 5; at < n;) {
        const uint32_t count = in[at] >> 16, code = in[at] & 0xffff;
        if (at == s.first_function) out.insert(out.end(), types.begin(), types.end());
        if (at == s.entry_at) {   // (SPIR-V 1.4 on: every global the entry point uses is in its interface)
            entry_with(in, at, s, {arena, params}, {s.workgroup_id, s.payload}, out);
        } else if (code == OpDecorate && count == 4 && (c4.count(in[at + 1]) || c5.count(in[at + 1])) &&
                   (in[at + 2] == kDescriptorSet || in[at + 2] == kBinding)) {
            // (c4 and c5 read from our copies: set kSet, bindings kC4 and kC5)
            const uint32_t v = in[at + 2] == kDescriptorSet ? kSet : c4.count(in[at + 1]) ? kC4 : kC5;
            o.op(OpDecorate, {in[at + 1], in[at + 2], v});
        } else {
            copy_instruction(in, at, s, ty, out);
        }
        const auto copy = copies.find(at);
        at += count;
        if (at == after) {   // (the slot, after OpSetMeshOutputsEXT: straight code, no branch)
            uint32_t prm[9];
            for (uint32_t i = 0; i < 9; i++) {
                const uint32_t p = s.bound++;
                o.op(OpAccessChain, {uni_u32, p, params, cparam[i]});
                o.op(OpLoad, {s.u32, prm[i] = s.bound++, p});
            }
            enum { kRun, kMaxSlots, kMaxTasks, kSlotsAt, kSlotWords, kCounter, kMapWrite, kMapAt, kTrash };
            const uint32_t wv = s.bound++, wg = s.bound++, tp = s.bound++, task = s.bound++, tk = s.bound++, key = s.bound++,
                           ok_task = s.bound++, has = s.bound++, wanted = s.bound++, elected = s.bound++, take = s.bound++,
                           inc = s.bound++, cp = s.bound++, old = s.bound++, slot = s.bound++, ok_slot = s.bound++,
                           ok = s.bound++, sw = s.bound++, start = s.bound++, base = s.bound++;
            o.op(OpLoad, {s.u32x3, wv, s.workgroup_id});
            o.op(OpCompositeExtract, {s.u32, wg, wv, 0});
            o.op(OpAccessChain, {s.payload_u32, tp, s.payload, cword});
            o.op(OpLoad, {s.u32, task, tp});
            o.op(OpIMul, {s.u32, tk, task, c32});
            o.op(OpIAdd, {s.u32, key, tk, wg});
            o.op(OpULessThan, {s.boolean, ok_task, task, prm[kMaxTasks]});
            o.op(OpINotEqual, {s.boolean, has, vertices, c0});
            o.op(OpLogicalAnd, {s.boolean, wanted, ok_task, has});
            // (one lane takes the slot, and the same lane's result goes to the others: OpGroupNonUniformElect is true in
            // the subgroup's lowest active lane, and OpGroupNonUniformBroadcastFirst reads that same lane. All the
            // workgroup's lanes are active here (straight code after OpSetMeshOutputsEXT), and the workgroup is one
            // subgroup (subgroup_lanes): one lane a workgroup. A lane picked by LocalInvocationId need not be the lane a
            // broadcast by subgroup id reads (BeanBot F15 on #4044))
            o.op(OpGroupNonUniformElect, {s.boolean, elected, csub});
            o.op(OpLogicalAnd, {s.boolean, take, elected, wanted});
            o.op(OpSelect, {s.u32, inc, take, c1, c0});
            o.op(OpAccessChain, {sb_u32, cp, arena, c0, prm[kCounter]});
            o.op(OpAtomicIAdd, {s.u32, old, cp, cdevice, c0, inc});
            o.op(OpGroupNonUniformBroadcastFirst, {s.u32, slot, csub, old});
            o.op(OpULessThan, {s.boolean, ok_slot, slot, prm[kMaxSlots]});
            o.op(OpLogicalAnd, {s.boolean, ok, wanted, ok_slot});
            o.op(OpIMul, {s.u32, sw, slot, prm[kSlotWords]});
            o.op(OpIAdd, {s.u32, start, prm[kSlotsAt], sw});
            o.op(OpSelect, {s.u32, base, ok, start, prm[kTrash]});
            // (the header: the key, the counts)
            const uint32_t h[3] = {key, vertices, primitives};
            for (uint32_t i = 0; i < 3; i++) {
                const uint32_t at_i = s.bound++, p = s.bound++;
                o.op(OpIAdd, {s.u32, at_i, base, cparam[i]});
                o.op(OpAccessChain, {sb_u32, p, arena, c0, at_i});
                store(p, h[i]);
            }
            // (run B: key -> slot + 1 in the map)
            const uint32_t writes = s.bound++, ok_map = s.bound++, mk = s.bound++, mat = s.bound++, mp = s.bound++,
                           plus = s.bound++;
            o.op(OpINotEqual, {s.boolean, writes, prm[kMapWrite], c0});
            o.op(OpLogicalAnd, {s.boolean, ok_map, ok, writes});
            o.op(OpIAdd, {s.u32, mk, prm[kMapAt], key});
            o.op(OpSelect, {s.u32, mat, ok_map, mk, prm[kTrash]});
            o.op(OpIAdd, {s.u32, plus, slot, c1});
            o.op(OpAccessChain, {sb_u32, mp, arena, c0, mat});
            store(mp, plus);
            // (the corners from the header's end; the indices after them, run A only, else into the trash)
            const uint32_t run_a = s.bound++, ok_idx = s.bound++, ib = s.bound++, tb = s.bound++;
            pos_base = s.bound++, idx_base = s.bound++;
            o.op(OpIAdd, {s.u32, pos_base, base, c4w});
            o.op(OpIEqual, {s.boolean, run_a, prm[kRun], c0});
            o.op(OpLogicalAnd, {s.boolean, ok_idx, ok, run_a});
            o.op(OpIAdd, {s.u32, ib, base, cindices});
            o.op(OpIAdd, {s.u32, tb, prm[kTrash], cindices});
            o.op(OpSelect, {s.u32, idx_base, ok_idx, ib, tb});
        }
        if (copy != copies.end()) {
            const size_t st = copy->first;
            const Scan::Chain& c = s.chains.at(in[st + 1]);
            const uint32_t value = in[st + 2];
            if (copy->second == 1) {   // (a corner's component: slot corners[v * 4 + c])
                const uint32_t m = s.bound++, mc = s.bound++, i = s.bound++, bits = s.bound++, p = s.bound++;
                o.op(OpIMul, {s.u32, m, c.indices[0], c4w});
                o.op(OpIAdd, {s.u32, mc, m, c.indices[1]});
                o.op(OpIAdd, {s.u32, i, pos_base, mc});
                o.op(OpBitcast, {s.u32, bits, value});
                o.op(OpAccessChain, {sb_u32, p, arena, c0, i});
                store(p, bits);
            } else {                   // (a triangle: its three indices in a word, 8 bits each)
                const uint32_t x = s.bound++, y = s.bound++, z = s.bound++, ys = s.bound++, zs = s.bound++, xy = s.bound++,
                               xyz = s.bound++, i = s.bound++, p = s.bound++;
                o.op(OpCompositeExtract, {s.u32, x, value, 0});
                o.op(OpCompositeExtract, {s.u32, y, value, 1});
                o.op(OpCompositeExtract, {s.u32, z, value, 2});
                o.op(OpShiftLeftLogical, {s.u32, ys, y, c8});
                o.op(OpShiftLeftLogical, {s.u32, zs, z, c16});
                o.op(OpBitwiseOr, {s.u32, xy, x, ys});
                o.op(OpBitwiseOr, {s.u32, xyz, xy, zs});
                o.op(OpIAdd, {s.u32, i, idx_base, c.indices[0]});
                o.op(OpAccessChain, {sb_u32, p, arena, c0, i});
                store(p, xyz);
            }
        }
        if (at == s.last_decorate_end) {
            o.op(OpDecorate, {runtime, kArrayStride, 4});
            o.op(OpDecorate, {arena_struct, kBlock});
            o.op(OpMemberDecorate, {arena_struct, 0, kOffset, 0});
            o.op(OpDecorate, {arena, kDescriptorSet, kSet});
            o.op(OpDecorate, {arena, kBinding, kArena});
            o.op(OpDecorate, {params_struct, kBlock});
            for (uint32_t i = 0; i < 9; i++) o.op(OpMemberDecorate, {params_struct, i, kOffset, i * 4});
            o.op(OpDecorate, {params, kDescriptorSet, kSet});
            o.op(OpDecorate, {params, kBinding, kParams});
        }
    }
    out[3] = s.bound;
    return true;
}

}   // namespace mesh_capture_spirv
