# Proposal for native equipment and magic APIs

Hyrule HUD Suite, a port of PixelSage's HUD mods, is the first use case for these APIs. The same operations should work for an accessible equipment menu, a read-only inventory tracker, or a magic HUD. Mods use the existing HUD and input APIs to implement their own layout, bindings and carousel behaviour.

## Public API boundary

- Use game actor IDs and named equipment or item slots supported by the build. Keep each slot's native eligibility rules and the build-specific hook addresses inside Longshot.
- Expose read queries and checked mutations as independently detectable features. Give mutations the relevant write permission, so a tracker can read state without permission to change it. Distinguish an empty slot from unavailable game state or an unsupported feature. [Longshot feature detection and permissions](../../modding/api-guide.md)
- Reuse `items.held()` for pouch counts, `game.flags.text()` for equipped actor names, and `game.flags.get("PlayerStatus.IsActiveHeadArmor")` for native mask wear state. A typed equipment snapshot can include those values if it reads from the same existing services. [Read-only equipment flags](https://git.magicbean.dev/MagicBeanDev/Longshot/pulls/3473)

## Equipment and Quick Select

| Capability | Contract |
| --- | --- |
| Native eligibility | Query the current selection and eligibility of specific actors for a supported slot. Distinguish eligibility to select from readiness to use where the native game treats them separately. Apply native age and context restrictions. Examples include bow and ammunition checks for arrows and casting restrictions for spells. |
| Equip or clear a slot | Set a supported slot to an eligible actor, or clear it where the native game permits. Run the native change and its notification. Report the resulting selection or a refusal. Setting the current value again leaves it as it is. |
| Assign a native usable item | Select an eligible actor for a supported native item slot through the game's assignment operation. Confirming updates the native selection and icon. The player can then use it normally. Arrows and fairy spells are the first test cases. Keep distinct slot kinds if the game uses different assignment paths. |
| Check and change accessory wear | Use the shared eligibility and slot assignment operations for carried masks. A separate checked wear operation sets the assigned accessory's worn state to the requested value. Preserve pouch ownership, the mask loan and quest progress. Shop availability belongs to the shop's inventory service if a future caller needs it. |

Run mutations on the owning game thread and recheck native eligibility at execution time. Reject stale queued requests after a change of player, age or map. For in-play requests, verify that pause, a cutscene, or a save load has not taken ownership of the action. Use the resulting native state to refresh the HUD after an accepted request.

`items.nativeSelected` already observes the native selection used by the custom-item integration. Verify whether the arrow and spell assignments pass through that routine and whether its item identifier can be resolved there. Confirming a native item from a script needs a supported call and eligibility checks. [Current custom-item support](https://git.magicbean.dev/MagicBeanDev/Longshot/pulls/2528) · [Native selection site](../../../game/sites/sites.toml)

## Magic meter

| Capability | Contract |
| --- | --- |
| Live meter snapshot | Read current and maximum usable magic and whether the meter is acquired. Expose a refill or consumption phase only if the game can report it consistently. HUDs and gameplay mods can share the snapshot. |
| Checked refill | Offer a native refill bounded by capacity, available only for an acquired meter in a valid gameplay state. Keep the meter and HUD in sync. Infinite Magic can decide when to refill. |
| Native full-meter highlight | Give a mod a scoped visual request. Apply it while the acquired meter is full with positive capacity, preserve the game's ordinary activation glow, and remove the request when its owner releases it or stops. |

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

- As child and adult Link, compare the eligible gear to the native menu. Equip and clear eligible gear. Verify that a rejection leaves the native selection as it was and that a successful change also refreshes the HUD. Repeat a successful request and confirm the state stays the same.
- Exercise the read queries from a script with read permission alone. Verify that the script can distinguish unsupported features, unavailable game state and empty slots and that mutation requires write permission.
- Select each arrow type and fairy spell. Verify the resulting native icon, then fire or cast normally. Check ownership, ammunition and casting restrictions, and confirm selecting alone spends neither resource.
- Assign a carried mask, toggle wear, and clear the assignment. Confirm a locked mask is rejected and the native D-pad Up action still works. Check that the loan and trade quest survive a save and reload.
- Queue an in-play change just before pause, load, or a cutscene. Confirm the request is rejected and the previous selection is preserved. Verify cancellation and controller release in the suite's integration tests.
- Test magic before acquisition, at partial and full charge, and after the meter upgrade. Verify spell and Lens of Truth use, the native activation highlight and the meter after disabling either magic feature.
