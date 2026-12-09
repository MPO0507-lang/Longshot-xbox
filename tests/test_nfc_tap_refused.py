"""A tap the menu refuses (its file is no figure's tag) leaves the tag held to the reader as it was.

host/nn_nfp.c hos_nfc_tap loaded the chosen file straight into the held tag's bytes: load_tag clears them and copies the
file in before it checks that it is a figure's NTAG215. A refused file (a .bin of another size, a dump that is no figure's)
was logged as "not an NFC tag's dump" and the tap returned 0, but the held tag was zeros or that file's bytes while the
reader still said a tag was there: the game then read a figure of UID 00..00, and saved the figure's application area
under that UID, not the held figure's. The Switch 2 Pro Controller's reader already reads into a buffer of its own and
copies after the check.

load_tag and hos_nfc_tap are compiled as they are in the source, with stand-ins for the lock, the log and the application
area: a figure's dump is tapped, then a file of 1000 bytes, then a 540-byte dump that is no figure's. Each refused tap
returns 0 and leaves the held tag's bytes, its name and the reader's state as the figure left them; the figure's own tap
looks for its application area under its UID.
python -I -B tests/test_nfc_tap_refused.py   (needs a C compiler)
"""
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))

from srccut import block  # noqa: E402

FIXTURE = r"""
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define NFC_MAX 256
#define TAG_SIZE 540
enum { ST_INIT = 0, ST_SEARCHING = 1, ST_FOUND = 2, ST_REMOVED = 3, ST_MOUNTED = 4, ST_UNAVAILABLE = 5 };
typedef struct {
    char name[128];
    char path[600];
} NfcFile;
typedef int SRWLOCK;
#define AcquireSRWLockExclusive(l) ((void)(l))
#define ReleaseSRWLockExclusive(l) ((void)(l))
static SRWLOCK nfc_lk;
static NfcFile nfc_files[NFC_MAX];
static int nfc_n;
static uint8_t tag[TAG_SIZE];
static char tag_name[128];
static int tag_held;
static int dev_state = ST_INIT;
static int areas_loaded;
static uint8_t area_uid[3];   /* (the UID area_path names the area's file by, as area_load read it) */
static void area_load(void) { areas_loaded++, memcpy(area_uid, tag, 3); }
static void hos_log(const char *fmt, ...) { (void)fmt; }
static FILE *open_utf8(const char *path, const char *mode) { return fopen(path, mode); }
/* CUT */
int main(int argc, char **argv) {
    if (argc < 4) return 2;
    static const char *names[3] = {"Figure", "Too long", "No figure"};
    for (int i = 0; i < 3; i++) {
        snprintf(nfc_files[i].name, sizeof nfc_files[i].name, "%s", names[i]);
        snprintf(nfc_files[i].path, sizeof nfc_files[i].path, "%s", argv[1 + i]);
    }
    nfc_n = 3;
    dev_state = ST_SEARCHING;
    int fails = 0;
    if (hos_nfc_tap(0) != 1 || !tag_held || dev_state != ST_FOUND || memcmp(tag, "\x04\xa1\xb2", 3))
        printf("FAIL: the figure's dump was not held to the reader\n"), fails++;
    if (memcmp(area_uid, "\x04\xa1\xb2", 3)) printf("FAIL: the figure's application area was looked for under another UID\n"), fails++;
    static uint8_t held[TAG_SIZE];
    memcpy(held, tag, TAG_SIZE);
    for (int i = 1; i < 3; i++) {
        if (hos_nfc_tap(i) != 0) printf("FAIL: \"%s\" was taken as a figure's tag\n", names[i]), fails++;
        if (memcmp(tag, held, TAG_SIZE))
            printf("FAIL: \"%s\" refused, the held tag's bytes changed (UID now %02x%02x%02x)\n", names[i], tag[0], tag[1], tag[2]), fails++;
        if (!tag_held || strcmp(tag_name, "Figure") || dev_state != ST_FOUND || areas_loaded != 1)
            printf("FAIL: \"%s\" refused, the reader's state moved\n", names[i]), fails++;
    }
    if (!fails) puts("PASS");
    return fails != 0;
}
"""


def dump(figure):
    """An NTAG215's 540 bytes: UID 04 a1 b2, the capability container of an NTAG215, a model ending in 02 if a figure's."""
    b = bytearray(540)
    b[0:3] = b"\x04\xa1\xb2" if figure else b"\x04\xc3\xd4"
    b[0x0C:0x10] = b"\xf1\x10\xff\xee"
    b[0x54:0x5C] = b"\x01\x02\x03\x04\x05\x06\x07" + (b"\x02" if figure else b"\x00")
    return bytes(b)


class NfcTapRefused(unittest.TestCase):
    def test_a_refused_tap_keeps_the_held_tag(self):
        cc = shutil.which("gcc") or shutil.which("clang")
        if not cc:
            self.skipTest("no C compiler")
        src = (ROOT / "host" / "nn_nfp.c").read_text(encoding="utf-8")
        self.assertIn("#define TAG_SIZE 540", src)
        code = block(src, "static int load_tag(const char *path, uint8_t out[TAG_SIZE]) {") + "\n"
        code += block(src, "int hos_nfc_tap(int index) {") + "\n"
        with tempfile.TemporaryDirectory(prefix="longshot-nfc-tap-") as tmp:
            tmp = Path(tmp)
            files = [tmp / "figure.bin", tmp / "long.bin", tmp / "plain.bin"]
            files[0].write_bytes(dump(True))
            files[1].write_bytes(b"\xab" * 1000)
            files[2].write_bytes(dump(False))
            (tmp / "t.c").write_text(FIXTURE.replace("/* CUT */", code), encoding="utf-8")
            binary = tmp / ("t.exe" if sys.platform == "win32" else "t")
            build = subprocess.run([cc, "-std=gnu11", "-Wall", "-Werror", str(tmp / "t.c"), "-o", str(binary)], text=True, capture_output=True)
            self.assertEqual(build.returncode, 0, build.stderr)
            run = subprocess.run([str(binary), *map(str, files)], text=True, capture_output=True, timeout=30)
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)


if __name__ == "__main__":
    raise SystemExit(unittest.main(verbosity=1))
