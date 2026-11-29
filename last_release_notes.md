## Noita Entangled Worlds v1.6.15

Add proxy Save Slots with crash-safe Single-Player `save00` protection:

- Add **Save Slots** panel on the proxy Connect screen: create, rename, switch, reset, and delete unlimited named multiplayer slots (e.g. for different friend groups), storing both per-slot host `save_state` (`run_info_v2.bit`, `world_chunks.bit`, `des_entity_storage.bit`, `flags.bit`) and per-slot Noita `save00` run snapshots (so both hosts and clients keep separate runs per slot).
- Automatically migrate any existing legacy `save_state/` into the `"Default"` slot on first launch.
- Add crash-safe **Protect single-player save (`save00`)** (enabled by default): backs up your single-player `save00` run files before launching Noita, mounts the selected slot, preserves `save00/persistent/` (unlocks/progress stay shared), `mod_config.xml`, and `steam_autocloud.vdf`, and automatically restores your single-player save when Noita exits (with crash-safe recovery + manual Restore button if Noita or the proxy closes unexpectedly).
- Remove obsolete `scripts/switch_ew_mod.ps1` / `.bat` scripts.
- Includes all `v1.6.9`–`v1.6.14` fixes: quiet-chunk request/handoff fixes, 3s stall recovery, host-preferred onscreen world authority toggle, 30/15/7.5 Hz onscreen world sync cadence, 2s wall-clock listener drift reconciliation, full-chunk liquid/fire reconciliation, and Holy Mountain statue physics holds.

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
