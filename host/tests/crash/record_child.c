/* The game's half of the crash record (host/hos_crash_record.c, the real file) for record.cpp: authored guest state; the
   block, its writes, the stop and the builder's read are real. Linux. */
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "hos_crash_record.c"
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/prctl.h>
#include <ucontext.h>
#include <unistd.h>

static uint64_t guest[32];
static _Alignas(16) unsigned char guest_memory[4096];
static char thread_name[48] = "fixture-thread";

static void authored(HosCrashContext *c, int reason) {
    memset(c, 0, sizeof *c);
    c->reason = reason;
    c->thread = thread_name;
    c->code = 0xc0000005u;
    c->guest_base = (uintptr_t)guest_memory;
    c->guest_size = sizeof guest_memory;
    c->guest_registers = guest;
}

/* (host/posix/windows.h's CONTEXT as the game's signal bridge fills it, win32_posix.c context_from: its head, rax to
   r15 in Windows' order and rip as words, then EFlags) */
static struct { uint64_t gpr[16], rip; uint32_t eflags, flags; } host_context;

static void on_segv(int sig, siginfo_t *si, void *uctx) {
    const ucontext_t *uc = (const ucontext_t *)uctx;
    static const int order[16] = {REG_RAX, REG_RCX, REG_RDX, REG_RBX, REG_RSP, REG_RBP, REG_RSI, REG_RDI,
                                  REG_R8,  REG_R9,  REG_R10, REG_R11, REG_R12, REG_R13, REG_R14, REG_R15};
    for (int i = 0; i < 16; i++) host_context.gpr[i] = (uint64_t)uc->uc_mcontext.gregs[order[i]];
    host_context.rip = (uint64_t)uc->uc_mcontext.gregs[REG_RIP];
    host_context.eflags = (uint32_t)uc->uc_mcontext.gregs[REG_EFL];
    HosCrashContext c;
    authored(&c, HOS_CRASH_REASON_SIGNAL);
    c.native_context = &host_context;   /* (as mkw_glue.c record_exception passes the bridge's on Linux) */
    /* (the values handed over, for record.cpp to find in the host file) */
    fprintf(stderr, "[child] handed rip %016llx eflags %08x r12 %016llx rcx %016llx\n",
            (unsigned long long)host_context.rip, host_context.eflags, (unsigned long long)host_context.gpr[12],
            (unsigned long long)host_context.gpr[1]);
    c.signal_number = sig, c.signal_code = si->si_code;
    c.fault_address = (uintptr_t)si->si_addr;
    c.pc = (uintptr_t)uc->uc_mcontext.gregs[REG_RIP];
    c.sp = (uintptr_t)uc->uc_mcontext.gregs[REG_RSP];
    c.fp = (uintptr_t)uc->uc_mcontext.gregs[REG_RBP];
    if (hos_crash_record_write(&c)) fprintf(stderr, "[hos host] CRASH: went on after the builder's read\n");
    signal(sig, SIG_DFL);   /* (the fault comes again and ends the process, with its own signal) */
}

static __attribute__((noinline)) int fatal_here(void) {
    HosCrashContext c;
    authored(&c, HOS_CRASH_REASON_FATAL);
    /* (a context captured where the error was raised, as mkw_glue.c hos_crash_record_fatal passes on Windows: no
       fault's registers, so no host file) */
    host_context.rip = (uint64_t)(uintptr_t)fatal_here;
    c.native_context = &host_context;
    c.pc = (uintptr_t)fatal_here;
    c.sp = (uintptr_t)&c;
    c.fp = (uintptr_t)__builtin_frame_address(0);
    return hos_crash_record_write(&c);
}

int child_main(int argc, char **argv) {
    if (argc < 2) return 2;
    const char *mode = argv[1];
    for (unsigned i = 0; i < 32; ++i) guest[i] = 0x1000 + i;
    guest[29] = 0x100, guest[30] = 0x80005678, guest[31] = 0x80;
    const uint64_t frames[] = {0x120, 0x80001234, 0, 0x80009abc};
    memcpy(guest_memory + 0x100, frames, sizeof frames);
    if (!strcmp(mode, "private")) snprintf(thread_name, sizeof thread_name, "%s", getenv("USER") ? getenv("USER") : "");
    hos_crash_record_start("fixture-v1-g1234");
    fprintf(stderr, "[hos host] longshot fixture-v1-g1234\n[hos host] run_id: %s\n", hos_report_run_id());
    if (!strcmp(mode, "return")) return 0;                       /* (atexit: a clean end) */
    if (!strcmp(mode, "clean-code")) { hos_crash_clean_end(); _exit(1); }
    if (!strcmp(mode, "killed")) raise(SIGKILL);
    if (!strcmp(mode, "quit")) { hos_crash_quit_asked(); raise(SIGKILL); }
    if (!strcmp(mode, "fatal") || !strcmp(mode, "private")) {
        const int won = fatal_here();
        const int again = fatal_here();   /* (a second fault never writes over the first) */
        fprintf(stderr, "[hos host] FATAL: went on (%d %d)\n", won, again);
        _exit(3);
    }
    if (!strcmp(mode, "bad-pointers")) {
        HosCrashContext c;
        authored(&c, HOS_CRASH_REASON_FATAL);
        c.thread = (const char *)8, c.guest_registers = (const uint64_t *)8;
        c.pc = (uintptr_t)child_main, c.sp = (uintptr_t)&c, c.fp = (uintptr_t)__builtin_frame_address(0);
        hos_crash_record_write(&c);
        _exit(3);
    }
    if (!strcmp(mode, "segv")) {
        struct sigaction sa;
        memset(&sa, 0, sizeof sa);
        sa.sa_sigaction = on_segv;
        sa.sa_flags = SA_SIGINFO;
        sigaction(SIGSEGV, &sa, NULL);
        *(volatile int *)(uintptr_t)0x40 = 1;
    }
    return 2;
}
