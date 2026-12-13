//! The addresses the callbacks read, by their named locations (the core's `[[location]]` tables: each build's own).

/// A named location's address in this build (the core's `[[location]]` tables, as the lift resolved them): 0 when the
/// build names none, and what needs it declines there.
fn located(name: &str) -> u64 {
    let find = |all: &[(String, u64)]| all.iter().find(|(n, _)| n == name).map_or(0, |(_, a)| *a);
    #[cfg(not(any(test, feature = "fake")))]
    {
        static ALL: std::sync::OnceLock<Vec<(String, u64)>> = std::sync::OnceLock::new();
        find(ALL.get_or_init(host_sys::locations::resolved))
    }
    #[cfg(any(test, feature = "fake"))]
    {
        find(&host_sys::locations::resolved())
    }
}

/// The bending pass: `cloth.bend`'s function, run whole from its callback (check mode, and the rest of a call done in
/// part). (the location cloth.bendPass)
pub(crate) fn bend_fn() -> u64 {
    located("cloth.bendPass")
}
/// The skinned-anchor pass: `cloth.anchor`'s (check mode). (cloth.anchorPass)
pub(crate) fn anchor_fn() -> u64 {
    located("cloth.anchorPass")
}
/// Prepare Matrices: `cloth.matrices`' (check mode). (cloth.matricesPass)
pub(crate) fn pm_fn() -> u64 {
    located("cloth.matricesPass")
}
/// The solver's constants: a pointer the game keeps (`[+0x50]`, `[+0x60]`, `[+0x160]`, `[+0x250]` read at run time).
/// (cloth.constants)
pub(crate) fn table_ptr() -> u64 {
    located("cloth.constants")
}
/// The image's 16-byte lane mask the capsule's and the sphere's contact dispatch read. (cloth.laneMask)
pub(crate) fn cap_mask_const() -> u64 {
    located("cloth.laneMask")
}
/// The image's four 15-entry u16 jump tables of the capsule's mode 0 (0x78 bytes). (cloth.capsuleTables)
pub(crate) fn cap_tables() -> u64 {
    located("cloth.capsuleTables")
}
/// The image's four 15-entry u16 jump tables of the sphere's mode 0 (0x78 bytes). (cloth.sphereTables)
pub(crate) fn sph_tables() -> u64 {
    located("cloth.sphereTables")
}

/// Build e0f3ccfa's values of these, for the tests' stand-in host.
#[cfg(test)]
pub(crate) const E0F3CCFA: [(&str, u64); 7] = [
    ("cloth.bendPass", 0x81c7_f880),
    ("cloth.anchorPass", 0x81c7_bd00),
    ("cloth.matricesPass", 0x81cd_ff40),
    ("cloth.constants", 0x84ca_4680),
    ("cloth.laneMask", 0x83e4_0bc0),
    ("cloth.capsuleTables", 0x83eb_8814),
    ("cloth.sphereTables", 0x83eb_9624),
];
