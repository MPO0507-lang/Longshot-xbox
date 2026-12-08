# Proposal for native equipment and magic APIs

Hyrule HUD Suite ports PixelSage's HUD mods to Longshot. Its carousels use existing HUD and input APIs, `items.held()` reads pouch counts, and `game.flags.text()` reads equipped actor names. The proposal adds the game operations needed to match the native menus and to support Infinite Magic and Full Magic Radiance. [Read-only equipment flags](https://git.magicbean.dev/MagicBeanDev/Longshot/pulls/3473)

## Equipment and Quick Select

| Capability | Contract |
| --- | --- |
| Native eligibility | Query the active choice and eligible owned actors for swords, tunics, shields, arrows and fairy magic. Use native age and context restrictions. For arrows, account for the bow and ammunition. For fairy magic, distinguish eligibility to select a spell from eligibility to cast it. |
| Equip or clear gear | Apply a checked operation through the native equipment setter or clear routine and send the native equipment-change notification. Return the resulting selection or a refusal. |
| Select a native arrow or spell | Use the game's bow or Quick Select assignment operation. Confirming updates the selection and native icon. The selected arrow or spell remains available for the player's next use. |
| Read and change mask state | Expose the assigned actor, whether it is worn, and the native wear eligibility of carried masks. Provide checked assign, clear and toggle-wear operations. These operations preserve pouch ownership, the mask loan and quest progress. A borrowable-list query would be needed if a future drawer shows masks available from the Happy Mask Shop. |

Run mutations on the owning game thread, and recheck eligibility against the current play state at execution time. Reject requests made in stale contexts, during save loads, cutscenes or pause, or after a change of player, age or map. Browsing and cancellation leave selection as it was. Use the resulting native state to refresh the HUD after an accepted request.

`items.nativeSelected` already observes the native selection used by the custom-item integration. Verify whether the arrow and spell assignments pass through that routine and whether its item identifier can be resolved there. Confirming a native item from a script needs a supported call and eligibility checks. [Current custom-item support](https://git.magicbean.dev/MagicBeanDev/Longshot/pulls/2528) · [Native selection site](../../../game/sites/sites.toml)

## Magic meter

| Capability | Contract |
| --- | --- |
| Live meter snapshot | Read current and maximum usable magic, acquired state, and any active refill or consumption transition. Both magic features use the same snapshot. |
| Checked refill | Use the native refill path, or a drain policy with the same observable result, to keep the live meter and HUD in sync. Apply only to an acquired meter in a valid gameplay state. |
| Native full-meter highlight | Enable the full-meter highlight while the meter is acquired, its capacity is positive, and its current value equals capacity. Preserve the game's ordinary activation glow. |

## Public upstream anchors

PixelSage's sources give these main-relative offsets for game update `v131072`, build `E0F3CCFAF50065AE4EA01EB5AEB13B1A45DA3348`. Verify the routine and its arguments before declaring a [Longshot hook site](hooks.md). The bow and spell assignment paths still need investigation.

| Routine or site | Offset | Source |
| --- | --- | --- |
| Native Quick Select list filter | `0x596AF0` | [Armory hook map](https://github.com/pixel-sage-mods/hyrule-armory/blob/main/docs/HOOKS.md) |
| Equip by name, clear and notify | `0xA7ACD0`, `0x33A6A40`, `0x33AC230` | [Masquerade equipment contract](https://github.com/pixel-sage-mods/hyrule-masquerade/blob/main/docs/INTERFACE_CONTRACT.md) |
| Equipped actor and mask visibility | `0xA7A860`, `0x2D04A0` | [Masquerade equipment contract](https://github.com/pixel-sage-mods/hyrule-masquerade/blob/main/docs/INTERFACE_CONTRACT.md) |
| Player update used by Infinite Magic | `0x49D8C0` | [Infinite Magic hook declaration](https://github.com/pixel-sage-mods/hyrule-magic/blob/main/infinite-magic/hsml/native/runtime/mods/infinite-magic/upstream/infinite-magic.json) |
| Full-magic highlight call site and target | `0x2CFE7C` → `0x2D2B70` | [Hyrule Magic hook map](https://github.com/pixel-sage-mods/hyrule-magic/blob/main/docs/HOOKS.md) |

Infinite Magic adapts MelianLuthien's Wayfarer. [Hyrule Magic credits](https://github.com/pixel-sage-mods/hyrule-magic/blob/main/NOTICE.md)

## Acceptance tests

- As child and adult Link, compare the eligible gear to the native menu. Equip and clear eligible gear. Verify that a rejection leaves the native selection as it was and that a successful change also refreshes the HUD.
- Select each arrow type and fairy spell. Verify the resulting native icon, then fire or cast normally. Check ownership, ammunition and casting restrictions, and confirm selecting alone spends neither resource.
- Assign a carried mask, toggle wear, and clear the assignment. Confirm a locked mask is rejected and the native D-pad Up action still works. Check that the loan and trade quest survive a save and reload.
- Queue a change just before pause, load, or a cutscene. Confirm the request is rejected and the controller returns to its normal mapping after release. Test a cancelled carousel session separately.
- Test magic before acquisition, at partial and full charge, and after the meter upgrade. Verify spell and Lens of Truth use, the native activation highlight and the meter after disabling either magic feature.
