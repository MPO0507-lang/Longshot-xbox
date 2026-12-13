# Fluid effects (`system/fluid-effects`)

This built-in mod owns two switches in the **Detail** section of the **Graphics** tab, between **View Distance & Vegetation** and **Volumetric Fog**. Both default to Off and are saved in the profile’s `settings.toml`.

- `fluid_simulation_off` stops the game’s fluid manager. That stops the fluid effects on the original simulated turf and ground mist.
- `ground_mist_off` hides the low ground mist. Its simulation and the original simulated turf keep running.

`FluidEffects` in `src/lib.rs` resolves the effects root and fluid manager class through the build’s named locations. It checks the manager’s type before applying or clearing the simulation switch at frame acquire through the mod API. Hide ground mist registers all mist program keys as one `gfx().skip_draws()` batch and retries while the table lacks room. Clearing the switch releases the hooks.

## Tests

`cargo test -p sysmod-fluid-effects` checks the saved defaults, missing locations, stop and resume with fake game memory, and recovery after hook capacity returns. On Windows, run Cargo through `python -I scripts/dev.py cargo -- test -p sysmod-fluid-effects`.
