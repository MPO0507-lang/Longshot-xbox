// draw()'s 8-bit index path (vk_draw.cpp, cut from the 8-bit widening decision to the end of the quads path) on a device without
// VK_EXT_index_type_uint8: quads' indices are read on the CPU and bound as 32-bit, so they are drawn; triangles select 16-bit indices.
#include "check.h"
#include "std_all.h"
#include "gpu/render/rx_nvn.h"
#define TLS_OBJECT(name, ...) inline __VA_ARGS__& name() { thread_local __VA_ARGS__ object; return object; }
#include "cut/index_scratch.inc"
#undef TLS_OBJECT
enum VkIndexType { VK_INDEX_TYPE_UINT16 = 0, VK_INDEX_TYPE_UINT32 = 1, VK_INDEX_TYPE_UINT8_EXT = 1000265000 };
#ifdef LS_NVN_PARITY
extern "C" nvn_quad_indices_fn hos_nvn_replay_quad_indices;
nvn_quad_indices_fn* transfer_quad_indices() { return hos_nvn_replay_quad_indices; }
#else
nvn_quad_indices_fn* transfer_quad_indices() { return nullptr; }
#endif
using VkCommandBuffer = int;
using VkBuffer = int;
int skipped, draws, binds, bound_type = -1, drawn_count, drawn_instances;
#define SKIP_HERE() { ++skipped; return; }
struct Dev { bool index_uint8 = false; } dev;
struct Occ { void issue() {} } occ;
struct Stream { uint8_t* mapped; VkBuffer stream = 1; };
alignas(16) uint8_t mapped[4096];
Stream stream{mapped};
Stream* cur = &stream;
struct Stats { int draws = 0; } ps;
int st_draws;
unsigned reads, reserves;
uint64_t reserved;
int32_t drawn_base;
bool full;
std::vector<uint8_t> game;   // (the game's index buffer)
bool memory_read_as_submitted(uint64_t, void* dst, uint64_t n) {
    ++reads;
    // A later missing page can leave a copied prefix.
    const size_t copied = std::min<size_t>(n, game.size());
    if (copied) std::memcpy(dst, game.data(), copied);
    return copied == n;
}
uint64_t stream_alloc(uint64_t bytes, uint64_t align) {
    ++reserves;
    reserved = bytes;
    return full || bytes > sizeof mapped || align != 16 ? UINT64_MAX : 0;
}
void bind_index(VkCommandBuffer, VkBuffer, uint64_t, VkIndexType type) { ++binds, bound_type = type; }
void vkCmdDrawIndexed(VkCommandBuffer, uint32_t count, uint32_t instances, uint32_t, int32_t base, uint32_t) {
    drawn_base = base;
    ++draws, drawn_count = (int)count, drawn_instances = (int)instances;
}
struct DrawArgs {
    bool indexed = true, indirect = false;
    int itype = 0, prim = NVN_DRAW_PRIMITIVE_QUADS, count = 0, first = 0, instances = 1, base_vertex = 0, base_instance = 0;
    uint64_t ibuf = 0x1000;
};
void draw(const DrawArgs& d) {
    VkCommandBuffer cmd = 0;
#include "cut/uint8_quads.inc"
        return;
    }
    bound_type = itype;
}
void reset() {
    skipped = draws = binds = drawn_count = drawn_instances = 0, bound_type = -1;
    reads = reserves = 0;
    full = false;
    std::memset(mapped, 0xCD, sizeof mapped);
}

TEST_CASE("quad expansion reads only complete quads and preserves the base vertex") {
    DrawArgs d;
    d.count = 11;
    d.instances = 0;
    d.first = -2;
    d.base_vertex = -37;
    for (int type : {-1, 0, 1, 2, 9}) {
        reset();
        d.indexed = type != -1;
        d.itype = type;
        const unsigned unit = type == 0 ? 1 : type == 1 ? 2 : 4;
        game.resize(8 * unit);
        for (size_t i = 0; i < game.size(); ++i) game[i] = uint8_t(137 * i + 193);
        draw(d);
        REQUIRE((!skipped && draws == 1 && binds == 1 && drawn_count == 12));
        CHECK((drawn_base == (d.indexed ? -37 : 0) && drawn_instances == 1));
        CHECK((reads == unsigned(d.indexed) && reserves == 1 && reserved == 48));
        CHECK(mapped[48] == 0xcd);
        unsigned i = 0;
        for (unsigned j : {0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7}) {
            uint32_t got, want = 0;
            if (d.indexed) std::memcpy(&want, game.data() + j * unit, unit);
            else want = j - 2;
            std::memcpy(&got, mapped + 4 * i++, 4);
            CHECK(got == want);
        }
    }
}

TEST_CASE("indexed quads reuse storage but never consume a previous snapshot") {
    std::vector<uint8_t>().swap(u8_scratch());
    DrawArgs d;
    d.count = 64;
    game.assign(64, 0xab);
    reset();
    draw(d);
    REQUIRE((draws == 1 && u8_scratch().size() == 64));
    const uint8_t* const storage = u8_scratch().data();
    d.count = 8;
    for (unsigned i = 1; i <= 32; ++i) {
        reset();
        game.assign(8, (uint8_t)i);
        draw(d);
        REQUIRE((draws == 1 && reads == 1 && reserves == 1));
        REQUIRE((u8_scratch().size() == 64 && u8_scratch().data() == storage));
        CHECK((storage[0] == i && storage[7] == i && storage[8] == 0xab));
        CHECK((mapped[0] == i && mapped[44] == i && mapped[48] == 0xcd));
    }
    reset();
    game.assign(5, 0x7f);
    draw(d);
    CHECK((skipped && reads == 1 && !reserves && !draws && !binds));
    REQUIRE((u8_scratch().size() == 64 && u8_scratch().data() == storage));
    CHECK((storage[4] == 0x7f && storage[5] == 32 && mapped[0] == 0xcd));
    reset();
    d.indexed = false;
    d.first = 19;
    draw(d);
    CHECK((draws == 1 && !reads && mapped[0] == 19 && mapped[44] == 26));
    CHECK((u8_scratch().data() == storage && storage[4] == 0x7f));
}

TEST_CASE("oversized quad snapshots are released on either early return") {
    DrawArgs d;
    d.count = (1 << 20) + 4;
    for (bool complete : {false, true}) {
        reset();
        game.resize(complete ? d.count : 4);
        draw(d);
        CHECK((skipped && reads == 1 && reserves == unsigned(complete) && !draws && !binds));
        CHECK((u8_scratch().capacity() == 0 && mapped[0] == 0xcd));
    }
}

TEST_CASE("quad admission rejects a short snapshot before reserving and a full stream before writing") {
    DrawArgs d;
    d.count = 8;
    reset();
    game.resize(7);
    draw(d);
    CHECK((reads == 1 && !reserves && skipped && !draws && !binds));
    reset();
    game.resize(8);
    full = true;
    draw(d);
    CHECK((reads == 1 && reserves == 1 && skipped && !draws && !binds && mapped[0] == 0xcd));
    for (int count : {-1, 3, (1 << 24) + 1, 8}) {
        reset();
        d.indirect = count == 8;
        d.count = count;
        draw(d);
        CHECK((skipped && !reads && !reserves && !draws && !binds));
    }
}

TEST_CASE("8-bit quads are drawn without uint8 index support; 8-bit triangles select the widened type") {
    reset();
    game = {0x00, 0x80, 0xFF, 0x01, 0x7F, 0x80, 0xFE, 0xFF};
    DrawArgs quads;
    quads.count = 8;
    draw(quads);
    const uint32_t want[12] = {0x00, 0x80, 0xFF, 0x00, 0xFF, 0x01, 0x7F, 0x80, 0xFE, 0x7F, 0xFE, 0xFF};
    CHECK((!skipped && draws == 1));
    CHECK((binds == 1 && bound_type == VK_INDEX_TYPE_UINT32));
    CHECK((drawn_count == 12 && drawn_instances == 1));
    CHECK(std::memcmp(mapped, want, sizeof want) == 0);   // (each byte one 32-bit index, two triangles a quad)
    reset();
    DrawArgs tris;
    tris.prim = NVN_DRAW_PRIMITIVE_TRIANGLES, tris.count = 3;
    draw(tris);
    CHECK((!skipped && !draws && !binds && bound_type == VK_INDEX_TYPE_UINT16));
    dev.index_uint8 = true;
    draw(tris);
    CHECK((!skipped && bound_type == VK_INDEX_TYPE_UINT8_EXT));
    dev.index_uint8 = false;
}
