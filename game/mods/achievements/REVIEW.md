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

## 2026-12-08 review of Windows build cffc79df5

Reviewed the Achievements-only diff against main at 02d8671c1. The Windows runtime was built and started with the Achievements Dev profile. Review verdict is request changes.

- [x] **P2. Preserve purchases observed in the same frame as a save request.** The host captures the save snapshot before the item callback records the purchase. Verify persistence after reloading the first save or Save As destination without saving twice.
- [x] **P2. Preserve built-in unlocks recorded by an earlier Achievements build.** Once the dedicated built-in history exists, startup omits awards that the earlier build subsequently adds to the legacy key. Reproduced using the migration logic. Verify an older build can record an award and the current build restores it on return, even with a different save loaded.

The diff passes the whitespace check. Paired menu captures, full regression suites, and matched performance measurements are pending.

## 2026-12-08 re-review of c8d5cc3c6

Reviewed the Achievements-only branch against main at 02d8671c1. The two P2 save-history fixes passed their focused checks. The branch remains WIP.

- [x] Shop receipts enter the save-note queue when the pouch accepts the purchase. Verified the first save, Save As, delayed commits, opt-out, return to title, and the case where a purchase finishes after the next slot has loaded.
- [x] Merge built-in awards written by earlier builds and revalidate Gold. Verified that the prototype's five-fountain record does not grant the six-fountain award and that mod IDs stay outside the built-in history.
- [x] **P2. Verify settings catalog paging and refresh.** The earlier check read a stale fake render after the page change. Presenting the frames showed the cards and exposed a separate refresh failure when the catalog changed while open. The updated catalog receives its current data as props, and the fixture verifies both page turns with the same preview toast visible.
- [x] Rerun the four previously failing Achievements cases for story and rematch titles, title-to-save counters, and the retroactive Hammer display. All pass after the catalog refresh fix.
- [ ] Verify save-then-title timing in the native game. The unit-level title cutoff drops a purchase if its purchase and completed save both arrive in the first title acquire. A native route that reaches that ordering has yet to be confirmed.
- [ ] Rerun the strict host suite with its required tools. The Windows run reported 678 passes, 253 failures, and 56 skips, with most failures caused by unavailable tools or header paths. The targeted rerun with pinned headers passed 6 checks on Windows. The remaining two controller fixtures passed on Linux.

The Windows native storage run passed all 12 tests, the production game crate passed its compile check, and there were no diff whitespace errors. Live-game verification and matched performance measurements are pending.

## 2026-12-08 re-review of 809a0fc4a

Reviewed the Achievements-only diff against main at 02d8671c1. The updated paging fixture failed on f33aa2b6b when a stopped mod's card stayed visible and passed after the same page received updated catalog props. It exercised page 1 to 2 and back with 223 entries and the same visible blank preview toast.

- [x] Achievements fake-game suite. 48 passed and 2 live-only cases skipped.
- [x] Registration example. All 3 tests passed.
- [x] Mod check, locale completeness, settings-key check, and diff whitespace check. Updated the published declaration to match the existing QuotaError documentation.
- [ ] Verify on the Windows runtime and complete the strict host and matched performance checks before opening the PR.

## 2026-12-08 Windows catalog paging verification

- [x] Reproduced the Mods tab failing to open the 160-card Achievements page because its measured height exceeded the host's 16,384-unit layout limit. Limit the catalog to 32 entries per page and keep the Mods tab scroll area.
- [x] Verified page 1 to 2 and back on the Windows runtime with 223 entries. The displayed cards changed, the page counter returned to 1 / 7, and the same Green preview toast stayed visible throughout. Achievements reported zero faults on this disposable profile.
- [x] Reran the Achievements fake-game suite against the fix. All 48 tests passed and the two live-only cases were skipped. The regression checks hosted height on both pages and when returning to page 1. Mod check and diff whitespace check passed.

- [x] Reran the full strict Windows host suite with pinned Vulkan and SPIR-V headers. It reported 766 passes, 165 failures, and 56 skips. The runner explicitly reported unavailable compilers or validation tools for 110 failures. The FPS overlay ordering check passed separately with the available Windows C++ compiler. A clean host run remains open.

## 2026-12-08 Windows host baseline comparison

- [x] Compared the 55 failures without a missing-tool report against the PR base, main at 02d8671c1. Main reproduced 54 failures. The render-thread test passed on main and on an isolated PR retry after its original 120-second timeout.
- [x] Installed Windows GCC, LLVM utilities, and SPIR-V Tools. Reran all 165 previous failures on both branches. Both passed the same 160 and failed the same five. The focused retest with a neutral temporary folder and GCC cleared three of the five on both branches.
- [x] Verified the LLVM-backed AArch64 decoder test on both branches. Each compared 1.8 million instructions with the installed validator.
- [ ] A clean Windows host run remains open. The Git update fixture still fails on both branches. The full Rust workspace check requires the LLVM-MinGW build environment. The configured follow-up hit its ten-minute limit on main during release compilation, so the PR follow-up was replaced by the focused decoder test.

## 2026-12-08 Full Windows host rerun for PR #3584

- [x] Reran the full strict host suite with GCC, LLVM utilities, and SPIR-V Tools. It recorded 928 passes, three failures, and 56 skips. The Git update fixture and the Clang walk-key fixture reproduced on main. The walk-key fixture passed with GCC.
- [x] Reran Rust in a checkout-local Cargo target after the full run reused dependencies built on main. Fixed the branch's formatting and Clippy findings. Workspace formatting and all-targets Clippy passed.
- [x] Updated the expected owner for the shared ui.panePlaced site to core. All six repository site tests passed after the update.
- [ ] The isolated Rust release run recorded 4,181 passes, nine failures, and seven ignored tests before the site fixture update. The compile-cache failure reproduced on main. The remaining build-tools, lifter, builder, and mod-inspection failures need follow-up before the host suite can be checked off.

## 2026-12-08 Windows Rust workspace baseline comparison

- [x] Reran each of the eight remaining release failures on main at 02d8671c1 and the PR at f9ad5ec40. Both used the same Windows LLVM-MinGW setup and separate Cargo targets. Every case failed at the same source location with the same assertion on both branches.
- [ ] The shared failures remain open for a clean workspace run. They cover the compile cache, toolchain environment, AArch64 exclusive monitor fixture, four builder CLI fixtures, and the mod inspector, which reports 0.04 against the fixture's expected 0.25.

## Review and verification

- [ ] Verify retroactive credit on a copied save, immediate unlocks from placement events, and recovery from a transient placement read failure.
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
