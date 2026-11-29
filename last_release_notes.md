## Noita Entangled Worlds v1.6.17

Fix Save Slots run cleanup, `save00/stats` preservation, and active-run detection:

- Fix `SaveState::reset()` (called on `end_run()`) not clearing `game_started`, which previously allowed `NetManager` / `NetInnerState` drop to write a stale `run_info_v2.bit` and `flags.bit` back into a cleared slot.
- Preserve `save00/stats/` alongside `persistent/`, `mod_config.xml`, and `steam_autocloud.vdf` so lifetime run history and Progress screen stats are never wiped or swapped across single-player and multiplayer slots.
- Detect active Noita run files in `SlotSummary` via `player.xml` / `world_state.xml` (`dir_has_noita_run`) so stray metadata such as legacy `stats/` does not falsely mark an empty slot as having a saved run.
- Includes all `v1.6.9`–`v1.6.16` features & fixes: activity-driven 30 Hz onscreen hot-chunk fast lane with inbound echo suppression, proxy Save Slots with crash-safe single-player `save00` protection, quiet-chunk request/handoff fixes, 3s stall recovery, host-preferred onscreen world authority toggle, 30/15/7.5 Hz onscreen cadence, 2s wall-clock listener drift reconciliation, full-chunk liquid/fire reconciliation, and Holy Mountain statue physics holds.

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
