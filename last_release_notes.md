## Noita Entangled Worlds v1.6.20

Fix for **Per-player world wands** in Mines and other selected biomes:

- **Fixed per-player world wand spawning**:
  - Pedestal wands (`spawn_wands` from `wand_altar.png` / `wand_altar_vault.png` and `spawn_trapwand` in Mines) do not carry `PositionSeedComponent` and were previously only executed on the first peer to enter a chunk.
  - `wang_hooks` now broadcasts discovered altar/trap wand sites in selected biomes to all peers (and syncs them to late-joining players), spawning each player's own local copy once when they approach the altar and tagging it before entity sync tracks it.
  - Dropped/thrown personal wands still clear their personal tags and sync normally to teammates, and Holy Mountain shop wands stay shared.
- Includes all `v1.6.19` changes (configurable per-player world wand biome list, `host_world_priority` default `false`, and periodic dirty-chunk checkpointing to host storage).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
