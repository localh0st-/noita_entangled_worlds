## Noita Entangled Worlds v1.6.26

Fixed Chaos Die & Greed Die multiplayer sync:

- **Fixed Chaos Dice / Greed Dice breaking in co-op**:
  - Stopped `init_remote_entity` (`ewext`) from deleting the `die_roll.lua` `LuaComponent` on synced dice (which previously permanently broke any die picked up by a player who didn't spawn it).
  - Flipped `ew_gid_lid` ownership immediately on `taken_over` pickup so throwing a die (or broken wand) picked up from a teammate rolls immediately on the throw frame.
  - Generated and synced a fresh `ew_rng` seed when a newly thrown die starts rolling before its initial sync tick (fixes seed `0` repeats and owner/client roll desync on throw).
  - Added kick forwarding (`ew_die_kicked` → `rpc.roll_die`) so kicking a Chaos/Greed Die on the ground works even when another player owns the entity.
- Includes all `v1.6.25` / `v1.6.24` / `v1.6.23` changes (opt-in fresh-joiner `[Warp to HM]` button, safe chunk-loading portal-pool HM teleport, Steam P2P disconnect stability, auto crash recovery fixes, and bottom-right Teammate Status HUD).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
