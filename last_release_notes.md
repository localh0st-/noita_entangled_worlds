## Noita Entangled Worlds v1.6.10

Major world-sync smoothness & reliability overhaul, proxy Save Slots with single-player `save00` protection, Holy Mountain statue physics fixes, and Windows Defender false-positive mitigations:

- **World Sync cadence & hot-chunk fast lane**: Overhauled onscreen sync cadence (Ring 0 at 30 Hz, Ring 1 at 15 Hz, Ring 2 at 7.5 Hz, Ring 3 at 2.5 Hz) plus an activity-driven hot fast lane (`HOT_COOLDOWN_FRAMES = 30`, up to 4 active Ring 1–2 chunks/tick at 30 Hz via round-robin `hot_cursor`) with listener inbound echo suppression (`INBOUND_SUPPRESS_FRAMES = 60`).
- **Host onscreen priority & stall recovery**: Added `"prefer host authority for onscreen chunks"` Game Settings toggle (`host_world_priority`, default on) to eliminate shared-screen split-authority seams, fixed quiet-chunk request/handoff stalls via `seen_local_chunks`, added 3s handshake timeout recovery (`reconcile_stalled_states`), and re-requested live chunks immediately on peer disconnect (`handle_peer_left`).
- **Liquid/fire drift & header fixes**: Fixed `EncodedAreaHeader` `.width`/`.height` FFI fields, switched proxy → Noita inbound writes to full authoritative chunks to eliminate dynamic liquid duplication and phantom burns, and added a 2s wall-clock listener drift reconciliation window (`reconcile_listener_drift`).
- **Proxy Save Slots & single-player `save00` protection**: Added the Save Slots panel on the Connect screen to create, rename, switch, reset, and delete named multiplayer slots (storing both per-slot proxy `save_state` and Noita `save00` snapshots, auto-migrating legacy `save_state/` into `"Default"`). Crash-safe single-player `save00` vaulting (enabled by default) preserves `persistent/`, `stats/`, `mod_config.xml`, and `steam_autocloud.vdf`, auto-restores when Noita exits, fixes `SaveState::reset()` clearing `game_started` on `end_run()`, and detects active run files via `player.xml`/`world_state.xml`.
- **Falling Holy Mountain statue & physics prop fixes**: Hold dynamic Box2D props static (`ew_no_ground_phys`) while outside the 320 px camera window or above unloaded floor chunks (releasing before serialization), add a 10-frame retry budget in `LocalDiffModel::phys_later`, and expand `wang_hooks.lua`'s `spawn_statue` `DoesWorldExistAt` wait box.
- **Windows Defender mitigation & self-updater rewrite**: Replaced `self-replace` with an in-place rename + deferred `.old` cleanup self-updater (`SelfRestarter::with_exe`), switched release builds to `lto = "thin"` / `strip = false`, added PE `VS_VERSION_INFO` metadata in `build.rs`, and upgraded CI workflows to Node.js 24 actions.

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
