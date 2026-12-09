"""The romfs index's compare of two names in folded case (compare_folded, host/romfs_index.c) folds only from where the two
names first differ. Opening the index sorts its 186,583 entries by folded name (fold, for hos_romfs_index_case): 3.3
million compares of paths whose neighbours share 41 of their 57 bytes on average, each folding every byte of the shared
part, 73 ms of the 86 ms the open takes, on the main thread at every start before the game runs.

compare_folded is cut from the source and run with a counting stand-in for hos_romfs_fold:
- its sign is the reference's (both names folded whole, then compared as bytes, the shorter first) for random names of
  upper and lower case letters, digits, '/', '.', '_', the bytes between 'Z' and 'a' and bytes past 0x7f, of every
  length to 40, and for pairs that differ in case only or one past the other's end;
- two names sharing a 47-byte prefix fold at most a few bytes, not the whole prefix.
Not checked: the speed of passing the shared bytes 8 at a time (what is counted is the folding). No game required.

python -I -B tests/test_romfs_folded_compare.py [--cc clang]   (default: $CC, else on Windows LONGSHOT_MINGW's clang,
else gcc, clang or cc on PATH)
"""
import argparse
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(Path(__file__).resolve().parent))   # (python -I leaves the check's own folder off the path)
from srccut import block  # noqa: E402
from compiler_command import parse_compiler  # noqa: E402


def compiler(given):
    """--cc, else $CC (a path, or a command with flags, split as tests/compiler_command.py splits it), else the
    configured llvm-mingw's clang (LONGSHOT_MINGW, Windows: run_all.py sets it to the clone's folder), else gcc, clang
    or cc on PATH; a command as a list"""
    for configured in (given, os.environ.get("CC")):
        if configured:
            try:
                command = parse_compiler(configured)
            except ValueError as e:
                raise SystemExit("test_romfs_folded_compare: cannot read the compiler command %r: %s" % (configured, e))
            if not command:
                raise SystemExit("test_romfs_folded_compare: an empty compiler command %r" % configured)
            return command
    mingw = os.environ.get("LONGSHOT_MINGW", "") if os.name == "nt" else ""
    if mingw and os.path.isfile(os.path.join(mingw, "bin", "clang.exe")):
        return [os.path.join(mingw, "bin", "clang.exe")]
    for n in ("gcc", "clang", "cc"):
        if shutil.which(n):
            return [shutil.which(n)]
    raise SystemExit("test_romfs_folded_compare: no C compiler (pass --cc or set CC)")

DRIVER = r'''#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static int fails;
#define CHECK(x) do { if (!(x)) { printf("FAIL line %d: %s\n", __LINE__, #x); fails++; } } while (0)

static long folds;   /* (hos_romfs_fold's calls) */
static int hos_romfs_fold(int c) { folds++; return c >= 'A' && c <= 'Z' ? c + 32 : c; }

/* COMPARE */

static int sign(int x) { return (x > 0) - (x < 0); }
static int reference(const char *a, size_t an, const char *b, size_t bn) {
    for (size_t i = 0; i < an && i < bn; i++) {
        const int x = a[i] >= 'A' && a[i] <= 'Z' ? a[i] + 32 : (unsigned char)a[i];
        const int y = b[i] >= 'A' && b[i] <= 'Z' ? b[i] + 32 : (unsigned char)b[i];
        if (x != y) return x - y;
    }
    return (an > bn) - (an < bn);
}

static uint32_t seed = 12345;
static uint32_t rnd(void) { seed = seed * 1103515245u + 12345u; return seed >> 8; }

int main(void) {
    static const char alphabet[] = "aAbBzZ09/._[\\]^`yY\x80\xff\xc3";
    char a[64], b[64];
    for (int t = 0; t < 200000; t++) {
        const size_t an = rnd() % 41, bn = rnd() % 41, common = rnd() % 41;
        for (size_t i = 0; i < an; i++) a[i] = alphabet[rnd() % (sizeof alphabet - 1)];
        for (size_t i = 0; i < bn; i++) b[i] = i < common && i < an ? a[i] : alphabet[rnd() % (sizeof alphabet - 1)];
        if (t % 3 == 0)   /* (the same letters, some in the other case) */
            for (size_t i = 0; i < bn && i < an; i++) b[i] = (rnd() & 1) && a[i] >= 'a' && a[i] <= 'z' ? (char)(a[i] - 32) : a[i];
        CHECK(sign(compare_folded(a, an, b, bn)) == sign(reference(a, an, b, bn)));
        CHECK(sign(compare_folded(a, an, a, an)) == 0);
    }
    /* (two paths of the romfs's shape: a long shared folder, then the file names) */
    const char *x = "Model/Npc/Village/Character/Texture/Common_Mat_Alb.bntx.zs";
    const char *y = "Model/Npc/Village/Character/Texture/Common_Mat_Nrm.bntx.zs";
    folds = 0;
    CHECK(compare_folded(x, strlen(x), y, strlen(y)) < 0);
    CHECK(folds <= 4);   /* (only the bytes where they differ folded, not the 47 before) */
    if (folds > 4) printf("folded %ld bytes for one compare of two names sharing 47\n", folds);
    folds = 0;
    CHECK(compare_folded(x, strlen(x), x, strlen(x)) == 0 && folds == 0);
    return fails ? 1 : 0;
}
'''


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--cc")
    a = p.parse_args()
    cc = compiler(a.cc)
    src = (ROOT / "host" / "romfs_index.c").read_text(encoding="utf-8")
    compare = block(src, "static int compare_folded(const char *a, size_t an, const char *b, size_t bn) {")
    code = DRIVER.replace("/* COMPARE */", compare)
    with tempfile.TemporaryDirectory(prefix="romfs-fold-") as tmp:
        c, exe = Path(tmp) / "fold.c", Path(tmp) / ("fold.exe" if sys.platform == "win32" else "fold")
        c.write_text(code, encoding="utf-8")
        r = subprocess.run(cc + ["-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function", str(c), "-o",
                            str(exe)], capture_output=True, text=True)
        if r.returncode:
            raise SystemExit("FAIL: the folded compare's fixture does not build:\n" + r.stdout + r.stderr)
        r = subprocess.run([str(exe)], capture_output=True, text=True)
        if r.returncode:
            raise SystemExit("FAIL: the romfs index's folded compare:\n" + r.stdout[-2000:] + r.stderr)
    print("PASS: the romfs index's folded compare orders as the folded names do, folding only where they differ")


if __name__ == "__main__":
    main()
