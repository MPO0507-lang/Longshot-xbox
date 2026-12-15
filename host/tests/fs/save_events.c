/* Observe the storage notifications from a progress file close. Restoration clears failed on success. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define HOS_FS_PATH 128
typedef void Ctx;
typedef struct { int writers, failed; } SaveNote;
typedef struct { int handles, writers; const char *committed; } Save;
typedef struct {
    int rom, h, writable, progress, caption, written, spoiled;
    Save *save;
    const char *relative, *path;
} Handle;
static SaveNote note;
static int writes_open, progress_writers, event, closed_ok;
#define hos_romfs_file_close(a) ((void)0)
#define CloseHandle(a) closed_ok
#define AcquireSRWLockShared(a) ((void)0)
#define ReleaseSRWLockShared(a) ((void)0)
static const char save_root[] = "user/save";
#define save_note(a,b,c) (&note)
#define save_join(a,b,c) 0
#define slot_closed(a,b,c) ((void)0)
#define host_path(a,b,c,d) 0
#define hos_log(...) ((void)0)
#define fs_trace() 0
#define free_handle(a) ((void)0)
#define AcquireSRWLockExclusive(a) ((void)0)
#define ReleaseSRWLockExclusive(a) ((void)0)
static int save_restore(Save *s, SaveNote *n) { n->failed = 0; return 1; }
static void game_save_note(int kind, const char *rel) {
    event = strcmp(rel, "slot_02/progress.sav") ? -1 : event * 10 + kind;
}
static int delete_ok;
#define save_busy(a,b) 0
#define save_remember_deleted(a,b,c) 1
#define save_free_notes(a) ((void)0)
#define save_keep_deleted(a,b) ((void)0)
#define save_changed(a,b,c,d) ((void)0)
#define DeleteFileA(path) delete_ok
#define RET(x) ((void)0)
typedef long long LONGLONG;
typedef struct { LONGLONG QuadPart; } LARGE_INTEGER;
#define ARG(n) 0
#define wrote_now() ((void)0)
#define SetFilePointerEx(a,b,c,d) 1
#define SetEndOfFile(a) 1
#include "cut/fs_save_events.inc"

static int replace_progress(void) {
    Save save = {0};
    const char *file = "slot_02/progress.sav";
    Handle h = {0};
    h.save = &save;
    h.relative = file;
    event = 0;
    fs_set_file_size(NULL, &h);
    if (event != 8) {
        fprintf(stderr, "truncation: expected conditional discard 8, got %d\n", event);
        return 1;
    }
    return 0;
}
static int delete_progress(void) {
    Save save = {0};
    const char *file = "slot_02/progress.sav";
    event = 0;
    delete_ok = 0;
    fs_delete_file(NULL, "work", &save, file);
    if (event) return 1;
    delete_ok = 1;
    fs_delete_file(NULL, "work", &save, file);
    if (event == 8) return 0;
    fprintf(stderr, "deletion: expected conditional discard 8, got %d\n", event);
    return 1;
}

static int check(const char *name, int direct, int written, int failed, int closed, int want) {
    Save save = {1, 1, "committed"};
    Handle *h = calloc(1, sizeof *h);
    h->save = direct ? NULL : &save;
    char relative[HOS_FS_PATH] = "";
    if (direct) direct_save_file(direct == 2 ? "user/save2/slot_02/progress.sav" : "user\\save\\slot_02/progress.sav", relative);
    h->relative = direct ? relative : "slot_02/progress.sav";
    h->writable = h->progress = writes_open = progress_writers = 1;
    h->written = written;
    h->spoiled = failed;
    note = (SaveNote){1, failed};
    closed_ok = closed;
    event = 0;
    fs_close_file(NULL, h);
    if (event == want) return 0;
    fprintf(stderr, "%s: expected event %d, got %d\n", name, want, event);
    return 1;
}

int main(void) {
    int errors = check("staged", 0, 1, 0, 1, 2);
    errors += check("restored", 0, 1, 1, 1, 6);
    errors += check("close failed", 0, 1, 0, 0, 6);
    errors += check("no bytes", 0, 0, 0, 1, 0);
    errors += check("in place", 1, 1, 0, 1, 7);
    errors += check("in place failed", 1, 1, 1, 1, 6);
    errors += check("in place close failed", 1, 1, 0, 0, 6);
    errors += check("in place empty", 1, 0, 0, 1, 0);
    errors += check("other mount", 2, 1, 0, 1, 0);
    errors += delete_progress();
    errors += replace_progress();
    return errors != 0;
}
