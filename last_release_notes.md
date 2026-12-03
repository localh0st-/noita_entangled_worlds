## Noita Entangled Worlds v1.6.25

Opt-in Holy Mountain catch-up warp for fresh late joiners:

- **Opt-in `[Warp to HM]` button only (no forced auto-warp)**:
  - Fresh late joiners now stay at surface spawn instead of being automatically teleported into a Holy Mountain.
  - When a team Holy Mountain is available, they get a one-time notice and can choose whether to click **`[Warp to HM]`** (bottom-right HUD).
  - The button disappears permanently once clicked or once the player leaves spawn (`y >= 400` or `|x - 227| > 900`).
- Includes all `v1.6.24` / `v1.6.23` changes (safe chunk-loading portal-pool HM teleport, Steam P2P disconnect stability, auto crash recovery fixes, and bottom-right Teammate Status HUD).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
