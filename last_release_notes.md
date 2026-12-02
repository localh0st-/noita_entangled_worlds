## Noita Entangled Worlds v1.6.19

Per-player world wands (configurable per biome) and host world priority default update:

- **Per-player world wands**:
  - New host setting (**Per-player world wands**, off by default) with a configurable biome checklist (defaulting to Mines, Collapsed Mines, Coal Pits, Fungal Caverns, and Snowy Depths, plus **First 2 / First 3 / All / None** quick buttons).
  - In selected biomes, each player sees and gets their own copy of world-spawned pedestal wands (like hearts and Tower wands). Holy Mountain shop wands stay shared, and intentionally dropped/thrown wands still sync normally to teammates.
- **Host world priority default**:
  - **Prefer host authority for onscreen chunks** (`host_world_priority`) now defaults to `false`.
- **Periodic dirty-chunk checkpointing**:
  - Authority peers now checkpoint modified chunks to host `chunk_storage` every 2 seconds (up to 4 chunks/tick), preventing brief disconnects or relogs from refilling recently mined tunnels and suffocating players.
- Includes all `v1.6.18` fixes (invulnerable enemy `ew_immortal` / HP-sync fixes, invalid physics body ID guard, stale component cache eviction, and separated macOS release workflow).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
