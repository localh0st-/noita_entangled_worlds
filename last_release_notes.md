## Local's Entangled World v1.6.35

Fungal Shift display, banner, and late-join sync fixes:

- **Fixed Fungal Shift showing `X -> X` (e.g. `Lava -> Lava`)**:
  - Material names are now resolved and cached *before* `ConvertMaterialEverywhere(mat_from, mat_to)` runs (since Noita overwrites `CellData[mat_from].ui_name` with `mat_to`'s UI name during conversion) across the shifter, remote peers, and late-join sync.
  - Added `$mat_<raw>` fallback for previously shifted materials so chained shifts still display the original source material name instead of a mutated UI name.
- **Custom Fungal Shift banner for the shifter too**:
  - Intercepted vanilla's cryptic `GamePrintImportant` during fungal shifts so the player triggering the shift also sees the custom `"You shifted reality (#N)"` banner with the exact `From -> To` conversion.
- **Synced `fungal_shift_iteration` on late-join catch-up**:
  - Host now includes `fungal_shift_iteration` when syncing fungal shifts to late joiners so their shift counter stays aligned with the host instead of resetting back to `#1`.
- Includes all `v1.6.34`–`v1.6.23` changes (Continue inventory protection, persistent run seeds & automatic host-to-client seed reconciliation, global TWWE late-join fix, Steam lobby invites, persistent Steam/GOG mode switching, dead-state `is_dead` crash backup flag, per-player Holy Mountain exit tinkering restriction, auto-disable mod for single-player, Local's Entangled World branding, independent macOS release uploads, and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
