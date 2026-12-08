# Achievements review checklist

Apply [Longshot's standards](../../../docs/dev/standards.md), the [PR template](../../../.forgejo/pull_request_template.md), and MagicBeanDev's review guidance. Compare against main and record the checkout, evidence and unresolved checks.

## Scope of this branch

This branch contains the achievement catalog, persisted progress, translations, native pause tab and fallback, toast display, and the registration API. The supporting UI and native hooks are used by those features. Purchases, pickups, and save progress use the existing item and storage services.

## P2 fixes

- [x] Tie the native item watch to active item-event subscriptions or grant support. Holding the read permission alone no longer starts the watch. The Achievements mod backfills placement flags in batches for the active save and then uses placement events. A native baseline reset triggers another backfill if individual events were skipped. Equipment fallbacks refresh on item events and game transitions.
- [x] Paginate the settings catalog. Up to 160 cards are mounted at once, leaving room under the renderer's 2,000-node mod budget for pause and toast UI. The pagination test exercises the last page and a preview toast.
- [x] Retry failed placement data reads with backoff and reuse successful responses, including empty maps. Newly discovered placements join the active save's backfill.
- [x] Accept the existing fallback Gold presentation.

The shared host still compares placement flags while consumers need live checks. Story and rematch flags lack comprehensive write notifications, so Achievements samples them during play. Replacing those reads needs verified write hooks for the relevant game paths.

## 2026-12-08 review of the Windows build

Compared the source of the Windows build at `429f387c5` with main at `02d8671c1`. Review verdict is request changes.

- [x] **P2. Preserve which playthrough a purchase belongs to.** The host stamps item adds and save notes in observation order. The purchase handler accepts only a receipt that belongs to the currently loaded playthrough. Save As keeps the current playthrough.
- [x] **P2. Bound the persisted history of mod achievements.** Built-in awards have a reserved profile key. New mod awards use individual keys. The old history is read for migrated profiles, including when a mod registers an achievement it had already awarded.
- [ ] Verify native and fallback pause visuals in game. Check stock button brightness, mouse exit, and parchment and content alignment in all Ultrawide menus modes.
- [x] Corrected the pagination button's UI module import. Confirmed hot reload, mod startup, and retroactive unlocks on Windows with the Achievements Dev profile. A standalone rebuild and the regression suites are still pending.

## Review and verification

- [ ] Verify retroactive credit on a copied save, immediate unlocks from placement events, and recovery from a transient placement read failure.
- [ ] Follow up on purchases whose first item notification and native save request reach the same acquire phase. The save snapshot is captured before item callbacks run.
- [ ] Verify the item watch turns off with Achievements disabled and no other consumers, and that grants still settle without listeners.
- [ ] Trace the native writers for the remaining achievement flags to determine where change events can replace periodic reads.
- [ ] Verify filter and controller navigation, pause scene recreation, toast placement, and opt-out in fullscreen, maximized and restored windows.
- [ ] Verify public mod registration, restart and progress at its documented capacity, with the settings catalog, pause page, and a toast.
- [ ] Verify Gold unlocks last, excludes external achievements, and retracts when the built-in catalog grows.
- [ ] Review translated text, spoiler-free hints and the in-game names. Earlier integrated builds verified matching keys and placeholders in all 14 locales.
- [ ] Run native Linux and Windows checks and the full project suite on this branch. Collect paired menu captures.
- [ ] Compare main with this branch using matched caches. Record gameplay and pause frame times, startup, private memory, and Achievements off and on.
- [ ] Keep the Vulkan pipeline-cache memory follow-up. Earlier comparisons showed that cache contents substantially affected private memory.

Prior integrated builds exercised the full system on copied profiles. The latest static reviews fixed mixed-anchor HUD overlap and the fallback pause slot reservation. Carry their targeted regression checks forward to this branch.
