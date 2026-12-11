// gpu_clock's negative controls that name the check meant to catch them (cuts.toml: GPU_CLOCK_MUTANT_CATCH, which the
// mutant's cut defines): such a run fails only through caught(), a normal exit after that check failed, which prints the
// line GPU_CLOCK_MUTANT_CAUGHT. Every other end exits 0, which tests/test.py reports as the mutant not caught (its judge
// takes any nonzero status for a catch, a crash too): a crash (a fatal signal, an unhandled exception on Windows,
// std::terminate, abort), an exit or a return from main whatever its status, another check's failure (review F9).
#pragma once
#ifdef GPU_CLOCK_MUTANT_CATCH
#include <csignal>
#include <cstdio>
#include <cstdlib>
#include <exception>
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#else
#include <signal.h>
#endif

namespace gpu_clock_mutant {

// (any end but caught(): 0, the mutant not caught. _Exit: safe in a signal handler, and no exit handler runs again)
[[noreturn]] inline void not_caught(int) { std::_Exit(0); }

// (the check meant to catch the mutant failed: the run's one nonzero end)
[[noreturn]] inline void caught() {
    std::printf("GPU_CLOCK_MUTANT_CAUGHT: %s\n", GPU_CLOCK_MUTANT_CATCH);
    std::fflush(nullptr);
    std::_Exit(1);
}

#ifdef _WIN32
inline LONG WINAPI unhandled(EXCEPTION_POINTERS*) { std::_Exit(0); }
#endif

// (every other end made 0: called before the check's code runs, and again where a test runner put its own handlers in
// their place, as doctest does around each test case)
inline void guard() {
    static const bool exits = [] {
        std::atexit([] {   // (an exit or main's return, whatever its status)
            std::fflush(nullptr);
            std::_Exit(0);
        });
        std::at_quick_exit([] { std::_Exit(0); });
        return true;
    }();
    (void)exits;
    std::set_terminate([] { std::_Exit(0); });
#ifdef _WIN32
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    _set_abort_behavior(0, _WRITE_ABORT_MSG | _CALL_REPORTFAULT);
    SetUnhandledExceptionFilter(unhandled);
    for (int s : {SIGSEGV, SIGFPE, SIGILL, SIGABRT}) std::signal(s, not_caught);
#else
    static char alt[1 << 16];   // (a stack of its own, so that a stack overflow reaches the handler too)
    stack_t st{};
    st.ss_sp = alt;
    st.ss_size = sizeof alt;
    sigaltstack(&st, nullptr);
    struct sigaction sa {};
    sa.sa_handler = not_caught;
    sa.sa_flags = SA_ONSTACK;
    sigemptyset(&sa.sa_mask);
    for (int s : {SIGSEGV, SIGBUS, SIGFPE, SIGILL, SIGABRT}) sigaction(s, &sa, nullptr);
#endif
}

// (before any static object's constructor: the check's and the cut code's)
__attribute__((constructor(101))) static void guard_at_start() { guard(); }

}   // namespace gpu_clock_mutant
#endif
