// (longshot, macOS) Forced into ReShade's FX compiler units (build-compile plan.rs, macOS only). Apple's libc++ marks
// std::from_chars for floating point available only from macOS 26 (the system library before it has none), and the lexer
// reads float literals with it. Here, after <charconv>, std::from_chars is named ls_from_chars: integers go to the
// library's own, floats and doubles to strtof/strtod over a NUL-ended copy (a literal is short), with from_chars' result.
#pragma once
#include <cerrno>
#include <charconv>
#include <cstdlib>
#include <cstring>
#include <system_error>
#include <type_traits>

namespace std {
template <class T>
inline from_chars_result ls_from_chars(const char* first, const char* last, T& value, int base = 10) {
    if constexpr (is_integral_v<T>) {
        return from_chars(first, last, value, base);
    } else {
        (void)base;
        char buf[128];
        const size_t n = static_cast<size_t>(last - first) < sizeof buf - 1 ? static_cast<size_t>(last - first) : sizeof buf - 1;
        memcpy(buf, first, n);
        buf[n] = 0;
        char* end = nullptr;
        errno = 0;
        const T v = is_same_v<T, float> ? static_cast<T>(strtof(buf, &end)) : static_cast<T>(strtod(buf, &end));
        if (end == buf) return {first, errc::invalid_argument};
        if (errno == ERANGE) return {first + (end - buf), errc::result_out_of_range};
        value = v;
        return {first + (end - buf), errc{}};
    }
}
}   // namespace std
#define from_chars ls_from_chars
