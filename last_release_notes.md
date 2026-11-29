## Noita Entangled Worlds v1.6.11

Critical Save Slots / End Run safety fix, physics prop stability fixes, Holy Mountain shop shelf sync, and world-transfer terrain desync fix:

- **Fix single-player `save00` prematurely restoring / swapping on End Run + New Game restart**: Never auto-restore single-player `save00` while inside a multiplayer lobby, detect any running `noita.exe` PID on the system (Windows/Linux) across Noita self-restarts on New Game, and clear the active slot's `noita_save00` (plus mounted `save00` run files when not in-world) on End Run so the menu starts fresh without touching single-player saves.
- **Fix minecarts/wagons flying across screen, vibrating/exploding TNT boxes, and displaced worm crystals**: Remove the 320 px camera distance check from `hold_physics_over_ungenerated_world`, skip multi-body jointed vehicles (`pbs.len() + pb2s.len() != 1`), and never re-freeze live physics props during gameplay—holding single-body props only while terrain underneath genuinely does not exist yet.
- **Fix missing / partial Holy Mountain upper shop shelves & worm crystal spawns**: Expand `DoesWorldExistAt` wait bounds for `spawn_all_shopitems`/`spawn_specialshop` (`x-64..x+384`, `y-128..y+64`) and `spawn_worm_deflector` (`x-32..x+32`, `y-32..y+96`), sync shop `LoadPixelScene` calls (`shop_second_row.png`) across all peers via `synced_pixel_scenes.lua`, and wait for world load before stamping synced pixel scenes.
- **Fix destroyed terrain (soft dirt) respawning on a peer until rejoin**: Seed `inbound_model` silently with the handed-off `chunk_data` when `RequestAuthorityTransfer` transitions `Authority → Listening`, and reset `sent_take_auth` on retried `LoseAuthority` from the same peer.
- Includes all `v1.6.10` features & fixes: 30/15/7.5 Hz onscreen world sync cadence + 30 Hz hot-chunk fast lane, host onscreen authority toggle, quiet-chunk stall/timeout recovery, 2s wall-clock listener drift reconciliation, proxy Save Slots, and Windows Defender false-positive mitigations.

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
