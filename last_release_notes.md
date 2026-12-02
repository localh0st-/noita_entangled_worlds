## Noita Entangled Worlds v1.6.21

Hotfix for **Per-player world wands** not spawning in selected biomes:

- **Fixed personal wand spawn guard**:
  - `spectate.lua` sets `ctx.spectating_over_peer_id = ctx.my_id` (not `nil`) while alive, which caused `wang_hooks.on_world_update` to return early and skip spawning queued personal wands. Fixed to only skip when spectating another peer (`ctx.spectating_over_peer_id ~= ctx.my_id`).
  - `net_handling.proxy.normal_flag` now logs coroutine resume errors instead of silently swallowing them.
- Includes all `v1.6.20` / `v1.6.19` changes (per-player world wands across altars/trap wands in selected biomes, `host_world_priority` default `false`, and periodic dirty-chunk checkpointing to host storage).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
