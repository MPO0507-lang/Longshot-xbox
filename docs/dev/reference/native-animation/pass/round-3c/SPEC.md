# The primary part of one model's animation pass

A model owns an animation state. The model itself or another binding source maps group numbers to live objects. The pass first lets the binding source's observer run, if present. The **primary part** then brings bound skeletons up to the current clip times when mask bit 0 is set. The secondary and material parts follow when their mask bits are set. The native unit is the primary part alone. The caller observes the resulting memory. There is no return value.

## Where the unit starts and ends

The unit starts after the binding-source observer has run (as the game's own code) and ends where the secondary part starts (which then runs as the game's own code, followed by the material part). So the unit never reads the observer field at binding source +72 and never looks at mask bits 1 and 2, the pending list, or the secondary and material records: none of them is its work. Everything the observer did is already in memory when the unit starts; everything the remainder does happens after the unit's writes are published. The runs hold exactly the primary part's stores, also where those bytes are also part of a secondary or material record or target; the unit neither computes nor lists any store of the remainder.

The game tests the state pointer (model +64) for null at its entry, before the observer: a null state leaves the whole pass there, so the unit never starts with a state the game found null. At the unit's start the tests come in this order:
1. mask bit 0: clear, the unit does nothing (an answer with no runs, and the remainder follows);
2. the state pointer, read again from model +64 (the observer may have changed it): null declines (the game's primary part would read through it);
3. the primary descriptor count (state +144, signed 32-bit): zero or negative, the unit does nothing more (an answer with no runs);
4. the group loop (below).

Below, "the pass" means this unit, the primary part, unless the text says otherwise.

## Decision and publication

Compute the decision from the memory as it is at the unit's start, read in bulk through the interface, and the unit's own private copy of what it has written so far. Later reads see earlier proposed writes: that is the kernel's own bookkeeping, since the interface's views never show the kernel's own writes. On any decline discard the entire proposal; the game's primary part then runs from the unit's start. Publish once, at the end. An accepted unit invokes no method of the game's. A pose observer whose asked entry is its default is answered without a call; any other observer method, a resource rebinder, a class initializer, a class query or an unknown method declines. An accepted unit consists entirely of computations with the meanings below. If the work would require any of the other operations described below, the translated primary part must run instead. This includes an unsupported call in the last bone of the last group.

All pointers, including pointer-table entries, are little-endian unsigned 64-bit guest byte addresses. Arrays here are contiguous, offsets and strides are in bytes, scalars can be unaligned. Verify spans and multiplication/addition of offsets before using host pointers. Explicitly manufactured pointers into a live guest stack, a write to the image, an unavailable span, insufficient private room or conflicting uses of an allocation may decline the whole unit. Keep old bytes for everything outside the described writes, including padding.

**The writes are exact to the byte.** The pass writes exactly the bytes its described stores cover, and no others. A described store writes its bytes even when the new value equals the old one; such a byte must be published like any other. Setting, clearing or replacing bits of a field stores the whole field at its stated width (a 16-bit flags field: both bytes; a 32-bit word: all four), even when no bit changes. Wherever this specification says a byte keeps, retains or preserves its value, or is never touched, the pass does not write it, and an answer must not publish it, not even with its old value: on the game's worker threads a same-value write can undo another thread's change. An answer lists the bytes it writes as runs that the caller publishes (INTERFACE.md), so the runs cover the written bytes only, in as many pieces as the writes take.

**Reads stay on the pass's pages.** On an answered call, every guest byte read lies on a 4 KiB page the primary part reads or writes on that same call as described here (model +64 included), or in the game image. (The routine's earlier reads, the observer's among them, widen what the caller tolerates; a kernel cannot know them and does not rely on them.) A read may take in bytes the pass skips, as long as every page it touches is one the pass reads or writes. Scalars named signed below are sign-extended at their field width. A bounded index selects element zero when its unsigned comparison with the count fails, including a negative signed index.

## Objects and masks

| Object | Fields used |
|---|---|
| Model | +64 pointer to animation state, read again at the unit's start (above). This is the only direct model field used in the primary part. |
| Binding source | +40 pointer to an array of 8-byte pointers to object cells. Entry g serves group g with no bound test, and each cell holds an object pointer. +72 optional observer, read before the cut only. |
| Animation state | +8 group count, +16 pointer to the group records, +24 embedded pose header, +56 layer count, +64 pointer to the layer records. +144 primary descriptor count, +152 pointer to the primary descriptors. +208 optional pose observer. (The secondary, material and pending fields belong to the remainder.) |
| Selection fields in state | +232 selected object (pointer), +244 selected group (unsigned halfword), +252 selected layer (unsigned halfword), +254 mode byte. |
| Pose observer | +0 method table. The method table's entry 0 (+0) and entry 1 (+8) are the two methods the primary part may call. |
| Group, 24 bytes | +0 number of indices (32 bits), +8 pointer to the unsigned 16-bit layer IDs, +16 active count (16 bits). |
| Layer, 176 bytes | +2 signed 16-bit descriptor index, +8 optional resource binding, +16 float weight, +24 embedded clip, +168 saved 32-bit revision, +172 16-bit flags, +174 16-bit linked layer ID. |
| Primary descriptor, 40 bytes | +32 flags byte. (+8, a binding mode, and +24, a binding resource, are read only on the rebinding path, which declines.) |
| Resolved object and skeleton | Object +0 method table, +18 16-bit status, +248 skeleton pointer. Skeleton +24 pointer to the output records, +72 unsigned 16-bit bone count. |
| Pose, embedded at state +24 | +0 record pointer, +10 unsigned 16-bit count, +12 32-bit flags, +24 optional auxiliary pointer. An accumulator record occupies 80 bytes and an output bone occupies 96. |
| Clip | +0 method table pointer, +8 pointer to the current float clock, +48 pointer to the cache records (32 bytes each), +56 signed 32-bit capacity, +60 signed 32-bit used count, +64 last sampled float clock. +72 pointer to the results (48 bytes each), +88 pointer to the binding words (32 bits each), +100 unsigned 16-bit result count, +112 pointer to the per-bone headers (56 bytes each), +124 32-bit selectors. |

Unless otherwise specified counts in the state and descriptors are 32-bit. The group count (state +8) bounds the group loop as an unsigned 32-bit number: a kernel may decline (`ANIM_PASS_ROOM`) a count above its limit (INTERFACE.md), and a negative signed count is such a count. The index count (group +0, 32-bit) and the active count (group +16, 16-bit) are unsigned. The primary descriptor count (+144) is signed: zero or negative disables the part. Only mask bit zero is read; ignore all other bits.

### When the model supplies its own bindings

Equal model and binding-source addresses are a required answer on every otherwise supported path, including multiple groups, either sampler, and direct and blended output. The two roles read distinct fields of the same object. They make no direct store through either argument. The whole pass checks model +64 first, then reads binding source +72 and calls its observer if present. The primary part, if enabled, captures model +64 after the observer and holds that state pointer throughout the primary traversal. For each active group it reads binding source +40, the group's table entry, and the object pointer in that entry's cell, in that order. The remainder independently rereads model +64 when it starts the enabled secondary part and again when it starts the enabled material part. When those parts resolve an object through the binding source, they load +40 at that lookup. They never ask the binding-source observer again.

Equality alone causes no write to either header field. A store through a resolved object can reach the shared header if the object itself overlaps it. In particular, support a resolved object's two-byte status field starting at shared +40 or +64, when its other fields can be resolved and the rest of the graph is supported. The status store at +40 can change the binding table for the very next active group. Reload +40 and follow the table entry and cell through the private current state at each lookup. A cached address or value is valid only while no earlier store can affect it. At +64 the store changes what the remainder sees, while the primary traversal continues with the state pointer it took at the start. Publish the status bytes like any other primary write. The observer field at +72 is used only before the cut. The kernel has no reason to fetch that field.

### The pose observer

The state's optional pose observer (+208) is asked at one point of each group's work: on the single-layer path between sampling and output, on the several-layer path between normalizing and building the bone matrices (both below). Read the observer pointer there, with the unit's current state. A null observer: nothing happens. Otherwise read its method table pointer (observer +0) and the one entry the path asks for: **entry 0** on the single-layer path, **entry 1** on the several-layer path. When that entry equals the default identity for that entry (the 64-bit value held in the library's pose-observer cell of the same number), the default method does nothing and the work goes on: there is no write. Any other value is a method of the game's to call: decline. The other entry is not read, and the observer is not read at all on a path that does not reach that point (a single active layer whose descriptor is disabled). On the single-layer path the observer is asked also when the clocks are equal and nothing is sampled. An observer or method table that cannot be viewed declines (`ANIM_PASS_RANGE`).

## Primary skeleton groups (mask bit zero)

Only a strictly positive signed primary descriptor count enables this part. Take the group count and, when it is nonzero, the group array pointer as the bounds for the primary traversal. Visit those group records in array order. A group whose active count (+16, unsigned 16-bit) is zero is **inactive**. Skip it before reading the binding source. For each active group, load binding source +40, entry g of that array, and the object pointer in the cell it points to. Then read the ready byte (the byte addressed by the pointer in the ready cell) with acquire ordering. A clear low bit requires synchronized initialization of class metadata, even for a null object. Decline. Once ready, skip a null object. For a nonnull object, compare its first method (the first pointer in its method table) to the value in the primary-class method cell. An unequal value requires a class-query callback which can substitute a different object or return null. Decline. The recognized method yields the original object. Read the ready byte again with acquire ordering before reading the object's status or skeleton. A clear low bit at that point also requires initialization.

For an accepted object, read its 16-bit status and skeleton pointer, then set status bit 8, store its pointer in the selected-object field, and store its group ordinal (16 bits) in the selected-group field. Reread the group count and group array pointer from the captured animation state to select the bounded record for this group's work. Writes reaching those fields may decline (`ANIM_PASS_ALIAS`). Reread that record's active count to select the single-layer path when it equals 1 and the several-layer path otherwise.

### Eligibility shared by both cases

To select a layer (the procedure the two cases below call "update eligibility"), use its ID as a bounded index into the layer array (the layer count, +56, unsigned). Clear bits 6 through 10 of its flags. Rebinding is needed if bit 1 is set, bits 2 and 5 differ, or the nonnull resource binding's 32-bit revision at +24 differs from the layer's saved 32-bit revision.

Rebinding attaches the clip to the resolved object's skeleton resource, using the bounded descriptor's optional resource and the requested layer mode. Attachment rebuilds the clip's binding map and dispatches through the attach-method table using the resulting clip selector, even for an empty clip. The pass sets bit 5 to the requested bit 2 and clears the dirty bit 1 when the descriptor's binding mode is 1. A nonnull binding can also dispatch through a resource method to adjust the mapping, after which the pass rereads and stores the resource revision. With no resource binding it resets the mapping's activity and saves revision zero. Only then does it reselect the layer and test eligibility.

This interface supplies neither the attach and resource methods nor a way to execute their effects inside a private proposal. Rebinding is a required whole-unit decline before publication, even with a disabled descriptor or after earlier layers staged writes.

A layer is eligible if bit 2 of its bounded primary descriptor's flag byte is set. Eligibility and all following tests use the private current state. A repeated layer ID is visited for each occurrence.

### Exactly one active layer

Use the first ID in the group's index list, including when the separate index count is zero. Update eligibility. On an eligible layer sample its clip if changed, ask the pose observer (entry 0, above) and scatter its rows into the selected skeleton. A disabled descriptor omits sampling, the observer and output. This path does not update the selected-layer field.

### Several active layers

Copy the skeleton's bone count into the pose's count, set bit 3 of the pose flags and clear the accumulators to zero: the pose count (just stored) records of 80 bytes at the pose's record pointer, all 80 bytes of each (+72 to +79 included). Use the first min(index count, active count) IDs in group order. For each, record the **unbounded original ID** in the selected-layer field and update the corresponding bounded layer's eligibility. An eligible layer with flag bit 3 set requires a separate specification for linked-layer selection, pose-mode changes and ordered two-clip blending and normalization, so it declines. For each other eligible occurrence retain the original layer ID for ordinary blending. Also retain its **position in the group's index list** for later direct output if layer flag bit 0 is set.

With at least one ordinary layer, the desired rotation mode is 2 when (pose flags AND 6) equals 4, otherwise it is twice bit 0 of the state's mode byte. Compare it with the two-bit value at pose flag bits 1 and 2 (the current mode). A change converts the accumulated pose: the conversion method is found in the pose-conversion table (whose address is in the library's conversion-table cell) at byte offset 16 times pose flag bit 2 (the high bit of the current mode), 8 bytes. Only the two supplied conversion identities are accepted (either one at either offset); any other declines. Both supplied conversions read the pose header's record pointer and count, visit every record of the pose count, and skip a record whose weight (+68) has magnitude below the threshold (a NaN weight is not skipped). The records were cleared just above, so the conversion is answered as a no-op, reading each record's weight and **storing no byte**, but only when, in the private current state, every weight it reads has magnitude below the threshold (a pass write that reached a record since the clear can break this): otherwise decline (`ANIM_PASS_CALLBACK`). Then, changed or not, replace the full pose flags word by 16 plus twice the desired mode. Process the retained ordinary IDs in order. Set the selected-layer field to each ID and add that layer's clip using its float weight. Normalize the pose after all retained layers. With no retained layers omit mode selection and normalization.

Then ask the pose observer (entry 1, above), whether or not any layer was retained. Build the local bone matrices using the pose and the skeleton output pointer, as specified in Appendix C. Then, for each retained direct-output **position** in order, use the position itself as a bounded layer index. Sample that clip if changed and scatter its rows, regardless of which ID originally occurred in that position. These writes may replace a just-built bone. Do not deduplicate repeated destinations.

## Sampling a clip

Three paths sample a clip: the single active layer, each retained direct-output position, and adding a weighted clip. The first two sample the clip directly; only adding a weighted clip finds its sampler through the clip's method table (that section's identity test applies to it alone). On every path the sampling table's identity below is tested.

Layer +40 is clip +16, which backs the current clock in the Market layout. In that layout the primary part reads those four bytes only through the clock pointer and never writes them. The observed clock was in the first layer of both 12-layer and 64-layer arrays. Each sampling path follows the pointer, which can address another offset in the same clip or a different layer's record. Several clips can share a clock.

**A clip clock wholly inside the layer array is a required answer on an otherwise supported call whose primary writes cannot reach any of its four bytes, including when the model is its own binding source.** If a primary write can reach any of those bytes, the kernel may decline with `ANIM_PASS_ALIAS`. An answer must use the staged bytes at each point described below, including any earlier writes, and preserve the sampling order. The clock pointer itself is read from the staged clip at each read of the clock.

Compare the value at the current clock pointer with the last sampled clock using binary32 ordered equality. Equal signed zeros are equal. Equal clocks leave the entire clip and its caches alone. For an unordered pair decline, including a signalling NaN. Under flush-to-zero a nonzero subnormal clock operand may decline.

On change, the low two clip selector bits index the sampling table, whose address is in the sample-table cell. Entries are 16 bytes, with the callable identity in the first eight. Only the cached-sampling identity is supported. The sampler reads the clock again at entry, before any curve stores, and captures this **frame** for every bone's curve evaluation on both cache paths. It reads the clip's count of bone results. One binding word, one 56-byte header and one 48-byte result correspond to each bone. Binding bit 30 inhibits sampling for that bone independently of the output-suppression bit 31.

Used (+60) and capacity (+56) are signed 32-bit and compared signed: when used is at least 1 and at most capacity the cached sampler runs, else the uncached one (a negative capacity always selects it). For the cached sampler, the cache address for bone number k is the cache base plus 32 times the sum of the unsigned bytes at header +46 of **all preceding bones**, whatever their bits 30 and 31 (no test of the cache offsets against the capacity). For each bone without bit 30 evaluate the per-bone curves at the frame, in order, with the supplied curve operation (Appendix A). A zero curve count contributes no changes. For each curve, first apply the cache fields listed in Appendix A, section 5.5, even if the plan reports no value change. Then store its four output bytes at the indicated offset of this bone's result. Later bones and layers see the changes. Output offsets above 44 and unsupported aliasing are whole-unit declines. When used is outside that closed interval, the **uncached sampler** runs instead: no cache record is read or written, and the header +46 sums are not formed. For each bone without bit 30, in order, evaluate its curves (Appendix A) at the frame, each curve from its own fresh record that is never current: the search always runs (Appendix A, section 4, step 5 and on, with `valid` zero), and the record it fills is the curve's own, never a guest byte. Only the four value bytes of each curve are written, at the indicated offset of this bone's result, in curve order (a later curve at the same offset overwrites an earlier one). Everything else is as for the cached sampler: the same curve forms, declines and acceptance rules (the cached segment's currency test is not made: it is never current), output offsets above 44 decline. A kernel that uses the supplied curve operation hands it private records whose `f1` is the most negative finite float and whose `valid` is zero (never current for any acceptable frame, and acceptable to its checks), at an address of no guest memory that its resolver answers from those private bytes (never through a view): the address plus 32 times the curve count must not wrap, and the range must be disjoint from every guest range the call reads or writes. It stores none of the plan's records. After either sampler returns, reread the clock pointer and the four bytes it addresses, then store those bytes as the clip's last sampled time (clip +64). A zero bone count still takes this step.

## Direct output

Use bits 2 and 3 of the clip selector as an unsigned selector from zero through three. Three is unsupported and requests an error path. Selectors zero through two obtain an identity from the corresponding rotation cell. Two identities are accepted: the supplied row operation (Appendix B, section 4: the quaternion rows or the angle rows by the result's form bits) and the angle-only row method (Appendix B, section 4.4: the angle rows whatever the form bits); any other declines as below. For each result in order, skip it if bit 31 of its binding word is set or the low 15 bits equal 32767. Otherwise those low bits give the destination output bone index. There is no bound test against the skeleton's bone count: an index at or past it writes past the array (a kernel may decline it). The selector and its identity are read once per scatter of a clip, before its results: selector three declines even when no result is scattered; an identity other than the two accepted ones declines only when at least one result is scattered. A scattered destination (the 96 bytes at its index, inside or past the bone count) that overlaps the clip's 128 bytes, its result array or its binding array, or any other range the pass reads after it, declines (`ANIM_PASS_ALIAS`).

Replace bits 23 through 27 of the destination's first word with the same bits of the result's first word. Copy 12 scale bytes from result +4 to bone +16 and 12 translation bytes from result +16 to bone +80. Set bone +28 and bone +92 (the word after each triple) to all zero bits. Put the three rotation rows computed from that same result at bone +32, using Appendix B (section 4 for the row operation, section 4.4 for the angle-only method). The angle case uses five coefficients apiece from the sine- and cosine-polynomial pointers. The quaternion case reads neither array. Unmentioned bytes retain their previous bits and are not written: each scattered bone gets its whole first word and bytes +16 through +95, never +4 through +15, and output bones no result names are not written.

## Adding a weighted clip

The threshold is the nearest binary32 value to one hundred-thousandth. An unordered weight can decline. A weight with magnitude strictly below the threshold contributes nothing and does not sample. Otherwise clear pose flag bit 3. The clip's method at table byte offset 24 must equal the supplied sample-if-changed identity. Apply its sampling semantics above. A different method can alter the graph and requires a decline.

The blend table base comes from its cell. The byte offset is 96 if the pose's auxiliary pointer is nonnull, else zero, **plus** 48 times pose flag bit 2 **plus** 16 times the clip's two-bit rotation selector. The clip's rotation selector here is bits 2 and 3 of its selectors (+124), zero through three; three is allowed (it reads the table at its offset like the others). Read the function identity at that address. Use only the supplied additive angle and additive quaternion identities, whatever the offset they were found at (the auxiliary pointer included); decline any other. (Pose flag bit 0 is always clear here: the flags word was just replaced.) Walk the results in increasing bone order. Skip the same bindings as in direct output. Each remaining low-15-bit index selects an 80-byte pose record; the game makes no test of it against the pose count, and an index at or past the count declines (`ANIM_PASS_ALIAS`). Add the result into that record, with the layer weight, using Appendix B's operation selected by identity. The angle calculation takes the table referenced by the sine-table cell (4096 bytes); a quaternion-form result needs no table. The quaternion blend with angle-form input does use the table. This is a sum of successively rounded contributions in visitation order. Reassociation across layers or repeated bindings changes the result.

### Normalizing the pose

For every accumulator, weight is the float at +68. Skip when its magnitude is strictly below the threshold. For other records, if pose flag bit 0 is clear and the magnitude of the separately rounded difference (weight minus 1) is at least the threshold, compute the separately rounded binary32 reciprocal 1 / weight. Multiply the first eight floats at +0 through +28 **independently by that rounded reciprocal**, rounding once per product. Then store float 1 in the weight field for every non-skipped record, whether or not it needed rescaling. The other bytes are not written: a skipped record gets no write, and a record that needs no rescaling gets only its weight field. On completion clear pose flag bits 3 and 4 and set bit 3. Build the bone records from these exact intermediate bytes, including the skipped (zero-weight) records of Appendix C.

## After the primary part

The unit ends here, where the secondary part begins. Its writes are published, and the game's code continues with the secondary records, the pending list and the material records (mask bits one and two), reading what the unit wrote. The unit computes none of their stores: not the pending count byte, not a record's flags, not a target's (a byte both parts store is in the runs for the primary part's own store).

## Floating-point boundaries and status

All arithmetic in the outer pass uses binary32, round-to-nearest with ties to even. The appendices specify operation and operand order for the supplied leaf functions. Counts, pointer and bit-field operations are integral. Copying a float field copies all its bits. An untouched value, even a signalling NaN, never needs to be canonicalized. Under flush-to-zero an arithmetic subnormal operand becomes a signed zero. The Arm chooses the sign of a flushed result from the exact value before rounding.

Let N be the smallest positive normal binary32. If an exact nonzero result under flush-to-zero has magnitude in [N minus half a subnormal unit, N), decline the entire unit, even if a subsequent operation hides that intermediate difference. The translated result rounds to a signed N while the Arm supplies signed zero. A product, quotient or fused operation in sampling, rotation, blending, normalization or building a bone may require this test. For the curve and rotation operations the acceptable-value and zero-result tests in Appendices A and B reject that entire interval; delegating requires honoring every negative answer. Appendix C gives its own mandatory boundary and unreachable cases. For normalization a kernel may decline any record whose weight is not a signed zero or finite with magnitude at least twice N, skipped or not (no such weight changes a stored bit, so answering it is exact too); for a rescaled record it must decline unless the reciprocal, the eight multiplicands and their products are all signed zero or finite with magnitude at least twice N. A product of nonzero inputs rounded to zero also declines. Comparisons, absolute value and copies do not create rounded arithmetic results. Sums or differences of two binary32 values are multiples of the subnormal unit; no such multiple lies in the interval. A reciprocal of a binary32 value could reach the interval only for a divisor strictly above 2^126 but no greater than 2^126 / (1 minus 2^-24); no binary32 value lies there. The fourth lanes of both accumulated rotation rows start at zero and only receive weighted zeros, so they cannot create a hidden boundary product in the two-row matrix calculation. There is no binary64 guest arithmetic or floating-point narrowing on an answered path. Exact wider host intermediates used by a leaf to classify a result do not change these rules.

A signalling NaN consumed in arithmetic or in an ordered comparison can raise invalid. An invalid arithmetic form without a NaN operand gives the default quiet NaN. The first signalling NaN in operand order takes priority, quieted, followed by the first quiet NaN. The matrix appendix specifies the sign and operand order of fused subtractions. The native outer pass declines unordered clocks and weights as indicated above. Overflow, underflow and inexact are possible in the nested arithmetic; flushing an input can set input-denormal. Zero or very small blend weights bypass division. The supplied operations' flag-sensitive declines still apply when called from this unit. Main's translation accumulates none of these arithmetic exception bits. Treat them as already set for admission and report none. No accepted computation saturates an integer result; the incoming saturation bit is preserved. The host's private float status must not leak into the guest.

The three appendices specify the supplied library operations by meaning. Section numbers within an appendix are local to that appendix. A decline anywhere returns control to the translated primary part at the unit's start.

# Appendix A. Per-bone curve evaluation

## 1. The arithmetic and the acceptance rule

### 1.1 Operations

Every float operation is binary32, rounded to nearest, ties to even: `a + b`, `a - b`, `a * b`, `a / b` each rounded
once; `fused(a * b + c)` is the exact `a * b + c` rounded ONCE. Converting an integer to float rounds to nearest even;
converting a float to an integer is said each time (truncation toward zero, or the floor). Compares of floats are
ordinary IEEE compares (no NaN reaches one: a NaN operand is declined first). Signed zeros follow IEEE
(`+0 + -0 = +0`, `-0 + +0 = +0`, `-0 + -0 = -0`); the additions of `acc` below (section 5.4) are real additions.

The kernel runs on the host in its default float mode (round to nearest, no flush to zero, no denormals-are-zero). The
game runs with flush to zero on or off; the rule below makes both give the same bits.

### 1.2 The acceptance rule

A value is ACCEPTABLE when it is a zero of either sign, or finite with a magnitude of at least 2^-125 (biased exponent
2 or more): no NaN, no infinity, no subnormal, nothing in [2^-126, 2^-125).

Throughout sections 3 to 6, "CHECK x" means: if `x` is not acceptable, the call is declined. In addition:
- a product `a * b` that is CHECKED and is zero while both `a` and `b` are nonzero declines (it underflowed);
- a quotient `a / b`: a zero divisor declines; a quotient that is CHECKED and is zero while `a` is nonzero declines;
- a fused result that is CHECKED and is zero declines unless the exact `a * b + c` is zero (compute it in binary64: the
  product of two floats is exact there).

Every operation result in the formulas below is CHECKED (sums, differences, products, quotients, fused results), and so
is every float the text says is CHECKED when it is read. A float that is only copied (moved into a record or out as a
value without an operation) is not checked unless the text says so. Integers converted from small integers (frame
numbers, key codes) need no check: they are exact.

A declined call: the kernel returns 0; the plan's contents do not matter. The checks of one call are all or nothing.
(Why: under this rule the game raises no float status flag but "inexact", which the outer status contract treats as set.)

### 1.3 Builds without fused arithmetic

The kernel exists for x86-64 with SSE4.1 and FMA enabled at compile time (`__SSE4_1__` and `__FMA__` defined). In a
build where either is missing it declines every call.

### 1.4 Integer conversions that decline

- `trunc32(x)`: `x` truncated toward zero to a signed 32-bit integer. Declines when `|x| >= 2^31`.
- `floor32(x)`: the largest signed 32-bit integer not above `x`. Declines when `|x| >= 2^31`.

## 2. Data (guest memory, read only through `mem`)

The bone's animation HEADER at `anim`: the u64 at `anim + 8` is the address of its curves; the u8 at `anim + 0x2e` is
the curve count `n` (0 to 255).

A CURVE is 0x30 bytes (curve `i` at `curves + 0x30 i`):

| offset | type | meaning |
|---|---|---|
| +0x00 | u64 | address of the key FRAMES (the search's array: one element per key, plus one more after the last) |
| +0x08 | u64 | address of the KEYS (the values; layout by the evaluator, section 5) |
| +0x10 | u16 | flags (below) |
| +0x12 | u16 | `nk`: the key count |
| +0x14 | u32 | `off`: where the curve's value goes, `result + off` |
| +0x18 | float | `start`: the span's first frame |
| +0x1c | float | `end`: the span's last frame |
| +0x20 | | not read |
| +0x24 | float | `vscale`: the value scale of integer keys |
| +0x28 | float | `voffset`: the value offset of integer keys |
| +0x2c | float | `delta`: the value gained per period (relative repeat) |

Flags: bits 0-1 `ftype` (which key search: an entry of the search table), bits 2-3 `ktype` (which evaluator: an entry
of the evaluator table), bits 4-7 `ctype` (0 cubic, 1 linear, 2 one key a frame, 3 step), bits 8-9 the wrap mode BEFORE
the span, bit 10 "the search table's second half", bits 12-13 the wrap mode AFTER the span, bit 14 "generic path". Wrap
modes: 0 clamp, 1 repeat, 2 mirror, 3 relative repeat. Bit 7 of the first curve marks a vector curve.

A CACHE RECORD is 32 bytes (curve `i`'s at `cache + 32 i`):

| offset | type | meaning |
|---|---|---|
| +0x00 | float | `f0`: the cached segment's first frame |
| +0x04 | float | `f1`: the frame where the segment ends |
| +0x08 | i32 | `idx`: the segment's key |
| +0x0c .. +0x1b | 4 floats | the segment's values: cubic `A0, A1, A2, A3`; linear: the value and the step to the next key; step: the value |
| +0x1c | u8 | `valid`: the values at +0x0c are the segment's |
| +0x1d .. +0x1f | | never touched |

Only assignments named in the search or evaluation change a byte of the record copy. Linear preserves +0x14..+0x1b,
and step preserves +0x10..+0x1b. Bytes +0x1d..+0x1f retain their entry values on every path.

The bone's RESULT at `result`: each curve's value is a float at `result + off`.

## 3. The call

1. Read the u8 at `anim + 0x2e`: `n`. If `n = 0`: done, `plan->n = 0`, nothing else read.
2. Read the u64 at `anim + 8` (the curves' address) and the `0x30 n` bytes of the curves; ask `mem(cache, 32 n)` for
   the records (they are written, not counted as read in step 7). Any NULL: decline.
3. If the first curve's flags have bit 7 set (a vector curve): decline.
4. CHECK `frame`.
5. For each curve `i` from 0 to `n - 1`, in order: if its flags lack bit 14: decline. Take a copy `r` of its record
   (as it is before the call); evaluate the curve (sections 4 and 5) on `r`, which updates `r` and gives the value `v`;
   `plan->rec[i] = r`, `plan->changed[i]` = whether `r` differs from the record before (any of its 32 bytes),
   `plan->off[i] = off`, `plan->val[i] = v`.
6. The RESULT RANGE is `[result + min off, result + max off + 4)` over the `n` curves (one range from the smallest to
   the largest offset, whatever lies between); `mem` must give it (else decline). It must not overlap the records
   `[cache, cache + 32 n)`.
7. Nothing the call writes may lie on anything it read: neither the records `[cache, cache + 32 n)` nor the result
   range may overlap any range READ by the call (the header byte `[anim + 0x2e, + 1)`, the 8 bytes at `anim + 8`, the
   curves, every table word and table entry read (section 6), every frames range and keys range read (sections 4, 5:
   only those the call actually read, with the sizes given there)). Overlap of `[a, a + an)` and `[b, b + bn)`:
   `a < b + bn` and `b < a + an`, 64-bit unsigned. Any overlap: decline.
8. Done: `plan->n = n`, return 1. In curve order, the cached sampler stores the fields listed in section 5.5 from
   `plan->rec[i]` at `cache + 32 i`, even when `plan->changed[i]` is zero. Both samplers then store the four bytes of
   `plan->val[i]` at `result + plan->off[i]` for each curve. A later curve at the same offset overwrites an earlier one.

The kernel may keep a list of the ranges it read for step 7 and may decline a call whose list would grow past what it
keeps; how many it keeps is the kernel's choice. Bones in play have at most a few dozen curves. The full frame and
key array ranges below are the spans requested by the supplied operation. The game's reads follow the individual
elements named by the search and evaluator. For example, a last-key search can read only the last frame, and an
invalid last-key evaluation can read only the last value. A guest span requested by the operation can therefore
include pages that the pass never touches. Follow the page rule when resolving it, or decline the call.

## 4. One curve: the frame wrapped, the segment found

`flags`, `nk`, `start`, `end` from the curve; `r` its record copy; `frame` the call's frame.

1. If `ctype > 3`: decline.
2. CHECK `start`, CHECK `end`.
3. THE WRAP. `acc = +0`. If `frame > end` (AFTER the span) or else `frame < start` (BEFORE the span):
   - `len = end - start`; `d = frame - start` (after) or `d = start - frame` (before);
   - `q = d / len`; `p = trunc32(q)`; `pf` = `p` converted to float;
   - `rem = fused(d - len * pf)` (that is `fused((-len) * pf + d)`);
   - the mode `m` = flags bits 12-13 (after) or bits 8-9 (before):
     - 0 clamp: `fw = end` (after) or `start` (before);
     - 1 repeat: `fw = start + rem` (after) or `end - rem` (before);
     - 2 mirror: `fw = end - rem` if `p` is odd, else `start + rem` (the same for after and before); both `start + rem` and
       `end - rem` are CHECKED, whichever one is used (a mirror wrap declines when either is not acceptable);
     - 3 relative repeat: CHECK `delta` (read); `fw = start + rem` (after) or `end - rem` (before);
       after the span, `k = pf`. Before the span, form the signed 32-bit integer `-p - 1`, then convert that integer
       to binary32, rounding to nearest, ties to even. In both cases `acc = (delta * k) + (+0)` with a rounded
       product followed by the addition of `+0`.
   Otherwise (inside the span) `fw = frame`.
   All of `len`, `d`, `q`, `rem` and the mode's results are CHECKED (the rule's quotient and fused zero tests apply).
4. Is the cached segment current? CHECK `r.f1`. If `r.f1 > fw`: CHECK `r.f0`; current when `fw >= r.f0` (else not).
   If `r.f1 > fw` is false, it is not current (and `r.f0` is not read as a float). Currency depends only on the
   interval and the wrapped frame. A current record can have `valid = 0`.
5. If not current, THE SEARCH:
   - `ctype = 2` (one key a frame): `t = fw - start`; `j = trunc32(t)`; `s = start + (j converted to float)`;
     `r.idx = j`, `r.valid = 0`, `r.f0 = s`, `r.f1 = s + 1`.
   - otherwise the search function found in the search table (section 6) at entry `ftype + 3 * (bit 10)` (that is
     byte offset `16 ftype + 0x30 * bit10`): `search_f32`, `search_s16` or `search_u8`; any other function word
     declines. The supplied operation requests a range of `nk + 1` elements of 4, 2 or 1 bytes at the curve's
     frames address. The search reads the elements named in section 4.1 or 4.2.

The value is section 5, with `fw`, `acc` and the record `r` as the search left it.

### 4.1 Integer frames (`search_s16`: i16 elements in 1/32 frame; `search_u8`: u8 elements in whole frames)

`E(i)` is element `i` as a signed 32-bit integer (i16 sign-extended, or the u8's value). `LE(a, b)` compares two such
integers: SIGNED `a <= b` for i16; for u8, UNSIGNED: both taken as unsigned 32-bit integers (so a negative frame number
compares above every key). For an i16 key, `FR(v) = binary32(v) / 32.0`. For a u8 key,
`FR(v) = binary32(v)`. Both conversions and the division are exact, including fractional i16 frames.

1. If `nk = 0`: decline.
2. `x = fw * 32` (i16) or `x = fw` (u8); `w = floor32(x)`.
3. `last = nk - 1`. If `LE(E(last), w)` (at or past the last key): `r.idx = last`, `r.valid = 0`,
   `r.f0 = FR(E(last))`, `r.f1 = r.f0 + 1`. Done.
4. If `r.valid == 1` (exactly 1), the cached segment's neighbours first. `i = r.idx`; if `i < 0` or `i > nk`: decline.
   - If `E(i) == w` or not `LE(E(i), w)` (the key at `i` is at or after the frame): if `i - 1 >= 0` and
     `LE(E(i - 1), w)`: `r.f1 = ` the old `r.f0` (its bits), `r.idx = i - 1`, `r.valid = 0`, `r.f0 = FR(E(i - 1))`.
     Done. Otherwise go to step 5.
   - Else (the key at `i` is before the frame): if `i < last` and not `LE(E(i + 2), w)`: `r.f0 = ` the old `r.f1`
     (its bits), `r.idx = i + 1`, `r.valid = 0`, `r.f1 = FR(E(i + 2))`. Done. Otherwise go to step 5.
5. The full search. `r.valid = 0`. The estimate
   `e = ((w - E(0)) * nk) / (E(last) - E(0))`, in 32-bit arithmetic: the difference and the product wrap modulo 2^32,
   the division is signed 32-bit truncating toward zero, a division by zero gives 0, and `-2^31 / -1` gives `-2^31`.
   - If `e >= nk`: CHECK the curve's `end` (read again); `r.idx = last`, `r.f0 = end`, `r.f1 = end + 1`. Done.
   - If `e < 0`: decline.
   - `i = e`. If `LE(E(i), w)`: while `i + 1 <= last` and `LE(E(i + 1), w)`: `i = i + 1`. Else: repeat { if `i = 0`:
     decline; `i = i - 1` } until `LE(E(i), w)`.
   - `r.idx = i`, `r.f0 = FR(E(i))`, `r.f1 = FR(E(i + 1))`.

### 4.2 Float frames (`search_f32`)

`F(i)` is float element `i`. Every `F(i)` the steps compare or compute with is CHECKED when read.

1. If `nk = 0`: decline. `last = nk - 1`.
2. CHECK `F(last)`. If `fw >= F(last)`: `r.idx = last`, `r.valid = 0`, `r.f0 = F(last)`, `r.f1 = F(last) + 1`. Done.
3. CHECK `F(0)`.
4. If `r.valid == 1` (exactly 1): `i = r.idx`; if `i < 0` or `i > nk`: decline. CHECK `F(i)`.
   - If `F(i) >= fw`: if `i - 1 >= 0`: CHECK `F(i - 1)`; if `fw >= F(i - 1)`: `r.f1 = ` the old `r.f0` (its bits),
     `r.idx = i - 1`, `r.valid = 0`, `r.f0 = F(i - 1)`. Done. Otherwise go to step 5.
   - Else, if `i < last`: CHECK `F(i + 2)`; if not `F(i + 2) <= fw`: `r.f0 = ` the old `r.f1` (its bits),
     `r.idx = i + 1`, `r.valid = 0`, `r.f1 = F(i + 2)`. Done. Otherwise go to step 5.
5. The full search. `r.valid = 0`. `e = trunc32(((fw - F(0)) * N) / (F(last) - F(0)))`, `N` = `nk` as a float (four
   operations, each CHECKED; a zero divisor declines).
   - If `e >= nk`: CHECK `end`; `r.idx = last`, `r.f0 = end`, `r.f1 = end + 1`. Done.
   - If `e < 0`: decline.
   - `i = e`. If `fw >= F(i)`: loop { if `i + 1 > last`: decline; if `F(i + 1) <= fw`: `i = i + 1`, else stop }.
     Else: repeat { if `i = 0`: decline; `i = i - 1` } until not `fw < F(i)`.
   - `r.idx = i`, `r.f0 = F(i)`, `r.f1 = F(i + 1)` (copies of the bits).

## 5. One curve: the value

`r.valid` here means: the byte is nonzero (any nonzero value), unlike the searches' "exactly 1".

The evaluator: for `ctype = 2` it is `linear_f32` (no table read). Otherwise the function found in the table of the
curve type (cubic table for `ctype` 0, linear table for 1, step table for 3; section 6) at entry `ktype` (byte offset
`16 ktype`). The evaluator found decides the layout and the formula, whichever table it came from (an entry may hold
another family's function: it is evaluated as that function). Only the nine cubic, linear and step value words are
accepted here. A search word or an unknown word in an evaluator slot declines.

For every key-value read, `last` is the signed integer `nk - 1`. Decline before reading keys if `r.idx < 0` or
`r.idx > last`. An empty array has `last = -1`, so every such read declines, including for one key a frame.
An evaluator using valid cached values reads no keys and makes no key-index test.

### 5.1 Cubic (`cubic_f32`, `cubic_u16`, `cubic_u8`)

Keys: `cubic_f32`: `nk` pairs of floats (value, slope), 8 bytes each, from the keys address. `cubic_u16`: a head of
two floats (`sscale`, `soffset`) then `nk` pairs of u16 codes (value code, slope code), 4 bytes each. `cubic_u8`: the
same head, then `nk` pairs of u8 codes, 2 bytes each. When `r.valid` is zero the supplied operation requests
`8 nk`, `8 + 4 nk` or `8 + 2 nk` bytes respectively.

1. CHECK `r.f0`, CHECK `r.f1`; `len = r.f1 - r.f0`.
2. If `r.valid`: CHECK the four values `A0, A1, A2, A3` at +0x0c, +0x10, +0x14, +0x18 (read from the record).
3. Else: `i = r.idx`, `last = nk - 1`; if `i < 0` or `i > last`: decline. Key `i`'s value `val0`:
   float keys: CHECK the float; integer keys: `val0 = fused(code * vscale + voffset)` with `vscale`, `voffset` CHECKED
   and the value code converted to float.
   - If `i = last`: go to 5.4 with `v = val0`, skipping step 4 and the evaluator stores in section 5.5.
   - Else the slopes and the next value. Integer keys: CHECK `sscale`, `soffset`;
     `sl0 = fused(slope code of key i * sscale + soffset)`, `val1 = fused(value code of key i+1 * vscale + voffset)`,
     `sl1 = fused(slope code of key i+1 * sscale + soffset)`. Float keys: CHECK and read `sl0` (key `i`'s slope),
     `val1` (key `i + 1`'s value), `sl1` (key `i + 1`'s slope).
   - `r.valid = 1`; `dv = val1 - val0`;
     `A3 = fused(dv * (-2) + (len * (sl0 + sl1)))` (the sum rounded, the product rounded, then fused);
     `A2 = fused(dv * 3 + (-(len * fused(sl0 * 2 + sl1))))` (the inner fused result, the product rounded, negated);
     `A1 = len * sl0`; `A0 = val0`. Store `A0, A1, A2, A3` at +0x0c .. +0x18.
4. `t = (fw - r.f0) / len`; `B = fused(A3 * t + A2)`; `C = fused(A1 * t + A0)`; `v = fused((t * B) * t + C)` (the
   product `t * B` rounded first).

### 5.2 Linear (`linear_f32`, `linear_u16`, `linear_u8`; also every `ctype = 2` curve)

Keys: `nk` values, floats (4 bytes) or u16 / u8 codes (2 / 1 bytes) with no head. When `r.valid` is zero the
supplied operation requests `4 nk`, `2 nk` or `nk` bytes respectively. KEY(k) = the float (CHECKED) or
`fused(code k * vscale + voffset)` (`vscale`, `voffset` CHECKED).

1. If `r.valid`: CHECK `g = ` the value at +0x0c and `h = ` the step at +0x10.
2. Else: `i = r.idx`, `last = nk - 1`; if `i < 0` or `i > last`: decline. `g = KEY(i)`.
   - If `i = last`: go to 5.4 with `v = g`, skipping step 3 and the evaluator stores in section 5.5.
   - Else: store `g` at +0x0c; `h = KEY(i + 1) - g`; `r.valid = 1`; store `h` at +0x10.
3. CHECK `r.f0`, CHECK `r.f1`; `v = g + ((h * (fw - r.f0)) / (r.f1 - r.f0))` (each operation rounded, in that order).

### 5.3 Step (`step_f32`, `step_u16`, `step_u8`)

Keys and requested spans as in 5.2.
1. If `r.valid`: `v` = the value at +0x0c (CHECKED).
2. Else: `i = r.idx`; if `i < 0` or `i > nk - 1`: decline. `v = KEY(i)`. Apply the step evaluator's
   stores from section 5.5, including when `i = nk - 1`.

### 5.4 The stored value

The curve's value is `v + acc` (one rounded addition, also when `acc` is `+0`: a `-0` becomes `+0`).

### 5.5 Which record bytes a curve stores

Offsets below are inclusive. A search stores `f0`, `f1` and `idx` at +0x00 .. +0x0b and sets `valid = 0`
at +0x1c. It does this on every search path, including when it finds the same segment or selects the last key.
A current segment skips the search.

The evaluator then uses the record as it stands after the currency test and any search. A nonzero `valid` byte
uses the cached values and produces no evaluator stores, even when `idx = nk - 1`. With `valid = 0`, the
stores depend on the resolved evaluator:

| Resolved evaluator | `idx < nk - 1` | `idx = nk - 1` |
|---|---|---|
| Cubic | Coefficients at +0x0c .. +0x1b and `valid = 1` at +0x1c | None |
| Linear, including one key a frame | Value and step at +0x0c .. +0x13 and `valid = 1` at +0x1c | None |
| Step | Value `v` at +0x0c .. +0x0f and `valid = 1` at +0x1c | Same as for an earlier key |

For a cached clip with a changed clock and an enabled bone, a search can select the last index with `valid = 0`.
For example, take keys at frames 0 and 1, a wrapped frame of 1, and a cached interval ending at 1. A later sample
within the interval produced by that search can find the last index current with `valid = 0` for cubic or linear,
or with `valid = 1` for step. A supplied current interval with the last index and `valid = 0` also reaches the
step fill directly. For example, take the same keys and wrapped frame with a cached interval of [1, 2).

The cached sampler lists the union of the search and evaluator stores with their final values, even for
unchanged bytes. Bytes outside the listed fields are unwritten. The uncached sampler keeps these fields private.
Both samplers always store the four value bytes at `result + off` after evaluating the curve.

These scalar evaluator rules apply to the answered generic path. The game can also sample specialized scalar
curves (bit 14 clear) and vector curves (bit 7 of the first curve set) at the last key. Decline these calls as
described in section 3. For the specialized scalar forms 0, 1, 3 and 5, a search that selects the last key stores
the interval and index. Their last-key evaluation leaves the whole record alone with either entry valid byte.
Specialized scalar forms 2, 4 and 6 index keys directly without using the record. For vector forms 8, 9 and 10,
the evaluator writes only +0x1c with either entry valid byte, clearing it for form 8 and setting it to 1 for
forms 9 and 10. A generic vector search also clears +0x1c and writes the interval and index. A specialized
vector search writes the interval and index. The same cached-sampler inputs described above can reach these
paths on a changed clock.

## 6. Dispatch: the library's tables

`AnimCurveLib` gives the guest addresses of four TABLE WORDS (search, cubic, linear, step). Looking up entry byte
offset `o` of a table: read the u64 at the table word's address (an 8-byte read range): the table's address `T`; read
the u64 at `T + o` (an 8-byte read range): the FUNCTION WORD. (The entry's second 8 bytes are not read.) A read that
`mem` refuses declines. The search table accepts the three search words in `AnimCurveLib` at byte offsets
`16 ftype + 0x30 * bit10` (entries 0 to 6). The other tables accept the nine value words at byte offset `16 ktype`.
For `ktype = 3`, read the eight bytes at `T + 48` for the selected cubic, linear or step table. This address depends
only on that table's base.

The game reads the same table words and entries again for every curve; nothing the call writes may land on them (step
7), so a kernel may look each one up once per call and keep it.

# Appendix B. Rotation rows and additive contributions

## 1. The arithmetic and the acceptance rule

### 1.1 Operations

Every operation below is one binary32 operation rounded to nearest, ties to even:

- `a + b`, `a - b`, `a * b`: the sum, difference or product rounded once. A product and the sum that uses it are two
  roundings unless the formula uses `fma`.
- `fma(a, b, c)` rounds the exact product plus the addend once. Exact cancellation of nonzero terms gives `+0`.
  If the product and addend are both zero, use the product's exclusive-or sign and the addition rule for two zeros.
- Unary `-` flips the sign bit, including on zero.
- Multiplying by exactly 1 or -1 and adding a number to itself (doubling) are exact.
- Signed zeros follow IEEE: `+0 + -0 = +0`, `-0 + -0 = -0`, `x - x = +0`, the sign of a zero product is the exclusive
  or of the signs. Where a formula adds a zero on purpose (the fourth float of a row, sections 2.4 and 4.3), that
  addition is part of the result: it turns a `-0` into `+0` in the cases IEEE says.

The kernels run on the host in its default float mode (round to nearest, no flush to zero, no denormals-are-zero). The
game runs with flush to zero on or off; the acceptance rule below makes both give the same bits, so the kernels never
look at the game's float mode.

### 1.2 The acceptance rule (when a kernel may answer)

A value is ACCEPTABLE when it is a zero of either sign, or finite with a magnitude of at least 2^-125 (biased exponent
2 or more). So no NaN, no infinity, no subnormal, nothing in [2^-126, 2^-125).

A call is DONE only when all of these hold, else it is DECLINED (the kernel returns 0 and writes nothing at all):
- every value listed as CHECKED for the routine (inputs read, and the result of every operation listed) is acceptable;
- every product `a * b` listed whose result is zero has a zero operand (a zero product of two nonzero factors
  underflowed);
- every fused result listed that is zero has an exact value `a * b + c` of zero (compute it in binary64: the product of
  two floats is exact there, and the sum is zero only if the exact sum is);
- the routine's own extra conditions (2.2).

The checks are all or nothing: the order in which a kernel tests them does not matter, but it must not write before it
knows the call is done. (Why: under this rule the game's routine raises no float status flag but "inexact", which the
outer status contract treats as set, so a done call needs no status reported.)

Values that are always zero by construction (the fourth float of a vector that the text sets to zero) need no test.

## 2. The additive blend, rotation as three angles (`anim_blend_euler`)

### 2.1 Data

The bone's animation RESULT, 48 bytes at `res`:

| offset | type | meaning |
|---|---|---|
| +0x00 | u32 | flags |
| +0x04, +0x08, +0x0c | float | scale x, y, z |
| +0x10, +0x14, +0x18 | float | translation x, y, z |
| +0x1c | | not read |
| +0x20, +0x24, +0x28 | float | rotation: three angles `a0`, `a1`, `a2` (radians) |
| +0x2c | float | not read by the angle path (the quaternion's fourth value, section 4) |

The bone's blended RECORD at `rec`, of which the routine reads and writes the first 0x48 bytes:

| offset | type | meaning |
|---|---|---|
| +0x00 | 4 floats | the scale sum (the fourth float carried along) |
| +0x10 | 4 floats | the translation sum |
| +0x20 | 4 floats | rotation row U sum |
| +0x30 | 4 floats | rotation row V sum |
| +0x40 | u32 | flag word |
| +0x44 | float | the weight sum |

The library's SINE TABLE at `sincos`: 256 entries of 16 bytes, entry `e` at `sincos + 16 e` holding four floats in this
order: `C[e]` (cosine at the entry), `S[e]` (sine at the entry), `dC[e]` (the cosine's step to the next entry), `dS[e]`
(the sine's step). The table is data the game owns: read whatever it holds.

The weight `w` is a float argument.

### 2.2 Cosine and sine of each angle

For each angle `a` (k = 0, 1, 2; `a = a_k`):
1. `t = a * K`, with the constant `K` = 683565248.0 (the float nearest 2^32 / 2 pi, bits 0x4e22f983).
2. If `|t| >= 2^63` (or `t` is NaN) the call is declined. Otherwise `n` = `t` truncated toward zero to a signed 64-bit
   integer.
3. The entry `e = (n >> 24) mod 256`, taking `n` as a 64-bit two's complement integer (bits 24 to 31 of `n`).
4. The fraction `f = (n mod 2^24) / 2^24`: the low 24 bits of `n` as an unsigned integer, times 2^-24 (exact).
5. `c_k = fma(dC[e], f, C[e])`, `s_k = fma(dS[e], f, S[e])`.

### 2.3 The two rotation rows

With `cos0, sin0` (from `a0`), `cos1, sin1` (from `a1`), `cos2, sin2` (from `a2`), seven products:

    pA = sin0 * sin1    pB = cos1 * cos2    pC = cos0 * cos2    pD = cos0 * sin2
    pE = cos1 * sin2    pF = sin0 * sin2    pG = cos2 * sin0

and four fused results:

    U1 = fma(pA, cos2, -pD)      U2 = fma(pC, sin1, pF)
    V1 = fma(pA, sin2, pC)      V2 = fma(pD, sin1, -pG)

Row `U = (pB, U1, U2, 0)`, row `V = (pE, V1, V2, 0)`.

### 2.4 The tail: adding the weighted result into the record (shared with section 3)

With `Sc = (scale x, scale y, scale z, 0)` and `Tr = (translation x, y, z, 0)` from the result, and the record's four
4-float vectors `R0` (+0x00), `R1` (+0x10), `R2` (+0x20), `R3` (+0x30), lane by lane (lanes 0 to 3):

    new R0[j] = R0[j] + (Sc[j] * w)
    new R1[j] = R1[j] + (Tr[j] * w)
    new R2[j] = R2[j] + (U[j]  * w)
    new R3[j] = R3[j] + (V[j]  * w)

Each line is a product rounded, then a sum rounded (not fused). Lane 3 is the record's own fourth float plus
`(+0 * w)`: a zero with the sign of `w`, which turns a record's `-0` into `+0` when `w` is positive or `+0`.

    new flag word   = old flag word | ~(result flags)       (32-bit bitwise or with the complement)
    new weight sum  = w + old weight sum

All 0x48 bytes are stored (the new R0, R1, R2, R3, flag word, weight sum). The result, the table and the record do not
overlap (the caller guarantees it).

### 2.5 CHECKED (the acceptance rule of 1.2 applies to each)

- inputs: the three angles; all four floats of each of the three table entries used (12 values); `w`; the three scale
  and three translation floats; all 16 record floats at +0x00 .. +0x3c; the old weight sum.
- products (also the zero-product rule): `a_k * K` (three); `pA` .. `pG`; every `Sc[j] * w`, `Tr[j] * w`, `U[j] * w`,
  `V[j] * w` for lanes 0 to 2.
- fused results (also the zero rule for fused results): `c_k`, `s_k` (six); `U1`, `U2`, `V1`, `V2`.
- sums: the 16 new record floats; the new weight sum.
- and the decline of 2.2 step 2.

The fraction `f` and the integer steps need no check.

## 3. The additive blend, rotation as a quaternion or three angles (`anim_blend_quat`)

If bits 4 and 5 of the result's byte 2 (`res[2] & 0x30`) are both clear, the call is exactly section 2.

Otherwise the rotation is the quaternion `(x, y, z, q)` at +0x20, +0x24, +0x28, +0x2c (`q` its real part). The sine
table is not read. With the doubled values `dx = x + x`, `dy = y + y`, `dz = z + z`, `dq = q + q`:

    products:  xx = x * dx   yy = y * dy   zz = z * dz
               yx = y * dx   zy = z * dy   zx = z * dx
               yq = y * dq   zq = z * dq   xq = x * dq
    t0 = 1 - yy             t1 = 1 - xx
    U = (t0 - zz,  yx - zq,  zx + yq,  0)
    V = (yx + zq,  t1 - zz,  zy - xq,  0)

(each `-` and `+` one rounded operation, in the order written: `(1 - yy) - zz`, not `1 - (yy + zz)`). Then the tail of
2.4 with these rows.

CHECKED: `x, y, z, q`; `dx, dy, dz, dq`; the nine products (also the zero-product rule); `t0`, `t1`; the six row values;
then everything section 2.5 lists for the tail (w, scale, translation, the 16 record floats, the old weight sum, the 12
tail products, the 16 sums, the new weight sum).

## 4. The rotation as three rows of a local matrix (`anim_rot_rows`)

Input: the result at `res` (section 2.1). Output: three rows of four floats (48 bytes) at `out`. The routine returns 1.
`res`, `out`, `sin_coef` and `cos_coef` may overlap in any combination. Every input used has its value at entry,
including coefficients covered by the output. The quaternion path uses no coefficients.

### 4.1 From a quaternion (bits 4-5 of `res[2]` not both clear)

The quaternion `(x, y, z, q)` at +0x20 .. +0x2c. Products, each then doubled (added to itself):

    XX = 2(x * x)   YY = 2(y * y)   ZZ = 2(z * z)
    YX = 2(y * x)   ZY = 2(z * y)   XZ = 2(x * z)
    ZQ = 2(z * q)   XQ = 2(x * q)   YQ = 2(y * q)

    D0 = 1 - (ZZ + YY)    D1 = 1 - (ZZ + XX)    D2 = 1 - (YY + XX)
    P0 = YX + ZQ          P1 = ZY + XQ          P2 = XZ + YQ
    M0 = YX - ZQ          M1 = ZY - XQ          M2 = XZ - YQ

    row 0 = (D0, P0, M2, +0)
    row 1 = (M0, D1, P1, +0)
    row 2 = (P2, M1, D2, +0)

CHECKED: `x, y, z, q`; the nine products before doubling (also the zero-product rule); the nine doubled values; the
three sums `ZZ + YY`, `ZZ + XX`, `YY + XX`; `D0, D1, D2`; `P0 .. P2`; `M0 .. M2`.

### 4.2 From three angles (bits 4-5 of `res[2]` both clear)

The angles `a0, a1, a2` at +0x20, +0x24, +0x28 (+0x2c not read). The library's polynomial coefficients: five floats
`SC[0..4]` at `sin_coef` and five `CC[0..4]` at `cos_coef` (data the game owns: read whatever they hold). Constants
(floats): `INV2PI` = 0.159154937 (bits 0x3e22f983), `TWOPI` = 6.28318548 (0x40c90fdb), `HALFPI` = 1.57079637
(0x3fc90fdb), `PI` = 3.14159274 (0x40490fdb).

For each angle `a` (k = 0, 1, 2):
1. `t = a * INV2PI`. Round `t` to the nearest integer-valued float `m`, ties to even. A zero `m` keeps the sign of `t`.
2. `r = fma(-TWOPI, m, a)`.
3. If `r > HALFPI`, `r` becomes `PI - r` (one rounded subtraction).
4. Then, if that `r` is below `-HALFPI`, `r` becomes `(-PI) - r` (one rounded subtraction).
5. `q = r * r`.
6. Sine: `u1 = fma(-q, SC[0], SC[1])`, `u2 = fma(q, u1, -SC[2])`, `u3 = fma(q, u2, SC[3])`,
   `u4 = fma(q, u3, -SC[4])`, `u5 = fma(q, u4, 1)`, `s_k = r * u5`.
7. Cosine: `k1 = fma(-q, CC[0], CC[1])`, `k2 = fma(q, k1, -CC[2])`, `k3 = fma(q, k2, CC[3])`,
   `k4 = fma(q, k3, -CC[4])`, `k5 = fma(q, k4, 1)`. If either step 3 or step 4 folded the angle, `c_k = -k5`
   (one sign flip even when both folded). Otherwise `c_k = k5`.

### 4.3 The rows from the angles

With `(sin0, cos0)`, `(sin1, cos1)`, `(sin2, cos2)` (products rounded one at a time, in the order the brackets give):

    row 0 = ( cos1 * cos2,                 cos1 * sin2,                  -sin1,               +0 )
    row 1 = ( (sin1 * cos2) * sin0 - (sin2 * cos0),   (sin1 * sin2) * sin0 + cos2 * cos0,   cos1 * sin0 + Z(cos0),   Z(sin0) + Z(cos0) )
    row 2 = ( (sin1 * cos2) * cos0 + sin2 * sin0,     (sin1 * sin2) * cos0 - cos2 * sin0,   cos1 * cos0 + Z(sin0),   Z(cos0) + Z(sin0) )

where `Z(v)` is a zero with the sign of `v` (`+0 * v`), and each `+` / `-` between the bracketed terms is one rounded
operation whose operands are the rounded products (row 1, lane 0 is `((sin1*cos2)*sin0) - (sin2*cos0)`). The added zeros are
real operations: `cos1 * sin0 + Z(cos0)` is `+0` when `cos1 * sin0` is `-0` and `cos0` is positive.

CHECKED for the angle path: the three angles; all ten coefficients; per angle `t`, `m`, `r` (each value it takes), `q`, `u1 .. u5`,
`s_k`, `k1 .. k5` (products `t`, `q`, `s_k` also under the zero-product rule; `r` and the `u`, `k` under the fused
zero rule); the products of 4.3 (`cos1*cos2`, `cos1*sin2`, `sin1*cos2`, `sin1*sin2`, `sin2*cos0`, `cos2*cos0`, `cos1*sin0`, the four products
by `sin0` / `cos0` of `sin1*cos2` and `sin1*sin2`, `cos1*cos0`, `sin2*sin0`, `cos2*sin0`; zero-product rule); and the twelve row values.

### 4.4 The angle-only row method

A second row method computes exactly the rows of 4.2 and 4.3 from the three angles at +0x20, +0x24, +0x28, **whatever
bits 4 and 5 of `res[2]` hold**: the quaternion form is never taken and +0x2c is not read. Every value, its operation
order, the coefficients, the CHECKED list and the declines are those of 4.2 and 4.3. The output is 48 bytes, as for the
row operation.

## 5. Summary of what each entry point writes

| entry point | done | declined |
|---|---|---|
| `anim_blend_euler`, `anim_blend_quat` | `rec[0x00 .. 0x47]` (all of it) | nothing |
| `anim_rot_rows` | `out[0 .. 47]` | nothing |
| the angle-only row method (4.4) | `out[0 .. 47]` | nothing |

# Appendix C. Accumulated records to local bone matrices

## 1. The data

### 1.1 The pose header (at `pose`)

| Offset | Type | Meaning |
|---|---|---|
| +0x00 | u64 | `records`: the guest address of input record 0 |
| +0x0a | u16 | `count`: the number of records |
| +0x0c | u8 | `mode`: bits 1 and 2 choose the way (below); the other bits mean nothing here |

Bytes +0x08, +0x09 and +0x0d on are not read.

- `mode & 6` nonzero: the **quaternion way** (section 4): the rotation is a quaternion.
- `mode & 6` zero: the **two-row way** (section 3): the rotation is given by two blended matrix rows.

### 1.2 An input record (80 bytes, record `i` at `records + 80 i`)

| Offset | Meaning |
|---|---|
| +0x00 | `scale`: 16 bytes (four floats), moved as bits |
| +0x10 | `translation`: 16 bytes (four floats), moved as bits |
| +0x20 | the two-row way: `u`, the first row sum (four floats `u[0..3]`); the quaternion way: the quaternion `(x, y, z, w)` |
| +0x30 | the two-row way: `a`, the second row sum (four floats `a[0..3]`); not read by the quaternion way |
| +0x40 | `flags`: a 32-bit word (its bits 23 to 27 are the bone's transform flags) |
| +0x44 | `weight`: the blend's weight sum (a float) |
| +0x48 | 8 bytes not read |

In play, `u` and `a` are sums of weighted rotation-matrix rows (their lane 3 a zero), and `weight` is the sum of the
weights; a record with a weight near zero was not blended this frame.

### 1.3 An output record (96 bytes, record `i` at `out + 96 i`)

| Offset | Meaning |
|---|---|
| +0x00 | a 32-bit header word (bits 23 to 27 written, the others kept) |
| +0x04 | 12 bytes never written |
| +0x10 | the scale (16 bytes) |
| +0x20, +0x30, +0x40 | the matrix rows 0, 1, 2 (four floats each) |
| +0x50 | the translation (16 bytes) |

## 2. The routine

For `i` from 0 while `i < count`, record by record in order (input record `i`, output record `i`):

1. **Skip test.** If `|weight| < T`, with `T` the float of bits `0x3727c5ac` (1e-5 rounded to binary32), the record is
   *skipped*: nothing is read but the weight and nothing is written; its output record keeps every byte. The test is an
   ordinary ordered comparison: a NaN weight is **not** skipped (the record is computed), an infinite one is not
   skipped, a zero or subnormal one is (with flush-to-zero on or off: the result is the same either way, and the
   weight never decides a decline).
2. **Moves** (a record not skipped, both ways). Bit for bit, no float operation, nothing flushed:
   - the header word: bits 23 to 27 become the complement of bits 23 to 27 of the input's `flags`; the word's other 27
     bits keep the output record's old bits. That is `new = (old AND NOT m) OR ((NOT flags) AND m)` with the mask
     `m = 0x0f800000`;
   - output +0x10 .. +0x1f = input +0x00 .. +0x0f (the scale);
   - output +0x50 .. +0x5f = input +0x10 .. +0x1f (the translation, all four lanes; the two-row way may then set lane
     3 to `+0`, section 3).
3. **The matrix**, by the way (sections 3 and 4).

`count` is the u16 at `pose + 0x0a`, read with the header (an answered call has its output records apart from the
header, so the count cannot change during the call). With `count = 0` nothing is read but the header and nothing is
written. The routine returns no value.

## 3. The two-row way (`mode & 6` zero)

The rows `a` (input +0x30) and `u` (input +0x20), all four lanes of each. In words: the second row is normalised;
the third axis is the normalised cross product of the first row with the second; the first axis is rebuilt as the
cross product of those two. The output matrix has these three axes as its columns:
`row j = (e[j], n[j], m[j], +0)` for `j = 0, 1, 2`, with `n` the normalised `a`, `m` the normalised third axis and `e`
the rebuilt first axis.

Each operation rounded once (round to nearest, ties to even) unless it says *fused*; the grouping and operand order of each step matter, the order between independent steps does not:

| Step | Value | How |
|---|---|---|
| 3.1 | `pa[k]`, k = 0..3 | `a[k] * a[k]`: four products, lane 3 included |
| 3.2 | `sa` | `(pa[2] + pa[0]) + (pa[3] + pa[1])`: the two inner sums first, then their sum |
| 3.3 | (test) | if `sa == 0` (a NaN is not equal to 0), the record stops here: its moves are done, its rows (+0x20 .. +0x4f) keep their old bytes and +0x50 keeps all 16 copied bytes |
| 3.4 | `g[k]` | the products `g = (u[1] * a[2], u[2] * a[0], u[0] * a[1], u[3] * a[3])` |
| 3.5 | `c[k]` | fused: `c[0] = fused(g[0] - a[1] * u[2])`, `c[1] = fused(g[1] - a[2] * u[0])`, `c[2] = fused(g[2] - a[0] * u[1])`, `c[3] = fused(g[3] - a[3] * u[3])`: the exact value of `g[k]` minus the exact product, rounded once |
| 3.6 | `pc[k]` | `c[k] * c[k]`, lane 3 included |
| 3.7 | `sc` | `(pc[2] + pc[0]) + (pc[3] + pc[1])` |
| 3.8 | (test) | if `sc == 0`, the record stops here, as at 3.3 |
| 3.9 | `la`, `lc` | `la = sqrt(sa)`, `lc = sqrt(sc)`: correctly rounded square roots |
| 3.10 | `ia`, `ic` | `ia = 1 / la`, `ic = 1 / lc`: correctly rounded divisions |
| 3.11 | `n[k]`, `m[k]` | `n[k] = a[k] * ia`, `m[k] = c[k] * ic` (products, not divisions) |
| 3.12 | `h[k]` | the products `h = (n[1] * m[2], n[2] * m[0], n[0] * m[1])` |
| 3.13 | `e[k]` | fused: `e[0] = fused(h[0] - m[1] * n[2])`, `e[1] = fused(h[1] - m[2] * n[0])`, `e[2] = fused(h[2] - m[0] * n[1])` |
| 3.14 | (stores) | output +0x20 = `(e[0], n[0], m[0], +0)`, +0x30 = `(e[1], n[1], m[1], +0)`, +0x40 = `(e[2], n[2], m[2], +0)`; output +0x5c (the translation's lane 3) = `+0` |

Notes:
- `c[0..2]` is the cross product `u x a`. `c[3]` is the rounded product `g[3]` minus the same product taken exactly:
  the amount its rounding added (exactly zero when that product is exact, as it is in play, where both lanes are
  zeros); it still enters `sc` through `pc[3]`. `a[3]` enters `sa` through `pa[3]`.
- Grouping of the sums is exactly as written: `(pa[2] + pa[0])` and `(pa[3] + pa[1])` first, each rounded, then their
  sum. Within one addition or multiplication the operand order changes nothing here (a NaN is never answered, section
  5).
- The fused steps are true fused multiply-adds: one rounding of the exact `g - p * q`. A product rounded first and then
  subtracted gives different bits.
- Lane 3 of `n` and of `m` (and a fourth lane of `h` and `e`, were one computed) is not stored and decides nothing.
- Signed zeros follow IEEE: `x - x` is `+0`; `+0 * -1` is `-0`; a fused result that is exactly zero is `+0` unless
  both `g` and `-(p * q)` are `-0` (then `-0`).
- A record whose `sa` or `sc` is a NaN is outside what a kernel answers: it is a value decline (section 5).

## 4. The quaternion way (`mode & 6` nonzero)

The quaternion `(x, y, z, w)` at input +0x20 (lanes 0 to 3). Each value below is one rounded operation with the operands
and grouping given (the order between independent values changes no bit); "doubled" means the value added to itself (one rounded addition).

| Value | Lanes 0, 1, 2 |
|---|---|
| `A` | the products `(y * x, z * y, x * z)`, then doubled |
| `B` | the products `(y * y, x * x, x * x)`, then doubled |
| `C` | the products `(z * z, z * z, y * y)`, then doubled |
| `S` | `C + B`, lane by lane (C's lane first) |
| `D` | `1 - S`, lane by lane |
| `W` | the products `(z * w, x * w, y * w)`, then doubled |
| `P` | `A + W`, lane by lane |
| `M` | `A - W`, lane by lane |

Stores: output +0x20 = `(D[0], P[0], M[2], +0)`, +0x30 = `(M[0], D[1], P[1], +0)`, +0x40 = `(P[2], M[1], D[2], +0)`.
The translation (+0x50) keeps all 16 copied bytes. Every record that is not skipped gets its three rows (there is no
zero test on this way). The second row slot (input +0x30) is not read.

## 5. The Arm's float rules, and the class a kernel answers

The game runs these operations with round to nearest, default NaN off, and flush-to-zero either on or off (the call's
`fz`). For values that are zeros, normal numbers or infinities, and results that are not NaNs, every operation above
gives the same bits on the Arm as IEEE-754 arithmetic on the host with flush-to-zero off. Two Arm rules differ:

- **Flush to zero** (`fz` = 1): an operand that is subnormal is read as a zero of its sign; a result whose exact value
  (before rounding) is nonzero and below `2^-126` in magnitude becomes a zero of its sign. This holds for every
  arithmetic operation: products, sums, the fused steps (their operands flushed, the exact product kept, the final
  result flushed), square roots, divisions, and the zero tests 3.3 and 3.8 (a subnormal sum compares equal to 0). The
  moves of section 2 are not arithmetic and flush nothing.
- **NaNs**: a result is a NaN when an operand is one or the operation is invalid (`inf - inf`, `0 * inf`, the square
  root of a negative number). The Arm keeps the first signalling NaN operand (made quiet), else the first quiet NaN
  operand, in operand order; an invalid operation without a NaN operand gives the default NaN (bits `0x7fc00000`).
  A fused step `fused(g - p * q)` (as written in sections 3.5 and 3.13, `p` the factor right after the minus) is the
  addend `g` plus the product of `-p` and `q`: its operand order is `g`, then `-p`, then `q`; a NaN taken from `p`
  comes out with its sign bit turned, one taken from `g` or `q` keeps its sign; and a quiet NaN `g` with a product of
  zero and infinity gives the default NaN. An ordinary difference `x - y` (section 4's `1 - S` and `A - W`) has
  operand order `x`, then `y`, and turns no sign: a NaN taken from `y` keeps its sign. The host's rules differ.

What a kernel may decline, for its values (the whole unit reports a value decline; for the flush boundary class of
5.1 it must): a computed record (one that is not
skipped and reaches a step) in which a value that decides stored bytes is a NaN, or, with `fz` = 1, a value that is
nonzero with a magnitude below `2^-125`. Nothing else is a value decline: not the weight (a NaN weight's record is
computed, section 2), not the moved bits (scale, translation, header word: stored as read, NaN or subnormal, flushed
or not). "A value that decides stored bytes" means, on the two-row way: `a[0..3]`, and
if the record goes past 3.3, `u[0..3]`, `g`, `c`, `pc`, the two inner sums and `sa`, `sc`, and if it goes past 3.8,
`la`, `lc`, `ia`, `ic`, lanes 0 to 2 of `n` and `m`, `h`, `e`; on the quaternion way: `x`, `y`, `z`, `w` and lanes 0 to
2 of every product, doubled value, `S`, `D`, `P` and `M`. Outside those declines the answer must be exact.

Why the rule is enough: with every operand and result zero or at least `2^-125` in magnitude, nothing is flushed (a
host result of zero has an exact value of at most `2^-150`, which flush-to-zero also makes a zero of the same sign, and
a host result of at least `2^-125` has an exact value above `2^-126`); with no NaN, no NaN rule applies. Then the host's
IEEE results are the Arm's bits, `fz` on or off. A kernel may answer more (by applying the two rules itself) as long as
it stays exact.

### 5.1 The flush boundary class (a required decline)

Longshot's lift, which the translated code runs, does not flush as the Arm does at one boundary. The Arm decides
flush-to-zero on the exact value, before rounding (section 5's first rule); the lift rounds first and flushes only a
result that is subnormal once rounded. They differ for an operation, under `fz` = 1, whose exact value is nonzero with
a magnitude in `[2^-126 - 2^-150, 2^-126)`: below the smallest normal, but rounding (to nearest, ties to even) up to
it. There the Arm's result is a zero of the value's sign and the lift's is `2^-126` of that sign. With `fz` = 0 both
give `2^-126`.

In this routine the class can be met, in a computed record, by a product or a fused step whose result decides stored
bytes: on the two-row way `g`, `c` (fused), `n`, `m` (lanes 0 to 2), `h` and `e` (fused), and the products `pa`, `pc`
(squares of one float, which in fact never land in the class); on the quaternion way the products of lanes 0 to 2.
Two examples: `g[0] = u[1] * a[2]` with `u[1] = 2^-126 (1 + 2^-23)` and `a[2] = 1 - 2^-23`; `c[0]` with `g[0] = 2^-125`
and `a[1] * u[2] = (1 - 2^-24) * 2^-126 (1 + 2^-23)`. Not reachable: sums and differences of two floats (their exact
values are multiples of `2^-149`, and the interval holds none), the doubled values, the square roots (under flush-to-
zero their operand is zero or at least `2^-126`, so the root is zero or at least `2^-63`) and the reciprocals `1 / la`,
`1 / lc` (they would need a divisor in `(2^126, 2^126 / (1 - 2^-24)]`, where no float lies).

A call in which an operation of a computed record meets the class under `fz` = 1 is not answered: the kernel declines
it (whole-unit value decline), even though the Arm's bytes are known, and the translated code stores the lift's values.
Section 5's value rule already covers every such call (a class value is below `2^-125`); here the decline is required,
not optional.

## 6. The float status

A kernel reports no float status. Longshot runs the game with a lift that raises none of the Arm's cumulative status
flags, so the host raises none either: a kernel is told every flag is set already, and its answer leaves the guest's
status as it was. The routine's operations raise Inexact on most records, Invalid for a signalling NaN weight in the
skip test or a NaN reaching an operation, Overflow and Underflow at the extremes, Input-denormal for a flushed operand;
none of these decides a decline beyond section 5's value rule.
