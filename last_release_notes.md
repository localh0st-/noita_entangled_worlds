## Local's Entangled World v1.6.38

Fix Chaos Die & Greed Die breaking in multiplayer:

- **Fixed recursive `shoot_projectile` wrapper & stale `entity_id` closure (`quant.ew`)**:
  - `die_status.lua` / `greed_die_status.lua` run every 5 frames in Noita's shared `LuaComponent` VM; previously `dice.lua` re-wrapped the global `shoot_projectile` every 5 frames capturing a stale `entity_id`, which quickly caused all Chaos/Greed Die effects to either get silently blocked (once any prior die died/unloaded/belonged to a teammate) or hit a Lua stack overflow.
  - Now caches `_ew_orig_shoot_projectile` once, checks `util.do_i_own(who_shot)` on the live shooter argument, and preserves the spawned entity return value.
- **Fixed shooting & Telekinetic Kicking a teammate's Chaos/Greed Die**:
  - `append_die_roll.lua` now forwards both `kick` (including Telekinetic Kick) and `damage_received` to the die's owner via `rpc.roll_die`, which directly triggers the roll state and animation without re-executing `die_roll.lua` in the mod's global environment.
- Includes all `v1.6.37`–`v1.6.23` changes (`ComponentGetValue2` nil-rejection & automatic stale `EntityManager` refresh/retry, `ComponentTag::EwImmortal`, Fungal Shift pre-conversion material names & shifter banner & late-join shift count sync, Continue inventory protection, persistent run seeds & automatic host-to-client seed reconciliation, global TWWE late-join fix, Steam lobby invites, persistent Steam/GOG mode switching, dead-state `is_dead` crash backup flag, per-player Holy Mountain exit tinkering restriction, auto-disable mod for single-player, Local's Entangled World branding, independent macOS release uploads, and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
