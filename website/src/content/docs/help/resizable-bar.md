---
title: Resizable BAR
description: What Resizable BAR is, why Longshot runs much slower without it, how to check it, and how to turn it on in the BIOS.
---

**Resizable BAR** (AMD calls it **Smart Access Memory**) lets the processor reach all of the graphics card's memory,
instead of a window of 256 MB. It is a setting of your PC's BIOS (UEFI), not of Windows or Linux, and many motherboards
ship with it off.

Longshot sends the game's data to the graphics card through that window, and without Resizable BAR it is too small for
it: the driver keeps moving memory around, and the processor and the graphics card wait for each other. One player's
Radeon RX 6700 XT ran at 18 to 47 FPS without it. With Resizable BAR on, the same PC held 60 FPS, its frame rate cap,
everywhere.

## Check whether it is on

- **The launcher** shows a banner on its home page when it is off.
- **The game's log** (`longshot_log.txt`) says it near the top, in the line that starts with `vk: policy: facts`:
  `resizable BAR 1` is on, `resizable BAR 0` is off.
- **Windows:** [GPU-Z](https://www.techpowerup.com/gpuz/) shows **Resizable BAR: Enabled** or **Disabled**. On an NVIDIA
  card, the **NVIDIA Control Panel** shows it under **System Information**.
- **Linux:** run `lspci -v | grep -A12 VGA`. One of the graphics card's `Memory at ... prefetchable` lines shows the size
  of its video memory (`[size=16G]`, `[size=12G]`, ...) when it is on, and `[size=256M]` when it is off.

## Turn it on

:::caution
Turning off CSM (step 4) works only for a system installed in UEFI mode: on one installed in *Legacy* mode the PC would
no longer start it. Check step 1 first. To undo any of this, set CSM back to Enabled, or load the BIOS defaults.
:::

1. **Check that your PC starts in UEFI mode**, which Resizable BAR needs. Windows: run `msinfo32`; **BIOS Mode** must
   say **UEFI**. Linux: `[ -d /sys/firmware/efi ] && echo UEFI || echo legacy`. If it says *Legacy*, stop here.
2. **Update the BIOS if it is from before 2021.** Older BIOS versions don't have the option. Your motherboard maker's
   support page has the update and its instructions.
3. **Open the BIOS**: press <kbd>Del</kbd> or <kbd>F2</kbd> right after switching the PC on, and switch to its
   advanced mode if it has one (often <kbd>F7</kbd>).
4. **Set three options:**
   - **Above 4G Decoding**: Enabled.
   - **Re-Size BAR Support**: Enabled or Auto. Some boards call it *Smart Access Memory* or, on ASRock, *Clever Access
     Memory*.
   - **CSM** (Compatibility Support Module), usually on the **Boot** page: Disabled.
5. **Save and restart** (often <kbd>F10</kbd>), then check again as above.

Where the options usually are:

| Motherboard | Above 4G Decoding and Re-Size BAR |
|---|---|
| ASUS | **Advanced** → **PCI Subsystem Settings** ([ASUS's guide](https://www.asus.com/US/support/FAQ/1046107)) |
| MSI | **Settings** → **Advanced** → **PCI Subsystem Settings** ([MSI's guide](https://www.msi.com/faq/faq-4197)) |
| Gigabyte | **Settings** → **IO Ports** |
| ASRock | **Advanced** → **Chipset Configuration** |

## When you can't turn it on

- **NVIDIA GeForce GTX 10 and 16 series and RTX 20 series** cards don't support it. Some early RTX 30 series cards need
  a firmware update from the card's maker first.
- **Some motherboards** never got it in a BIOS update, and many **laptops** have it fixed by their maker. If the option
  isn't there after a BIOS update, your board or processor doesn't offer it.
- **Handhelds and PCs without a separate graphics card** (Steam Deck, an AMD APU) don't need it: their graphics share
  the main memory, and the launcher doesn't warn on them.

Longshot still runs without it, more slowly. [Low FPS](/help/#low-fps-or-it-slows-down-after-a-while)
has the other things to check.

Still stuck? [Ask on Discord](https://discord.gg/magicbean) or [report a problem](/help/report/), with your
motherboard, your graphics card and your `longshot_log.txt`.
