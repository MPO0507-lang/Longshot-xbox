# ReShade FX

The standalone ReShade FX parser, preprocessor and SPIR-V generator from
<https://github.com/crosire/reshade/tree/7bf9de8b33bcc76c3177007e65d73c72dd0f34c0/source>.
The selected files are upstream copies under BSD-3-Clause (see `LICENSE.md`), with two macOS patches:
`effect_symbol_table.cpp` takes `alloca` from `<alloca.h>`, and `effect_lexer.cpp` reads a float literal
with `strtof_l` in the C locale, as macOS's libc++ has the floating-point `std::from_chars` only from macOS 26.

Longshot supplies its restricted include resolver outside this directory. The ReShade runtime,
injector, overlay and other shader backends are outside this source subset.

tree-sha256: b62ece3e71a80bf967c1b4a80beeac6383ca152b7a970f8319f443d770d3dd3c
