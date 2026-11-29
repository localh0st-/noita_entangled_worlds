## Noita Entangled Worlds v1.6.12

Mina appearance customization upgrades, explosion frame-freeze fix, and global perk ignore list fix:

- **Fix seconds-per-frame freeze on clients during intense explosion scenes**:
  - Coalesce inbound world chunk updates by `(cx, cy)` and apply them under a 4 ms/frame wall-clock budget prioritized by pending `world_ack` dependencies and distance to the camera (`world_sync.lua`).
  - Pace proxy-to-Noita chunk flushes to ~40 Hz unless an authority-handoff `world_ack` is pending so rapid explosion deltas coalesce before TCP serialization (`net.rs`, `world.rs`).
  - Deduplicate overlapping same-frame explosions and restore a per-frame explosion radius budget on the host so explosion chains cannot stall the host proxy (`explosion_cuts.lua`).
  - Neutralize disabled `ExplodeOnDamageComponent`s and strip additional retaliation/explosion `script_damage_received` scripts on remote copies (`diff_model.rs`).
- **Customizable belt color**: Added a **Belt color** slot to the Mina color picker (with live preview, Shift Hue support, in-game sprite/Lukki recoloring, and backwards-compatible `proxy.ron` loading).
- **Hex color code entry & Copy/Paste controls**: Added a live `Hex:` input (`#RRGGBB`, `RRGGBB`, `0xRRGGBB`, `#RGB`) and **Copy** / **Paste** buttons for individual color slots, plus **Copy all** / **Paste all** buttons to share or import full Mina palettes in one click.
- **Fix spaces in `disabled_globals` (and perk/spell ban lists)**: Trim whitespace around comma-separated entries in the proxy and mod, and preserve spaces in `proxy_opt` string messages so entries after a space (e.g. `NO_MORE_SHUFFLE, PEACE_WITH_GODS`) are no longer truncated.
- Includes all `v1.6.11` fixes (single-player `save00` protection on End Run/New Game restart, physics prop stability, Holy Mountain upper shop shelves & worm crystal spawns, and world-transfer terrain sync).

> **Note:** Because `PlayerColor` includes the new belt color field, all players in a lobby should update to `v1.6.12`.

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
