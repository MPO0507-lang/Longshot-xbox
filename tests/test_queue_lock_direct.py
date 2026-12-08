"""The replay's queue (dev.queue) is used by one thread at a time (no GPU or game required).

Vulkan requires a queue's external synchronisation: vkQueueSubmit2, vkQueueWaitIdle and vkQueuePresentKHR on one queue from
two threads at once is undefined. Every user of dev.queue takes its lock, dev.present_mu (or holds it from its caller, which
the function's comment says: "dev.present_mu held"). The movie upscale's start-up dispatch (vk_draw.cpp, from pcache_init on
the thread that makes the first pipeline) and FSR 4's warm-up frame (vk_fsr4.cpp, while the start-up screen presents)
submitted and waited without it: with the dispatch repeated on its own thread, 5 starts of 5 lost the device on an RTX 4070
SUPER ("Class 0xc9c0 Subchannel 0x0 Mismatch"), none of 5 with the lock.

This finds every direct vkQueueSubmit2 / vkQueueWaitIdle on dev.queue in gpu/vk and checks that its function takes the lock
before it, holds it by its caller, or is a named exception that runs before any other thread uses the queue.

python -I -B tests/test_queue_lock_direct.py
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
VK = ROOT / "gpu/vk"

CALL = re.compile(r"\b(vkQueueSubmit2|vkQueueWaitIdle|vkQueueSubmit)\s*\(\s*dev\.queue\b")
LOCKED = re.compile(r"(lock_guard|unique_lock|scoped_lock)[^;]*\(\s*dev\.present_mu\s*\)|\bqueue_hold\s*\(\s*\)")
HELD = re.compile(r"dev\.present_mu\s+held|present_mu held")
FUNC = re.compile(r"^[A-Za-z_][\w:<>,\s\*&]*\b[\w:~]+\s*\([^;]*$")
# (files whose direct use runs before any other thread can use the queue: create_device's probes)
EXCEPT = {
    "vk_coopmat.cpp": "the cooperative-matrix probe in create_device: before the swapchain, the replay and any other thread",
}


def enclosing(lines, at):
    """The line where the function holding line `at` starts (a line at column 0 that opens a function), and its comment."""
    for i in range(at, -1, -1):
        line = lines[i]
        if line and not line[0].isspace() and FUNC.match(line) and not line.startswith(("if", "for", "while", "return")):
            j = i - 1
            while j >= 0 and lines[j].lstrip().startswith(("//", "///")):
                j -= 1
            return i, "\n".join(lines[j + 1:i])
    return 0, ""


def check(vk=VK):
    fail = []
    seen = 0
    for path in sorted(vk.glob("*.cpp")):
        lines = path.read_text(encoding="utf-8").splitlines()
        for n, line in enumerate(lines):
            if not CALL.search(line) or line.lstrip().startswith("//"):
                continue
            seen += 1
            if path.name in EXCEPT:
                continue
            start, comment = enclosing(lines, n)
            body = "\n".join(lines[start:n + 1])
            if LOCKED.search(body) or HELD.search(body) or HELD.search(comment):
                continue
            fail.append("%s:%d: %s on the replay's queue without dev.present_mu" % (path.name, n + 1, CALL.search(line).group(1)))
    if seen < 10:
        fail.append("only %d direct uses of dev.queue found: the pattern no longer matches the code" % seen)
    return fail


def main():
    fail = check()
    if fail:
        raise SystemExit("\n".join(fail))
    print("queue lock: every direct use of the replay's queue takes dev.present_mu")


if __name__ == "__main__":
    main()
