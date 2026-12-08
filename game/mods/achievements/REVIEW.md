# Achievements review checklist

Apply [Longshot's standards](../../../docs/dev/standards.md), the [PR template](../../../.forgejo/pull_request_template.md), and MagicBeanDev's review guidance. Compare against main and record the checkout, evidence and unresolved checks.

## Scope of this branch

This branch contains the achievement catalog, persisted progress, translations, native pause tab and fallback, toast display, and the registration API. The supporting UI and native hooks are used by those features. Purchases, pickups, and save progress use the existing item and storage services. Shared save publication, grant receipts, and undo fixes are in a separate branch. The standalone ultrawide pause hitbox work remains parked.

## Review and verification

- [ ] Verify retroactive credit on a copied save and fresh unlocks for saved reward and placement flags.
- [ ] Verify filter and controller navigation, pause scene recreation, toast placement, and opt-out in fullscreen, maximized and restored windows.
- [ ] Verify public mod registration, restart and progress at its documented capacity. The settings page currently renders every card eagerly and can exhaust the per-mod UI node limit while the pause page or a toast opens.
- [ ] Verify Gold unlocks last, excludes external achievements, retracts when the built-in catalog grows, and has a persistent badge in both pause paths. The fallback currently counts Gold without showing its badge.
- [ ] Review translated text, spoiler-free hints and the in-game names. Earlier integrated builds verified matching keys and placeholders in all 14 locales.
- [ ] Run native Linux and Windows checks and the full project suite on this branch. Collect paired menu captures.
- [ ] Compare main with this branch using matched caches. Record gameplay and pause frame times, startup, private memory, and Achievements off and on.
- [ ] Keep the Vulkan pipeline-cache memory follow-up. Earlier comparisons showed that cache contents substantially affected private memory.

Prior integrated builds exercised the full system on copied profiles. The latest static reviews fixed mixed-anchor HUD overlap and the fallback pause slot reservation. Carry their targeted regression checks forward to this branch.
