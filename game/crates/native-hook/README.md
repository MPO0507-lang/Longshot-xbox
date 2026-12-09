# native-hook

What a native area's hooks share. A native area runs pieces of the game's code on host kernels that give the game's
results bit for bit, from engine callbacks on hook sites ([hook sites](../../../docs/dev/reference/hooks.md)); the
cloth (`HOS_NATIVE_CLOTH`, [native-cloth](../../../docs/dev/reference/native-cloth/README.md)) is the first. Around its
kernels every such area needs the same few things; they are here, and the area's crate keeps only what is its own: its
layouts, its pieces and their names in the log, its kernels and their FFI, its hooks.

The crate holds no kernel, no site and no address of the game's, and logs no words of its own: the lines' heads and the
pieces' names are the area's.

## What it gives an area

| Module | What |
|---|---|
| `lib.rs` | `Mode` and `read_mode(switch)`: an area's switch (`=0` lifted, unset or `1` native, `check` both compared), by the switches' one rule (`switch_on`, `value_on`) |
| `regs` | `Regs`: the registers at the site, copied out (`Regs::of`, or `load` from a raw context) and put back (`put`, `store`: X and V only); the float status: FPCR.FZ (`fz`), the float-mode gate (`fpcr_plain`: FPCR at its default but FZ), FPSR never written: the lift raises no cumulative flag, so a kernel is told every one is set already (`FPSR_FLAGS`) and what it reports is dropped, the cloth's rule |
| `mem` | Guest memory checked by the host's range check alone (`host`, `span`), 64-bit addresses kept whole; `Span`'s loads checked against the range resolved; u16 scans of records checked once (`record_u16s`, `u16_span`, `top_u16`); `overlaps`; `mark` for the renderer's write watch |
| `check` | Check mode: a thread's `Scratch` for the copies, a `Part` (a region the call writes and its copy: `Part::copy`, `diff`, `diff_records`), and the registers a caller can see compared (`seen_diff`: x19-x29, SP, the low halves of v8-v15, the v registers in its mask whole, FPSR, but not x0-x18 or NZCV: an integer result is the area's to compare; `kept_diff`: the x and v registers in its masks, FPSR, but not NZCV, which `store` does not hand back either), each difference in words |
| `stats` | The counts: `Totals` (a `static`) and `Local` (a `thread_local!`), `P` pieces by `S` counts, the thread's table into the totals every 256 calls, the log's line at most every 10 s (`log_due`), the first mismatch said once (`first_report`); `Lines` packs an area's line of whole parts under the logger's limit |
| `fp` | The host's float control around a kernel: `at_default` runs it at MXCSR's default word (the caller's flags kept), the word an area's offline proofs entered their kernels at, and puts the caller's word back. Since `LONGSHOT_FP_NATIVE` (#2235) a game thread's MXCSR follows FPCR.FZ (FTZ and DAZ with FZ), so without it a kernel that leaves the control bits as it finds them computes under a word its proof never had; `mxcsr`, `set_mxcsr` |
| `mem::in_image` | Whether a range meets the game's loaded image (every module's span, or the main module): what a whole function's outputs stay out of |
| `include/native_hook.h` | The adapters' C ([below](#adapters)): the gate, the window check, the image test, the page marks, MXCSR at a kernel's word, all inline; `NATIVE_HOOK_FAKE` builds an adapter over the stand-in host (`fake_c`) |
| `declines` | Why records run lifted: a `Table` a piece, each declined call put down to one reason (`Why`: what, and how it was found), the reasons by records in at most two lines |

## Reading guest memory in a hook

**The rule every hook keeps.** On a call it answers, a hook reads guest memory only on pages (4 KiB) the game's routine
also reads on that call, or inside the game image (committed when the game starts, never decommitted). It may copy
whole spans whose ends the routine reads, so it can read some bytes the routine skips, but it never touches a page the
routine would not, so it cannot commit memory, touch a guard page or fault where the routine would not. Reads leave
nothing the game can observe. Writes match the routine's byte for byte: the bytes it writes, with its values. Where a
hook cannot know in advance that the routine reads a page on that call, it uses a guarded read (`copy_out`, below) or
declines the call.

The ways to read, in those terms:

- `mem::host`, `mem::span`: a host pointer to a resolved range, whose loads go straight to the pages; for ranges on
  pages the routine reads on that call.
- `mem::hook_read`: a plain copy of a span on pages the routine reads on that call; the span may include bytes the
  routine skips between or beside the ones it loads.
- `host_sys::mem::copy_out`: a guarded copy for a page the hook cannot know the routine reads on that call (a probe
  ahead of the routine, check mode's snapshots; the mod API reads this way too): it fails instead of faulting and never
  commits a page. On Windows it is a system call (`ReadProcessMemory`), so it costs more than a plain copy.
- The game image (`host_sys::info::main_image`, `image_span`): always committed, so a hook may read in it on any call.

`mem::hook_read(addr, &mut bytes)` copies guest bytes from pages the replaced routine reads on that call. What it
guarantees:

- It returns `false`, copying nothing, when the start is below guest `0x100000` or any byte is outside the guest window
  (an empty read checks its start the same). The hook declines then, and the lift makes the access.
- Otherwise it copies and returns `true`. On Windows a reserved or decommitted page is committed on touch
  (`commit_on_touch` takes the faulting address whatever code made the load) and reads as zeros, as it does for the
  lifted load (on a page the routine reads, the routine's own load would commit it the same); Linux maps the whole
  window readable. A concurrent decommit races the copy as it races the lifted load.
  A real protection fault, or a commit that fails, is raised as it would be for the lift. Write-watched pages read the
  same either way, renderer-imported pages keep their backing, and guest stacks are ordinary guest pages
  (`stack_on_touch` guards the host's native stacks, which are outside the window).
- It is a byte copy (`memcpy`) and nothing more: no width is read in one load, and it orders nothing against other
  threads. A value another thread stores during the call can be torn, where the lifted routine's aligned load would
  not be. Use it for data no other thread writes while the routine runs.

The cloth does not use `hook_read`: its hooks read through `Span`s (`span`, resolved once a call). Its callers are
the areas after it.

On the stand-in host (`host-sys`'s `fake`), a range with any byte nothing maps is declined, so a test sees a read of
memory it never set up; `fake::set_unmapped_reads_zero(true)` gives the host's zeros instead.

## Adapters

A piece whose site row is a native one (`native = "<area>"`, [native pieces](../../../docs/dev/reference/hooks.md#native-pieces))
is called by the lift directly: its function is a thin wrapper that reads the area's byte (`hos_native_<area>`: 0 off,
1 on, 2 check) and jumps to the piece's adapter, `void native_<area>_<piece>(Ctx *, A64Fn body)`, or its check
entry, `void native_check_<area>_<piece>(Ctx *, A64Fn body)`, with the function's own body, which the adapter runs
itself when it declines (else to the body). No trampoline, no
`SiteCx`, no Rust between the wrapper and the kernel on the plain path: an adapter is C over `include/native_hook.h`,
which holds what an adapter asks per call, inline:

- `nh_gate_open`, `nh_fz`: the float-mode gate and FZ, as `regs` has them;
- `nh_range`, `nh_resolver`: a range wholly in the guest window (`host/hos.h`'s `hos_guest_range`), and the resolver a
  kernel is given;
- `nh_in_image`: an output outside the game's loaded image (`mem::in_image`'s test, over the same globals);
- `nh_mark`: the pages of a store's first and last byte marked, as a lifted store marks its own (`A64_MARK`, through
  the runtime's pointers to the marks);
- `nh_default_enter`, `nh_default_leave`: `fp::at_default`, for a kernel proven at MXCSR's default word.

What the build decided is never asked again: the game build (the row's `builds.<id>`), the ExeFS patches over the
piece's code ([below](#patched-code-runs-translated)), and the switch (the byte). The plain path keeps no counts; the
check entry does, as a site's check mode does (`check`, `stats`, `declines`). An area builds its adapters twice: for
the game, and with `NATIVE_HOOK_FAKE` over the stand-in host (`fake_c`), its symbols `fake_native_...`, for its
game-free tests (each adapter held to the area's own hook behind a site's callback) and its offline proofs.

## Patched code runs translated

A mod's ExeFS patch can change an instruction anywhere in a routine, not only at a site's signature or guards, and
the build takes it. A kernel answers with the stock routine's behaviour, so a hook answers only where no patch of the
build writes a byte of the code it stands in for: the routine, and every routine it calls that the kernel does not
call back through the game. `host_sys::info::exefs_overlaps` says so (`Some(false)`) from the offsets the build's
patches write, which the game module holds beside the code they describe (the lift's `gen/image.c`, from the image's
`patch_ranges`: game-files' `write_ranges`), never a file of the game folder another build's could stand in for after
a rollback or a stopped install; `Some(true)` (patched) or `None` (a module that does not say, or a host that cannot
tell) leaves the call to the translation. The ranges are published once at the game's start (`longshot-game`'s
`switches::apply`, after the hooks are installed and before the first guest instruction), so a piece asks on its
first call and keeps the answer: a [`Stock`](src/stock.rs) a piece, `Stock::new(spans)`, and `is_stock()` before any
guest memory is read. A piece found patched counts its calls as declined, with the reason.

A native piece the lift calls directly asks nothing of this at run time: the lift writes its wrapper only where no
patch of the build writes a byte of its function or of any function it reaches by a direct call or a tail call (from
the same `patch_ranges`, in the image the lift reads), and where none of them calls through a register; else the
function is lifted as it would be without the row (`builder/crates/edits/src/native.rs`).

## How cloth uses it

`game/crates/cloth` keeps its module names (`regs`, `mem`, `check`, `stats`, `declines`) and takes the general parts
from here:

- `regs.rs` and most of `mem.rs` are re-exports; `mem.rs` keeps the cloth's records of particle slots (`Records`,
  `BATCH_AT`);
- `check.rs` keeps the scratch's size (`SPAN`), its `Copies` (two regions, or the particle slots the records name),
  the pending answer at a loop's way out, and the compare's counting;
- `stats.rs` keeps the passes (`Pass`: names, capture names), the counts (`S`) and the words of its lines over a
  `Totals<14, 10>` and a `Local<14, 10>`;
- `declines.rs` keeps its switches (`HOS_CLOTH_DECLINES`, `HOS_CLOTH_CAPTURE`), the noted reason (a thread-local
  `Noted`), and the capture file, over a `Table` a pass.

An area's own copy of a module is a copy of its file here: nothing in it names another module of the crate but
`regs` (in `check`).

## Tests

```
cargo test -p native-hook
```

On the stand-in host (`host-sys`'s `fake`), game-free: guest ranges at 64 GB and just below the window's top (2^39)
in and out of range, the loads and scans past their span, FPSR, FPCR and NZCV left as the site had them, the
float-mode gate, the callee-saved compare
catching each changed register, check mode's copy catching a changed byte, the counts and their line, the declines'
reasons and lines, the mode's switch.
