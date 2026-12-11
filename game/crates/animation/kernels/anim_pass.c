#include "anim_pass.h"

#include <immintrin.h>
#include <limits.h>
#include <setjmp.h>
#include <stdbool.h>
#include <string.h>

enum {
    MAX_ITEMS = 512,
    MAX_TYPES = 128,
    PAGE_SIZE = 4096,
    PAGE_SLOTS = 512,
    PAGE_WORDS = PAGE_SIZE / 64,
    BONE_STORE_BYTES = 84,
    BONE_WORDS = MAX_ITEMS / 64,
    LAYER_BYTES = 176,
    LAST_FRAME_OFFSET = 88,
    LAYER_FLAGS_OFFSET = 172
};

typedef struct {
    uint64_t base;
    const uint8_t *original;
    uint8_t *copy;
    uint64_t *written;
    uint64_t nonempty;
    uint16_t next_dirty, snapshot;
} Page;

typedef struct {
    uint64_t base, end;
    unsigned role;
} Allocation;

typedef struct {
    uint64_t base;
    uint8_t *data;
    uint64_t touched[BONE_WORDS], rows[BONE_WORDS];
    bool data_only;
    unsigned capacity;
    const uint8_t *view;
    unsigned view_first, view_end;
} BoneBuffer;

enum {
    MODEL_STATE, BINDING_TABLE, STATE, GROUPS, OBJECT_CELLS, OBJECT_CELL,
    OBJECT_METHOD, OBJECT_STATUS, OBJECT_SKELETON, SKELETON, GROUP_IDS, LAYERS, DESCRIPTORS, REVISION, CLOCK,
    CLIP_BINDINGS, CLIP_HEADERS, CLIP_RESULTS, CLIP_CACHE, POSE_RECORDS,
    OUTPUT, OBSERVER, METHOD_SLOT, COEFFICIENTS, ALLOCATION_ROLES
};

typedef struct {
    Page pages[PAGE_SLOTS];
    Allocation alloc[MAX_TYPES];
    BoneBuffer outputs[MAX_TYPES];
    /* The multilayer IDs and single-layer groups each contribute at most MAX_ITEMS. */
    uint64_t layer_clocks[2 * MAX_ITEMS];
} PassRecords;

typedef struct {
    const AnimPassCall *call;
    jmp_buf abort;
    int *reason;
    Page *pages;
    uint16_t slots[PAGE_SLOTS];
    Page *clock_page, *scalar_page;
    unsigned page_count;
    uint16_t dirty, acquire;
    bool single_group, shared_table;
    uint64_t output_low, output_high;
    uint64_t pose_base;
    uint8_t *pose_data;
    unsigned pose_written, pose_capacity;
    size_t bottom, temporary;
    Allocation *alloc;
    unsigned alloc_count;
    uint8_t order[MAX_TYPES], recent[ALLOCATION_ROLES];
    BoneBuffer *outputs;
    unsigned output_count, sample_runs;
    uint64_t layer_base, layer_bytes;
    uint64_t *layer_clocks;
    unsigned layer_clock_count;
} Pass;

static _Noreturn __attribute__((cold, noinline)) void decline(Pass *p, int why)
{
    *p->reason = why;
    longjmp(p->abort, 1);
}

static bool valid_span(uint64_t at, uint64_t n)
{
    return n && n <= UINT64_MAX - at;
}

static bool overlaps(uint64_t a, uint64_t end, uint64_t b, uint64_t bend)
{
    return a < bend && b < end;
}

static uint64_t address(Pass *p, uint64_t base, uint64_t offset)
{
    if (offset > UINT64_MAX - base)
        decline(p, ANIM_PASS_RANGE);
    return base + offset;
}

static const uint8_t *in_image(const AnimPassCall *c, uint64_t at, uint64_t n)
{
    uint64_t off = at - c->image_base;
    if (off < c->image_bytes && n <= c->image_bytes - off && at >= c->image_base)
        return c->image + off;
    return NULL;
}

static bool image_overlap(const AnimPassCall *c, uint64_t at, uint64_t n)
{
    return c->image_bytes && (at >= c->image_base ? at - c->image_base < c->image_bytes
                                                   : c->image_base - at < n);
}

/* A resolved object's fields can reach the shared model/source header. */
static bool shared_object_field(unsigned role, uint64_t at, uint64_t header)
{
    return role == OBJECT_METHOD || role == OBJECT_SKELETON ||
           (role == OBJECT_STATUS && at == header);
}

/* The inventory is disjoint and ordered by guest address. The order
   indexes the entries so that a recently found type stays at its slot. */
static unsigned lower_allocation(const Pass *p, uint64_t at)
{
    unsigned low = 0, high = p->alloc_count;
    if (!high || p->alloc[p->order[high - 1]].base < at)
        return high;
    if (p->alloc[p->order[0]].base >= at)
        return 0;
    low = 1;
    --high;
    while (low < high) {
        unsigned i = low + (high - low) / 2;
        if (p->alloc[p->order[i]].base < at)
            low = i + 1;
        else
            high = i;
    }
    return low;
}

static bool allocation(Pass *p, uint64_t at, uint64_t n, unsigned role)
{
    if (!n)
        return false;
    if (!valid_span(at, n))
        decline(p, ANIM_PASS_RANGE);

    uint64_t end = at + n;
    if (p->call->model == p->call->bindings) {
        uint64_t model = p->call->model;
        if (role == MODEL_STATE)
            return false;
        if (role == BINDING_TABLE) {
            if (!p->shared_table) {
                for (unsigned i = 0; i < p->alloc_count; ++i) {
                    const Allocation *a = &p->alloc[i];
                    if (overlaps(at, end, a->base, a->end) &&
                        !shared_object_field(a->role, a->base, at))
                        decline(p, ANIM_PASS_ALIAS);
                }
                p->shared_table = true;
            }
            return false;
        }
        if ((overlaps(at, end, model + 64, model + 72) &&
             !shared_object_field(role, at, model + 64)) ||
            (p->shared_table && overlaps(at, end, model + 40, model + 48) &&
             !shared_object_field(role, at, model + 40)))
            decline(p, ANIM_PASS_ALIAS);
    }
    if (role == OUTPUT) {
        if (at < p->output_low)
            p->output_low = at;
        if (end > p->output_high)
            p->output_high = end;
    }
    bool prefix = role == OUTPUT || role == CLIP_CACHE || role == GROUP_IDS || role == POSE_RECORDS;
    unsigned hint = p->recent[role];
    if (hint) {
        const Allocation *a = &p->alloc[hint - 1];
        if (at == a->base && (end == a->end || (prefix && end < a->end)))
            return false;
    }

    unsigned i = lower_allocation(p, at);
    if (i && p->alloc[p->order[i - 1]].end > at)
        decline(p, ANIM_PASS_ALIAS);
    if (i < p->alloc_count) {
        unsigned slot = p->order[i];
        Allocation *next = &p->alloc[slot];
        if (next->base == at) {
            if (next->role != role || (!prefix && next->end != end))
                decline(p, ANIM_PASS_ALIAS);
            if (end > next->end) {
                if (i + 1 < p->alloc_count && p->alloc[p->order[i + 1]].base < end)
                    decline(p, ANIM_PASS_ALIAS);
                next->end = end;
            }
            p->recent[role] = (uint8_t)(slot + 1);
            return false;
        }
        if (next->base < end)
            decline(p, ANIM_PASS_ALIAS);
    }
    if (p->alloc_count == MAX_TYPES)
        decline(p, ANIM_PASS_ROOM);
    if (i < p->alloc_count)
        memmove(p->order + i + 1, p->order + i, p->alloc_count - i);
    p->order[i] = (uint8_t)p->alloc_count;
    p->alloc[p->alloc_count++] = (Allocation){at, end, role};
    p->recent[role] = (uint8_t)p->alloc_count;
    return true;
}

/* Curve inputs can share read-only storage. They cannot be another
   active allocation whose bytes this transaction is free to change. */
static bool overlaps_writable_type(const Pass *p, uint64_t at, uint64_t end)
{
    const unsigned roles = (1u << STATE) | (1u << OBJECT_STATUS) | (1u << LAYERS) |
                           (1u << CLIP_RESULTS) | (1u << CLIP_CACHE) |
                           (1u << POSE_RECORDS) | (1u << OUTPUT);
    for (unsigned i = lower_allocation(p, end); i; ) {
        const Allocation *a = &p->alloc[p->order[--i]];
        if (a->end <= at)
            break;
        if (roles & (1u << a->role))
            return true;
    }
    return false;
}

static __attribute__((noinline)) Page *find_page(Pass *p, uint64_t base, unsigned slot)
{
    unsigned id;
    while ((id = p->slots[slot]) != 0) {
        Page *v = &p->pages[id - 1];
        if (v->base == base)
            return v;
        slot = (slot + 1) & (PAGE_SLOTS - 1);
    }
    if (p->page_count == PAGE_SLOTS - 1)
        return NULL;
    Page *v = &p->pages[p->page_count++];
    p->slots[slot] = p->page_count;
    *v = (Page){.base = base};
    if (valid_span(base, PAGE_SIZE))
        v->original = p->call->view(base, PAGE_SIZE);
    return v;
}

static inline Page *page(Pass *p, uint64_t at)
{
    uint64_t base = at & ~(uint64_t)(PAGE_SIZE - 1);
    uint64_t number = at >> 12;
    unsigned slot = (number ^ (number >> 9) ^ (number >> 18)) & (PAGE_SLOTS - 1);
    unsigned id = p->slots[slot];
    if (id && p->pages[id - 1].base == base)
        return &p->pages[id - 1];
    return find_page(p, base, slot);
}

static uint8_t *temporary(Pass *p, uint64_t n)
{
    if (n > p->temporary - p->bottom)
        return NULL;
    size_t start = (p->temporary - n) & ~(size_t)15;
    if (start < p->bottom)
        return NULL;
    p->temporary = start;
    return p->call->store + start;
}

static uint64_t low_bits(unsigned count)
{
    return count == 64 ? UINT64_MAX : (UINT64_C(1) << count) - 1;
}

static uint64_t byte_mask(unsigned offset, unsigned count)
{
    return low_bits(count) << offset;
}

static unsigned first_bit(uint64_t bits)
{
    return (unsigned)__builtin_ctzll(bits);
}

static unsigned ones(uint64_t bits)
{
    return bits == UINT64_MAX ? 64 : first_bit(~bits);
}

static void mark(Page *v, unsigned offset, unsigned n)
{
    unsigned first = offset / 64;
    unsigned last = (offset + n - 1) / 64;
    v->nonempty |= byte_mask(first, last - first + 1);
    if (first == last) {
        v->written[first] |= byte_mask(offset % 64, n);
        return;
    }
    v->written[first] |= UINT64_MAX << (offset % 64);
    for (unsigned i = first + 1; i < last; ++i)
        v->written[i] = UINT64_MAX;
    v->written[last] |= low_bits((offset + n - 1) % 64 + 1);
}

static void overlay_page(const Page *v, unsigned off, unsigned n,
                         uint64_t words, uint8_t *memory)
{
    while (words) {
        unsigned word = first_bit(words);
        unsigned begin = off > word * 64 ? off - word * 64 : 0;
        unsigned stop = off + n - word * 64;
        if (stop > 64)
            stop = 64;
        uint64_t written = v->written[word] & byte_mask(begin, stop - begin);
        while (written) {
            unsigned byte = first_bit(written);
            unsigned length = ones(written >> byte);
            unsigned pos = 64 * word + byte;
            memcpy(memory + (pos - off), v->copy + pos, length);
            written ^= byte_mask(byte, length);
        }
        words &= words - 1;
    }
}

/* Only the current ready-byte acquire can cover a bulk snapshot. Older
   pages supply our written bytes, with the rest coming from the live view. */
static const uint8_t *page_read(Pass *p, Page *v, unsigned off, unsigned n)
{
    const uint8_t *source = v->original ? v->original + off : p->call->view(v->base + off, n);
    if (!source || !v->copy)
        return source;
    if (v->original && v->snapshot == p->acquire)
        return v->copy + off;

    unsigned first = off / 64;
    unsigned last = (off + n - 1) / 64;
    uint64_t words = v->nonempty & byte_mask(first, last - first + 1);
    if (!words)
        return source;
    if (first == last) {
        uint64_t mask = byte_mask(off % 64, n);
        uint64_t written = v->written[first] & mask;
        if (written == mask)
            return v->copy + off;
        if (!written)
            return source;
    }

    uint8_t *memory = temporary(p, n);
    if (!memory)
        return NULL;
    memcpy(memory, source, n);
    overlay_page(v, off, n, words, memory);
    return memory;
}

static const uint8_t *resolve(Pass *p, uint64_t at, uint64_t n)
{
    if (!valid_span(at, n))
        return NULL;
    if (p->pose_written && overlaps(at, at + n, p->pose_base, p->pose_base + p->pose_written)) {
        uint64_t offset = at - p->pose_base;
        if (offset < p->pose_written && n <= p->pose_written - offset)
            return p->pose_data + offset;
        return NULL;
    }
    const uint8_t *image = in_image(p->call, at, n);
    if (image)
        return image;

    unsigned off = at & (PAGE_SIZE - 1);
    if (n <= PAGE_SIZE - off) {
        Page *v = page(p, at);
        return v ? page_read(p, v, off, n) : NULL;
    }

    /* A wide live view can bypass the page index when there is no overlay. */
    if (!image_overlap(p->call, at, n)) {
        bool pristine = true;
        for (unsigned id = p->dirty; id; id = p->pages[id - 1].next_dirty) {
            const Page *v = &p->pages[id - 1];
            if ((v->nonempty || v->snapshot == p->acquire) &&
                at + n > v->base && (at <= v->base || at - v->base < PAGE_SIZE)) {
                pristine = false;
                break;
            }
        }
        if (pristine)
            return p->call->view(at, n);
    }

    uint8_t *memory = temporary(p, n);
    if (!memory)
        return NULL;
    for (uint64_t done = 0; done < n;) {
        uint64_t part_at = at + done;
        unsigned part_off = part_at & (PAGE_SIZE - 1);
        unsigned length = PAGE_SIZE - part_off;
        if (n - done < length)
            length = (unsigned)(n - done);
        uint8_t *dest = memory + done;
        const uint8_t *source = in_image(p->call, part_at, length);
        if (source) {
            memcpy(dest, source, length);
        } else {
            Page *part = page(p, part_at);
            if (!part)
                return NULL;
            if (part->original && part->copy && part->snapshot == p->acquire) {
                memcpy(dest, part->copy + part_off, length);
            } else {
                source = part->original ? part->original + part_off : p->call->view(part_at, length);
                if (!source)
                    return NULL;
                memcpy(dest, source, length);
                if (part->copy && part->nonempty) {
                    unsigned first = part_off / 64, last = (part_off + length - 1) / 64;
                    uint64_t words = part->nonempty & byte_mask(first, last - first + 1);
                    overlay_page(part, part_off, length, words, dest);
                }
            }
        }
        done += length;
    }
    return memory;
}

static const uint8_t *read_span(Pass *p, uint64_t at, uint64_t n)
{
    if (at < p->output_high && valid_span(at, n) && at + n > p->output_low) {
        for (unsigned i = 0; i < p->alloc_count; ++i) {
            const Allocation *a = &p->alloc[i];
            if (a->role == OUTPUT && overlaps(at, at + n, a->base, a->end))
                decline(p, ANIM_PASS_ALIAS);
        }
    }
    const uint8_t *source = resolve(p, at, n);
    if (!source)
        decline(p, ANIM_PASS_RANGE);
    return source;
}

static __attribute__((noinline)) void shadow_page(Pass *p, Page *v, bool snapshot)
{
    size_t size = PAGE_SIZE + PAGE_WORDS * sizeof(uint64_t);
    if (size > p->temporary - p->bottom)
        decline(p, ANIM_PASS_ROOM);
    v->copy = p->call->store + p->bottom;
    v->written = (uint64_t *)(void *)(v->copy + PAGE_SIZE);
    p->bottom += size;
    v->snapshot = UINT16_MAX;
    if (v->original && snapshot && p->single_group) {
        memcpy(v->copy, v->original, PAGE_SIZE);
        v->snapshot = p->acquire;
    }
    memset(v->written, 0, PAGE_WORDS * sizeof(*v->written));
    v->next_dirty = p->dirty;
    p->dirty = (uint16_t)(v - p->pages + 1);
}

static inline Page *near_page(Pass *p, Page **hint, uint64_t at)
{
    Page *v = *hint;
    if (!v || (at ^ v->base) >= PAGE_SIZE)
        *hint = v = page(p, at);
    return v;
}

static inline uint8_t *writable(Pass *p, Page *v, uint64_t at, unsigned n)
{
    if (!v)
        decline(p, ANIM_PASS_ROOM);
    if (!v->original && !p->call->view(at, n))
        decline(p, ANIM_PASS_RANGE);
    if (!v->copy)
        shadow_page(p, v, true);
    return v->copy + (at & (PAGE_SIZE - 1));
}

static inline uint8_t *edit_page(Pass *p, uint64_t at, unsigned n)
{
    Page *v = page(p, at);
    uint8_t *data = writable(p, v, at, n);
    mark(v, at & (PAGE_SIZE - 1), n);
    return data;
}

static void write_span(Pass *p, uint64_t at, const void *data, uint64_t n)
{
    if (!valid_span(at, n) || image_overlap(p->call, at, n))
        decline(p, ANIM_PASS_RANGE);
    const uint8_t *source = data;
    while (n) {
        unsigned length = PAGE_SIZE - (at & (PAGE_SIZE - 1));
        if (length > n)
            length = (unsigned)n;
        uint8_t *dest = edit_page(p, at, length);
        if (dest != source)
            memmove(dest, source, length);
        source += length;
        at += length;
        n -= length;
    }
}

static __attribute__((noinline)) uint64_t scalar_slow(Pass *p, uint64_t at,
                                                          unsigned size)
{
    size_t saved = p->temporary;
    const uint8_t *data = read_span(p, at, size);
    uint64_t value = 0;
    __builtin_memcpy(&value, data, size);
    p->temporary = saved;
    return value;
}

static inline const uint8_t *scalar_data(Pass *p, uint64_t at, unsigned size)
{
    const uint8_t *image = in_image(p->call, at, size);
    if (image)
        return image;
    unsigned offset = at & (PAGE_SIZE - 1);
    if (offset > PAGE_SIZE - size || !valid_span(at, size) ||
        (at < p->output_high && at + size > p->output_low) ||
        (p->pose_written && overlaps(at, at + size, p->pose_base, p->pose_base + p->pose_written)))
        return NULL;
    Page *v = near_page(p, &p->scalar_page, at);
    if (!v || !v->original)
        return NULL;
    if (!v->copy)
        return v->original + offset;
    if (v->snapshot == p->acquire)
        return v->copy + offset;
    if (offset % 64 <= 64 - size) {
        uint64_t mask = byte_mask(offset % 64, size);
        uint64_t written = v->written[offset / 64] & mask;
        if (!written)
            return v->original + offset;
        if (written == mask)
            return v->copy + offset;
    }
    return NULL;
}

#define SCALAR(name, type)                                                      \
    static inline type name(const void *data)                                   \
    {                                                                           \
        type value;                                                             \
        __builtin_memcpy(&value, data, sizeof(value));                           \
        return value;                                                           \
    }                                                                           \
    static inline type read_##name(Pass *p, uint64_t at, uint64_t off)             \
    {                                                                           \
        at = address(p, at, off);                                              \
        const uint8_t *data = scalar_data(p, at, sizeof(type));                \
        if (data)                                                              \
            return name(data);                                                 \
        uint64_t value = scalar_slow(p, at, sizeof(type));                     \
        return name(&value);                                                   \
    }

SCALAR(u8, uint8_t)
SCALAR(u16, uint16_t)
SCALAR(u32, uint32_t)
SCALAR(u64, uint64_t)
SCALAR(i16, int16_t)
SCALAR(i32, int32_t)
SCALAR(f32, float)

static inline __attribute__((always_inline))
void store_word(Pass *p, uint64_t at, uint64_t off, uint64_t word, unsigned size)
{
    at = address(p, at, off);
    if (!valid_span(at, size) || image_overlap(p->call, at, size))
        decline(p, ANIM_PASS_RANGE);
    if ((at & (PAGE_SIZE - 1)) <= PAGE_SIZE - size) {
        Page *v = near_page(p, &p->scalar_page, at);
        uint8_t *dest = writable(p, v, at, size);
        mark(v, at & (PAGE_SIZE - 1), size);
        __builtin_memcpy(dest, &word, size);
    } else {
        write_span(p, at, &word, size);
    }
}

static unsigned list_runs(Pass *p)
{
    AnimPassRun *runs = p->call->runs;
    unsigned count = p->sample_runs;
    if (p->pose_written) {
        if (count == ANIM_PASS_MAX_RUNS)
            decline(p, ANIM_PASS_ROOM);
        runs[count++] = (AnimPassRun){p->pose_base, p->pose_data, p->pose_written};
    }
    for (unsigned id = p->dirty; id; id = p->pages[id - 1].next_dirty) {
        Page *v = &p->pages[id - 1];
        uint64_t remaining = v->nonempty;
        while (remaining) {
            unsigned word = first_bit(remaining);
            uint64_t bits = v->written[word];
            while (bits) {
                unsigned start = first_bit(bits);
                unsigned length = ones(bits >> start);
                unsigned offset = 64 * word + start;
                bits ^= byte_mask(start, length);
                if (count && runs[count - 1].at + runs[count - 1].n == v->base + offset &&
                    runs[count - 1].bytes + runs[count - 1].n == v->copy + offset) {
                    runs[count - 1].n += length;
                } else {
                    if (count == ANIM_PASS_MAX_RUNS)
                        decline(p, ANIM_PASS_ROOM);
                    runs[count++] = (AnimPassRun){v->base + offset, v->copy + offset, length};
                }
            }
            remaining &= remaining - 1;
        }
    }
    for (unsigned a = 0; a < p->output_count; ++a) {
        const BoneBuffer *out = &p->outputs[a];
        unsigned previous = MAX_ITEMS;
        for (unsigned word = 0; word < BONE_WORDS; ++word) {
            uint64_t bits = out->touched[word];
            if (bits && !(bits & (bits + 1)) && (bits & out->rows[word]) == bits) {
                unsigned first = 64 * word;
                unsigned length = (unsigned)__builtin_popcountll(bits);
                bool adjacent = first == previous + 1;
                if (count > ANIM_PASS_MAX_RUNS - length - !adjacent)
                    decline(p, ANIM_PASS_ROOM);
                uint64_t at = out->base + 96 * first;
                const uint8_t *bytes = out->data + BONE_STORE_BYTES * first;
                if (adjacent)
                    runs[count - 1].n += 4;
                else
                    runs[count++] = (AnimPassRun){at, bytes, 4};
                for (unsigned i = 1; i < length; ++i) {
                    runs[count++] = (AnimPassRun){at + 16, bytes + 4, 84};
                    at += 96;
                    bytes += BONE_STORE_BYTES;
                }
                runs[count++] = (AnimPassRun){at + 16, bytes + 4, 80};
                previous = first + length - 1;
                continue;
            }
            while (bits) {
                unsigned bit = first_bit(bits);
                unsigned index = 64 * word + bit;
                uint64_t dest = out->base + 96 * index;
                const uint8_t *source = out->data + BONE_STORE_BYTES * index;
                bool rows = ((out->rows[word] >> bit) & 1) != 0;
                /* A body's last byte is immediately before the next
                   bone's header, both in guest memory and in this buffer. */
                bool adjacent = index == previous + 1;
                unsigned needed = (rows ? 1 : 2) + !adjacent;
                if (count > ANIM_PASS_MAX_RUNS - needed)
                    decline(p, ANIM_PASS_ROOM);
                if (adjacent)
                    runs[count - 1].n += 4;
                else
                    runs[count++] = (AnimPassRun){dest, source, 4};
                previous = index;
                if (rows) {
                    runs[count++] = (AnimPassRun){dest + 16, source + 4, 80};
                } else {
                    runs[count++] = (AnimPassRun){dest + 16, source + 4, 16};
                    runs[count++] = (AnimPassRun){dest + 80, source + 68, 16};
                }
                bits &= bits - 1;
            }
        }
    }
    return count;
}

static void clear_pose_records(Pass *p, uint64_t base, unsigned count)
{
    unsigned bytes = count * 80;
    if (!bytes)
        return;
    allocation(p, base, bytes, POSE_RECORDS);
    if (image_overlap(p->call, base, bytes))
        decline(p, ANIM_PASS_RANGE);
    if (p->pose_written && base != p->pose_base)
        decline(p, ANIM_PASS_ALIAS);
    if (bytes > p->pose_capacity) {
        /* The larger clear covers all earlier pose writes. */
        unsigned room = (bytes + 511) & ~511u;
        if (room > p->temporary - p->bottom)
            decline(p, ANIM_PASS_ROOM);
        p->pose_base = base;
        p->pose_data = p->call->store + p->bottom;
        p->pose_capacity = room;
        p->bottom += room;
    }
    if (bytes > p->pose_written) {
        if (!p->call->view(base + p->pose_written, bytes - p->pose_written))
            decline(p, ANIM_PASS_RANGE);
        p->pose_written = bytes;
    }
    memset(p->pose_data, 0, bytes);
}

static uint32_t float_bits(float value)
{
    return u32(&value);
}

static uint32_t magnitude(float value)
{
    return float_bits(value) & UINT32_C(0x7fffffff);
}

static bool acceptable(float value)
{
    uint32_t abs = magnitude(value);
    return !abs || abs - UINT32_C(0x01000000) < UINT32_C(0x7e800000);
}

static bool nan_value(float value)
{
    return magnitude(value) > UINT32_C(0x7f800000);
}

static inline const uint8_t *near_read(Pass *p, Page **hint, uint64_t at, uint64_t n)
{
    unsigned off = at & (PAGE_SIZE - 1);
    const uint8_t *image = in_image(p->call, at, n);
    if (image)
        return image;
    if (n <= PAGE_SIZE - off &&
        !(at < p->output_high && at + n > p->output_low) &&
        !(p->pose_written && overlaps(at, at + n, p->pose_base, p->pose_base + p->pose_written))) {
        Page *v = near_page(p, hint, at);
        if (v && v->original) {
            if (!v->copy)
                return v->original + off;
            if (v->snapshot == p->acquire)
                return v->copy + off;
        }
    }
    return read_span(p, at, n);
}

/* Read bytes proved disjoint from the proposal, even on a staged page. */
static const uint8_t *live_span(Pass *p, uint64_t at, unsigned n)
{
    if (!valid_span(at, n))
        decline(p, ANIM_PASS_RANGE);
    const uint8_t *data = in_image(p->call, at, n);
    if (data)
        return data;
    unsigned off = at & (PAGE_SIZE - 1);
    if (n <= PAGE_SIZE - off) {
        Page *v = near_page(p, &p->clock_page, at);
        if (v && v->original)
            return v->original + off;
    }
    data = p->call->view(at, n);
    if (!data)
        decline(p, ANIM_PASS_RANGE);
    return data;
}

static uint32_t clip_clock(Pass *p, uint64_t clip)
{
    uint64_t clock = read_u64(p, clip, 8);
    uint64_t offset = clock - p->layer_base;
    if (p->layer_bytes < 4 || offset > p->layer_bytes - 4) {
        allocation(p, clock, 4, CLOCK);
        return u32(live_span(p, clock, 4));
    }

    /* All other writable allocations are disjoint from LAYERS. Within
       a layer only the last sampled time and flags can be written.
       The first three bytes of the following layer contain neither field. */
    unsigned byte = offset % LAYER_BYTES;
    if ((byte + 4 > LAST_FRAME_OFFSET && byte < LAST_FRAME_OFFSET + 4) ||
        (byte + 4 > LAYER_FLAGS_OFFSET && byte < LAYER_FLAGS_OFFSET + 2)) {
        unsigned i = 0;
        while (i < p->layer_clock_count && p->layer_clocks[i] != clock)
            ++i;
        if (i == p->layer_clock_count) {
            if (i == 2 * MAX_ITEMS)
                decline(p, ANIM_PASS_ROOM);
            p->layer_clocks[p->layer_clock_count++] = clock;
        }
        return read_u32(p, clock, 0);
    }
    return u32(live_span(p, clock, 4));
}

/* Both layer stores use store_word, so the dirty pages have the complete
   layer write set, including same-value stores and split fields. */
static void check_layer_clocks(Pass *p)
{
    for (unsigned i = 0; i < p->layer_clock_count; ++i) {
        uint64_t clock = p->layer_clocks[i];
        for (unsigned id = p->dirty; id; id = p->pages[id - 1].next_dirty) {
            const Page *v = &p->pages[id - 1];
            if (clock + 4 <= v->base || (clock >= v->base && clock - v->base >= PAGE_SIZE))
                continue;
            for (unsigned byte = 0; byte < 4; ++byte) {
                uint64_t off = clock + byte - v->base;
                if (off < PAGE_SIZE && (v->written[off / 64] >> (off % 64) & 1))
                    decline(p, ANIM_PASS_ALIAS);
            }
        }
    }
}

static uint64_t read_cell(Pass *p, uint64_t at)
{
    const uint8_t *data = in_image(p->call, at, 8);
    if (!data)
        decline(p, ANIM_PASS_RANGE);
    return u64(data);
}

static uint64_t read_method(Pass *p, uint64_t table, unsigned offset)
{
    uint64_t at = address(p, table, offset);
    const uint8_t *data = in_image(p->call, at, 8);
    if (data)
        return u64(data);
    allocation(p, at, 8, METHOD_SLOT);
    return read_u64(p, at, 0);
}

static uint64_t table_entry(Pass *p, uint64_t cell, unsigned offset)
{
    return read_method(p, read_cell(p, cell), offset);
}

#if defined(__FMA__) && defined(__SSE4_1__)
static inline float checked(Pass *p, float x)
{
    if (!acceptable(x))
        decline(p, ANIM_PASS_VALUE);
    return x;
}

static inline float product(Pass *p, float a, float b)
{
    float x = checked(p, a * b);
    if (x == 0 && a != 0 && b != 0)
        decline(p, ANIM_PASS_VALUE);
    return x;
}

static inline float quotient(Pass *p, float a, float b)
{
    if (b == 0)
        decline(p, ANIM_PASS_VALUE);
    float x = checked(p, a / b);
    if (x == 0 && a != 0)
        decline(p, ANIM_PASS_VALUE);
    return x;
}

static inline float fused(Pass *p, float a, float b, float c)
{
    float x = checked(p, _mm_cvtss_f32(_mm_fmadd_ss(_mm_set_ss(a), _mm_set_ss(b), _mm_set_ss(c))));
    if (x == 0 && (double)a * (double)b != -(double)c)
        decline(p, ANIM_PASS_VALUE);
    return x;
}

static int32_t truncate_frame(Pass *p, float x)
{
    if (magnitude(x) >= UINT32_C(0x4f000000))
        decline(p, ANIM_PASS_VALUE);
    return (int32_t)x;
}

typedef struct {
    float f0, f1, coefficient[4];
    int32_t index;
    unsigned valid;
} Segment;

enum { CUBIC, LINEAR, STEP };

typedef struct {
    unsigned form, width;
} Evaluator;

typedef struct {
    uint64_t low, high;
} InputGap;

typedef struct {
    Page *header, *curves, *frames, *keys, *cache, *result;
    InputGap input_gaps[4];
    unsigned next_gap;
    Evaluator evaluators[3][4];
    uint8_t search_widths[7];
    bool cache_in_data, result_in_data, direct_runs;
    uint8_t *cache_copy;
    uint64_t window_base, window_end;
    uint64_t cache_base, cache_limit, results_base, results_limit;
    const uint8_t *window;
} Sampler;

typedef struct {
    uint64_t cache, cache_end, result, results_base, results_end;
    Sampler *sampler;
} CurveRanges;

static void check_curve_range(Pass *p, const CurveRanges *r, uint64_t at, uint64_t n)
{
    if (!valid_span(at, n))
        decline(p, ANIM_PASS_RANGE);
    if ((r->cache && overlaps(at, at + n, r->cache, r->cache_end)) ||
        overlaps(at, at + n, r->results_base, r->results_end))
        decline(p, ANIM_PASS_ALIAS);
}

/* The sampler's writable allocations are fixed before it starts. A gap
   between them can serve as many curve, frame and key reads as fit. */
static __attribute__((noinline)) void remember_input_gap(Pass *p, Sampler *s,
                                                           uint64_t at, uint64_t end)
{
    const unsigned roles = (1u << STATE) | (1u << OBJECT_STATUS) | (1u << LAYERS) |
                           (1u << CLIP_RESULTS) | (1u << CLIP_CACHE) |
                           (1u << POSE_RECORDS) | (1u << OUTPUT);
    unsigned next = lower_allocation(p, end);
    uint64_t low = 0, high = UINT64_MAX;
    for (unsigned i = next; i; ) {
        const Allocation *a = &p->alloc[p->order[--i]];
        if (roles & (1u << a->role)) {
            if (a->end > at)
                decline(p, ANIM_PASS_ALIAS);
            low = a->end;
            break;
        }
    }
    for (unsigned i = next; i < p->alloc_count; ++i) {
        const Allocation *a = &p->alloc[p->order[i]];
        if (roles & (1u << a->role)) {
            high = a->base;
            break;
        }
    }
    s->input_gaps[s->next_gap++ & 3] = (InputGap){low, high};
}

static inline void curve_input(Pass *p, Sampler *s, uint64_t at, uint64_t n)
{
    if (!valid_span(at, n))
        decline(p, ANIM_PASS_RANGE);
    for (unsigned i = 0; i < 4; ++i)
        if (at >= s->input_gaps[i].low && at + n <= s->input_gaps[i].high)
            return;
    remember_input_gap(p, s, at, at + n);
}

static const uint8_t *curve_read(Pass *p, const CurveRanges *r, Page **hint,
                                 uint64_t at, uint64_t n)
{
    Sampler *s = r->sampler;
    if (at >= s->window_base && at < s->window_end && n <= s->window_end - at)
        return s->window + (at - s->window_base);
    curve_input(p, s, at, n);
    const uint8_t *data = in_image(p->call, at, n);
    if (data)
        return data;
    unsigned offset = at & (PAGE_SIZE - 1);
    if (n <= PAGE_SIZE - offset) {
        Page *v = near_page(p, hint, at);
        if (v && v->original)
            return v->original + offset;
    }
    data = p->call->view(at, n);
    if (!data)
        decline(p, ANIM_PASS_RANGE);
    return data;
}

static uint64_t curve_dispatch(Pass *p, const CurveRanges *r, uint64_t cell,
                               unsigned slot, bool *stable)
{
    const uint8_t *image_cell = in_image(p->call, cell, 8);
    check_curve_range(p, r, cell, 8);
    if (!image_cell)
        allocation(p, cell, 8, METHOD_SLOT);
    uint64_t table = u64(image_cell ? image_cell : read_span(p, cell, 8));
    uint64_t entry = address(p, table, 16 * slot);
    const uint8_t *image_entry = in_image(p->call, entry, 8);
    check_curve_range(p, r, entry, 8);
    if (!image_entry)
        allocation(p, entry, 8, METHOD_SLOT);
    *stable = image_cell && image_entry && r->sampler->result_in_data &&
              (!r->cache || r->sampler->cache_in_data);
    return u64(image_entry ? image_entry : read_span(p, entry, 8));
}

static unsigned load_search_width(Pass *p, const CurveRanges *r, unsigned slot)
{
    const AnimCurveLib *lib = &p->call->library->curves;
    bool stable;
    uint64_t identity = curve_dispatch(p, r, lib->search_table, slot, &stable);
    unsigned width;
    if (identity == lib->search_f32)
        width = 4;
    else if (identity == lib->search_s16)
        width = 2;
    else if (identity == lib->search_u8)
        width = 1;
    else
        decline(p, ANIM_PASS_VALUE);
    if (stable)
        r->sampler->search_widths[slot] = (uint8_t)width;
    return width;
}

static float wrapped_frame(Pass *p, const uint8_t *curve, unsigned flags, float frame,
                           float start, float end, bool after, float *gain)
{

    float length = checked(p, end - start);
    float distance = checked(p, after ? frame - start : start - frame);
    int32_t period = truncate_frame(p, quotient(p, distance, length));
    float fp = (float)period;
    float remainder = fused(p, -length, fp, distance);
    switch ((flags >> (after ? 12 : 8)) & 3) {
    case 0:
        return after ? end : start;
    case 2: {
        float forward = checked(p, start + remainder);
        float backward = checked(p, end - remainder);
        return (period & 1) ? backward : forward;
    }
    case 3: {
        float delta = checked(p, f32(curve + 44));
        float k = after ? fp : (float)(-period - 1);
        *gain = checked(p, product(p, delta, k) + 0.0f);
        break;
    }
    default:
        break;
    }
    return checked(p, after ? start + remainder : end - remainder);
}

/* A contiguous frame array is safe to view inside one page. Across
   pages, the search fetches only the elements it actually examines. */
typedef struct {
    const CurveRanges *ranges;
    const uint8_t *span;
    uint64_t base;
} FrameArray;

static inline const uint8_t *frame_at(Pass *p, const FrameArray *frames,
                                       unsigned width, unsigned index)
{
    unsigned offset = width * index;
    return frames->span ? frames->span + offset
                        : curve_read(p, frames->ranges, &frames->ranges->sampler->frames,
                                     frames->base + offset, width);
}

static inline int32_t int_frame(Pass *p, const FrameArray *frames,
                                 unsigned width, unsigned index)
{
    const uint8_t *element = frame_at(p, frames, width, index);
    return width == 2 ? i16(element) : *element;
}

static inline float float_frame(Pass *p, const FrameArray *frames, unsigned index)
{
    return checked(p, f32(frame_at(p, frames, 4, index)));
}

static bool key_le(int32_t key, int32_t frame, unsigned width)
{
    return width == 2 ? key <= frame : (uint32_t)key <= (uint32_t)frame;
}

static void segment_at(Pass *p, Segment *seg, int32_t index, float first)
{
    seg->index = index;
    seg->f0 = first;
    seg->f1 = checked(p, first + 1.0f);
}

static void search_integer(Pass *p, Segment *seg, const FrameArray *frames, unsigned width,
                           int32_t nk, float frame, float end, const uint8_t *record)
{
    float unit = width == 2 ? 0x1p-5f : 1.0f;
    float x = width == 2 ? product(p, frame, 32.0f) : frame;
    int32_t w = truncate_frame(p, _mm_cvtss_f32(_mm_floor_ss(_mm_setzero_ps(), _mm_set_ss(x))));
    int32_t last = nk - 1;
    int32_t final = int_frame(p, frames, width, last);
    if (key_le(final, w, width)) {
        segment_at(p, seg, last, (float)final * unit);
        return;
    }

    if (seg->valid == 1) {
        int32_t i = seg->index;
        if ((uint32_t)i > (uint32_t)nk)
            decline(p, ANIM_PASS_VALUE);
        int32_t key = int_frame(p, frames, width, i);
        if (key == w || !key_le(key, w, width)) {
            if (i > 0) {
                int32_t previous = int_frame(p, frames, width, i - 1);
                if (key_le(previous, w, width)) {
                    seg->index = i - 1;
                    seg->f1 = f32(record);
                    seg->f0 = (float)previous * unit;
                    return;
                }
            }
        } else if (i < last) {
            int32_t next = int_frame(p, frames, width, i + 2);
            if (!key_le(next, w, width)) {
                seg->index = i + 1;
                seg->f0 = seg->f1;
                seg->f1 = (float)next * unit;
                return;
            }
        }
    }

    int32_t first = int_frame(p, frames, width, 0);
    int32_t numerator = (int32_t)(((uint32_t)w - (uint32_t)first) * (uint32_t)nk);
    int32_t divisor = final - first;
    int32_t i = divisor ? (int32_t)((int64_t)numerator / divisor) : 0;
    if (i >= nk) {
        segment_at(p, seg, last, end);
        return;
    }
    if (i < 0)
        decline(p, ANIM_PASS_VALUE);
    if (key_le(int_frame(p, frames, width, i), w, width)) {
        while (i < last && key_le(int_frame(p, frames, width, i + 1), w, width))
            ++i;
    } else {
        do {
            if (i == 0)
                decline(p, ANIM_PASS_VALUE);
            --i;
        } while (!key_le(int_frame(p, frames, width, i), w, width));
    }
    seg->index = i;
    seg->f0 = (float)int_frame(p, frames, width, i) * unit;
    seg->f1 = (float)int_frame(p, frames, width, i + 1) * unit;
}

static void search_float(Pass *p, Segment *seg, const FrameArray *frames, int32_t nk,
                         float frame, float end, const uint8_t *record)
{
    int32_t last = nk - 1;
    float final = float_frame(p, frames, last);
    if (frame >= final) {
        segment_at(p, seg, last, final);
        return;
    }
    float first = float_frame(p, frames, 0);
    if (nk == 2 && seg->valid != 1 && frame >= first) {
        float length = final - first;
        float distance = frame - first;
        uint32_t len_bits = magnitude(length), dist_bits = magnitude(distance);
        /* Distinct positive binary32 values below length have a relative
           separation of at least 2^-24. Scaling their ratio by two cannot
           round up to two. The bounds keep the omitted arithmetic normal. */
        if (len_bits - UINT32_C(0x26800000) <= UINT32_C(0x32000000) &&
            (!dist_bits || dist_bits >= UINT32_C(0x26800000))) {
            if (distance < length) {
                seg->index = 0;
                seg->f0 = first;
                seg->f1 = final;
            } else {
                segment_at(p, seg, last, end);
            }
            return;
        }
    }
    if (seg->valid == 1) {
        int32_t i = seg->index;
        if ((uint32_t)i > (uint32_t)nk)
            decline(p, ANIM_PASS_VALUE);
        if (float_frame(p, frames, i) >= frame) {
            if (i > 0) {
                float previous = float_frame(p, frames, i - 1);
                if (frame >= previous) {
                    seg->index = i - 1;
                    seg->f1 = f32(record);
                    seg->f0 = previous;
                    return;
                }
            }
        } else if (i < last) {
            float next = float_frame(p, frames, i + 2);
            if (next > frame) {
                seg->index = i + 1;
                seg->f0 = seg->f1;
                seg->f1 = next;
                return;
            }
        }
    }

    float numerator = product(p, checked(p, frame - first), (float)nk);
    float length = checked(p, final - first);
    int32_t i = truncate_frame(p, quotient(p, numerator, length));
    if (i >= nk) {
        segment_at(p, seg, last, end);
        return;
    }
    if (i < 0)
        decline(p, ANIM_PASS_VALUE);
    if (frame >= float_frame(p, frames, i)) {
        do {
            if (i == last)
                decline(p, ANIM_PASS_VALUE);
            if (float_frame(p, frames, i + 1) > frame)
                break;
            ++i;
        } while (true);
    } else {
        do {
            if (i == 0)
                decline(p, ANIM_PASS_VALUE);
            --i;
        } while (frame < float_frame(p, frames, i));
    }
    seg->index = i;
    seg->f0 = float_frame(p, frames, i);
    seg->f1 = float_frame(p, frames, i + 1);
}

static float key_value(Pass *p, const uint8_t *at, unsigned width, float scale, float offset)
{
    if (width == 4)
        return checked(p, f32(at));
    unsigned code = width == 2 ? u16(at) : *at;
    return fused(p, (float)code, scale, offset);
}

static Evaluator load_evaluator(Pass *p, const CurveRanges *ranges, unsigned category,
                                    unsigned slot)
{
    const AnimCurveLib *lib = &p->call->library->curves;
    uint64_t cell = category == 0 ? lib->cubic_table : category == 1 ? lib->linear_table : lib->step_table;
    bool stable;
    uint64_t identity = curve_dispatch(p, ranges, cell, slot, &stable);
    Evaluator result;
    if (identity == lib->cubic_f32)       result = (Evaluator){CUBIC, 4};
    else if (identity == lib->cubic_u16)  result = (Evaluator){CUBIC, 2};
    else if (identity == lib->cubic_u8)   result = (Evaluator){CUBIC, 1};
    else if (identity == lib->linear_f32) result = (Evaluator){LINEAR, 4};
    else if (identity == lib->linear_u16) result = (Evaluator){LINEAR, 2};
    else if (identity == lib->linear_u8)  result = (Evaluator){LINEAR, 1};
    else if (identity == lib->step_f32)   result = (Evaluator){STEP, 4};
    else if (identity == lib->step_u16)   result = (Evaluator){STEP, 2};
    else if (identity == lib->step_u8)    result = (Evaluator){STEP, 1};
    else
        decline(p, ANIM_PASS_VALUE);
    if (stable)
        ranges->sampler->evaluators[category][slot] = result;
    return result;
}

static inline Evaluator evaluator(Pass *p, const CurveRanges *ranges, unsigned type, unsigned flags)
{
    if (type == 2)
        return (Evaluator){LINEAR, 4};
    unsigned category = type == 3 ? 2 : type;
    unsigned slot = (flags >> 2) & 3;
    Evaluator known = ranges->sampler->evaluators[category][slot];
    return known.width ? known : load_evaluator(p, ranges, category, slot);
}

static float curve_value(Pass *p, const CurveRanges *ranges, const uint8_t *curve,
                         const uint8_t *record, Segment *seg, int32_t nk, float frame,
                         Evaluator op, unsigned *filled)
{
    float length = 0;
    if (op.form == CUBIC)
        length = checked(p, checked(p, seg->f1) - checked(p, seg->f0));

    float *a = seg->coefficient;
    unsigned coefficients = op.form == CUBIC ? 4 : op.form == LINEAR ? 2 : 1;
    if (seg->valid) {
        const uint8_t *stored = record + 12;
        for (unsigned i = 0; i < coefficients; ++i)
            a[i] = checked(p, f32(stored + 4 * i));
    } else {
        int32_t i = seg->index;
        if (i < 0 || i >= nk)
            decline(p, ANIM_PASS_VALUE);
        unsigned head = op.form == CUBIC && op.width != 4 ? 8 : 0;
        unsigned stride = op.form == CUBIC ? 2 * op.width : op.width;
        uint64_t keys = u64(curve + 8);
        unsigned key_bytes = head + stride * nk;
        bool last = i == nk - 1;
        unsigned used = op.form == STEP || last ? op.width : 2 * stride;
        Sampler *sampler = ranges->sampler;
        const uint8_t *key;
        const uint8_t *slope = NULL;
        if ((keys & (PAGE_SIZE - 1)) + key_bytes <= PAGE_SIZE ||
            (keys >= sampler->window_base && keys < sampler->window_end &&
             key_bytes <= sampler->window_end - keys)) {
            const uint8_t *span = curve_read(p, ranges, &sampler->keys, keys, key_bytes);
            key = span + head + stride * i;
            slope = span;
        } else {
            /* Check typed overlap for the declared array without viewing
               it. Only a nonterminal cubic fill reads the slope header. */
            curve_input(p, sampler, keys, key_bytes);
            key = curve_read(p, ranges, &sampler->keys, keys + head + stride * i, used);
        }
        float scale = 0, offset = 0;
        if (op.width != 4) {
            scale = checked(p, f32(curve + 36));
            offset = checked(p, f32(curve + 40));
        }
        a[0] = key_value(p, key, op.width, scale, offset);
        if (op.form != STEP) {
            if (last)
                return a[0];
            if (op.form == LINEAR) {
                a[1] = checked(p, key_value(p, key + stride, op.width, scale, offset) - a[0]);
            } else {
                if (head && !slope)
                    slope = curve_read(p, ranges, &sampler->keys, keys, head);
                float slope_scale = head ? checked(p, f32(slope)) : 0;
                float slope_offset = head ? checked(p, f32(slope + 4)) : 0;
                float sl0 = key_value(p, key + op.width, op.width, slope_scale, slope_offset);
                float val1 = key_value(p, key + stride, op.width, scale, offset);
                float sl1 = key_value(p, key + stride + op.width, op.width, slope_scale, slope_offset);
                float dv = checked(p, val1 - a[0]);
                a[3] = fused(p, dv, -2.0f, product(p, length, checked(p, sl0 + sl1)));
                a[2] = fused(p, dv, 3.0f, -product(p, length, fused(p, sl0, 2.0f, sl1)));
                a[1] = product(p, length, sl0);
            }
        }
        seg->valid = 1;
        *filled = coefficients * 4;
    }

    if (op.form == CUBIC) {
        float t = quotient(p, checked(p, frame - seg->f0), length);
        float b = fused(p, a[3], t, a[2]);
        float c = fused(p, a[1], t, a[0]);
        return fused(p, product(p, t, b), t, c);
    }
    if (op.form == LINEAR) {
        float from = checked(p, seg->f0);
        float to = checked(p, seg->f1);
        float num = product(p, a[1], checked(p, frame - from));
        return checked(p, a[0] + quotient(p, num, checked(p, to - from)));
    }
    return a[0];
}

static void save_segment(Pass *p, const CurveRanges *ranges, uint64_t at,
                         const Segment *seg, bool current, unsigned filled)
{
    if (current && !filled)
        return;

    const uint32_t fields[3] = {float_bits(seg->f0), float_bits(seg->f1), (uint32_t)seg->index};
    if (ranges->sampler->cache_copy) {
        bool joined = filled == 16;
        if (p->sample_runs > ANIM_PASS_MAX_RUNS - (joined ? 1 : 2))
            decline(p, ANIM_PASS_ROOM);
        uint8_t *dest = ranges->sampler->cache_copy + (at - ranges->cache);
        unsigned first = current ? 12 : 0;
        if (!current)
            __builtin_memcpy(dest, fields, 12);
        if (filled)
            memcpy(dest + 12, seg->coefficient, filled);
        dest[28] = (uint8_t)seg->valid;
        p->call->runs[p->sample_runs++] =
            (AnimPassRun){at + first, dest + first, 12 - first + filled + joined};
        if (!joined)
            p->call->runs[p->sample_runs++] = (AnimPassRun){at + 28, dest + 28, 1};
        return;
    }
    unsigned off = at & (PAGE_SIZE - 1);
    if (off <= PAGE_SIZE - 29 && ranges->sampler->cache_in_data) {
        Page *v = near_page(p, &ranges->sampler->cache, at);
        uint8_t *dest = writable(p, v, at, 29);
        if (!current)
            __builtin_memcpy(dest, fields, 12);
        switch (filled) {
        case 16: __builtin_memcpy(dest + 12, seg->coefficient, 16); break;
        case  8: __builtin_memcpy(dest + 12, seg->coefficient, 8);  break;
        case  4: __builtin_memcpy(dest + 12, seg->coefficient, 4);  break;
        default: break;
        }
        dest[28] = (uint8_t)seg->valid;

        uint64_t mask = (UINT64_C(1) << 28) | (low_bits(filled) << 12);
        if (!current)
            mask |= 0xfff;
        unsigned word = off / 64, shift = off % 64;
        v->written[word] |= mask << shift;
        v->nonempty |= UINT64_C(1) << word;
        if (shift > 35) {
            v->written[word + 1] |= mask >> (64 - shift);
            v->nonempty |= UINT64_C(1) << (word + 1);
        }
    } else {
        if (!current)
            write_span(p, at, fields, sizeof(fields));
        if (filled)
            write_span(p, address(p, at, 12), seg->coefficient, filled);
        store_word(p, at, 28, seg->valid, 1);
    }
}

static const uint8_t *cached_record(Pass *p, const CurveRanges *ranges, uint64_t at)
{
    unsigned off = at & (PAGE_SIZE - 1);
    if (off <= PAGE_SIZE - 29 && ranges->sampler->cache_in_data) {
        Page *v = near_page(p, &ranges->sampler->cache, at);
        if (v) {
            const uint8_t *bytes = page_read(p, v, off, 29);
            if (bytes)
                return bytes;
        }
    }
    return read_span(p, at, 29);
}

/* The scatter or blend will read these results after sampling. Keep
   their live page and overlay together for this acquire generation. */
static inline uint8_t *sample_result_page(Pass *p, Page *v, uint64_t at, unsigned n)
{
    if (!v || !v->original || v->copy || p->single_group)
        return writable(p, v, at, n);
    shadow_page(p, v, false);
    memcpy(v->copy, v->original, PAGE_SIZE);
    v->snapshot = p->acquire;
    return v->copy + (at & (PAGE_SIZE - 1));
}

static void save_curve_value(Pass *p, const CurveRanges *ranges, unsigned offset, float value)
{
    uint64_t at = ranges->result + offset;
    unsigned off = at & (PAGE_SIZE - 1);
    if (off <= PAGE_SIZE - 4 && ranges->sampler->result_in_data) {
        Page *v = near_page(p, &ranges->sampler->result, at);
        uint8_t *dest = sample_result_page(p, v, at, 4);
        __builtin_memcpy(dest, &value, 4);
        mark(v, off, 4);
    } else {
        write_span(p, at, &value, 4);
    }
}

static void evaluate_curve(Pass *p, const CurveRanges *ranges, const uint8_t *curve,
                           uint64_t record, const uint8_t *bytes, float frame)
{
    unsigned flags = u16(curve);
    unsigned type = (flags >> 4) & 15;
    unsigned off = u32(curve + 4);
    if (!(flags & 0x4000) || type > 3)
        decline(p, ANIM_PASS_VALUE);
    if (off > 44)
        decline(p, ANIM_PASS_ALIAS);

    int32_t nk = u16(curve + 2);
    float start = checked(p, f32(curve + 8));
    float end = checked(p, f32(curve + 12));
    float gain = 0, wrapped = frame;
    bool after = frame > end;
    if (after || frame < start)
        wrapped = wrapped_frame(p, curve - 16, flags, frame, start, end, after, &gain);
    Segment seg = {0};
    bool current = false;
    if (ranges->cache) {
        if (!bytes)
            bytes = cached_record(p, ranges, record);
        seg.f1 = checked(p, f32(bytes + 4));
        if (seg.f1 > wrapped) {
            seg.f0 = checked(p, f32(bytes));
            current = wrapped >= seg.f0;
        }
        seg.valid = bytes[28];
        seg.index = i32(bytes + 8);
    }
    if (!current) {
        if (type == 2) {
            int32_t index = truncate_frame(p, checked(p, wrapped - start));
            segment_at(p, &seg, index, checked(p, start + (float)index));
        } else {
            unsigned slot = (flags & 3) + 3 * ((flags >> 10) & 1);
            unsigned width = ranges->sampler->search_widths[slot];
            if (!width)
                width = load_search_width(p, ranges, slot);
            if (!nk)
                decline(p, ANIM_PASS_VALUE);
            Sampler *sampler = ranges->sampler;
            uint64_t base = u64(curve - 16);
            unsigned span = width * (nk + 1);
            FrameArray frames = {.ranges = ranges, .base = base};
            if ((base & (PAGE_SIZE - 1)) + span <= PAGE_SIZE ||
                (base >= sampler->window_base && base < sampler->window_end &&
                 span <= sampler->window_end - base)) {
                frames.span = curve_read(p, ranges, &sampler->frames, base, span);
            } else {
                curve_input(p, sampler, base, span);
            }
            if (width == 4)
                search_float(p, &seg, &frames, nk, wrapped, end, bytes);
            else
                search_integer(p, &seg, &frames, width, nk, wrapped, end, bytes);
        }
        seg.valid = 0;
    }

    unsigned filled = 0;
    Evaluator op = evaluator(p, ranges, type, flags);
    float value = checked(p, curve_value(p, ranges, curve - 16, bytes, &seg, nk,
                                         wrapped, op, &filled) + gain);
    if (ranges->cache)
        save_segment(p, ranges, record, &seg, current, filled);
    save_curve_value(p, ranges, off, value);
}

/* An allocation sampled again switches back to byte masks. The old
   runs already point into its private pages. Moving their store sets
   preserves them, including bytes the later sampler leaves alone. */
static void retire_sample_runs(Pass *p, uint64_t results, unsigned result_bytes,
                                uint64_t cache, unsigned cache_bytes)
{
    unsigned i = 0;
    while (i < p->sample_runs) {
        AnimPassRun run = p->call->runs[i];
        if (overlaps(run.at, run.at + run.n, results, results + result_bytes) ||
            (cache_bytes && overlaps(run.at, run.at + run.n, cache, cache + cache_bytes))) {
            unsigned offset = run.at & (PAGE_SIZE - 1);
            Page *v = page(p, run.at);
            if (run.n <= PAGE_SIZE - offset && v && v->copy && run.bytes == v->copy + offset)
                mark(v, offset, run.n);
            else
                write_span(p, run.at, run.bytes, run.n);
            --p->sample_runs;
            if (i != p->sample_runs)
                p->call->runs[i] = p->call->runs[p->sample_runs];
        } else {
            ++i;
        }
    }
}

static void sample_bone(Pass *p, uint64_t curves, unsigned n, uint64_t result,
                        uint64_t cache, const uint8_t *records, float frame,
                        Sampler *sampler)
{
    if (!valid_span(curves, 48 * n))
        decline(p, ANIM_PASS_RANGE);
    CurveRanges read = {.sampler = sampler};
    const uint8_t *array = curve_read(p, &read, &sampler->curves, curves, 48 * n);
    if (u16(array + 16) & 128)
        decline(p, ANIM_PASS_VALUE);
    CurveRanges ranges = {sampler->cache_base, sampler->cache_limit, result,
                          sampler->results_base, sampler->results_limit, sampler};
    size_t saved = p->temporary;
    for (unsigned i = 0; i < n; ++i) {
        const uint8_t *record = records ? records + 32 * i : NULL;
        evaluate_curve(p, &ranges, array + 48 * i + 16,
                       ranges.cache ? cache + 32 * i : 0, record, frame);
        p->temporary = saved;
    }
}

static void curve_window(Pass *p, Sampler *s, uint64_t first, uint64_t last)
{
    if (!valid_span(last, 48) || last - first >= 64 * 1024)
        return;
    uint64_t end = last + 48;
    if (overlaps_writable_type(p, first, end))
        return;

    size_t saved = p->temporary;
    const uint8_t *window = resolve(p, first, end - first);
    if (window) {
        s->window = window;
        s->window_base = first;
        s->window_end = end;
    } else {
        p->temporary = saved;
    }
}

#if defined(__AVX2__)
enum { LINEAR_LANES = 8 };

static inline bool regular_number(float value)
{
    uint32_t abs = magnitude(value);
    return !abs || abs - UINT32_C(0x35800000) <= UINT32_C(0x14000000);
}

static const uint8_t *window_bytes(const Sampler *s, uint64_t at, unsigned n)
{
    uint64_t offset = at - s->window_base;
    if (offset > s->window_end - s->window_base - n)
        return NULL;
    return s->window + offset;
}

static inline __m256i outside_lanes(__m256 values, int32_t low, int32_t high)
{
    __m256i abs = _mm256_and_si256(_mm256_castps_si256(values), _mm256_set1_epi32(INT32_MAX));
    __m256i small = _mm256_and_si256(_mm256_cmpgt_epi32(_mm256_set1_epi32(low), abs),
                                     _mm256_cmpgt_epi32(abs, _mm256_setzero_si256()));
    __m256i large = _mm256_cmpgt_epi32(abs, _mm256_set1_epi32(high));
    return _mm256_or_si256(small, large);
}

static __m256i irregular_lanes(__m256 values)
{
    return outside_lanes(values, 0x35800000, 0x49800000);
}

static __m256i unacceptable_lanes(__m256 values)
{
    return outside_lanes(values, 0x01000000, 0x7f7fffff);
}

/* Within a newly admitted dense cache there is no second read of this
   record. A later sampler sharing it retires the direct runs into the
   byte masks before reading, so its untouched cache bytes stay live. */
static inline uint8_t *batch_cache(Pass *p, Page *cache, Page *results, uint64_t at,
                                   bool direct)
{
    if (!cache->copy)
        shadow_page(p, cache, !direct || cache == results);
    return cache->copy + (at & (PAGE_SIZE - 1));
}

static bool save_linear_batch(Pass *p, const CurveRanges *range, uint64_t cache, uint64_t results,
                              const float *first, const float *last, const float *base,
                              const float *steps, const float *samples, const unsigned *offsets)
{
    Sampler *sampler = range->sampler;
    bool compact = sampler->cache_copy != NULL;
    unsigned coff = cache & (PAGE_SIZE - 1), roff = results & (PAGE_SIZE - 1);
    if (!sampler->cache_in_data || !sampler->result_in_data ||
        (!compact && coff > PAGE_SIZE - 32 * LINEAR_LANES) || roff > PAGE_SIZE - 48 * LINEAR_LANES)
        return false;

    Page *cp = compact ? NULL : near_page(p, &sampler->cache, cache);
    Page *rp = near_page(p, &sampler->result, results);
    if ((!compact && (!cp || !cp->original)) || !rp || !rp->original)
        return false;
    uint8_t *records = compact ? sampler->cache_copy + (cache - sampler->cache_base)
                               : batch_cache(p, cp, rp, cache, sampler->direct_runs);
    uint8_t *values = sample_result_page(p, rp, results, 48 * LINEAR_LANES);
    bool direct = sampler->direct_runs && rp->snapshot == p->acquire;
    if (compact && !direct)
        return false;
    unsigned run = p->sample_runs;
    if (direct && run > ANIM_PASS_MAX_RUNS - 3 * LINEAR_LANES)
        decline(p, ANIM_PASS_ROOM);
    for (unsigned i = 0; i < LINEAR_LANES; i += 4) {
        __m128 f0 = _mm_loadu_ps(first + i);
        __m128 f1 = _mm_loadu_ps(last + i);
        __m128 index = _mm_setzero_ps();
        __m128 coefficients = _mm_loadu_ps(base + i);
        _MM_TRANSPOSE4_PS(f0, f1, index, coefficients);
        _mm_storeu_ps((float *)(void *)(records + 32 * i), f0);
        _mm_storeu_ps((float *)(void *)(records + 32 * (i + 1)), f1);
        _mm_storeu_ps((float *)(void *)(records + 32 * (i + 2)), index);
        _mm_storeu_ps((float *)(void *)(records + 32 * (i + 3)), coefficients);

        if (direct) {
            AnimPassRun *runs = p->call->runs + run;
            for (unsigned j = i; j < i + 4; ++j) {
                uint8_t *record = records + 32 * j;
                __builtin_memcpy(record + 16, &steps[j], 4);
                record[28] = 1;
                unsigned value = 48 * j + offsets[j];
                __builtin_memcpy(values + value, &samples[j], 4);
                uint64_t rec = cache + 32 * j;
                runs[0] = (AnimPassRun){rec, record, 20};
                runs[1] = (AnimPassRun){rec + 28, record + 28, 1};
                runs[2] = (AnimPassRun){results + value, values + value, 4};
                runs += 3;
            }
            run += 12;
        } else {
            for (unsigned j = i; j < i + 4; ++j) {
                uint8_t *record = records + 32 * j;
                __builtin_memcpy(record + 16, &steps[j], 4);
                record[28] = 1;
                unsigned value = 48 * j + offsets[j];
                __builtin_memcpy(values + value, &samples[j], 4);
                mark(rp, roff + value, 4);
            }
        }
    }
    if (direct) {
        p->sample_runs = run;
        return true;
    }

    const uint64_t pattern = UINT64_C(0x100fffff100fffff);
    unsigned word = coff / 64, shift = coff % 64;
    uint64_t forward = pattern << shift;
    uint64_t carry = shift ? pattern >> (64 - shift) : 0;
    cp->written[word] |= forward;
    for (unsigned i = 1; i < LINEAR_LANES / 2; ++i)
        cp->written[word + i] |= forward | carry;
    if (carry)
        cp->written[word + LINEAR_LANES / 2] |= carry;
    cp->nonempty |= byte_mask(word, LINEAR_LANES / 2 + (carry != 0));
    return true;
}

/* A batch may straddle a page even when each actual store fits. Keep
   those individual stores on the direct-run path where possible. */
static bool save_linear_edge(Pass *p, const CurveRanges *range, uint64_t cache,
                             unsigned offset, const Segment *seg, float value)
{
    Sampler *sampler = range->sampler;
    uint64_t result = range->result + offset;
    bool compact = sampler->cache_copy != NULL;
    unsigned coff = cache & (PAGE_SIZE - 1), roff = result & (PAGE_SIZE - 1);
    if (!sampler->direct_runs || !sampler->cache_in_data || !sampler->result_in_data ||
        (!compact && coff > PAGE_SIZE - 29) || roff > PAGE_SIZE - 4)
        return false;
    Page *cp = compact ? NULL : near_page(p, &sampler->cache, cache);
    Page *rp = near_page(p, &sampler->result, result);
    if ((!compact && (!cp || !cp->original)) || !rp || !rp->original)
        return false;
    uint8_t *record = compact ? sampler->cache_copy + (cache - sampler->cache_base)
                              : batch_cache(p, cp, rp, cache, true);
    uint8_t *dest = sample_result_page(p, rp, result, 4);
    if (rp->snapshot != p->acquire)
        return false;
    unsigned n = p->sample_runs;
    if (n > ANIM_PASS_MAX_RUNS - 3)
        decline(p, ANIM_PASS_ROOM);

    __m128 fields = _mm_setr_ps(seg->f0, seg->f1, 0.0f, seg->coefficient[0]);
    _mm_storeu_ps((float *)(void *)record, fields);
    __builtin_memcpy(record + 16, seg->coefficient + 1, 4);
    record[28] = 1;
    __builtin_memcpy(dest, &value, 4);
    p->call->runs[n++] = (AnimPassRun){cache, record, 20};
    p->call->runs[n++] = (AnimPassRun){cache + 28, record + 28, 1};
    p->call->runs[n++] = (AnimPassRun){result, dest, 4};
    p->sample_runs = n;
    return true;
}

/* A dense clip's window is disjoint from every cache and result in the
   clip. Therefore gathering eight input pairs before any of their stores
   preserves visitation order. The conservative input bounds keep every
   nonzero linear intermediate outside the flush boundary. */
static unsigned linear_batch(Pass *p, CurveRanges *range, const uint64_t *curves,
                         uint64_t cache, const uint8_t *records, uint64_t results, float frame)
{
    Sampler *sampler = range->sampler;
    _Alignas(32) float first[LINEAR_LANES], last[LINEAR_LANES], base[LINEAR_LANES], next[LINEAR_LANES];
    _Alignas(32) float starts[LINEAR_LANES], ends[LINEAR_LANES], old_ends[LINEAR_LANES];
    unsigned offsets[LINEAR_LANES];
    unsigned common_flags = u16(sampler->window + (curves[0] - sampler->window_base) + 16);
    if ((common_flags & 0x40f0) != 0x4010)
        return LINEAR_LANES;
    for (unsigned i = 0; i < LINEAR_LANES; ++i) {
        const uint8_t *curve = sampler->window + (curves[i] - sampler->window_base);
        unsigned flags = u16(curve + 16);
        unsigned offset = u32(curve + 20);
        if (flags != common_flags || u16(curve + 18) != 2 || offset > 44)
            return i + 1;
        const uint8_t *rec = records ? records + 32 * i : NULL;
        if (rec && rec[28] == 1)
            return i + 1;
        starts[i] = f32(curve + 24);
        ends[i] = f32(curve + 28);
        old_ends[i] = rec ? f32(rec + 4) : frame;
        const uint8_t *frames = window_bytes(sampler, u64(curve), 12);
        const uint8_t *keys = window_bytes(sampler, u64(curve + 8), 8);
        if (!frames || !keys)
            return i + 1;
        first[i] = f32(frames);
        last[i] = f32(frames + 4);
        base[i] = f32(keys);
        next[i] = f32(keys + 4);
        offsets[i] = offset;
    }

    __m256 v0 = _mm256_load_ps(first), v1 = _mm256_load_ps(last);
    __m256 g = _mm256_load_ps(base), next_key = _mm256_load_ps(next);
    __m256 frame_vector = _mm256_set1_ps(frame);
    __m256 start = _mm256_load_ps(starts), end = _mm256_load_ps(ends);
    __m256 old = _mm256_load_ps(old_ends);
    __m256 begins = _mm256_and_ps(_mm256_cmp_ps(start, frame_vector, _CMP_LE_OQ),
                                  _mm256_cmp_ps(old, frame_vector, _CMP_LE_OQ));
    __m256 valid_time = _mm256_and_ps(begins, _mm256_cmp_ps(frame_vector, end, _CMP_LE_OQ));
    __m256 brackets = _mm256_and_ps(_mm256_cmp_ps(v0, frame_vector, _CMP_LE_OQ),
                                    _mm256_cmp_ps(frame_vector, v1, _CMP_LT_OQ));
    __m256i frame_bad = _mm256_or_si256(irregular_lanes(v0), irregular_lanes(v1));
    __m256i key_bad = _mm256_or_si256(irregular_lanes(g), irregular_lanes(next_key));
    __m256i clock_bad = _mm256_or_si256(_mm256_or_si256(unacceptable_lanes(start), unacceptable_lanes(end)),
                                       unacceptable_lanes(old));
    __m256i bad = _mm256_or_si256(_mm256_or_si256(frame_bad, key_bad), clock_bad);
    unsigned invalid = ((unsigned)_mm256_movemask_ps(_mm256_and_ps(brackets, valid_time)) ^ 0xff) |
                       (unsigned)_mm256_movemask_ps(_mm256_castsi256_ps(bad));
    if (invalid)
        return first_bit(invalid) + 1;

    unsigned slot = (common_flags & 3) + 3 * ((common_flags >> 10) & 1);
    unsigned width = sampler->search_widths[slot];
    if (!width)
        width = load_search_width(p, range, slot);
    if (width != 4 || sampler->search_widths[slot] != 4)
        return LINEAR_LANES;
    Evaluator op = evaluator(p, range, 1, common_flags);
    if (op.form != LINEAR || op.width != 4 || !sampler->evaluators[1][(common_flags >> 2) & 3].width)
        return LINEAR_LANES;

    __m256 distance = _mm256_sub_ps(frame_vector, v0);
    __m256 length = _mm256_sub_ps(v1, v0);
    /* The float search may choose the end of the curve when the separately
       rounded distance equals its span. Such lanes use the scalar search. */
    unsigned tail = (unsigned)_mm256_movemask_ps(_mm256_cmp_ps(distance, length, _CMP_GE_OQ));
    if (tail)
        return first_bit(tail) + 1;
    __m256 h = _mm256_sub_ps(next_key, g);
    __m256 numerator = _mm256_mul_ps(h, distance);
    __m256i bits = _mm256_castps_si256(length);
    __m256i fraction = _mm256_set1_epi32(0x007fffff);
    __m256 q;
    if (_mm256_testz_si256(bits, fraction)) {
        /* The reciprocal of each positive power of two here is exact. */
        __m256 reciprocal = _mm256_castsi256_ps(_mm256_sub_epi32(_mm256_set1_epi32(0x7f000000), bits));
        q = _mm256_mul_ps(numerator, reciprocal);
    } else {
        q = _mm256_div_ps(numerator, length);
    }
    __m256 values = _mm256_add_ps(g, q);
    _Alignas(32) float steps[LINEAR_LANES], samples[LINEAR_LANES];
    _mm256_store_ps(steps, h);
    _mm256_store_ps(samples, _mm256_add_ps(values, _mm256_setzero_ps()));
    if (!records) {
        unsigned roff = results & (PAGE_SIZE - 1);
        if (sampler->result_in_data && roff <= PAGE_SIZE - 48 * LINEAR_LANES) {
            Page *page = near_page(p, &sampler->result, results);
            uint8_t *values = sample_result_page(p, page, results, 48 * LINEAR_LANES);
            if (sampler->direct_runs && page->snapshot == p->acquire) {
                unsigned run = p->sample_runs;
                if (run > ANIM_PASS_MAX_RUNS - LINEAR_LANES)
                    decline(p, ANIM_PASS_ROOM);
                for (unsigned i = 0; i < LINEAR_LANES; ++i) {
                    unsigned offset = 48 * i + offsets[i];
                    __builtin_memcpy(values + offset, &samples[i], 4);
                    p->call->runs[run + i] = (AnimPassRun){results + offset, values + offset, 4};
                }
                p->sample_runs = run + LINEAR_LANES;
            } else {
                for (unsigned i = 0; i < LINEAR_LANES; ++i) {
                    unsigned offset = 48 * i + offsets[i];
                    __builtin_memcpy(values + offset, &samples[i], 4);
                    mark(page, roff + offset, 4);
                }
            }
        } else {
            for (unsigned i = 0; i < LINEAR_LANES; ++i) {
                range->result = results + 48 * i;
                save_curve_value(p, range, offsets[i], samples[i]);
            }
        }
        return 0;
    }
    if (save_linear_batch(p, range, cache, results, first, last, base, steps, samples, offsets))
        return 0;

    for (unsigned i = 0; i < LINEAR_LANES; ++i) {
        Segment seg = {.f0 = first[i], .f1 = last[i], .index = 0, .valid = 1,
                       .coefficient = {base[i], steps[i]}};
        range->result = results + 48 * i;
        uint64_t record = cache + 32 * i;
        if (!save_linear_edge(p, range, record, offsets[i], &seg, samples[i])) {
            save_segment(p, range, record, &seg, false, 8);
            save_curve_value(p, range, offsets[i], samples[i]);
        }
    }
    return 0;
}
#endif
#endif

static __attribute__((noinline)) void sample_changed(Pass *p, uint64_t clip)
{
    const AnimPassLibrary *lib = p->call->library;
    size_t clip_scratch = p->temporary;
    unsigned selector = read_u32(p, clip, 124) & 3;
    if (table_entry(p, lib->sample_table_cell, 16 * selector) != lib->sample_cached)
        decline(p, ANIM_PASS_CALLBACK);
    uint32_t frame_bits = clip_clock(p, clip);
    float frame = f32(&frame_bits);
    unsigned count = read_u16(p, clip, 100);
    if (count > MAX_ITEMS)
        decline(p, ANIM_PASS_ROOM);

    if (count) {
        uint64_t bindings = read_u64(p, clip, 88);
        uint64_t headers = read_u64(p, clip, 112);
        uint64_t results = read_u64(p, clip, 72);
        int32_t used = read_i32(p, clip, 60);
        bool cached = used >= 1 && used <= read_i32(p, clip, 56);
        uint64_t cache = cached ? read_u64(p, clip, 48) : 0;
        allocation(p, bindings, 4 * count, CLIP_BINDINGS);
        allocation(p, headers, 56 * count, CLIP_HEADERS);
        bool new_results = allocation(p, results, 48 * count, CLIP_RESULTS);
        const uint8_t *mapping = read_span(p, bindings, 4 * count);
        uint8_t counts[MAX_ITEMS];
        unsigned last = 0, total = 0;
        Page *header_hint = NULL;
        uint32_t inhibited = 0;
        unsigned mapped = 0;
#if defined(__AVX2__)
        __m256i bits = _mm256_setzero_si256();
        for (; mapped + 8 <= count; mapped += 8) {
            __m256i words = _mm256_loadu_si256((const __m256i *)(const void *)(mapping + 4 * mapped));
            bits = _mm256_or_si256(bits, words);
        }
        inhibited = !_mm256_testz_si256(bits, _mm256_set1_epi32(0x40000000));
#endif
        for (; mapped < count; ++mapped)
            inhibited |= u32(mapping + 4 * mapped) & UINT32_C(0x40000000);

        /* Every page between these count bytes is needed by a dense clip. */
        const uint8_t *dense_headers = NULL;
        unsigned header_start = 46;
        if (!inhibited) {
            if (((headers + 8) >> 12) == ((headers + 46) >> 12))
                header_start = 8;
            uint64_t first = headers + header_start;
            unsigned span = 56 * (count - 1) + 47 - header_start;
            dense_headers = in_image(p->call, first, span);
            if (!dense_headers) {
                unsigned off = first & (PAGE_SIZE - 1);
                if (span <= PAGE_SIZE - off) {
                    header_hint = page(p, first);
                    if (header_hint && header_hint->original)
                        dense_headers = header_hint->original + off;
                } else {
                    dense_headers = p->call->view(first, span);
                }
            }
        }
        unsigned ones_only = 1;
        if (dense_headers) {
            const uint8_t *header = dense_headers + 46 - header_start;
            unsigned differing_counts = 0;
            for (unsigned i = 0; i < count; ++i, header += 56) {
                unsigned n = *header;
                counts[i] = (uint8_t)n;
                differing_counts |= n ^ 1;
                total += n;
            }
            ones_only = differing_counts == 0;
            if (total) {
                last = count;
                while (!counts[last - 1])
                    --last;
            }
        } else {
            for (unsigned i = 0; i < count; ++i) {
                unsigned n = 0;
                if (!(u32(mapping + 4 * i) & UINT32_C(0x40000000)))
                    n = *near_read(p, &header_hint, headers + 56 * i + 46, 1);
                counts[i] = (uint8_t)n;
                if (cached)
                    total += n;
                if (n)
                    last = i + 1;
                ones_only &= n == 1;
            }
        }
#if defined(__FMA__) && defined(__SSE4_1__)
        bool new_cache = false;
        if (cached && last) {
            if (!cache)
                decline(p, ANIM_PASS_RANGE);
            if (inhibited) {
                for (unsigned i = 0; i < last; ++i) {
                    if (!(u32(mapping + 4 * i) & UINT32_C(0x40000000)))
                        continue;
                    counts[i] = *near_read(p, &header_hint, headers + 56 * i + 46, 1);
                    total += counts[i];
                }
            }
            new_cache = allocation(p, cache, 32 * total, CLIP_CACHE);
        }
        if (last && p->sample_runs && (!new_results || (cached && !new_cache)))
            retire_sample_runs(p, results, 48 * count, cache, cached ? 32 * total : 0);
        Sampler sampler = {
            .header = header_hint,
            .cache_in_data = cached && !image_overlap(p->call, cache, 32 * total),
            .result_in_data = !image_overlap(p->call, results, 48 * count),
            .direct_runs = p->single_group && new_results && (!cached || new_cache),
            .cache_base = cached ? cache : 0,
            .cache_limit = cached ? cache + 32 * total : 0,
            .results_base = results,
            .results_limit = results + 48 * count
        };
        if (last)
            checked(p, frame);

        const uint8_t *dense_cache = NULL;
        if (cached && ones_only)
            dense_cache = read_span(p, cache, 32 * (count - 1) + 29);

        unsigned prefix = 0;
        uint64_t *curves = dense_headers && ones_only && (!cached || dense_cache)
                           ? (uint64_t *)(void *)temporary(p, count * sizeof(uint64_t)) : NULL;
        size_t saved = p->temporary;
        if (curves) {
            curves[0] = header_start == 8 ? u64(dense_headers)
                                             : u64(near_read(p, &sampler.header, headers + 8, 8));
            uint64_t previous = curves[0];
            bool consecutive_pages = true;
            for (unsigned i = 1; i < count; ++i) {
                uint64_t next = u64(dense_headers + 56 * i + 8 - header_start);
                consecutive_pages &= next - previous <= PAGE_SIZE;
                curves[i] = previous = next;
            }
            if (consecutive_pages)
                curve_window(p, &sampler, curves[0], previous);
            saved = p->temporary;
            if (sampler.window) {
                /* These dense records are read once from dense_cache.
                   A later clip that shares this allocation materializes
                   the eager runs into pages before it reads the cache. */
                size_t cache_room = (32 * count + 511) & ~511u;
                if (cached && sampler.direct_runs && sampler.cache_in_data &&
                    cache_room <= p->temporary - p->bottom) {
                    sampler.cache_copy = p->call->store + p->bottom;
                    p->bottom += cache_room;
                }
                CurveRanges range = {cache, cached ? cache + 32 * count : 0, results, results,
                                     results + 48 * count, &sampler};
#if defined(__AVX2__)
                bool batch = regular_number(frame);
                unsigned retry_at = 0, misses = 0;
#endif
                for (unsigned i = 0; i < count;) {
#if defined(__AVX2__)
                    if (batch && i >= retry_at && count - i >= LINEAR_LANES) {
                        if (count - i > LINEAR_LANES)
                            __builtin_prefetch(sampler.window + (curves[i + LINEAR_LANES] - sampler.window_base), 0, 1);
                        unsigned scalar = linear_batch(p, &range, curves + i, cache + 32 * i,
                                                       cached ? dense_cache + 32 * i : NULL, results + 48 * i, frame);
                        p->temporary = saved;
                        if (!scalar) {
                            misses = 0;
                            i += LINEAR_LANES;
                            continue;
                        }
                        retry_at = i + scalar;
                        batch = ++misses < 4;
                    }
#endif
                    const uint8_t *definition = sampler.window + (curves[i] - sampler.window_base);
                    if (definition[16] & 128)
                        decline(p, ANIM_PASS_VALUE);
                    range.result = results + 48 * i;
                    evaluate_curve(p, &range, definition + 16, cache + 32 * i,
                                   cached ? dense_cache + 32 * i : NULL, frame);
                    p->temporary = saved;
                    ++i;
                }
            } else {
                for (unsigned i = 0; i < count; ++i) {
                    sample_bone(p, curves[i], 1, results + 48 * i,
                                cache + 32 * i, cached ? dense_cache + 32 * i : NULL, frame, &sampler);
                    p->temporary = saved;
                }
            }
        } else {
            for (unsigned i = 0; i < last; ++i) {
                unsigned n = counts[i];
                if (n && !(u32(mapping + 4 * i) & UINT32_C(0x40000000))) {
                    uint64_t curves = u64(near_read(p, &sampler.header, headers + 56 * i + 8, 8));
                    sample_bone(p, curves, n, results + 48 * i,
                                cached ? cache + 32 * prefix : 0, NULL, frame, &sampler);
                    p->temporary = saved;
                }
                if (cached)
                    prefix += n;
            }
        }
#else
        (void)frame;
        (void)counts;
        (void)cache;
        (void)total;
        (void)ones_only;
        (void)new_results;
        if (last)
            decline(p, ANIM_PASS_BUILD);
#endif
    }
    p->temporary = clip_scratch;
    store_word(p, clip, 64, clip_clock(p, clip), 4);
}

static void sample_clip(Pass *p, uint64_t clip)
{
    uint32_t frame_bits = clip_clock(p, clip);
    float frame = f32(&frame_bits);
    float previous = read_f32(p, clip, 64);
    uint32_t a = magnitude(frame), b = magnitude(previous);
    if (a > UINT32_C(0x7f800000) || b > UINT32_C(0x7f800000) ||
        (p->call->fz && ((a && a < UINT32_C(0x00800000)) || (b && b < UINT32_C(0x00800000)))))
        decline(p, ANIM_PASS_VALUE);
    if (frame == previous)
        return;
    sample_changed(p, clip);
}

#define TRANSFORM_FLAGS UINT32_C(0x0f800000)
#define THRESHOLD_BITS UINT32_C(0x3727c5ac)

static inline bool skip_weight(float weight)
{
    return magnitude(weight) < THRESHOLD_BITS;
}

static void matrix_check(Pass *p, __m128 x)
{
    if (_mm_movemask_ps(_mm_cmpunord_ps(x, x)))
        decline(p, ANIM_PASS_VALUE);
    if (p->call->fz) {
        __m128i a = _mm_and_si128(_mm_castps_si128(x), _mm_set1_epi32(INT32_MAX));
        __m128i small = _mm_and_si128(_mm_cmpgt_epi32(_mm_set1_epi32(0x01000000), a),
                                      _mm_cmpgt_epi32(a, _mm_setzero_si128()));
        if (_mm_movemask_ps(_mm_castsi128_ps(small)))
            decline(p, ANIM_PASS_VALUE);
    }
}

static inline __m128 yzx(__m128 x)
{
    return _mm_shuffle_ps(x, x, _MM_SHUFFLE(3, 0, 2, 1));
}

static inline __m128 zxy(__m128 x)
{
    return _mm_shuffle_ps(x, x, _MM_SHUFFLE(3, 1, 0, 2));
}

static inline __attribute__((always_inline))
void quaternion_matrix(Pass *p, __m128 xyzw, uint8_t *out)
{
    bool fz = p && p->call->fz;

    __m128 xyz = _mm_shuffle_ps(xyzw, xyzw, _MM_SHUFFLE(0, 2, 1, 0));
    __m128 w = _mm_shuffle_ps(xyzw, xyzw, _MM_SHUFFLE(3, 3, 3, 3));
    __m128 a = _mm_mul_ps(yzx(xyz), xyz);
    __m128 b = _mm_mul_ps(xyz, xyz);
    __m128 weighted = _mm_mul_ps(zxy(xyz), w);
    if (fz) {
        matrix_check(p, a);
        matrix_check(p, b);
        matrix_check(p, weighted);
    }
    a = _mm_add_ps(a, a);
    b = _mm_add_ps(b, b);
    weighted = _mm_add_ps(weighted, weighted);
    __m128 sum = _mm_add_ps(_mm_shuffle_ps(b, b, _MM_SHUFFLE(1, 1, 2, 2)),
                             _mm_shuffle_ps(b, b, _MM_SHUFFLE(0, 0, 0, 1)));
    __m128 diag = _mm_sub_ps(_mm_set1_ps(1.0f), sum);
    __m128 plus = _mm_add_ps(a, weighted);
    __m128 minus = _mm_sub_ps(a, weighted);
    if (p) {
        const __m128 xyz_lanes = _mm_castsi128_ps(_mm_set_epi32(0, -1, -1, -1));
        matrix_check(p, diag);
        matrix_check(p, _mm_and_ps(plus, xyz_lanes));
        matrix_check(p, _mm_and_ps(minus, xyz_lanes));
    }

#if defined(__SSE4_1__)
    __m128 r0 = _mm_insert_ps(_mm_insert_ps(diag, plus, 0x10), minus, 0xa8);
    __m128 r1 = _mm_insert_ps(_mm_insert_ps(diag, minus, 0x00), plus, 0x68);
    __m128 r2 = _mm_insert_ps(_mm_insert_ps(diag, plus, 0x80), minus, 0x58);
    _mm_storeu_ps((float *)(void *)out, r0);
    _mm_storeu_ps((float *)(void *)(out + 16), r1);
    _mm_storeu_ps((float *)(void *)(out + 32), r2);
#else
    float d[4], add[4], sub[4];
    _mm_storeu_ps(d, diag);
    _mm_storeu_ps(add, plus);
    _mm_storeu_ps(sub, minus);
    const float rows[12] = {d[0], add[0], sub[2], 0, sub[0], d[1], add[1], 0,
                            add[2], sub[1], d[2], 0};
    memcpy(out, rows, sizeof(rows));
#endif
}

static inline __m128 lanes_at(const uint8_t *at)
{
    return _mm_loadu_ps((const float *)(const void *)at);
}

static inline bool within_magnitudes(__m128 values, int32_t low, int32_t high)
{
    __m128i a = _mm_and_si128(_mm_castps_si128(values), _mm_set1_epi32(INT32_MAX));
    __m128i small = _mm_and_si128(_mm_cmpgt_epi32(_mm_set1_epi32(low), a),
                                  _mm_cmpgt_epi32(a, _mm_setzero_si128()));
    __m128i large = _mm_cmpgt_epi32(a, _mm_set1_epi32(high));
    return !_mm_movemask_ps(_mm_castsi128_ps(_mm_or_si128(small, large)));
}

static inline bool usual_inputs(__m128 values)
{
    return within_magnitudes(values, 0x35800000, 0x49800000);
}

/* The record was cleared and only admitted blends have reached it.
   With the bounded new inputs, a nonzero term is at least 2^-79 and
   at most 2^58. Nearly cancelling sums stay normal. A term this small
   cannot overflow the largest finite accumulators. */
static bool blend_quaternion(const uint8_t *source, uint8_t *dest, float weight)
{
    __m128 q = lanes_at(source + 32);
    if (!usual_inputs(q))
        return false;
    const __m128 xyz_mask = _mm_castsi128_ps(_mm_set_epi32(0, -1, -1, -1));
    __m128 scale = _mm_and_ps(lanes_at(source + 4), xyz_mask);
    __m128 translation = _mm_and_ps(lanes_at(source + 16), xyz_mask);
    if (!usual_inputs(scale) || !usual_inputs(translation))
        return false;
    float old_weight = f32(dest + 68);

    __m128 twice = _mm_add_ps(q, q);
    __m128 squares = _mm_mul_ps(q, twice);
    __m128 offdiag = _mm_mul_ps(_mm_shuffle_ps(q, q, _MM_SHUFFLE(3, 2, 2, 1)),
                                _mm_shuffle_ps(twice, twice, _MM_SHUFFLE(3, 0, 1, 0)));
    __m128 w = _mm_shuffle_ps(twice, twice, _MM_SHUFFLE(3, 3, 3, 3));
    __m128 weighted = _mm_mul_ps(zxy(q), w);
    __m128 yyxx = _mm_shuffle_ps(squares, squares, _MM_SHUFFLE(0, 0, 0, 1));
    __m128 zz = _mm_shuffle_ps(squares, squares, _MM_SHUFFLE(2, 2, 2, 2));
    __m128 d = _mm_sub_ps(_mm_sub_ps(_mm_set1_ps(1.0f), yyxx), zz);
    __m128 plus = _mm_add_ps(offdiag, weighted);
    __m128 minus = _mm_sub_ps(offdiag, weighted);
    __m128 u = _mm_setr_ps(d[0], minus[0], plus[2], 0.0f);
    __m128 v = _mm_setr_ps(plus[0], d[1], minus[1], 0.0f);
#if defined(__AVX__)
    __m256 wv = _mm256_set1_ps(weight);
    __m256 st = _mm256_mul_ps(_mm256_set_m128(translation, scale), wv);
    __m256 uv = _mm256_mul_ps(_mm256_set_m128(v, u), wv);
    __m256 prior_st = _mm256_loadu_ps((const float *)(const void *)dest);
    __m256 prior_uv = _mm256_loadu_ps((const float *)(const void *)(dest + 32));
    _mm256_storeu_ps((float *)(void *)dest, _mm256_add_ps(prior_st, st));
    _mm256_storeu_ps((float *)(void *)(dest + 32), _mm256_add_ps(prior_uv, uv));
#else
    __m128 layer_weight = _mm_set1_ps(weight);
    __m128 r0 = _mm_add_ps(lanes_at(dest), _mm_mul_ps(scale, layer_weight));
    __m128 r1 = _mm_add_ps(lanes_at(dest + 16), _mm_mul_ps(translation, layer_weight));
    __m128 r2 = _mm_add_ps(lanes_at(dest + 32), _mm_mul_ps(u, layer_weight));
    __m128 r3 = _mm_add_ps(lanes_at(dest + 48), _mm_mul_ps(v, layer_weight));
    _mm_storeu_ps((float *)(void *)dest, r0);
    _mm_storeu_ps((float *)(void *)(dest + 16), r1);
    _mm_storeu_ps((float *)(void *)(dest + 32), r2);
    _mm_storeu_ps((float *)(void *)(dest + 48), r3);
#endif
    uint32_t flags = u32(dest + 64) | ~u32(source);
    float sum = weight + old_weight;
    __builtin_memcpy(dest + 64, &flags, 4);
    __builtin_memcpy(dest + 68, &sum, 4);
    return true;
}

#if defined(__AVX2__) && defined(__FMA__) && defined(__SSE4_1__)
static inline __m256 scale_translation(const uint8_t *result)
{
    __m256 both = _mm256_set_m128(lanes_at(result + 16), lanes_at(result + 4));
    const __m256 xyz = _mm256_castsi256_ps(_mm256_set_epi32(0, -1, -1, -1, 0, -1, -1, -1));
    return _mm256_and_ps(both, xyz);
}

static inline void blend_pair_tail(const uint8_t *source, uint8_t *dest, __m256 st,
                                    __m256 uv, __m256 weights, float weight)
{
    __m256 old_st = _mm256_loadu_ps((const float *)(const void *)dest);
    __m256 old_uv = _mm256_loadu_ps((const float *)(const void *)(dest + 32));
    _mm256_storeu_ps((float *)(void *)dest, _mm256_add_ps(old_st, _mm256_mul_ps(st, weights)));
    _mm256_storeu_ps((float *)(void *)(dest + 32), _mm256_add_ps(old_uv, uv));
    uint32_t flags = u32(dest + 64) | ~u32(source);
    float sum = weight + f32(dest + 68);
    __builtin_memcpy(dest + 64, &flags, 4);
    __builtin_memcpy(dest + 68, &sum, 4);
}

/* The two mapped accumulators are distinct. The same input bounds
   used for the single blend apply separately to both halves. */
static bool blend_quaternion_pair(const uint8_t *s0, uint8_t *d0, const uint8_t *s1,
                                   uint8_t *d1, float weight)
{
    __m256 q = _mm256_set_m128(lanes_at(s1 + 32), lanes_at(s0 + 32));
    __m256 st0 = scale_translation(s0), st1 = scale_translation(s1);
    __m256i bad = _mm256_or_si256(irregular_lanes(q),
                                 _mm256_or_si256(irregular_lanes(st0), irregular_lanes(st1)));
    if (_mm256_movemask_ps(_mm256_castsi256_ps(bad)))
        return false;

    __m256 twice = _mm256_add_ps(q, q);
    __m256 squares = _mm256_mul_ps(q, twice);
    __m256 offdiag = _mm256_mul_ps(_mm256_shuffle_ps(q, q, _MM_SHUFFLE(3, 2, 2, 1)),
                                   _mm256_shuffle_ps(twice, twice, _MM_SHUFFLE(3, 0, 1, 0)));
    __m256 w = _mm256_shuffle_ps(twice, twice, _MM_SHUFFLE(3, 3, 3, 3));
    __m256 weighted = _mm256_mul_ps(_mm256_shuffle_ps(q, q, _MM_SHUFFLE(3, 1, 0, 2)), w);
    __m256 yyxx = _mm256_shuffle_ps(squares, squares, _MM_SHUFFLE(0, 0, 0, 1));
    __m256 zz = _mm256_shuffle_ps(squares, squares, _MM_SHUFFLE(2, 2, 2, 2));
    __m256 diag = _mm256_sub_ps(_mm256_sub_ps(_mm256_set1_ps(1.0f), yyxx), zz);
    __m256 plus = _mm256_add_ps(offdiag, weighted), minus = _mm256_sub_ps(offdiag, weighted);
    __m256 shifted_minus = _mm256_permute_ps(minus, _MM_SHUFFLE(3, 1, 0, 0));
    __m256 u = _mm256_blend_ps(diag, shifted_minus, 0x22);
    u = _mm256_blend_ps(u, plus, 0x44);
    __m256 v = _mm256_blend_ps(diag, plus, 0x11);
    v = _mm256_blend_ps(v, shifted_minus, 0x44);
    const __m256 zero = _mm256_setzero_ps();
    __m256 weights = _mm256_set1_ps(weight);
    u = _mm256_mul_ps(_mm256_blend_ps(u, zero, 0x88), weights);
    v = _mm256_mul_ps(_mm256_blend_ps(v, zero, 0x88), weights);
    blend_pair_tail(s0, d0, st0, _mm256_permute2f128_ps(u, v, 0x20), weights, weight);
    blend_pair_tail(s1, d1, st1, _mm256_permute2f128_ps(u, v, 0x31), weights, weight);
    return true;
}
#endif

static float length_squared(Pass *p, __m128 x)
{
    __m128 squares = _mm_mul_ps(x, x);
    if (p->call->fz) {
        /* A square cannot land in the half-subnormal boundary interval. */
        __m128i bits = _mm_castps_si128(squares);
        __m128i normal = _mm_cmpgt_epi32(bits, _mm_set1_epi32(0x007fffff));
        squares = _mm_castsi128_ps(_mm_and_si128(bits, normal));
    }
    __m128 pairs = _mm_add_ps(squares, _mm_shuffle_ps(squares, squares, _MM_SHUFFLE(1, 0, 3, 2)));
    __m128 sum = _mm_add_ss(pairs, _mm_shuffle_ps(pairs, pairs, _MM_SHUFFLE(1, 1, 1, 1)));
    matrix_check(p, _mm_shuffle_ps(sum, sum, _MM_SHUFFLE(0, 0, 0, 0)));
    return _mm_cvtss_f32(sum);
}

#if defined(__FMA__)
static inline __m128 cross_product(Pass *p, __m128 left, __m128 right)
{
    __m128 g = _mm_mul_ps(yzx(left), zxy(right));
    __m128 c = _mm_fnmadd_ps(yzx(right), zxy(left), g);
    if (p->call->fz) {
        matrix_check(p, g);
        matrix_check(p, c);
    }
    return c;
}
#endif

static bool two_row_matrix(Pass *p, const uint8_t *record, uint8_t *out)
{
    /* The clear and the admitted blends supplied both input rows. */
    __m128 a = _mm_loadu_ps((const float *)(const void *)(record + 48));
    float sa = length_squared(p, a);
    if (sa == 0)
        return false;

#if defined(__FMA__)
    __m128 u = _mm_loadu_ps((const float *)(const void *)(record + 32));
    __m128 c = cross_product(p, u, a);
    float sc = length_squared(p, c);
    if (sc == 0)
        return false;

    __m128 sums = _mm_setr_ps(sa, sc, 1.0f, 1.0f);
    __m128 inverse = _mm_div_ps(_mm_set1_ps(1.0f), _mm_sqrt_ps(sums));
    __m128 ia = _mm_shuffle_ps(inverse, inverse, _MM_SHUFFLE(0, 0, 0, 0));
    __m128 ic = _mm_shuffle_ps(inverse, inverse, _MM_SHUFFLE(1, 1, 1, 1));
    const __m128 lanes = _mm_castsi128_ps(_mm_set_epi32(0, -1, -1, -1));
    __m128 n = _mm_mul_ps(_mm_and_ps(a, lanes), ia);
    __m128 m = _mm_mul_ps(_mm_and_ps(c, lanes), ic);
    /* The fourth lanes of the normalized vectors are unused. */
    n = _mm_and_ps(n, lanes);
    m = _mm_and_ps(m, lanes);
    if (p->call->fz) {
        matrix_check(p, n);
        matrix_check(p, m);
    }
    __m128 e = cross_product(p, n, m);
    if (!p->call->fz)
        matrix_check(p, e);
    __m128 zero = _mm_setzero_ps();
    _MM_TRANSPOSE4_PS(e, n, m, zero);
    _mm_storeu_ps((float *)(void *)out, e);
    _mm_storeu_ps((float *)(void *)(out + 16), n);
    _mm_storeu_ps((float *)(void *)(out + 32), m);
    return true;
#else
    (void)out;
    decline(p, ANIM_PASS_BUILD);
#endif
}

#if defined(__AVX2__) && defined(__FMA__)
static inline __m256 matrix_square_sum(__m256 x, bool fz)
{
    __m256 squares = _mm256_mul_ps(x, x);
    if (fz) {
        __m256i normal = _mm256_cmpgt_epi32(_mm256_castps_si256(squares),
                                           _mm256_set1_epi32(0x007fffff));
        squares = _mm256_and_ps(squares, _mm256_castsi256_ps(normal));
    }
    __m256 pairs = _mm256_add_ps(squares, _mm256_permute_ps(squares, _MM_SHUFFLE(1, 0, 3, 2)));
    return _mm256_add_ps(pairs, _mm256_permute_ps(pairs, _MM_SHUFFLE(2, 3, 0, 1)));
}

static inline __m256 matrix_pair_cross(__m256 left, __m256 right, __m256 *product)
{
    __m256 ly = _mm256_permute_ps(left, _MM_SHUFFLE(3, 0, 2, 1));
    __m256 lz = _mm256_permute_ps(left, _MM_SHUFFLE(3, 1, 0, 2));
    __m256 ry = _mm256_permute_ps(right, _MM_SHUFFLE(3, 0, 2, 1));
    __m256 rz = _mm256_permute_ps(right, _MM_SHUFFLE(3, 1, 0, 2));
    *product = _mm256_mul_ps(ly, rz);
    return _mm256_fnmadd_ps(ry, lz, *product);
}

static inline __m256 matrix_pair_bad(__m256 value)
{
    __m256 abs = _mm256_and_ps(value, _mm256_castsi256_ps(_mm256_set1_epi32(INT32_MAX)));
    return _mm256_and_ps(_mm256_cmp_ps(abs, _mm256_setzero_ps(), _CMP_NEQ_UQ),
                         _mm256_cmp_ps(abs, _mm256_set1_ps(0x1p-125f), _CMP_NGE_UQ));
}

static inline bool matrix_pair_stops(__m256 sum, bool fz)
{
    if (fz && _mm256_movemask_ps(matrix_pair_bad(sum)))
        return true;
    return _mm256_movemask_ps(_mm256_cmp_ps(sum, _mm256_setzero_ps(), _CMP_EQ_UQ)) != 0;
}

/* Compute two disjoint records, falling back to the scalar traversal
   before any row is stored when either record stops or goes out of range. */
static bool two_row_pair(const uint8_t *record0, const uint8_t *record1,
                          uint8_t *out0, uint8_t *out1, bool fz)
{
    __m256 a = _mm256_set_m128(lanes_at(record1 + 48), lanes_at(record0 + 48));
    __m256 sa = matrix_square_sum(a, fz);
    if (matrix_pair_stops(sa, fz))
        return false;
    __m256 u = _mm256_set_m128(lanes_at(record1 + 32), lanes_at(record0 + 32));
    __m256 g;
    __m256 c = matrix_pair_cross(u, a, &g);
    __m256 sc = matrix_square_sum(c, fz);
    if (matrix_pair_stops(sc, fz))
        return false;

    __m256 inverse = _mm256_div_ps(_mm256_set1_ps(1.0f),
                                   _mm256_sqrt_ps(_mm256_blend_ps(sa, sc, 0xcc)));
    __m256 ia = _mm256_permute_ps(inverse, _MM_SHUFFLE(0, 0, 0, 0));
    __m256 ic = _mm256_permute_ps(inverse, _MM_SHUFFLE(2, 2, 2, 2));
    __m256 xyz = _mm256_castsi256_ps(_mm256_setr_epi32(-1, -1, -1, 0, -1, -1, -1, 0));
    __m256 n = _mm256_and_ps(_mm256_mul_ps(a, ia), xyz);
    __m256 m = _mm256_and_ps(_mm256_mul_ps(c, ic), xyz);
    __m256 h;
    __m256 e = matrix_pair_cross(n, m, &h);
    if (fz) {
        __m256 bad = _mm256_or_ps(matrix_pair_bad(g), matrix_pair_bad(c));
        bad = _mm256_or_ps(bad, _mm256_or_ps(matrix_pair_bad(n), matrix_pair_bad(m)));
        bad = _mm256_or_ps(bad, _mm256_or_ps(matrix_pair_bad(h), matrix_pair_bad(e)));
        if (_mm256_movemask_ps(bad))
            return false;
    } else if (_mm256_movemask_ps(_mm256_cmp_ps(e, e, _CMP_UNORD_Q))) {
        return false;
    }

    __m256 en_lo = _mm256_unpacklo_ps(e, n);
    __m256 en_hi = _mm256_unpackhi_ps(e, n);
    __m256 m0_lo = _mm256_unpacklo_ps(m, _mm256_setzero_ps());
    __m256 m0_hi = _mm256_unpackhi_ps(m, _mm256_setzero_ps());
    __m256 rows[3] = {_mm256_shuffle_ps(en_lo, m0_lo, _MM_SHUFFLE(1, 0, 1, 0)),
                     _mm256_shuffle_ps(en_lo, m0_lo, _MM_SHUFFLE(3, 2, 3, 2)),
                     _mm256_shuffle_ps(en_hi, m0_hi, _MM_SHUFFLE(1, 0, 1, 0))};
    for (unsigned i = 0; i < 3; ++i) {
        _mm_storeu_ps((float *)(void *)(out0 + 16 * i), _mm256_castps256_ps128(rows[i]));
        _mm_storeu_ps((float *)(void *)(out1 + 16 * i), _mm256_extractf128_ps(rows[i], 1));
    }
    return true;
}

static inline void fresh_two_row_fields(const uint8_t *record, const uint8_t *original,
                                         uint8_t *dest)
{
    uint32_t flags = (u32(original) & ~TRANSFORM_FLAGS) | (~u32(record + 64) & TRANSFORM_FLAGS);
    __builtin_memcpy(dest, &flags, 4);
    _mm_storeu_ps((float *)(void *)(dest + 4), lanes_at(record));
    __m128 xyz = _mm_castsi128_ps(_mm_set_epi32(0, -1, -1, -1));
    _mm_storeu_ps((float *)(void *)(dest + 68), _mm_and_ps(lanes_at(record + 16), xyz));
}
#endif

static BoneBuffer *bone_buffer(Pass *p, uint64_t base, unsigned extent)
{
    BoneBuffer *out = NULL;
    for (unsigned i = 0; i < p->output_count; ++i) {
        if (p->outputs[i].base == base) {
            out = &p->outputs[i];
            break;
        }
    }
    if (!out) {
        if (p->output_count == MAX_TYPES)
            decline(p, ANIM_PASS_ROOM);
        out = &p->outputs[p->output_count++];
        *out = (BoneBuffer){.base = base, .data_only = !image_overlap(p->call, base, 96 * MAX_ITEMS)};
    }
    if (extent > out->capacity) {
        unsigned count = (extent + 31) & ~31u;
        size_t size = (BONE_STORE_BYTES * count + 511) & ~511u;
        if (size > p->temporary - p->bottom)
            decline(p, ANIM_PASS_ROOM);
        uint8_t *data = p->call->store + p->bottom;
        p->bottom += size;
        if (out->capacity)
            memcpy(data, out->data, BONE_STORE_BYTES * out->capacity);
        out->data = data;
        out->capacity = count;
    }
    return out;
}

/* Between the first and last touched bones, this many total holes
   cannot leave a whole guest page unused. The live view only supplies
   headers for bones whose privately stored header is still absent. */
static void view_bones(Pass *p, BoneBuffer *out, unsigned first, unsigned end, unsigned unique)
{
    if (out->view && first >= out->view_first && end <= out->view_end)
        return;
    if (!out->data_only || end - first - unique >= PAGE_SIZE / 96)
        return;

    const uint8_t *view = p->call->view(out->base + 96 * first, 96 * (end - first));
    if (view) {
        out->view = view;
        out->view_first = first;
        out->view_end = end;
    }
}

typedef struct {
    uint8_t *transform;
    uint32_t flags;
    bool full_view;
} BoneWrite;

static inline __attribute__((always_inline))
void start_bone(Pass *p, BoneBuffer *out, unsigned index, Page **hint, BoneWrite *bone)
{
    uint8_t *local = out->data + BONE_STORE_BYTES * index;
    bone->transform = local + 4;
    bool touched = ((out->touched[index / 64] >> (index % 64)) & 1) != 0;
    if (out->view && index >= out->view_first && index < out->view_end) {
        bone->flags = touched ? u32(local) : u32(out->view + 96 * (index - out->view_first));
        bone->full_view = true;
        return;
    }

    uint64_t at = out->base + 96 * index;
    unsigned off = at & (PAGE_SIZE - 1);
    Page *v = out->data_only ? near_page(p, hint, at) : NULL;
    if (touched) {
        bone->flags = u32(local);
    } else {
        const uint8_t *old = v && v->original && off <= PAGE_SIZE - 4
                             ? v->original + off : resolve(p, at, 4);
        if (!old)
            decline(p, ANIM_PASS_RANGE);
        bone->flags = u32(old);
    }

    bone->full_view = v && v->original;
    if (bone->full_view && off > PAGE_SIZE - 96) {
        Page *tail = near_page(p, hint, at + 95);
        bone->full_view = tail && tail->original;
    }
}

static void verify_output(Pass *p, uint64_t at, unsigned n)
{
    if (image_overlap(p->call, at, n) || !p->call->view(at, n))
        decline(p, ANIM_PASS_RANGE);
}

static inline __attribute__((always_inline))
void finish_bone(Pass *p, BoneBuffer *out, unsigned index, BoneWrite *bone,
                        uint32_t flags, bool rows)
{
    if (!bone->full_view) {
        uint64_t at = out->base + 96 * index;
        verify_output(p, at, 4);
        if (rows) {
            verify_output(p, at + 16, 80);
        } else {
            verify_output(p, at + 16, 16);
            verify_output(p, at + 80, 16);
        }
    }
    flags = (bone->flags & ~TRANSFORM_FLAGS) | (flags & TRANSFORM_FLAGS);
    __builtin_memcpy(bone->transform - 4, &flags, 4);
    unsigned word = index / 64;
    uint64_t bit = UINT64_C(1) << (index % 64);
    out->touched[word] |= bit;
    if (rows)
        out->rows[word] |= bit;
}

typedef struct {
    uint64_t bits[BONE_WORDS];
    unsigned first, end, count;
} PoseCoverage;

static void build_matrices(Pass *p, uint64_t pose, uint64_t output, unsigned count,
                            const PoseCoverage *coverage)
{
    bool quaternion = (read_u8(p, pose, 12) & 6) != 0;
    allocation(p, output, count * 96, OUTPUT);
    if (!coverage->count)
        return;
    unsigned previous_buffers = p->output_count;
    BoneBuffer *buffer = bone_buffer(p, output, count);
    view_bones(p, buffer, coverage->first, coverage->end, coverage->count);
    const uint8_t *fresh_view = buffer->view && previous_buffers != p->output_count
                               ? buffer->view : NULL;
    Page *hint = NULL;
    for (unsigned word = coverage->first / 64; word * 64 < coverage->end; ++word) {
        uint64_t bits = coverage->bits[word];
        uint64_t row_bits = 0;
        if (fresh_view)
            buffer->touched[word] = bits;
        while (bits) {
            unsigned i = 64 * word + first_bit(bits);
            bits &= bits - 1;
            const uint8_t *record = p->pose_data + i * 80;
#if defined(__AVX2__) && defined(__FMA__)
            if (fresh_view && !quaternion && bits) {
                unsigned next_bit = first_bit(bits);
                unsigned j = 64 * word + next_bit;
                const uint8_t *next_record = p->pose_data + j * 80;
                uint8_t *out = buffer->data + BONE_STORE_BYTES * i;
                uint8_t *next_out = buffer->data + BONE_STORE_BYTES * j;
                if (two_row_pair(record, next_record, out + 20, next_out + 20, p->call->fz)) {
                    fresh_two_row_fields(record, fresh_view + 96 * (i - coverage->first), out);
                    fresh_two_row_fields(next_record, fresh_view + 96 * (j - coverage->first), next_out);
                    row_bits |= (UINT64_C(1) << (i % 64)) | (UINT64_C(1) << next_bit);
                    bits &= bits - 1;
                    continue;
                }
            }
#endif
            size_t saved = p->temporary;
            BoneWrite bone;
            if (fresh_view) {
                bone.transform = buffer->data + BONE_STORE_BYTES * i + 4;
                bone.flags = u32(fresh_view + 96 * (i - coverage->first));
            } else {
                start_bone(p, buffer, i, &hint, &bone);
            }
            uint8_t *transform = bone.transform;
            __m128 scale = lanes_at(record);
            __m128 translation = lanes_at(record + 16);
            bool rows;
            if (quaternion) {
                __m128 q = lanes_at(record + 32);
                if (usual_inputs(q))
                    quaternion_matrix(NULL, q, transform + 16);
                else
                    quaternion_matrix(p, q, transform + 16);
                rows = true;
            } else {
                rows = two_row_matrix(p, record, transform + 16);
                if (rows)
                    translation = _mm_and_ps(translation, _mm_castsi128_ps(_mm_set_epi32(0, -1, -1, -1)));
            }
            _mm_storeu_ps((float *)(void *)transform, scale);
            _mm_storeu_ps((float *)(void *)(transform + 64), translation);
            uint32_t flags = ~u32(record + 64);
            if (fresh_view) {
                flags = (bone.flags & ~TRANSFORM_FLAGS) | (flags & TRANSFORM_FLAGS);
                __builtin_memcpy(transform - 4, &flags, 4);
                if (rows)
                    row_bits |= UINT64_C(1) << (i % 64);
            } else {
                finish_bone(p, buffer, i, &bone, flags, rows);
            }
            p->temporary = saved;
        }
        if (fresh_view)
            buffer->rows[word] = row_bits;
    }
}

static void rescale_pose_record(Pass *p, uint8_t *record, float inverse)
{
#if defined(__AVX2__)
    __m256 fields = _mm256_loadu_ps((const float *)(const void *)record);
    __m256 scaled = _mm256_mul_ps(fields, _mm256_set1_ps(inverse));
    __m256i abs = _mm256_and_si256(_mm256_castps_si256(scaled), _mm256_set1_epi32(INT32_MAX));
    __m256i zero = _mm256_cmpeq_epi32(abs, _mm256_setzero_si256());
    __m256i small = _mm256_andnot_si256(zero, _mm256_cmpgt_epi32(_mm256_set1_epi32(0x01000000), abs));
    __m256i large = _mm256_cmpgt_epi32(abs, _mm256_set1_epi32(0x7f7fffff));
    __m256i vanished = _mm256_and_si256(zero, _mm256_castps_si256(_mm256_cmp_ps(fields, _mm256_setzero_ps(), _CMP_NEQ_OQ)));
    if (_mm256_movemask_ps(_mm256_castsi256_ps(_mm256_or_si256(_mm256_or_si256(small, large), vanished))))
        decline(p, ANIM_PASS_VALUE);
    _mm256_storeu_ps((float *)(void *)record, scaled);
#else
    for (unsigned i = 0; i < 8; ++i) {
        float x = f32(record + 4 * i);
        float scaled = x * inverse;
        if (!acceptable(scaled) || (scaled == 0 && x != 0))
            decline(p, ANIM_PASS_VALUE);
        __builtin_memcpy(record + 4 * i, &scaled, 4);
    }
#endif
}

static void normalize_pose(Pass *p, uint64_t pose, unsigned count, PoseCoverage *coverage)
{
    uint32_t flags = read_u32(p, pose, 12);
    uint32_t previous = 0;
    float inverse = 0;
    /* Mode selection cleared bit 0. Every accumulator float is either
       from the clear or from an admitted additive contribution. */
    for (unsigned i = 0; i < count; ++i) {
        uint8_t *rec = p->pose_data + 80 * i;
        uint32_t bits = u32(rec + 68);
        if ((bits & UINT32_C(0x7fffffff)) < THRESHOLD_BITS)
            continue;
        if (!coverage->count)
            coverage->first = i;
        coverage->end = i + 1;
        ++coverage->count;
        coverage->bits[i / 64] |= UINT64_C(1) << (i % 64);
        /* The earlier clear already put this field in the store set. */
        if (bits == UINT32_C(0x3f800000))
            continue;
        float weight = f32(&bits);
        if (!skip_weight(weight - 1.0f)) {
            if (previous != bits) {
                inverse = 1.0f / weight;
                if (!acceptable(inverse) || inverse == 0)
                    decline(p, ANIM_PASS_VALUE);
                previous = bits;
            }
            rescale_pose_record(p, rec, inverse);
        }
        const float one = 1.0f;
        __builtin_memcpy(rec + 68, &one, 4);
    }
    store_word(p, pose, 12, (flags & ~UINT32_C(24)) | 8, 4);
}

static const uint8_t *clip_mapping(Pass *p, uint64_t clip, unsigned count)
{
    uint64_t at = read_u64(p, clip, 88);
    allocation(p, at, count * 4, CLIP_BINDINGS);
    return read_span(p, at, count * 4);
}

static const uint8_t *clip_result(Pass *p, uint64_t at, bool can_quat, uint8_t buffer[48],
                                  Page **hint)
{
    unsigned off = at & (PAGE_SIZE - 1);
    if (off <= PAGE_SIZE - 48) {
        const uint8_t *image = in_image(p->call, at, 48);
        if (image)
            return image;
        Page *v = near_page(p, hint, at);
        if (v && v->original) {
            const uint8_t *bytes = page_read(p, v, off, 48);
            if (bytes)
                return bytes;
        }
        return read_span(p, at, 48);
    }
    const uint8_t *source = read_span(p, at, 44);
    if (can_quat && (source[2] & 0x30))
        return read_span(p, at, 48);
    memcpy(buffer, source, 44);
    memset(buffer + 44, 0, 4);
    return buffer;
}

static unsigned binding_index(uint32_t binding)
{
    return (binding & UINT32_C(0x80000000)) ? 32767 : binding & 32767;
}

static bool identity_mapping(const uint8_t *mapping, unsigned count)
{
    unsigned i = 0;
#if defined(__AVX2__)
    const __m256i mask = _mm256_set1_epi32((int32_t)UINT32_C(0x80007fff));
    __m256i indices = _mm256_setr_epi32(0, 1, 2, 3, 4, 5, 6, 7);
    for (; i + 8 <= count; i += 8) {
        __m256i entries = _mm256_loadu_si256((const __m256i *)(const void *)(mapping + 4 * i));
        __m256i matches = _mm256_cmpeq_epi32(_mm256_and_si256(entries, mask), indices);
        if (_mm256_movemask_epi8(matches) != -1)
            return false;
        indices = _mm256_add_epi32(indices, _mm256_set1_epi32(8));
    }
#endif
    for (; i < count; ++i)
        if (binding_index(u32(mapping + 4 * i)) != i)
            return false;
    return true;
}

typedef struct {
    const uint8_t *data;
    unsigned first, last;
    bool last_full;
} ClipResults;

static ClipResults open_results(Pass *p, uint64_t base, unsigned first, unsigned last)
{
    /* The scalar inputs cover 44 bytes per named result. A quaternion
       can require the last four bytes on an extra page. */
    uint64_t start = base + 48 * first;
    unsigned bytes = 48 * (last - first) + 44;
    bool last_full = ((start + bytes - 1) >> 12) == ((start + bytes + 3) >> 12);
    size_t saved = p->temporary;
    const uint8_t *data = resolve(p, start, bytes + (last_full ? 4 : 0));
    if (!data)
        p->temporary = saved;
    return (ClipResults){data, first, last, last_full};
}

static ClipResults view_results(Pass *p, uint64_t base, const uint8_t *mapping, unsigned count)
{
    unsigned first = 0;
    while (first < count && binding_index(u32(mapping + 4 * first)) == 32767)
        ++first;
    if (first == count)
        return (ClipResults){0};

    unsigned last = count - 1;
    while (last > first && binding_index(u32(mapping + 4 * last)) == 32767)
        --last;

    /* With two named ends this short, even a completely skipped
       interior is smaller than one untouched page. */
    if (last - first > PAGE_SIZE / 48) {
        unsigned previous = first;
        for (unsigned i = first + 1; i <= last; ++i) {
            if (binding_index(u32(mapping + 4 * i)) == 32767)
                continue;
            if (i - previous > PAGE_SIZE / 48)
                return (ClipResults){0};
            previous = i;
        }
    }
    return open_results(p, base, first, last);
}

static inline const uint8_t *result_at(Pass *p, const ClipResults *view, uint64_t base,
                                       unsigned index, bool can_quat, uint8_t buffer[48],
                                       Page **hint)
{
    if (view->data) {
        const uint8_t *source = view->data + 48 * (index - view->first);
        if (view->last_full || index != view->last)
            return source;
        if (!can_quat || !(source[2] & 0x30)) {
            __builtin_memcpy(buffer, source, 44);
            memset(buffer + 44, 0, 4);
            return buffer;
        }
    }
    return clip_result(p, base + 48 * index, can_quat, buffer, hint);
}

static const uint8_t *sine_entries(Pass *p, uint64_t table, const uint8_t *result,
                                   uint8_t entries[ANIM_SINCOS_BYTES])
{
    const uint8_t *image = in_image(p->call, table, ANIM_SINCOS_BYTES);
    if (image)
        return image;
    for (unsigned i = 0; i < 3; ++i) {
        float t = f32(result + 32 + 4 * i) * 683565248.0f;
        if (magnitude(t) >= UINT32_C(0x5f000000))
            decline(p, ANIM_PASS_VALUE);
        unsigned index = ((uint64_t)(int64_t)t >> 24) & 255;
        memcpy(entries + 16 * index, read_span(p, address(p, table, 16 * index), 16), 16);
    }
    return entries;
}

typedef struct {
    const uint8_t *image;
    uint64_t at;
    bool loaded;
} BlendTable;

static __attribute__((noinline)) int blend_with_guest_table(Pass *p, uint64_t table,
                                                          const uint8_t *source, uint8_t *dest,
                                                          float weight)
{
    uint8_t entries[ANIM_SINCOS_BYTES];
    return anim_blend_euler(source, dest, sine_entries(p, table, source, entries), weight);
}

static int blend_angle_result(Pass *p, BlendTable *table,
                                                       const uint8_t *source, uint8_t *dest,
                                                       float weight)
{
    if (!table->loaded) {
        table->at = read_cell(p, p->call->library->sine_table_cell);
        table->image = in_image(p->call, table->at, ANIM_SINCOS_BYTES);
        if (!table->image)
            allocation(p, table->at, ANIM_SINCOS_BYTES, COEFFICIENTS);
        table->loaded = true;
    }
    if (table->image)
        return anim_blend_euler(source, dest, table->image, weight);
    return blend_with_guest_table(p, table->at, source, dest, weight);
}

#if defined(__AVX2__) && defined(__FMA__) && defined(__SSE4_1__)
static unsigned blend_quaternion_prefix(uint8_t *pose, unsigned pose_count,
                                       const uint8_t *mapping, const uint8_t *results,
                                       unsigned count, float weight)
{
    unsigned i = 0;
    for (; i + 1 < count; i += 2) {
        unsigned first = binding_index(u32(mapping + 4 * i));
        unsigned second = binding_index(u32(mapping + 4 * (i + 1)));
        if (first >= pose_count || second >= pose_count || first == second)
            break;
        const uint8_t *source = results + 48 * i;
        if (!(source[2] & 0x30) || !(source[50] & 0x30) ||
            !blend_quaternion_pair(source, pose + 80 * first, source + 48,
                                   pose + 80 * second, weight))
            break;
    }
    return i;
}
#endif

static void blend_results(Pass *p, unsigned pose_count, uint64_t clip, float weight, bool quaternion)
{
    unsigned count = read_u16(p, clip, 100);
    if (count > MAX_ITEMS)
        decline(p, ANIM_PASS_ROOM);
    if (!count)
        return;
    uint64_t results = read_u64(p, clip, 72);
    allocation(p, results, count * 48, CLIP_RESULTS);
    const uint8_t *mapping = clip_mapping(p, clip, count);
    ClipResults view = view_results(p, results, mapping, count);
    BlendTable table = {0};
    bool bounded_weight = magnitude(weight) <= UINT32_C(0x47800000);
    unsigned consumed = 0;
#if defined(__AVX2__) && defined(__FMA__) && defined(__SSE4_1__)
    if (quaternion && bounded_weight && view.data && view.first == 0 &&
        view.last + 1 == count && view.last_full)
        consumed = blend_quaternion_prefix(p->pose_data, pose_count, mapping, view.data,
                                            count, weight);
#endif
    Page *result_hint = NULL;
    size_t saved = p->temporary;
    for (unsigned i = consumed; i < count; ++i) {
        unsigned index = binding_index(u32(mapping + 4 * i));
        if (index == 32767)
            continue;
        if (index >= pose_count)
            decline(p, ANIM_PASS_ALIAS);
        uint8_t *dest = p->pose_data + 80 * index;
        uint8_t source_buffer[48];
        const uint8_t *source = result_at(p, &view, results, i, quaternion, source_buffer, &result_hint);
        bool quat_form = quaternion && (source[2] & 0x30);

#if defined(__AVX2__) && defined(__FMA__) && defined(__SSE4_1__)
        if (bounded_weight && quat_form && i + 1 < count) {
            unsigned second = binding_index(u32(mapping + 4 * (i + 1)));
            if (second < pose_count && second != index) {
                uint8_t second_buffer[48];
                const uint8_t *source2 = result_at(p, &view, results, i + 1, true,
                                                  second_buffer, &result_hint);
                if ((source2[2] & 0x30) &&
                    blend_quaternion_pair(source, dest, source2, p->pose_data + 80 * second, weight)) {
                    p->temporary = saved;
                    ++i;
                    continue;
                }
            }
        }
#endif
        int ok;
        if (quat_form)
            ok = (bounded_weight && blend_quaternion(source, dest, weight)) ||
                 anim_blend_quat(source, dest, NULL, weight);
        else
            ok = blend_angle_result(p, &table, source, dest, weight);
        if (!ok)
            decline(p, ANIM_PASS_VALUE);
        p->temporary = saved;
    }
}

static void add_weighted(Pass *p, uint64_t pose, uint64_t layer, unsigned count)
{
    const AnimPassLibrary *lib = p->call->library;
    float weight = read_f32(p, layer, 16);
    if (nan_value(weight))
        decline(p, ANIM_PASS_VALUE);
    if (skip_weight(weight))
        return;
    uint32_t flags = read_u32(p, pose, 12);
    store_word(p, pose, 12, flags & ~UINT32_C(8), 4);
    uint64_t clip = layer + 24;
    uint64_t methods = read_u64(p, clip, 0);
    if (read_method(p, methods, 24) != lib->sample_if_changed)
        decline(p, ANIM_PASS_CALLBACK);
    sample_clip(p, clip);

    unsigned selector = (read_u32(p, clip, 124) >> 2) & 3;
    unsigned offset = (read_u64(p, pose, 24) ? 96 : 0) +
                      48 * ((read_u32(p, pose, 12) >> 2) & 1) + 16 * selector;
    uint64_t method = table_entry(p, lib->blend_table_cell, offset);
    if (method != lib->blend_angles && method != lib->blend_quaternions)
        decline(p, ANIM_PASS_CALLBACK);
    blend_results(p, count, clip, weight, method == lib->blend_quaternions);
}

#if defined(__AVX2__) && defined(__FMA__) && defined(__SSE4_1__)
static inline void scatter_pair_rows(__m256 q, uint8_t *first, uint8_t *second)
{
    __m256 xyz = _mm256_permute_ps(q, _MM_SHUFFLE(0, 2, 1, 0));
    __m256 w = _mm256_permute_ps(q, _MM_SHUFFLE(3, 3, 3, 3));
    __m256 a = _mm256_mul_ps(_mm256_permute_ps(xyz, _MM_SHUFFLE(3, 0, 2, 1)), xyz);
    __m256 b = _mm256_mul_ps(xyz, xyz);
    __m256 weighted = _mm256_mul_ps(_mm256_permute_ps(xyz, _MM_SHUFFLE(3, 1, 0, 2)), w);
    a = _mm256_add_ps(a, a);
    b = _mm256_add_ps(b, b);
    weighted = _mm256_add_ps(weighted, weighted);
    __m256 sum = _mm256_add_ps(_mm256_permute_ps(b, _MM_SHUFFLE(1, 1, 2, 2)),
                               _mm256_permute_ps(b, _MM_SHUFFLE(0, 0, 0, 1)));
    __m256 diag = _mm256_sub_ps(_mm256_set1_ps(1.0f), sum);
    __m256 plus = _mm256_add_ps(a, weighted);
    __m256 minus = _mm256_sub_ps(a, weighted);
    __m256 left_plus = _mm256_permute_ps(plus, _MM_SHUFFLE(3, 1, 0, 2));
    __m256 xyz_lanes = _mm256_castsi256_ps(_mm256_setr_epi32(-1, -1, -1, 0, -1, -1, -1, 0));
    __m256 rows[3] = {
        _mm256_blend_ps(_mm256_blend_ps(diag, left_plus, 0x22), minus, 0x44),
        _mm256_blend_ps(_mm256_blend_ps(diag, minus, 0x11), left_plus, 0x44),
        _mm256_blend_ps(_mm256_blend_ps(diag, left_plus, 0x11), minus, 0x22)
    };
    for (unsigned i = 0; i < 3; ++i) {
        __m256 row = _mm256_and_ps(rows[i], xyz_lanes);
        _mm_storeu_ps((float *)(void *)(first + 16 * i), _mm256_castps256_ps128(row));
        _mm_storeu_ps((float *)(void *)(second + 16 * i), _mm256_extractf128_ps(row, 1));
    }
}
#endif

static inline void scatter_identity_fields(const uint8_t *source, uint8_t *dest,
                                            const uint8_t *prior)
{
    const __m128 xyz = _mm_castsi128_ps(_mm_set_epi32(0, -1, -1, -1));
    uint32_t flags = (u32(prior) & ~TRANSFORM_FLAGS) | (u32(source) & TRANSFORM_FLAGS);
    __builtin_memcpy(dest, &flags, 4);
    _mm_storeu_ps((float *)(void *)(dest + 4), _mm_and_ps(lanes_at(source + 4), xyz));
    _mm_storeu_ps((float *)(void *)(dest + 68), _mm_and_ps(lanes_at(source + 16), xyz));
}

/* A dense identity mapping leaves the guest and private strides
   independent. A different result form resumes the general traversal. */
static unsigned scatter_identity_quats(const uint8_t *source, uint8_t *dest,
                                        const uint8_t *prior, unsigned prior_stride, unsigned count)
{
    unsigned i = 0;
#if defined(__AVX2__) && defined(__FMA__) && defined(__SSE4_1__)
    for (; i + 1 < count; i += 2, source += 96, dest += 2 * BONE_STORE_BYTES, prior += 2 * prior_stride) {
        if (!(source[2] & 0x30) || !(source[50] & 0x30))
            break;
        __m256 pair = _mm256_set_m128(lanes_at(source + 80), lanes_at(source + 32));
        if (_mm256_movemask_ps(_mm256_castsi256_ps(irregular_lanes(pair))))
            break;
        scatter_identity_fields(source, dest, prior);
        scatter_identity_fields(source + 48, dest + BONE_STORE_BYTES, prior + prior_stride);
        scatter_pair_rows(pair, dest + 20, dest + BONE_STORE_BYTES + 20);
    }
#endif
    for (; i < count; ++i, source += 48, dest += BONE_STORE_BYTES, prior += prior_stride) {
        if (!(source[2] & 0x30))
            break;
        __m128 q = lanes_at(source + 32);
        if (!usual_inputs(q))
            break;
        scatter_identity_fields(source, dest, prior);
        quaternion_matrix(NULL, q, dest + 20);
    }
    return i;
}

static void scatter(Pass *p, uint64_t clip, uint64_t output)
{
    const AnimPassLibrary *lib = p->call->library;
    unsigned selector = (read_u32(p, clip, 124) >> 2) & 3;
    if (selector == 3)
        decline(p, ANIM_PASS_MODE);
    uint64_t method = read_cell(p, lib->rotation_cells[selector]);
    unsigned count = read_u16(p, clip, 100);
    if (count > MAX_ITEMS)
        decline(p, ANIM_PASS_ROOM);
    if (!count)
        return;
    const uint8_t *mapping = clip_mapping(p, clip, count);
    uint64_t results = read_u64(p, clip, 72);
    allocation(p, results, count * 48, CLIP_RESULTS);

    unsigned mapped, nonidentity, extent, first, unique;
    uint64_t destinations[BONE_WORDS] = {0};
    if (identity_mapping(mapping, count)) {
        mapped = extent = unique = count;
        nonidentity = first = 0;
        for (unsigned i = 0; 64 * i < count; ++i) {
            unsigned left = count - 64 * i;
            destinations[i] = low_bits(left < 64 ? left : 64);
        }
    } else {
        mapped = nonidentity = 0;
        for (unsigned i = 0; i < count; ++i) {
            unsigned index = binding_index(u32(mapping + 4 * i));
            if (index == 32767)
                continue;
            if (index >= MAX_ITEMS)
                decline(p, ANIM_PASS_ROOM);
            ++mapped;
            nonidentity |= index ^ i;
            destinations[index / 64] |= UINT64_C(1) << (index % 64);
        }
        if (!mapped)
            return;
        extent = unique = 0;
        first = MAX_ITEMS;
        for (unsigned word = 0; word < BONE_WORDS; ++word) {
            uint64_t bits = destinations[word];
            if (!bits)
                continue;
            if (!unique)
                first = 64 * word + first_bit(bits);
            extent = 64 * (word + 1) - (unsigned)__builtin_clzll(bits);
            unique += (unsigned)__builtin_popcountll(bits);
        }
    }
    if (method != lib->rotation_rows && method != lib->rotation_angle_rows)
        decline(p, ANIM_PASS_CALLBACK);
    allocation(p, output, 96 * extent, OUTPUT);
    bool angle_only = method == lib->rotation_angle_rows;
    const uint8_t *sine = NULL, *cosine = NULL;
    Page *result_hint = NULL, *output_hint = NULL;
    unsigned previous_buffers = p->output_count;
    BoneBuffer *buffer = bone_buffer(p, output, extent);
    view_bones(p, buffer, first, extent, unique);
    const uint8_t *fresh_view = previous_buffers != p->output_count && unique == mapped
                               ? buffer->view : NULL;
    ClipResults view = mapped == count ? open_results(p, results, 0, count - 1)
                                       : view_results(p, results, mapping, count);
    unsigned consumed = 0;
    if (!angle_only && nonidentity == 0 && mapped == count && view.data && view.last_full) {
        if (fresh_view) {
            consumed = scatter_identity_quats(view.data, buffer->data, fresh_view, 96, count);
        } else {
            unsigned word = 0;
            while (word * 64 < count && (buffer->rows[word] & destinations[word]) == destinations[word])
                ++word;
            if (word * 64 >= count)
                consumed = scatter_identity_quats(view.data, buffer->data, buffer->data, BONE_STORE_BYTES, count);
        }
    }
    size_t saved = p->temporary;
    for (unsigned i = consumed; i < count; ++i) {
        unsigned index = binding_index(u32(mapping + 4 * i));
        if (index == 32767)
            continue;
        uint8_t source_buffer[48], angles[48];
        const uint8_t *source = result_at(p, &view, results, i, !angle_only, source_buffer, &result_hint);
        const uint8_t *row_input = source;
        if (angle_only && (source[2] & 0x30)) {
            memset(angles, 0, sizeof(angles));
            __builtin_memcpy(angles + 32, source + 32, 12);
            row_input = angles;
        }
        if (!(row_input[2] & 0x30) && !sine) {
            uint64_t sine_at = read_cell(p, lib->sine_polynomial_cell);
            uint64_t cosine_at = read_cell(p, lib->cosine_polynomial_cell);
            if (!in_image(p->call, sine_at, 20))
                allocation(p, sine_at, 20, COEFFICIENTS);
            if (!in_image(p->call, cosine_at, 20))
                allocation(p, cosine_at, 20, COEFFICIENTS);
            sine = read_span(p, sine_at, 20);
            cosine = read_span(p, cosine_at, 20);
            saved = p->temporary;
        }
        BoneWrite bone;
        if (fresh_view) {
            bone.transform = buffer->data + BONE_STORE_BYTES * index + 4;
            bone.flags = u32(fresh_view + 96 * (index - first));
        } else {
            start_bone(p, buffer, index, &output_hint, &bone);
        }
        uint8_t *transform = bone.transform;
        if (row_input[2] & 0x30) {
            __m128 q = lanes_at(row_input + 32);
            if (usual_inputs(q))
                quaternion_matrix(NULL, q, transform + 16);
            else if (!anim_rot_rows(row_input, transform + 16, NULL, NULL))
                decline(p, ANIM_PASS_VALUE);
        } else if (!anim_rot_rows(row_input, transform + 16, sine, cosine)) {
            decline(p, ANIM_PASS_VALUE);
        }
        const __m128 xyz = _mm_castsi128_ps(_mm_set_epi32(0, -1, -1, -1));
        __m128 scale = _mm_and_ps(lanes_at(source + 4), xyz);
        __m128 translation = _mm_and_ps(lanes_at(source + 16), xyz);
        _mm_storeu_ps((float *)(void *)transform, scale);
        _mm_storeu_ps((float *)(void *)(transform + 64), translation);
        uint32_t flags = u32(source);
        if (fresh_view) {
            flags = (bone.flags & ~TRANSFORM_FLAGS) | (flags & TRANSFORM_FLAGS);
            __builtin_memcpy(transform - 4, &flags, 4);
        } else {
            finish_bone(p, buffer, index, &bone, flags, true);
        }
        p->temporary = saved;
    }
    if (fresh_view) {
        __builtin_memcpy(buffer->touched, destinations, sizeof(destinations));
        __builtin_memcpy(buffer->rows, destinations, sizeof(destinations));
    }
}

static void observe(Pass *p, uint64_t state, unsigned slot)
{
    uint64_t observer = read_u64(p, state, 208);
    if (!observer)
        return;
    allocation(p, observer, 8, OBSERVER);
    uint64_t methods = read_u64(p, observer, 0);
    uint64_t asked = read_method(p, methods, slot * 8);
    if (asked != read_cell(p, p->call->library->pose_observer_cells[slot]))
        decline(p, ANIM_PASS_CALLBACK);
}

static unsigned bounded(unsigned index, unsigned count)
{
    return index < count ? index : 0;
}

typedef struct {
    uint64_t state, layers, descriptors;
    unsigned layer_count, descriptor_count;
    bool has_layers, has_descriptors;
} LayerSelection;

static uint64_t layer_address(Pass *p, LayerSelection *selection, unsigned index)
{
    if (!selection->has_layers) {
        uint64_t state = selection->state;
        selection->layer_count = read_u32(p, state, 56);
        selection->layers = read_u64(p, state, 64);
        unsigned count = selection->layer_count ? selection->layer_count : 1;
        allocation(p, selection->layers, LAYER_BYTES * (uint64_t)count, LAYERS);
        p->layer_base = selection->layers;
        p->layer_bytes = LAYER_BYTES * (uint64_t)selection->layer_count;
        selection->has_layers = true;
    }
    return selection->layers + LAYER_BYTES * (uint64_t)bounded(index, selection->layer_count);
}

/* The typed state allocation protects the array bounds and pointers
   from earlier staged stores. Reuse them for the rest of this group. */
static int update_eligibility(Pass *p, LayerSelection *selection, uint64_t layer)
{
    unsigned flags = read_u16(p, layer, LAYER_FLAGS_OFFSET) & ~0x7c0u;
    store_word(p, layer, LAYER_FLAGS_OFFSET, flags, 2);
    if ((flags & 2) || (((flags >> 2) ^ (flags >> 5)) & 1))
        decline(p, ANIM_PASS_BINDING);
    uint64_t binding = read_u64(p, layer, 8);
    if (binding) {
        allocation(p, address(p, binding, 24), 4, REVISION);
        if (read_u32(p, binding, 24) != read_u32(p, layer, 168))
            decline(p, ANIM_PASS_BINDING);
    }

    unsigned count = selection->descriptor_count;
    if (!selection->has_descriptors) {
        selection->descriptors = read_u64(p, selection->state, 152);
        allocation(p, selection->descriptors, 40 * (uint64_t)count, DESCRIPTORS);
        selection->has_descriptors = true;
    }
    unsigned index = bounded((unsigned)(int32_t)read_i16(p, layer, 2), count);
    return (read_u8(p, selection->descriptors, 40 * (uint64_t)index + 32) & 4) ? (int)flags : -1;
}

static void select_mode(Pass *p, uint64_t state, uint64_t pose)
{
    uint32_t flags = read_u32(p, pose, 12);
    unsigned mode = (flags >> 1) & 3;
    unsigned desired = (flags & 6) == 4 ? 2 : 2 * (read_u8(p, state, 254) & 1);
    if (mode != desired) {
        const AnimPassLibrary *lib = p->call->library;
        uint64_t method = table_entry(p, lib->conversion_table_cell, 16 * (mode >> 1));
        if (method != lib->convert_rows && method != lib->convert_quaternions)
            decline(p, ANIM_PASS_CALLBACK);

        uint64_t records = read_u64(p, pose, 0);
        unsigned count = read_u16(p, pose, 10);
        for (unsigned i = 0; i < count; ++i) {
            if (!skip_weight(read_f32(p, records + 80 * i, 68)))
                decline(p, ANIM_PASS_CALLBACK);
        }
    }
    store_word(p, pose, 12, 16 + 2 * desired, 4);
}

static void several_layers(Pass *p, LayerSelection *selection, uint64_t group,
                           uint64_t skeleton, unsigned active)
{
    uint64_t state = selection->state;
    uint64_t pose = state + 24;
    unsigned count = read_u16(p, skeleton, 72);
    if (count > MAX_ITEMS)
        decline(p, ANIM_PASS_ROOM);
    store_word(p, pose, 10, count, 2);
    store_word(p, pose, 12, read_u32(p, pose, 12) | 8, 4);
    uint64_t records = read_u64(p, pose, 0);
    clear_pose_records(p, records, count);

    unsigned index_count = read_u32(p, group, 0);
    unsigned visit = index_count < active ? index_count : active;
    if (visit > MAX_ITEMS)
        decline(p, ANIM_PASS_ROOM);
    uint16_t ordinary[MAX_ITEMS], direct[MAX_ITEMS];
    unsigned ordinary_count = 0, direct_count = 0;
    if (visit) {
        uint64_t ids = read_u64(p, group, 8);
        allocation(p, ids, 2 * visit, GROUP_IDS);
        const uint8_t *indices = read_span(p, ids, 2 * visit);
        for (unsigned pos = 0; pos < visit; ++pos) {
            unsigned id = u16(indices + 2 * pos);
            if (id >= MAX_ITEMS)
                decline(p, ANIM_PASS_ROOM);
            store_word(p, state, 252, id, 2);
            uint64_t layer = layer_address(p, selection, id);
            int flags = update_eligibility(p, selection, layer);
            if (flags < 0)
                continue;
            if (flags & 8)
                decline(p, ANIM_PASS_MODE);
            ordinary[ordinary_count++] = id;
            if (flags & 1)
                direct[direct_count++] = pos;
        }
    }

    PoseCoverage coverage = {0};
    if (ordinary_count) {
        select_mode(p, state, pose);
        for (unsigned i = 0; i < ordinary_count; ++i) {
            unsigned id = ordinary[i];
            store_word(p, state, 252, id, 2);
            add_weighted(p, pose, layer_address(p, selection, id), count);
        }
        normalize_pose(p, pose, count, &coverage);
    }
    observe(p, state, 1);
    uint64_t output = read_u64(p, skeleton, 24);
    build_matrices(p, pose, output, count, &coverage);

    for (unsigned i = 0; i < direct_count; ++i) {
        uint64_t clip = layer_address(p, selection, direct[i]) + 24;
        sample_clip(p, clip);
        scatter(p, clip, output);
    }
}

static void one_layer(Pass *p, LayerSelection *selection, uint64_t group, uint64_t skeleton)
{
    uint64_t ids = read_u64(p, group, 8);
    allocation(p, ids, 2, GROUP_IDS);
    uint64_t layer = layer_address(p, selection, read_u16(p, ids, 0));
    if (update_eligibility(p, selection, layer) < 0)
        return;
    uint64_t clip = layer + 24;
    sample_clip(p, clip);
    observe(p, selection->state, 0);
    scatter(p, clip, read_u64(p, skeleton, 24));
}

static void require_ready(Pass *p)
{
    uint64_t at = read_cell(p, p->call->library->ready_cell);
    const uint8_t *ready = in_image(p->call, at, 1);
    if (!ready)
        decline(p, ANIM_PASS_RANGE);
    if (!(__atomic_load_n(ready, __ATOMIC_ACQUIRE) & 1))
        decline(p, ANIM_PASS_INITIALIZATION);
    ++p->acquire;
}

static void primary_groups(Pass *p, uint64_t state, unsigned descriptor_count)
{
    const AnimPassCall *call = p->call;
    const AnimPassLibrary *lib = call->library;
    unsigned count = read_u32(p, state, 8);
    if (count > MAX_ITEMS)
        decline(p, ANIM_PASS_ROOM);
    if (!count)
        return;
    p->single_group = count == 1;
    uint64_t groups = read_u64(p, state, 16);
    allocation(p, groups, 24 * count, GROUPS);

    for (unsigned g = 0; g < count; ++g) {
        size_t saved = p->temporary;
        uint64_t group = groups + g * 24;
        unsigned active = read_u16(p, group, 16);
        if (!active)
            continue;

        allocation(p, address(p, call->bindings, 40), 8, BINDING_TABLE);
        uint64_t cells = read_u64(p, call->bindings, 40);
        allocation(p, cells, count * 8, OBJECT_CELLS);
        uint64_t cell = read_u64(p, cells, g * 8);
        allocation(p, cell, 8, OBJECT_CELL);
        uint64_t object = read_u64(p, cell, 0);
        require_ready(p);
        if (!object)
            continue;

        address(p, object, 256);
        allocation(p, object, 8, OBJECT_METHOD);
        uint64_t methods = read_u64(p, object, 0);
        if (read_method(p, methods, 0) != read_cell(p, lib->primary_class_cell))
            decline(p, ANIM_PASS_CALLBACK);
        require_ready(p);
        allocation(p, object + 18, 2, OBJECT_STATUS);
        allocation(p, object + 248, 8, OBJECT_SKELETON);
        uint16_t status = read_u16(p, object, 18);
        uint64_t skeleton = read_u64(p, object, 248);
        allocation(p, skeleton, 74, SKELETON);
        store_word(p, object, 18, status | 0x100, 2);
        store_word(p, state, 232, object, 8);
        store_word(p, state, 244, g, 2);

        unsigned current_count = read_u32(p, state, 8);
        uint64_t current_groups = read_u64(p, state, 16);
        group = current_groups + 24 * bounded(g, current_count);
        active = read_u16(p, group, 16);
        LayerSelection selection = {.state = state, .descriptor_count = descriptor_count};
        if (active == 1)
            one_layer(p, &selection, group, skeleton);
        else
            several_layers(p, &selection, group, skeleton, active);
        p->temporary = saved;
    }
}

int anim_model_pass(const AnimPassCall *call, uint32_t *run_count, int *reason)
{
    *run_count = 0;
    *reason = ANIM_PASS_DONE;
    if (!(call->passes & 1))
        return 1;

    /* The caller's aligned scratch holds the large tables. Keep the
       small invocation frame independent of the traversal limits. */
    const size_t records_at = (ANIM_PASS_STORE_BYTES - sizeof(PassRecords)) & ~(size_t)511;
    PassRecords *records = (PassRecords *)(void *)(call->store + records_at);
    Pass p;
    p.call = call;
    p.reason = reason;
    p.pages = records->pages;
    p.alloc = records->alloc;
    p.outputs = records->outputs;
    p.page_count = 0;
    p.clock_page = p.scalar_page = NULL;
    p.dirty = 0;
    p.acquire = 0;
    p.single_group = p.shared_table = false;
    p.sample_runs = 0;
    p.output_low = UINT64_MAX;
    p.output_high = 0;
    p.pose_written = 0;
    p.pose_capacity = 0;
    p.output_count = 0;
    p.layer_base = p.layer_bytes = 0;
    p.layer_clocks = records->layer_clocks;
    p.layer_clock_count = 0;
    p.bottom = 0;
    p.temporary = records_at;
    p.alloc_count = 0;
    memset(p.recent, 0, sizeof(p.recent));
    memset(p.slots, 0, sizeof(p.slots));
    if (setjmp(p.abort))
        return 0;

    uint64_t model_end = address(&p, call->model, 72);
    if (call->model != call->bindings &&
        overlaps(call->model, model_end, call->bindings, address(&p, call->bindings, 80)))
        decline(&p, ANIM_PASS_ALIAS);
    allocation(&p, call->model + 64, 8, MODEL_STATE);
    uint64_t state = read_u64(&p, call->model, 64);
    if (!state)
        decline(&p, ANIM_PASS_RANGE);
    allocation(&p, state, 255, STATE);
    int descriptor_count = read_i32(&p, state, 144);
    if (descriptor_count > 0)
        primary_groups(&p, state, (unsigned)descriptor_count);
    check_layer_clocks(&p);
    *run_count = list_runs(&p);
    return 1;
}
