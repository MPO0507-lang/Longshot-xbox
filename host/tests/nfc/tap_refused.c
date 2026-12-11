/* A tap the menu refuses (host/nn_nfp.c hos_nfc_tap, cut): its file is no figure's tag (a .bin of another size, a dump that is
   no figure's). load_tag loaded the file straight into the held tag's bytes, so a refused tap left zeros or that file's bytes
   under a reader that still said a tag was there, and the game saved the figure's application area under another UID. Now
   each refused tap returns 0 and leaves the held tag's bytes, its name and the reader's state as the figure left them; the
   figure's own tap looks for its application area under its UID. Made-up dumps, written to the working folder and removed. */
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
static uint8_t area_uid[8];   /* (tag[0..7] as area_load saw them) */
static void area_load(void) { areas_loaded++, memcpy(area_uid, tag, 8); }
static void hos_log(const char *fmt, ...) { (void)fmt; }
static FILE *open_utf8(const char *path, const char *mode) { return fopen(path, mode); }
#include "cut/nfc_tap.inc"

/* An NTAG215's 540 bytes: a UID, the capability container, a model ending in 02 if a figure's, bytes of its own to the end */
static void dump(uint8_t b[TAG_SIZE], int figure) {
    for (int i = 0; i < TAG_SIZE; i++) b[i] = (uint8_t)(i * 7 + (figure ? 3 : 5));
    memcpy(b, figure ? "\x04\xa1\xb2\x95\x11\x22\x33\x44" : "\x04\xc3\xd4\x93\x55\x66\x77\x88", 8);
    memcpy(b + 0x0c, "\xf1\x10\xff\xee", 4);
    memcpy(b + 0x54, "\x01\x02\x03\x04\x05\x06\x07", 7);
    b[0x5b] = figure ? 0x02 : 0x00;
}
static int write_file(const char *path, const uint8_t *b, size_t n) {
    FILE *f = fopen(path, "wb");
    if (!f) return 0;
    const size_t w = fwrite(b, 1, n, f);
    return fclose(f) == 0 && w == n;
}
int main(void) {
    static const char *names[3] = {"Figure", "Too long", "No figure"};
    static const char *files[3] = {"ls_nfc_figure.bin", "ls_nfc_long.bin", "ls_nfc_plain.bin"};
    static uint8_t figure[TAG_SIZE], plain[TAG_SIZE], big[1000], held[TAG_SIZE];
    dump(figure, 1);
    dump(plain, 0);
    memset(big, 0xab, sizeof big);
    if (!write_file(files[0], figure, TAG_SIZE) || !write_file(files[1], big, sizeof big) ||
        !write_file(files[2], plain, TAG_SIZE)) {
        puts("could not write the dumps");
        return 2;
    }
    for (int i = 0; i < 3; i++) {
        snprintf(nfc_files[i].name, sizeof nfc_files[i].name, "%s", names[i]);
        snprintf(nfc_files[i].path, sizeof nfc_files[i].path, "%s", files[i]);
    }
    nfc_n = 3;
    dev_state = ST_SEARCHING;
    int fails = 0;
    if (hos_nfc_tap(0) != 1 || !tag_held || dev_state != ST_FOUND || memcmp(tag, figure, TAG_SIZE))
        printf("FAIL: the figure's dump was not held to the reader whole\n"), fails++;
    if (memcmp(area_uid, figure, 8)) printf("FAIL: the figure's application area was looked for under another UID\n"), fails++;
    memcpy(held, tag, TAG_SIZE);
    for (int i = 1; i < 3; i++) {
        if (hos_nfc_tap(i) != 0) printf("FAIL: \"%s\" was taken as a figure's tag\n", names[i]), fails++;
        if (memcmp(tag, held, TAG_SIZE))
            printf("FAIL: \"%s\" refused, the held tag's bytes changed (UID now %02x%02x%02x)\n", names[i], tag[0], tag[1],
                   tag[2]), fails++;
        if (!tag_held || strcmp(tag_name, "Figure") || dev_state != ST_FOUND || areas_loaded != 1)
            printf("FAIL: \"%s\" refused, the reader's state moved\n", names[i]), fails++;
    }
    for (int i = 0; i < 3; i++) remove(files[i]);
    if (!fails) puts("PASS");
    return fails != 0;
}
