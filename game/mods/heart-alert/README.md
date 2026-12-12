# Low health warning

**Gameplay → Disable low health warning** stops the repeating beep and red flash together. The hearts still glow.
The setting defaults to Off and retains the original key `disable_low_health_audio`.

The mod owns the jump at `player.heartAlert`. Only the pulse takes this path, so the mod never filters other sounds.
The hook reads one boolean, reset on stop. To check it in play, drop to one heart, toggle the setting on and off,
and check the beep, flash and heart meter after each change.
