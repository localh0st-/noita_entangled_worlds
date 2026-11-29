## Noita Entangled Worlds v1.6.12

Hotfix for smoke and falling water jittering/sticking in place on `Listening` chunks:

- Fix silent listener drift reconciliation firing every ~48ms (`6` proxy 8ms ticks) instead of waiting for real authority silence, which snapped moving smoke and falling water back to stale snapshots between authority updates. Now uses a 2-second wall-clock silence window that resets on every real authority update.
- Lower Ring 3 (`±3` offscreen) chunk priority from `+2` to `+3` in `world_sync.lua` so onscreen Ring 2 peers take authority from offscreen Ring 3 peers whose local Noita simulation has paused.
- Includes all `v1.6.9`–`v1.6.11` fixes: full-chunk reconciliation for dynamic liquids, Holy Mountain statue physics holds, `world_sync.lua` header field fix, Defender mitigations, and mod switcher.

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
