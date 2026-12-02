## Noita Entangled Worlds v1.6.22

Quality-of-life fix for **Wand Radar** and **Item Radar**:

- **Ignore teammates on Wand Radar & Item Radar**:
  - Patched `data/scripts/perks/radar_wand.lua` and `data/scripts/perks/radar_item.lua` to skip wands and items held by remote peers (`ew_peer` / `ew_client`), so Wand Radar and Item Radar no longer constantly point at teammates' inventories.
  - World wands, dropped wands, and enemy-held wands still show up normally.
- Includes all `v1.6.21` / `v1.6.20` / `v1.6.19` changes (working per-player world wands across selected biomes, `host_world_priority` default `false`, and periodic dirty-chunk checkpointing to host storage).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
