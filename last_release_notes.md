## Noita Entangled Worlds v1.6.24

Safe Holy Mountain teleporting & fresh-joiner-only HM warp gating:

- **Fixed Holy Mountain warp (and crash backup restores) dropping players underground**:
  - Warps now snap to each Holy Mountain's exact open-air portal arrival pool (`-678 + pw_offset, y1 + 149` for standard/Nightmare/NG+ HMs, `1914 + pw_offset, 13119` for the final HM before Kolmi) instead of raw biome coordinates that could land in brickwork or collapsed rubble.
  - Added per-frame chunk-loading safe teleport (`start_safe_teleport` / `step_active_teleport`): aims the camera, pins player position and zeroes velocity every frame until `DoesWorldExistAt` stays true for 12 frames (with `PROTECTION_ALL`), then resolves open space via `FindFreePositionForBody` with a gentle upward float.
- **Restricted Holy Mountain warp strictly to fresh late joiners**:
  - One-time catch-up warp only for fresh joiners at surface spawn (`y < 250`, within 900 px of spawn) who haven't restored a crash backup or entered the run yet.
  - The in-game `[Warp to HM]` fallback button only appears for eligible fresh joiners at spawn and disappears permanently once used or once you leave spawn.
  - Removed the always-available `"Warp"` button from the `noita_proxy` player list so HM warp is never a mid-run teleport feature.
- Includes all `v1.6.23` changes (Steam P2P disconnect stability, auto crash recovery fixes, and bottom-right Teammate Status HUD).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
