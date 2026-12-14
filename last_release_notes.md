## Local's Entangled World v1.6.46

Fixed `RefCell already borrowed` error in `chest_sync.lua` so chests stay properly synced and their wand/spell/item drops are truly clientside:

- **Fixed Clientside Chest Drops (`chest_sync.lua`)**:
  - Removed the re-entrant `CrossCall` → `ewext.notrack` call inside `chest_sync.lua:init` (which ran while `ewext`'s `ExtState` `RefCell` was borrowed, preventing both drop tagging and chest cleanup).
  - Chest drops (wands, spells, and pickable items) are now tagged directly in Lua (`ew_no_enemy_sync`, `ew_personal_wand`, and `item_notify.lua`), wrapped in `pcall` before `EntityKill(entity_id)`, so chests open and despawn in sync while each player sees only their own drops (and dropping/throwing an item still shares it with teammates).
- Includes all `v1.6.45`–`v1.6.23` changes (Apotheosis Void & timed Tinker Everywhere/buff revive fixes; 2× highest living teammate HP % zombie scaling; Synced Co-op Pause; Team Combat Log with outgoing damage, scoreboard & filters; Apotheosis Attunium teammate homing fix; polymorph pre-spawn guard; dead-entity guards in `apply_init`/`init_remote_entity`; Chaos/Greed Die wrapper fix; `ComponentGetValue2` nil-rejection & stale `EntityManager` retry; Fungal Shift fixes; Continue inventory protection; persistent run seeds & seed reconciliation; Steam lobby invites; crash backup `is_dead` fix; Holy Mountain exit tinkering restriction; auto-disable mod for single-player; Local's Entangled World branding; and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
