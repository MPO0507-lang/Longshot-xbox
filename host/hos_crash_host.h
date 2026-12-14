/* SPDX-License-Identifier: GPL-3.0-or-later */
/* (longshot) The CRASH lines' host part (mkw_glue.c report_crash): the host registers the fault left and the code bytes
   around rip. Linux's crash record keeps no host context (hos_crash_record.c copies Windows' CONTEXT only), so on Linux
   these lines are all a crash keeps of them: with them a fault in lifted code at a raw guest address shows which
   register held the address, and the bytes show the instruction: decode from the "|" (rip) on, as x86's lengths vary
   the bytes before it are only a guess to resync from (`xxd -r -p` then `objdump -D -b binary -m i386:x86-64`); ctx,
   the thread's guest register file (0 on a host thread), says whether the register a store used was it. The bytes are
   usually the lifted game's code (else a library's): like the guest's register rows, these lines stay in the player's
   log (crash::clean::memory_row). Run in the crash handler (on Linux the signal handler): no allocation, no lock, and
   the one read on a page the CPU just fetched from (Longshot maps no execute-only page: win32_posix.c). */
#pragma once
#include <stdint.h>
#include <stdio.h>

enum { HOS_CRASH_AROUND = 16, HOS_CRASH_HOST_LINES = 6, HOS_CRASH_HOST_LINE = 160 };

/* The general registers in Windows' CONTEXT order (rax rcx rdx rbx rsp rbp rsi rdi r8-r15), rip, eflags, and the
   faulting thread's guest context (its Ctx, 0 for none) */
typedef struct { uint64_t gpr[16], rip; uint32_t eflags; uint64_t ctx; } HosCrashHost;

/* The bytes [*from, *to) around rip that can be read without a second fault: up to HOS_CRASH_AROUND on each side, on
   rip's own page only (the faulting instruction was fetched from it: it is mapped, and readable unless execute-only),
   and none when the fault is on that page (a jump to a bad address, or a page that went away; and when a fault without
   an address, an illegal instruction on Linux say, has rip on page 0) */
static inline void hos_crash_code_window(uint64_t rip, uint64_t fault, uint64_t *from, uint64_t *to) {
    const uint64_t page = rip & ~(uint64_t)4095;
    *from = *to = rip;
    if ((fault & ~(uint64_t)4095) == page) return;
    *from = rip - page < HOS_CRASH_AROUND ? page : rip - HOS_CRASH_AROUND;
    *to = page + 4096 - rip < HOS_CRASH_AROUND ? page + 4096 : rip + HOS_CRASH_AROUND;
}

/* The lines into out (each a whole line, without its newline): the registers, then the code of [from, to) (code its
   bytes, from <= rip <= to; no code line when the window is empty). Their count */
static inline int hos_crash_host_lines(const HosCrashHost *h, const uint8_t *code, uint64_t from, uint64_t to,
                                       char out[HOS_CRASH_HOST_LINES][HOS_CRASH_HOST_LINE]) {
    static const char names[16][4] = {"rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi",
                                      "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15"};
    int n = 0;
    for (int i = 0; i < 16; i += 4, n++)
        snprintf(out[n], HOS_CRASH_HOST_LINE, "CRASH: host %-3s %016llx  %-3s %016llx  %-3s %016llx  %-3s %016llx",
                 names[i], (unsigned long long)h->gpr[i], names[i + 1], (unsigned long long)h->gpr[i + 1], names[i + 2],
                 (unsigned long long)h->gpr[i + 2], names[i + 3], (unsigned long long)h->gpr[i + 3]);
    snprintf(out[n++], HOS_CRASH_HOST_LINE, "CRASH: host rip %016llx  eflags %08x  ctx %016llx",
             (unsigned long long)h->rip, (unsigned)h->eflags, (unsigned long long)h->ctx);
    if (!code || from >= to || h->rip < from || h->rip > to) return n;
    int k = snprintf(out[n], HOS_CRASH_HOST_LINE, "CRASH: host code at rip-%u:", (unsigned)(h->rip - from));
    for (uint64_t a = from; a < to && k < HOS_CRASH_HOST_LINE - 6; a++)
        k += snprintf(out[n] + k, (size_t)(HOS_CRASH_HOST_LINE - k), a == h->rip ? " | %02x" : " %02x", code[a - from]);
    return n + 1;
}
