"""HOS_NATIVE_SYNC_FAST's routing (host/nn_os_sync_native.h) names exactly the nn::os functions of the five kinds whose
objects live in game/crates/hos-sync: mutexes, condition variables, events, semaphores and reader/writer locks.

With the switch on, each kind's objects are on one side for the whole run. A function of one of those kinds left out
of the list would run host/nn_os_sync.c's own object beside the native one of the same address: a SignalEvent overload
added there without its line would signal an event no native waiter sleeps on. A line for a function of another kind
(a queue, a timer, a multi-wait holder) would do the reverse. So, read from the source:

- every HLE in nn_os_sync.c that touches one of the five kinds (by its body: the kind, event_init, sema_init,
  wait_any; a Finalize by the type it takes) has its NAT_<sym> line and its NAT(<sym>) function, and no other has;
- the seven functions other host files call for those kinds (hos.h) are renamed and defined over both ways;
- the form an unrouted function takes (HLE_C) is hos.h's HLE, word for word.

python -I -B tests/test_native_sync_routes.py
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
NATIVE_TYPES = ("MutexType", "ConditionVariableType", "EventType", "LightEventType", "SystemEventType", "SemaphoreType",
                "LightSemaphoreType", "ReaderWriterLockType")
SHARED = ("hos_guest_mutex_lock", "hos_guest_mutex_unlock", "hos_event_signal", "hos_event_init", "hos_system_event_init",
          "hos_system_event_signal", "hos_system_event_clear")


def block(text, start):
    """The braces' block that opens at or after start, through its closing brace"""
    end = text.index("{", start) + 1
    depth = 1
    while depth:
        depth += (text[end] == "{") - (text[end] == "}")
        end += 1
    return text[start:end]


def macro(text, head):
    """A #define's lines after its first, without the continuation marks and the indentation"""
    lines = text[text.index(head):].split("\n")
    body = []
    for line in lines[1:]:
        body.append(line.rstrip("\\").strip())
        if not line.endswith("\\"):
            break
    return body


def native(sym, body):
    """Whether the HLE function sym, with that body, is one of the five kinds'"""
    if re.search(r"\bK_(MUTEX|COND|EVENT|SEMA|RWLOCK)\b|\b(event_init|sema_init|wait_any)\(", body):
        return True
    if re.search(r"\bdrop\(ARG\(0\)\)", body):
        return "SystemEventD2" in sym or any(re.search(r"\d+%sE$" % t, sym) for t in NATIVE_TYPES)
    return False


def main():
    src = (ROOT / "host" / "nn_os_sync.c").read_text(encoding="utf-8")
    top = (ROOT / "host" / "nn_os_sync_native.h").read_text(encoding="utf-8")
    hle = (ROOT / "host" / "nn_os_sync_native_hle.h").read_text(encoding="utf-8")
    bad = []
    want = {m.group(1) for m in re.finditer(r"^HLE\((\w+)\)", src, re.M) if native(m.group(1), block(src, m.start()))}
    routed = set(re.findall(r"^#define NAT_(\w+) ~,$", top, re.M))
    made = set(re.findall(r"^NAT\((\w+)\) \{", hle, re.M))
    for sym in sorted(want - routed):
        bad.append("%s is one of the five kinds' and has no NAT_ line in nn_os_sync_native.h" % sym)
    for sym in sorted(routed - want):
        bad.append("nn_os_sync_native.h routes %s, which is no function of the five kinds in nn_os_sync.c" % sym)
    for sym in sorted(routed ^ made):
        bad.append("%s: a NAT_ line and a NAT() function go together" % sym)
    if len(want) < 60:
        bad.append("only %d functions of the five kinds found in nn_os_sync.c: this check no longer reads it" % len(want))
    for name in SHARED:
        if not re.search(r"^(int|void) %s\(" % name, src, re.M):
            bad.append("nn_os_sync.c no longer defines %s" % name)
        if "#define %s c_%s\n" % (name, name) not in top or "#undef %s\n" % name not in hle:
            bad.append("%s is not renamed for nn_os_sync.c's own definition and put back after it" % name)
        if not re.search(r"^(int|void) %s\([^)]*\) \{\n    (return |if \()native_sync\(\)" % name, hle, re.M):
            bad.append("nn_os_sync_native_hle.h does not define %s over both ways" % name)
    if src.count('#include "nn_os_sync_native.h"') != 1 or src.index('#include "nn_os_sync_native.h"') > src.index("\nHLE("):
        bad.append("nn_os_sync.c includes nn_os_sync_native.h once, before its first HLE")
    if not src.rstrip().endswith("/* (longshot, HOS_NATIVE_SYNC_FAST: the routed functions' other side) */"):
        bad.append("nn_os_sync.c ends with its include of nn_os_sync_native_hle.h")
    if macro((ROOT / "host" / "hos.h").read_text(encoding="utf-8"), "#define HLE(sym)") != macro(top, "#define HLE_C(sym)"):
        bad.append("nn_os_sync_native.h's HLE_C is no longer host/hos.h's HLE: an unrouted function must be as hos.h makes it")
    if bad:
        print("FAIL: HOS_NATIVE_SYNC_FAST's routing\n  " + "\n  ".join(bad))
        return 1
    print("PASS: %d nn::os functions of the five kinds routed, each with its native side; %d shared host functions over "
          "both ways; an unrouted function is hos.h's own" % (len(routed), len(SHARED)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
