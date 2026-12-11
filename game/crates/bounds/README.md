# Native model bounds

The engine registers whole-function entries for model box and bounding sphere. The object pass's bounding-sphere stretch is unwired. Transform-history rotation is unwired ([below](#unwired-since-2235)): its kernel, callbacks and tests stay, but its sites are not in the site table, so the game runs its translated code. The C kernels in `kernels/` were written from the [behavioural kits](../../../docs/dev/reference/native-bounds/README.md). `HOS_NATIVE_BOUNDS` selects native execution, translation (`0`), or comparison (`check`).

An ExeFS patch that touches a signature, guard or site point can prevent placement. At game initialization the build's patch manifest identifies affected routines. Each hook leaves its work to translation if the manifest is unavailable or a patch intersects its code. The model-box check also covers the shape-of-mesh class function, the mesh-box class function and the matrix transform. The object sphere's also covers the fast paths of the three settings readers its stretch calls. Other bounds hooks can continue to answer.

## Guarded production hooks

Each callback copies its guest inputs into private buffers with `native_hook::mem::hook_read`, and the kernels read only those buffers. `hook_read` is a plain copy with no lock and no probe. It fails only for an address below `0x100000` or a range outside the guest window. On Windows a reserved page it touches is committed, just as the lifted load on that page would commit it.

**Reads.** On a call it answers, the hook reads guest memory only on pages the game's routine also reads on that call. It batches its copies into spans whose ends the routine reads, so it reads some bytes the routine skips, but it never touches a page the routine would not, so it cannot commit memory or fault where the routine would not. The audit found every hook clean at page level. At byte level the batched copies span gaps: the bounding sphere's 27-byte descriptor copy holds 16 bytes the routine does not read, and rotation's 96-byte object copy spans the 4-byte pads between the matrices' rows, which the routine does not load. Writes match the routine's byte for byte. Check mode's copies of bytes the routine may not read use `host_sys::mem::copy_out`, which commits nothing. Bytes it cannot copy are not compared.

Model box gathers the selected shape, entry and mesh tables by level. When related tables share a page, a fresh snapshot supplies their links. Bounding sphere copies its descriptor from the sphere pointer to the several-spheres flag in one span, reads the index-array pointer only when that flag is set, then the indices and the contiguous sphere array. Both copy the selected matrices into a private palette. When a broad copy fails, the hook reads the fields the call needs one by one. On the game's hosts that happens only at the edge of the guest window. On the stand-in host it also happens where a test leaves padding unmapped. Guest coordinates determine image, range and alias declines. The hook publishes its output and stack residue after the inputs and destinations pass their checks.

Rotation copies both matrices and the control word in a single snapshot, then reads the separate frame word and run-time threshold. The callback writes the full scalar registers, including cleared upper halves, the three spills, and the comparison flags. The two jump sites select the continuation. In check mode the two exit observers compare the full state and the three spills. The lifted continuation runs between the step and the exit in check mode, so the rest of the frame is not compared.

Median nanoseconds per ordinary call on one core, with total CPU below 10% in every retained run. Each measurement interleaves pinned main, the disabled branch site and the native callback. Rotation includes its continuation through return.

| Piece | Main | Off | Native | Decision |
|---|---:|---:|---:|---|
| Model box | 2,737.48 | 2,824.74 | 896.41 | Enabled |
| Bounding sphere | 825.40 | 820.48 | 486.13 | Enabled then; unwired after #2235, wired again on a new kernel ([below](#unwired-since-2235)) |
| Rotation through return | 404.16 | 418.17 | 398.90 | Enabled then; unwired since #2235 |
| Sphere merge | 19.61 | 19.85 | 67.92 | slower (67.92 against 19.61), left unwired |

All three enabled hooks beat main in every run. Main here is the pinned main before #2235. The table gives medians only. The runs' spreads are not recorded here. Rotation's margin is 5.26 ns (1.3%). The earlier direct-read timings were 403.62 ns for model box, 346.31 ns for bounding sphere, 395.64 ns for rotation and 48.52 ns for sphere merge. Guarded reads still cost time on each piece.

The Off column is the branch with the callback disabled, as `HOS_NATIVE_BOUNDS=0` leaves it. Its sites still cost time: 87.26 ns per model box (2,824.74 against 2,737.48) and 14.01 ns per rotation (418.17 against 404.16). Bounding sphere's Off time was within 5 ns of main. The unwired pieces' sites have since left the table and cost nothing.

In the game (2026-12-06), with all three pieces wired, every native area merged and every switch at `check` ran 0 mismatches in child Market and child Kakariko, a few minutes each. The CPU A/B at a 60 fps cap, with process CPU split by side, measured bounds at +0.17%. That is within the A/A noise of about ±1%: the game shows no measurable gain or loss from bounds.

## Unwired since #2235

`main` @ `fe0f4577d` (#2235, `LONGSHOT_FP_NATIVE`) made main's lifted float code much faster. The production-hook timing (2026-12-07: main's object against the release callback with the float-control guard, every side at the game thread's MXCSR for the case's FZ, three interleaved trials of 28 rounds on one core, the same sign in every trial; medians) found two of the three pieces slower than main:

| Piece | Decision |
|---|---|
| Model box | Wired |
| Bounding sphere (`bounds.boundingSphere`) | slower (435.57 against 427.22 ns a call, the production hook against `main` @ `fe0f4577d`'s lift), left unwired; wired again on a new kernel (below) |
| Rotation (`bounds.rotation`) | slower (308.43 against 232.30 ns a call, the production hook against `main` @ `fe0f4577d`'s lift), left unwired |

The four unwired sites (`bounds.rotation` with its zero-angle resume and two check-mode exits) are out of `game/sites/sites.toml`, so the lift places nothing there and pays no site cost. `callbacks` installs only the pieces whose sites the table has, and the counts log only those. The `fake` feature builds rotation's callbacks and kernel for the crate's offline tests, on model box's site ID.

**Bounding sphere, wired again (2026-12-10).** A new kernel (`kernels/bsphere/bounds_bsphere.c`), written by separate implementer sessions from the revised kit alone ([reference](../../../docs/dev/reference/native-bounds/README.md)), is faster than main's lift through the production hook: 305.41 against 421.40 ns a call (main @ `0ffba5481`'s own object of the routine against the branch's lift with the site and the release callback; 320 ordinary inputs on which main, the site off and the callback agree on every observable byte, each answered; MXCSR as a game thread's for the case's FZ; one core; three trials of 28 interleaved rounds, medians, the callback faster than main in every trial; load 6 to 7 %). The site off costs 444.72. The kernel alone, in the kit's paired bench against main's object of the routine: 146.50 against 544.02 ns a call. The kit's check, four seeds of 20,000 cases plus its directed cases at x86-64-v3, v2 and the baseline: 0 mismatches, every outcome the reference's. The revised kit enters the kernel at the game's own float control for the call's FZ (MXCSR `0x9FC0` under FZ, `0x1F80` without), so plain SSE arithmetic flushes as the game does; it requires a decline where an add or subtract gives a result the flush turns into zero, since the routine raises Underflow there.

## The object's bounding sphere

Medians in ns per pass over 400 answered FZ cases. Each trial interleaved main, the branch with the site disabled,
and the branch through its production callback for 28 rounds on one pinned core. Total system CPU stayed below
10% before and through each retained trial. The three arms agreed on each case before timing.

| Piece | Main @ `da57646a1` | Off | On | Trials | CPU range | Decision |
|---|---:|---:|---:|---:|---|---|
| Object sphere | 68.10 | 69.81 | 99.42 | 3 | 0.47–9.55% | slower (99.42 against 68.10), left unwired |

The kernel, hooks and offline tests stay available. `bounds.objectSphere` and `bounds.objectSphereEnd` have no rows
in `game/sites/sites.toml`, so the engine installs neither callback. The
[object-sphere speed round](../../../docs/dev/reference/native-bounds/README.md#object-sphere-speed-round) records
the current kernel's provenance and exact gate.

`bounds.objectSphere` is a `jump` site in the bounds update's object pass (kit `rotloops`): from the store of the
object's new state word to the first step of the viewer walk. It does not overlap rotation's stretch, which lies later
in the same routine; each has its own sites, stock check and counter line. The kernel (`kernels/rotloops/`) takes the
object, the system record, the new state word, the viewer list's end marker and the expected listener method (an image
cell, read in place), and reads guest memory through a view callback: a host pointer straight into the guest window
(`native_hook::mem::host`), null at or below the guest null guard (`0x100000`, as `hook_read`), outside the window, or
on the routine's frame (`[SP, SP + 0x9a0)`), which no record may share. The kernel asks only for spans on pages the
routine reads on that call (its kit's rule, which its offline gate checked page by page), so a direct load commits a
page exactly where the lifted load would.

When it answers, the hook stores the state word, the mark word when the pass stores it, and the routine's working
copies in its frame (the centre and radius in three lane orders and as splats, the reaches, the bias and three
constant words), marks them for the write watch, and sets what the walk reads: the first viewer, the walk's three
counters, and the radius, height reach, margin, a zero and the centre in whole vector registers (upper bits zero). It
leaves NZCV, FPSR and every other register as they are. Before the kernel runs, it declines on the float control, on
patched code, and on a store span (the object's mark-to-state span or the frame's) outside the window or inside the
game image; the kernel declines on the routine's other ways out, the parent lookups, NaNs and infinities, the
flush-to-zero boundary class, a null view, and a read that would see a word the pass stored.

In check mode the jump computes the answer and writes nothing; the translated pass runs. The way out
(`bounds.objectSphereEnd`, installed only in check mode, reached again once a viewer) compares the first arrival after
an answered pass on the same guest context: the registers the rest of the routine reads, whole (the ones the hook sets
and the record pointers and SP that pass through), the callee-saved registers the stretch leaves (x24, x25, the frame
pointer), FPSR, every byte of the frame `[SP, SP + 0x9a0)` and the object's
span from the mark word to the end of the state word, each against its bytes at the jump with the predicted stores
laid over them. A prediction a second pass replaces before its way out is counted as not compared.

## The float control

Model box and rotation call their kernels inside `native_hook::fp::at_default`: MXCSR at its default word (`0x1F80`, the caller's flags kept) for the call, the caller's whole word put back after. The bounding sphere and object sphere kernels use the game's own float control and enter inside `native_hook::fp::at_game_fz`: MXCSR `0x9FC0` (FTZ and DAZ) when the call's FPCR.FZ is set, else `0x1F80`, the caller's flags kept and its word put back after. On a game thread, whose word already follows FZ, that is one `stmxcsr` and a compare, no write; a flag the kernel's own arithmetic raises stays, which no guest state reads. Since `LONGSHOT_FP_NATIVE` (#2235) a game thread's MXCSR follows FPCR.FZ, `0x9FC0` (FTZ and DAZ) while the game runs with FZ. The kernels take FZ as an argument and never set MXCSR themselves (model box only saves and restores it), so without the guard they would compute under a word their offline proofs never entered them at. The guard is one a kernel call, around the whole kernel: model box's meshes and bounding sphere's spheres are looped inside it. Bounding sphere's check-mode replay of a replaced record is a second kernel call, guarded the same way. The guard holds in on and check mode alike, and check mode's lifted run stays outside it, at the thread's word. Rotation's widening of matrix entries into the registers it hands back is Rust outside the kernel, at the thread's word, as the offline rerun at the game thread's word (2026-12-07) ran it. Tests run each hook at `0x9FC0` and at `0x1F80` and find the same answer and bytes, the kernel entered at its proof's word (model box's at the default, bounding sphere's at the call's FZ word), and the caller's word back.

## NaN results

Since `LONGSHOT_FP_NATIVE` (#2235) the lift's add, subtract, multiply, divide, fused multiply-add and square root give x86's NaN bits where they make a NaN (the default NaN `0xFFC00000`, x86's choice between two NaN operands), not the Arm's. Model box therefore declines, with `nan`, a call that would leave a NaN in its output box, the last mesh's box or the last four-lane corners. None of those words is ever a copied input, so every NaN there is an operation's. The kernel decides after computing, from the words it hands back, and the hook stores nothing of a declined call. A NaN met on the way and dropped, such as a NaN corner of an earlier bone that the mesh box never takes, does not decline the call. The vector path never makes one: it answers only inputs within its certified range, and the exact replay decides the rest.

## Working stack and bounding-sphere padding

The model-box speed pass handles pairs of bones and repeats just the meshes that need exact software arithmetic. Before guarded reads, the production hook measured 394 ns per call on the ordinary kit models and 16,720 ns on the mixed replay, against 2,720 and 2,144 ns respectively for pinned main. [Model-box measurements](../../../docs/dev/reference/native-bounds/README.md#model-box-measurements)

When a later bone sphere replaces the record, its last twelve bytes come from the incoming guest stack. A previous model-box call can supply those bytes, even if the two calls have different stack depths. Every answered model box writes its caller’s 96-byte save area. For populated models the kernel supplies the holder, last mesh key, entry and local box addresses, and finished mesh box. The hook also leaves the model, output and frame-local addresses at their specified offsets. A call that transformed a box leaves the last pair of four-lane corners. All gaps keep their incoming bytes.

A bounding-sphere call with a record saves the incoming frame pointer and return address. With two or more spheres, the kernel supplies the last individually placed centre and radius, including the fourth centre lane. The hook writes these twenty bytes and preserves the twelve adjacent bytes. Check mode compares the output record and every byte of the 144-byte working area below the stack top (for model box, the 0x300-byte area), or only the predicted groups when it cannot copy the area. Both kernels decline the FZ round-up class.
