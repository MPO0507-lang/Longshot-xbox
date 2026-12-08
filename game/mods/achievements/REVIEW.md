# Achievements review checklist

Apply [Longshot's standards](../../../docs/dev/standards.md), the [PR template](../../../.forgejo/pull_request_template.md), and MagicBeanDev's review guidance. Compare against main and record the checkout, evidence and unresolved checks.

## Scope of this branch

This branch contains the achievement catalog, persisted progress, translations, native pause tab and fallback, toast display, and the registration API. The supporting UI and native hooks are used by those features. Purchases, pickups, and save progress use the existing item and storage services.

## Static review of `d10289318`

**2026-12-08. Request changes.** Reviewed the Achievements-only diff against
current main at `02d8671c1`. The Windows runtime built and linked at
`abb75348f`. The only later change at this review head is documentation.
Current main provides the pickup and purchase events and the save storage this
feature uses.

- [ ] **P2. Avoid native item polling when Achievements is disabled.**
  [The system mod manifest](mod.toml#L15) grants `items.read` even when the
  Gameplay checkbox is off. Main's item service treats that permission as a
  reason to install the item watch, independent of subscriptions. Its native
  poll copies the placement table and reads song flags each update. Start
  observation when a consumer subscribes or a grant needs it. Verify the watch
  turns off when the last consumer leaves.
- [ ] **P2. Size the settings catalog for the advertised registration limit.**
  [The settings page](src/main.tsx#L242) keeps every card mounted, including when
  hidden. A completed base catalog plus 256 valid tracked mod entries can fill
  the renderer's 2,000-node budget before opening pause or showing a toast.
  Paginate or virtualize the settings list and check the other surfaces at
  the API limit.
- [ ] **P2. Recover incomplete collectible placement scans.**
  [The placement reader](src/rewards.ts#L12) retries a busy queue but treats
  other read errors as an empty map. [The catalog loader](src/main.tsx#L52)
  publishes the partial scan and then skips future scans, even after toggling
  Achievements. A temporary map read failure can keep the all-Skulltulas award
  and Gold out of reach for that session. Keep failed reads pending and retry
  them with a bounded budget. Distinguish failures from a map with no matches.
- [ ] **P3. Show the final Gold badge in the fallback browser.**
  [The fallback](src/browser.tsx#L662) counts Gold but provides no persistent
  award indicator. Show the same locked and unlocked state on both pause paths.

The narrow pause slot release and mixed-anchor HUD fixes remain in the diff.
The 14 localization catalogs match the earlier reviewed contents. The diff
contains no game files, build output, third-party changes, or renderer ABI
changes. No tests, builds, or live runs were performed during this review.
Native behavior, the matched performance comparison, and project checks remain
open. Complete the PR template's Tested, Still to test, Measurements, and
checklist sections before marking it ready.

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
