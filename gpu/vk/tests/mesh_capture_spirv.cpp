// mesh_capture_spirv.h alone (#1449, the mesh capture), on modules made here (nothing of the game's): a task module and
// a mesh module in the translator's shape (Position and PrimitiveTriangleIndicesEXT arrays indexed by the vertex or the
// primitive, constant buffers named c4 and c5, an 800-word payload), patched and checked:
//   - the task module stores its workgroup's number in payload word 799 before it launches the mesh workgroups;
//   - the mesh module writes into the arena by atomic stores only (the header, the map, every corner, every triangle),
//     takes a slot by one atomic, hands it on by one subgroup broadcast, reads c4 and c5 from set 1, and gets the
//     GroupNonUniformBallot capability when it lacks it (once when it has it);
//   - an atomic add of the game's on its memory gets 0 (it leaves the memory as it is), and a module that stores into
//     the game's memory is refused, as is one whose workgroup is more lanes than a subgroup holds, one before SPIR-V
//     1.3, one without c4 and c5;
// and the exit status says whether every check held (BeanBot F9 on #4044: ctest ran this with no module, so it passed
// with nothing checked).
// By hand: bin/gpu/vk/tests/mesh_capture_spirv --write DIR writes the made modules and their patched forms into DIR, for
// spirv-val; bin/gpu/vk/tests/mesh_capture_spirv <module.spv> ... patches modules named (a refused one is a failure),
// writing <name>.cap.spv beside each. Modules out of a local program cache are game data: they stay local.
#include "std_all.h"
#include <initializer_list>

#include "mesh_capture_spirv.h"

namespace {

enum : uint32_t {
    OpExtension = 10, OpMemoryModel = 14, OpEntryPoint = 15, OpExecutionMode = 16, OpCapability = 17, OpTypeVoid = 19,
    OpTypeBool = 20, OpTypeInt = 21, OpTypeFloat = 22, OpTypeVector = 23, OpTypeArray = 28, OpTypeRuntimeArray = 29,
    OpTypeStruct = 30, OpTypePointer = 32, OpTypeFunction = 33, OpConstant = 43, OpConstantComposite = 44, OpFunction = 54,
    OpFunctionEnd = 56, OpVariable = 59, OpLoad = 61, OpStore = 62, OpAccessChain = 65, OpDecorate = 71,
    OpMemberDecorate = 72, OpCompositeExtract = 81, OpLabel = 248, OpReturn = 253, OpAtomicStore = 228, OpAtomicIAdd = 234,
    OpGroupNonUniformElect = 333, OpGroupNonUniformBroadcast = 337, OpGroupNonUniformBroadcastFirst = 338,
    OpEmitMeshTasksEXT = 5294, OpSetMeshOutputsEXT = 5295, OpName = 5, OpLogicalAnd = 167, OpSelect = 169,
};
constexpr uint32_t kShader = 1, kMeshShadingEXT = 5283, kBallot = 64, kTaskEXT = 5364, kMeshEXT = 5365, kLocalSize = 17,
                   kOutputVertices = 26, kOutputPrimitivesEXT = 5270, kOutputTrianglesEXT = 5298, kBuiltIn = 11,
                   kPosition = 0, kTriangleIndices = 5296, kWorkgroupId = 26, kLocalInvocationId = 27, kBlock = 2,
                   kOffset = 35, kArrayStride = 6, kDescriptorSet = 34, kBinding = 33, kInput = 1, kUniform = 2,
                   kOutput = 3, kStorageBuffer = 12, kPayload = 5402, kFunctionNone = 0, kScopeDevice = 1;

void put(std::vector<uint32_t>& w, uint32_t code, std::initializer_list<uint32_t> operands) {
    w.push_back(static_cast<uint32_t>(operands.size() + 1) << 16 | code);
    w.insert(w.end(), operands);
}
void put_text(std::vector<uint32_t>& w, uint32_t code, std::initializer_list<uint32_t> before, const std::string& s) {
    std::vector<uint32_t> o(before);
    for (size_t i = 0; i <= s.size(); i += 4) {
        uint32_t word = 0;
        for (size_t k = 0; k < 4 && i + k < s.size(); k++) word |= static_cast<uint32_t>(static_cast<unsigned char>(s[i + k])) << (8 * k);
        o.push_back(word);
    }
    w.push_back(static_cast<uint32_t>(o.size() + 1) << 16 | code);
    w.insert(w.end(), o.begin(), o.end());
}

/// What a made module may have besides the plain shape
struct Shape {
    bool task = false;
    uint32_t version = 0x10400;   // (mesh shaders: SPIR-V 1.4 on)
    uint32_t lanes = 32;           // (LocalSize x)
    uint32_t outputs = 96;         // (OutputVertices and OutputPrimitivesEXT)
    bool ballot = false;           // (it declares GroupNonUniformBallot already)
    bool names = true;             // (its constant buffers are named c4 and c5)
    bool store_memory = false;     // (it stores into a storage buffer of the game's)
    bool atomic_memory = false;    // (it adds to a counter in a storage buffer of the game's)
};

// The ids, fixed: a made module is small and its numbers are read back by the checks
enum : uint32_t {
    kMain = 1, kVoid, kFn, kBool, kU32, kF32, kV3U, kV4F, kC0, kC1, kC2, kC96, kC800, kF1, kArrPos, kPtrArrPos, kPos, kArrIdx,
    kPtrArrIdx, kIdx, kPtrInV3, kWgId, kLid, kArrPay, kPtrArrPay, kPay, kPtrPayU32, kPtrOutF32, kPtrOutV3, kCbStruct,
    kPtrCb, kC4, kC5, kTri, kRta, kSsboStruct, kPtrSsbo, kSsbo, kPtrSbU32, kC799, kCScope, kLabel, kLv, kL, kPc, kIc, kSbp,
    kAtom, kWv, kW, kPp, kBound
};

std::vector<uint32_t> make(const Shape& m) {
    std::vector<uint32_t> w{0x07230203u, m.version, 0, kBound, 0};
    put(w, OpCapability, {kShader});
    put(w, OpCapability, {kMeshShadingEXT});
    if (m.ballot) put(w, OpCapability, {kBallot});
    put_text(w, OpExtension, {}, "SPV_EXT_mesh_shader");
    put(w, OpMemoryModel, {0, 1});   // (Logical, GLSL450)
    // (the entry point, then its interface: every global its own code uses, as SPIR-V 1.4 wants: the mesh module's code
    // reads no workgroup id and no payload, so the patch must add them; its word count set after them)
    const size_t entry = w.size();
    put_text(w, OpEntryPoint, {m.task ? kTaskEXT : kMeshEXT, kMain}, "main");
    if (m.task)
        for (uint32_t v : {kWgId, kPay}) w.push_back(v);
    else
        for (uint32_t v : {kPos, kIdx, kLid}) w.push_back(v);
    if (!m.task && (m.store_memory || m.atomic_memory)) w.push_back(kSsbo);
    w[entry] = static_cast<uint32_t>(w.size() - entry) << 16 | OpEntryPoint;
    put(w, OpExecutionMode, {kMain, kLocalSize, m.lanes, 1, 1});
    if (!m.task) {
        put(w, OpExecutionMode, {kMain, kOutputVertices, m.outputs});
        put(w, OpExecutionMode, {kMain, kOutputPrimitivesEXT, m.outputs});
        put(w, OpExecutionMode, {kMain, kOutputTrianglesEXT});
    }
    if (!m.task && m.names) {
        put_text(w, OpName, {kC4}, "c4");
        put_text(w, OpName, {kC5}, "c5");
    }
    put(w, OpDecorate, {kWgId, kBuiltIn, kWorkgroupId});
    if (!m.task) {
        put(w, OpDecorate, {kPos, kBuiltIn, kPosition});
        put(w, OpDecorate, {kIdx, kBuiltIn, kTriangleIndices});
        put(w, OpDecorate, {kLid, kBuiltIn, kLocalInvocationId});
        put(w, OpDecorate, {kCbStruct, kBlock});
        put(w, OpMemberDecorate, {kCbStruct, 0, kOffset, 0});
        put(w, OpDecorate, {kC4, kDescriptorSet, 0});
        put(w, OpDecorate, {kC4, kBinding, 4});
        put(w, OpDecorate, {kC5, kDescriptorSet, 0});
        put(w, OpDecorate, {kC5, kBinding, 5});
        put(w, OpDecorate, {kRta, kArrayStride, 4});
        put(w, OpDecorate, {kSsboStruct, kBlock});
        put(w, OpMemberDecorate, {kSsboStruct, 0, kOffset, 0});
        put(w, OpDecorate, {kSsbo, kDescriptorSet, 0});
        put(w, OpDecorate, {kSsbo, kBinding, 6});
    }
    put(w, OpTypeVoid, {kVoid});
    put(w, OpTypeFunction, {kFn, kVoid});
    put(w, OpTypeBool, {kBool});
    put(w, OpTypeInt, {kU32, 32, 0});
    put(w, OpTypeFloat, {kF32, 32});
    put(w, OpTypeVector, {kV3U, kU32, 3});
    put(w, OpTypeVector, {kV4F, kF32, 4});
    put(w, OpConstant, {kU32, kC0, 0});
    put(w, OpConstant, {kU32, kC1, 1});
    put(w, OpConstant, {kU32, kC2, 2});
    put(w, OpConstant, {kU32, kC96, 96});
    put(w, OpConstant, {kU32, kC800, 800});
    put(w, OpConstant, {kU32, kC799, 799});
    put(w, OpConstant, {kU32, kCScope, kScopeDevice});
    put(w, OpConstant, {kF32, kF1, 0x3f800000u});
    put(w, OpTypePointer, {kPtrInV3, kInput, kV3U});
    put(w, OpVariable, {kPtrInV3, kWgId, kInput});
    put(w, OpTypeArray, {kArrPay, kU32, kC800});
    put(w, OpTypePointer, {kPtrArrPay, kPayload, kArrPay});
    put(w, OpTypePointer, {kPtrPayU32, kPayload, kU32});
    put(w, OpVariable, {kPtrArrPay, kPay, kPayload});
    if (!m.task) {
        put(w, OpVariable, {kPtrInV3, kLid, kInput});
        put(w, OpTypeArray, {kArrPos, kV4F, kC96});
        put(w, OpTypePointer, {kPtrArrPos, kOutput, kArrPos});
        put(w, OpVariable, {kPtrArrPos, kPos, kOutput});
        put(w, OpTypeArray, {kArrIdx, kV3U, kC96});
        put(w, OpTypePointer, {kPtrArrIdx, kOutput, kArrIdx});
        put(w, OpVariable, {kPtrArrIdx, kIdx, kOutput});
        put(w, OpTypePointer, {kPtrOutF32, kOutput, kF32});
        put(w, OpTypePointer, {kPtrOutV3, kOutput, kV3U});
        put(w, OpTypeStruct, {kCbStruct, kV4F});
        put(w, OpTypePointer, {kPtrCb, kUniform, kCbStruct});
        put(w, OpVariable, {kPtrCb, kC4, kUniform});
        put(w, OpVariable, {kPtrCb, kC5, kUniform});
        put(w, OpConstantComposite, {kV3U, kTri, kC0, kC1, kC2});
        put(w, OpTypeRuntimeArray, {kRta, kU32});
        put(w, OpTypeStruct, {kSsboStruct, kRta});
        put(w, OpTypePointer, {kPtrSsbo, kStorageBuffer, kSsboStruct});
        put(w, OpTypePointer, {kPtrSbU32, kStorageBuffer, kU32});
        put(w, OpVariable, {kPtrSsbo, kSsbo, kStorageBuffer});
    }
    put(w, OpFunction, {kVoid, kMain, kFunctionNone, kFn});
    put(w, OpLabel, {kLabel});
    if (m.task) {
        put(w, OpLoad, {kV3U, kWv, kWgId});
        put(w, OpCompositeExtract, {kU32, kW, kWv, 0});
        put(w, OpAccessChain, {kPtrPayU32, kPp, kPay, kC0});
        put(w, OpStore, {kPp, kW});
        put(w, OpEmitMeshTasksEXT, {kC1, kC1, kC1, kPay});
    } else {
        put(w, OpSetMeshOutputsEXT, {kC96, kC96});
        put(w, OpLoad, {kV3U, kLv, kLid});
        put(w, OpCompositeExtract, {kU32, kL, kLv, 0});
        put(w, OpAccessChain, {kPtrOutF32, kPc, kPos, kL, kC0});
        put(w, OpStore, {kPc, kF1});
        put(w, OpAccessChain, {kPtrOutV3, kIc, kIdx, kL});
        put(w, OpStore, {kIc, kTri});
        if (m.store_memory || m.atomic_memory) put(w, OpAccessChain, {kPtrSbU32, kSbp, kSsbo, kC0, kL});
        if (m.store_memory) put(w, OpStore, {kSbp, kC1});
        if (m.atomic_memory) put(w, OpAtomicIAdd, {kU32, kAtom, kSbp, kCScope, kC0, kC1});
        put(w, OpReturn, {});
    }
    put(w, OpFunctionEnd, {});
    return w;
}

/// Every instruction of a module: (opcode, its words from the opcode's)
std::vector<std::pair<uint32_t, std::vector<uint32_t>>> instructions(const std::vector<uint32_t>& w) {
    std::vector<std::pair<uint32_t, std::vector<uint32_t>>> out;
    for (size_t at = 5; at < w.size();) {
        const uint32_t n = w[at] >> 16;
        if (!n || at + n > w.size()) break;
        out.push_back({w[at] & 0xffffu, std::vector<uint32_t>(w.begin() + (ptrdiff_t)at, w.begin() + (ptrdiff_t)(at + n))});
        at += n;
    }
    return out;
}
size_t count_of(const std::vector<uint32_t>& w, uint32_t code) {
    size_t n = 0;
    for (const auto& [c, words] : instructions(w)) n += c == code;
    return n;
}
/// The value an OpConstant of the module gives an id (~0u: none)
uint32_t constant_of(const std::vector<uint32_t>& w, uint32_t id) {
    for (const auto& [c, words] : instructions(w))
        if (c == OpConstant && words.size() == 4 && words[2] == id) return words[3];
    return ~0u;
}

int failures = 0;
void check(bool ok, const char* what) {
    if (!ok) {
        printf("FAIL: %s\n", what);
        failures++;
    }
}

void write_to(const std::string& to, const std::vector<uint32_t>& w) {
    FILE* f = fopen(to.c_str(), "wb");
    const bool ok = f && fwrite(w.data(), 4, w.size(), f) == w.size();
    if (f) fclose(f);
    check(ok, ("written: " + to).c_str());
}
void write(const std::string& dir, const char* name, const std::vector<uint32_t>& w) { write_to(dir + "/" + name, w); }

void made_modules(const char* dir) {
    namespace mc = mesh_capture_spirv;
    const char* why = nullptr;
    // the task module: its workgroup's number into payload word 799, before it launches the mesh workgroups
    Shape ts;
    ts.task = true;
    const std::vector<uint32_t> task = make(ts);
    std::vector<uint32_t> task_out;
    check(mc::patch_task(task, task_out, &why), "a task module is patched");
    {
        const auto ins = instructions(task_out);
        size_t stores_799 = 0, emit = 0, last_store_799 = 0;
        for (size_t i = 0; i < ins.size(); i++) {
            const auto& [c, words] = ins[i];
            if (c == OpEmitMeshTasksEXT) emit = i;
            if (c == OpAccessChain && words.size() == 5 && words[3] == kPay && constant_of(task_out, words[4]) == mc::kTaskWord)
                stores_799++, last_store_799 = i;
        }
        check(stores_799 == 1 && emit > last_store_799, "the task stores its number in payload word 799 before it launches");
        check(task_out[3] > task[3], "the task module's id bound grows");
    }
    // the mesh module: atomic stores into the arena only, one slot atomic, one broadcast, the capability added
    const std::vector<uint32_t> mesh = make(Shape{});
    std::vector<uint32_t> mesh_out;
    why = nullptr;
    check(mc::patch_mesh(mesh, mesh_out, &why, 32), "a mesh module is patched");
    if (why) printf("  (refused: %s)\n", why);
    check(count_of(mesh_out, OpStore) == count_of(mesh, OpStore), "the patch adds no plain store");
    // (the header's three words, the map's, the one corner component and the one triangle the module stores)
    check(count_of(mesh_out, OpAtomicStore) == 6, "every write into the arena is an atomic store (6 here)");
    check(count_of(mesh_out, OpAtomicIAdd) == 1, "one atomic takes the slot");
    check(count_of(mesh_out, OpGroupNonUniformBroadcast) == 0, "no broadcast by a lane's number");
    check(count_of(mesh_out, OpGroupNonUniformBroadcastFirst) == 1, "one broadcast hands the slot on");
    check(count_of(mesh_out, OpGroupNonUniformElect) == 1, "one lane is elected");
    {   // (BeanBot F15: the lane that adds 1 is the lane the broadcast reads: elect -> and -> select -> the atomic's
        // increment -> its result -> broadcast-first)
        uint32_t elected = 0, take = 0, inc = 0, old = 0, slot = 0;
        for (const auto& [c, words] : instructions(mesh_out)) {
            if (c == OpGroupNonUniformElect) elected = words[2];
            if (c == OpLogicalAnd && elected && (words[3] == elected || words[4] == elected)) take = words[2];
            if (c == OpSelect && take && words[3] == take && constant_of(mesh_out, words[4]) == 1u && constant_of(mesh_out, words[5]) == 0u)
                inc = words[2];
            if (c == OpAtomicIAdd && inc && words[6] == inc) old = words[2];
            if (c == OpGroupNonUniformBroadcastFirst && old && words[4] == old) slot = words[2];
        }
        check(elected && take && inc && old && slot, "the elected lane adds 1, and the broadcast reads that lane's result");
    }
    size_t ballots = 0;
    for (const auto& [c, words] : instructions(mesh_out)) ballots += c == OpCapability && words[1] == kBallot;
    check(ballots == 1, "the broadcast's capability is added");
    size_t c4_set1 = 0;
    for (const auto& [c, words] : instructions(mesh_out))
        c4_set1 += c == OpDecorate && (words[1] == kC4 || words[1] == kC5) && words[2] == kDescriptorSet && words[3] == mc::kSet;
    check(c4_set1 == 2, "c4 and c5 are read from set 1");
    size_t interface_added = 0;
    for (const auto& [c, words] : instructions(mesh_out))
        if (c == OpEntryPoint)
            for (size_t k = 3; k < words.size(); k++) interface_added += words[k] == kWgId || words[k] == kPay;
    check(interface_added == 2, "the workgroup id and the payload the patch reads are added to the interface");
    Shape with_ballot;
    with_ballot.ballot = true;
    std::vector<uint32_t> out;
    check(mc::patch_mesh(make(with_ballot), out, &why, 32), "a mesh module that has the capability is patched");
    ballots = 0;
    for (const auto& [c, words] : instructions(out)) ballots += c == OpCapability && words[1] == kBallot;
    check(ballots == 1, "the capability is not declared twice");
    // the game's atomic on its memory leaves it as it is: its value is 0 in the copy
    Shape atomic;
    atomic.atomic_memory = true;
    const std::vector<uint32_t> with_atomic = make(atomic);
    out.clear();
    check(mc::patch_mesh(with_atomic, out, &why, 32), "a mesh module with an atomic add on its memory is patched");
    size_t harmless = 0;
    for (const auto& [c, words] : instructions(out))
        harmless += c == OpAtomicIAdd && words.size() == 7 && words[3] == kSbp && constant_of(out, words[6]) == 0u;
    check(harmless == 1, "the game's atomic add gets the value 0");
    // refused: a store into the game's memory, a workgroup wider than a subgroup, SPIR-V before 1.3, no c4 and c5
    Shape store;
    store.store_memory = true;
    out.clear();
    check(!mc::patch_mesh(make(store), out, &why, 32) && out.empty(), "a mesh module that stores into its memory is refused");
    Shape wide;
    wide.lanes = 64;
    check(!mc::patch_mesh(make(wide), out, &why, 32), "a workgroup of 64 lanes with subgroups of 32 is refused");
    check(mc::patch_mesh(make(wide), out, &why, 64), "a workgroup of 64 lanes with subgroups of 64 is patched");
    check(!mc::patch_mesh(make(Shape{}), out, &why, 0), "no lanes known: refused");
    Shape big;   // (BeanBot F14: outputs past a slot's 96 corners and triangles would write past the slot)
    big.outputs = 128;
    check(!mc::patch_mesh(make(big), out, &why, 32), "a module that may output 128 corners is refused (a slot holds 96)");
    Shape small;
    small.outputs = 64;
    check(mc::patch_mesh(make(small), out, &why, 32), "a module of 64 corners is patched");
    Shape old;
    old.version = 0x10200;
    check(!mc::patch_mesh(make(old), out, &why, 32), "SPIR-V 1.2 is refused");
    if (dir) write(dir, "made_mesh_wide.cap.spv", [&] { std::vector<uint32_t> o; mc::patch_mesh(make(wide), o, &why, 64); return o; }());
    Shape unnamed;
    unnamed.names = false;
    check(!mc::patch_mesh(make(unnamed), out, &why, 32), "a module without c4 and c5 is refused");
    if (dir) {
        write(dir, "made_task.spv", task), write(dir, "made_task.cap.spv", task_out);
        write(dir, "made_mesh.spv", mesh), write(dir, "made_mesh.cap.spv", mesh_out);
        write(dir, "made_mesh_atomic.spv", with_atomic);
        std::vector<uint32_t> a;
        if (mc::patch_mesh(with_atomic, a, &why, 32)) write(dir, "made_mesh_atomic.cap.spv", a);
    }
}

/// A module named on the command line: patched as a task module, else as a mesh module (32 lanes), written beside it;
/// one refused both ways is a failure
void named_module(const char* path) {
    std::vector<uint32_t> in, out;
    FILE* f = fopen(path, "rb");
    if (!f) return check(false, (std::string(path) + ": read").c_str());
    fseek(f, 0, SEEK_END);
    in.resize((size_t)ftell(f) / 4);
    fseek(f, 0, SEEK_SET);
    const size_t got = fread(in.data(), 4, in.size(), f);
    fclose(f);
    const char* why = "";
    const bool task = got == in.size() && mesh_capture_spirv::patch_task(in, out, &why);
    const char* why_mesh = "";
    if (!task && (got != in.size() || !mesh_capture_spirv::patch_mesh(in, out, &why_mesh, 32))) {
        printf("%s: left alone: as a task module: %s; as a mesh module: %s\n", path, why, why_mesh);
        return check(false, (std::string(path) + ": patched").c_str());
    }
    write_to(std::string(path) + ".cap.spv", out);
    printf("%s: patched as a %s module, %zu -> %zu words\n", path, task ? "task" : "mesh", in.size(), out.size());
}

}   // namespace

int main(int argc, char** argv) {
    const char* dir = nullptr;
    std::vector<const char*> named;
    for (int i = 1; i < argc; i++) {
        if (std::string(argv[i]) == "--write" && i + 1 < argc) dir = argv[++i];
        else named.push_back(argv[i]);
    }
    made_modules(dir);
    for (const char* path : named) named_module(path);
    printf("mesh_capture_spirv: %s (%d failed)\n", failures ? "FAILED" : "all checks hold", failures);
    return failures ? 1 : 0;
}
