# native-hook

Shared runtime support for native areas, including [cloth](../cloth/README.md) and [physics](../physics/README.md).
Areas supply their own layouts, kernels, hooks and log labels. See [hook sites](../../../docs/dev/reference/hooks.md)
for the callback and direct-call forms.

## Main parts

| Module | What it provides |
|---|---|
| `lib.rs` | `Mode` and `read_mode` map an area's switch to lifted (`0`), native (unset or `1`) or check mode (`check`) |
| `regs` | `Regs` copies the registers, writes back X and V, and exposes FZ and the float-mode gate |
| `mem` | Checked 64-bit guest ranges, bounded loads and record scans, image overlap checks and page marks |
| `check` | `Scratch` and `Part` for memory copies and diffs. `seen_diff` compares callee-saved state and FPSR. The area compares its return values |
| `stats` and `declines` | Per-thread counters, totals and bounded log lines for comparisons and decline reasons |
| `fp` | `at_default` enters a kernel with default MXCSR controls, preserves the incoming flags and restores the caller's full word. `at_game_fz` enters at the game's controls for the call's FZ, leaving MXCSR alone when already there |
| `stock` | `Stock` caches the patch check for a callback's code ranges |
| [`include/native_hook.h`](include/native_hook.h) | Inline C helpers for direct-call adapters |

## Reading guest memory in a hook

An answered call may read pages the original routine reads on that call and the always-committed game image.
Writes must match the routine byte for byte. For pages it cannot prove the routine reads, the hook uses a guarded
copy or declines.

- `mem::host` and `mem::span` resolve a range for direct loads on the routine's pages.
- `mem::hook_read(addr, &mut bytes)` copies a span on those pages, including bytes between loads. It declines
  addresses below guest `0x100000` or outside the guest window. On Windows it follows the lift's first-touch
  commitment and protection faults. Linux maps the whole window readable. Use this byte copy for data that
  stays stable during the call, since a concurrent write can tear a value.
- `host_sys::mem::copy_out` is a guarded copy for probes and check-mode snapshots. It fails on inaccessible
  memory without committing pages. On Windows it uses `ReadProcessMemory`.

The stand-in host declines reads of unmapped bytes by default. `fake::set_unmapped_reads_zero(true)` gives
zero-filled reads instead.

## Adapters

The C header provides `nh_gate_open` and `nh_fz` for float control, `nh_range` and `nh_resolver` for the guest
window, `nh_in_image` for output protection, and `nh_mark` for marking the first and last pages of stores.
`nh_default_enter` and `nh_default_leave` apply the same MXCSR control as `fp::at_default`. With
`LONGSHOT_FP_NATIVE`, a game thread with guest FZ set enters with FTZ and DAZ set. Use these helpers for
kernels proven at the default controls that depend on the incoming word.

Build with `NATIVE_HOOK_FAKE` for the stand-in host and the `fake_native_...` symbols. The
[native site form](../../../docs/dev/reference/hooks.md#native-pieces) defines how the lift calls the adapter.

## Patched code runs translated

A callback can use [`Stock::new(spans)`](src/stock.rs) for the routine and the callees its kernel absorbs. `Stock::guarded` also checks a build-time admission condition.
Call `is_stock()` before guest reads. It caches the first answer from `host_sys::info::exefs_overlaps`, using
the patch ranges published at startup from the game module. Patched or unknown ranges require lifted fallback.
The [native site form](../../../docs/dev/reference/hooks.md#native-pieces) checks direct-call eligibility during the lift.

## Used by / uses

Used by cloth for its Rust callbacks and by physics for its Rust callbacks and C adapters.
Uses `host-sys` and `game-sites`.

## Tests

```sh
cargo test -p native-hook
```

The stand-in host tests cover guest ranges at 64 GB and near 2^39, bounded reads, register and float status handling,
comparison failures, patch checks, mode parsing, counts and decline lines.
