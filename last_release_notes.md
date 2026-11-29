## Noita Entangled Worlds v1.6.13

Higher-rate onscreen world sync and host-preferred onscreen authority for smoother falling liquids:

- Increase onscreen world sync cadence in `world_sync.lua` (at default `world_sync = 4`): Ring 0 now syncs at **30 Hz** (every 2 frames, 2× faster), Ring 1 at **15 Hz** (every 4 frames, 4× faster), Ring 2 at **7.5 Hz** (every 8 frames, 4× faster), and Ring 3 at **2.5 Hz** (every 24 frames, 2× faster). Unchanged chunks still send 0 bytes.
- Add host-preferred onscreen authority: Host Rings 0–2 (`priority 0..2`) beat Client Rings 0–2 (`priority 4..6`), eliminating split-authority chunk seams whenever players share an area, while Client Rings 0–2 still beat Host's offscreen Ring 3 (`priority 8`) whenever players split up.
- Includes all `v1.6.9`–`v1.6.12` fixes: 2-second wall-clock listener drift reconciliation, full-chunk liquid/fire reconciliation, Holy Mountain statue physics holds, `world_sync.lua` header field fix, Defender mitigations, and mod switcher.

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
