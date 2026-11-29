## Noita Entangled Worlds v1.6.16

Activity-driven onscreen world sync cadence for smoother falling liquids, fire, and explosions across Ring 1–2:

- Add activity-driven hot-chunk fast lane in `quant.ew/files/system/world_sync/world_sync.lua`: tracks per-chunk encoded pixel changes (`last_encoded_blob`) with a 0.5 s cooldown (`HOT_COOLDOWN_FRAMES = 30`) and lifts actively changing Ring 1 and Ring 2 onscreen chunks up to **30 Hz** (`fast_int`, capped at 4 hot chunks/tick with fair round-robin scheduling via `hot_cursor`).
- Preserve exact per-ring authority priorities (`priority + 1` for Ring 1, `priority + 2` for Ring 2) and keep baseline Rings 0–3 sweeps intact so `v1.6.14`'s quiet-chunk requests and immediate `LoseAuthority` handoffs continue working without double-encoding chunks on the same frame.
- Add listener inbound suppression (`INBOUND_SUPPRESS_FRAMES = 60`) in `handle_world_data` so clients don't waste CPU promoting chunks actively driven by another peer's authority, and prune all activity tables cleanly on movement and `world_num` changes.
- Includes all `v1.6.9`–`v1.6.15` features & fixes: proxy Save Slots with crash-safe single-player `save00` protection, quiet-chunk request/handoff fixes, 3s stall recovery, host-preferred onscreen world authority toggle, 30/15/7.5 Hz onscreen cadence, 2s wall-clock listener drift reconciliation, full-chunk liquid/fire reconciliation, and Holy Mountain statue physics holds.

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
