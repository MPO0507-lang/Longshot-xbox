# The brief of the session that rewrote the neighbour's kernel for speed

The complete prompt the implementer received on 2026-12-09 (`crowd_agent.c` in this repository), with its local paths
shortened. It worked from `SPEC.md`, `INTERFACE.md`, the header and the check's output alone.

---

# Neighbour routine speed revision

Write `crowd_agent` in `crowd_kernels.c` in its run folder. The capsule and choice routines have their own implementations. This run needs only the neighbour entry point. Allow one hour and report the best verified result.

Your sources are `SPEC.md`, `INTERFACE.md` and `crowd_kernels.h` in the kit's folder, plus the output of the check below. Use your own structure and names. Read only those three kit files and your own candidate. Run the check without inspecting its sources, generated work folder, game files, other implementations, repositories, history or the web.

Follow section 2 of the spec and the shared definitions it uses (section 0; in 0.4, "The neighbour's float environment"). Match the return value and every stored byte on both CPU targets (x86-64-v3 and plain x86-64).

**The float environment at entry.** The caller sets the host's float control from the call's FZ flag (MXCSR control bits `0x1f80`, or `0x9fc0` with FZ) and restores its own on return. Use ordinary host scalar or vector arithmetic with the specified grouping and rounding, one host operation per operation of the spec, no fused multiply-add. With FZ set, operands and results flush in hardware: do not emulate flushing per operation and do not set MXCSR yourself. Observe the smallest-normal boundary the spec names. The exception flags are whatever the caller's thread had: any of the six may already be set when you are entered, and most calls in the game arrive that way. Never decline because of a flag you did not raise. The check enters you with every flag combination and counts such a decline as a failure.

**NaNs.** You may decline a call that would store a NaN, whether it arose in arithmetic or came from an input. You may complete the outputs with plain arithmetic, stage them and test them once at the end. On decline, write nothing: the translated code runs the whole call. If you answer, every bit of a NaN counts. A NaN in a discarded lane occurs in ordinary geometry and is not a reason to decline.

**Plain calls must be answered.** The older tiny-value declines stay allowed where you cannot be exact otherwise, but a decline of ordinary geometry whose results hold no NaN fails the check.

**Speed requirement.** The x86-64-v3 kernel alone must take at most 75% of the pinned main lift's time on the same cases. The kit measured 218.5 ns per call for main at `0ffba5481`, giving a target of about 164 ns. The bench reports the limit from its paired run. The stretch goal is twice the lift's speed, about 109 ns. Main's lift does each float operation as one host instruction with no checks, so matching it takes the same freedom: no per-operation tests, the resolver asked once per range, the 32 groups of four candidates evaluated several lanes at a time while each lane keeps its order of operations.

Run these commands in PowerShell from your run folder. They put all generated work in its `work` subfolder.

    $py = '<the kit's Python>'
    $check = '<the kit>\check.py'
    & $py -IB $check .\crowd_kernels.c --routines agent --work .\work --show 0
    & $py -IB $check .\crowd_kernels.c --routines agent --work .\work --bench --no-exact

For a quick exactness run, add `--seeds 11 --cases 2000` to the first command (`--show 3` prints the first mismatches with their inputs). For completion, run the four default seeds of 20,000 cases with both builds. Report exactness, answered and declined counts, plain declines, declines with a NaN result, both median times, and whether you met the required and stretch targets. Keep case data local.
