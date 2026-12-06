/* Compile the Windows first-touch handler as C, with the real guest address mapping. */
#include "hos.h"
#include <stdlib.h>

uint8_t *a64_dirty_at, *a64_gpu_pages_at; /* Unused by reads. */

#ifdef _WIN32
#include <windows.h>
void hos_log(const char *fmt, ...) { (void)fmt; }
void hos_out_of_memory(int wait) { (void)wait; abort(); }
#include "cut/hook_read_touch.inc"

void *hook_read_install_handler(void) {
    return AddVectoredExceptionHandler(1, commit_on_touch);
}
#endif
