## Local's Entangled World v1.6.45

Made synced chest drops clientside (per-player) so chests no longer pile up duplicate wands/items visible to everyone:

- **Clientside Chest Drops (`chest_sync.lua` & `entity_sync_helper.lua`)**:
  - When a synced chest opens (regular chests, great treasure chests, utility boxes, steel/light/dark chests), root wands, spells (`card_action`), and pickable items (potions, pouches, stones, broken wands, etc.) spawned locally on each client are marked clientside (`ewext.notrack` + `ew_no_enemy_sync` + `ew_personal_wand`).
  - Each player still receives their own copy of the chest drop without N duplicates cluttering the floor for everyone.
  - Picking up an item syncs normally in your inventory, and dropping/throwing it removes `ew_personal_wand` / `ew_no_enemy_sync` so teammates can see and pick it up when shared.
- Includes all `v1.6.44`–`v1.6.23` changes (Apotheosis Void & timed Tinker Everywhere/buff revive fixes; 2× highest living teammate HP % zombie scaling; Synced Co-op Pause; Team Combat Log with outgoing damage, scoreboard & filters; Apotheosis Attunium teammate homing fix; polymorph pre-spawn guard; dead-entity guards in `apply_init`/`init_remote_entity`; Chaos/Greed Die wrapper fix; `ComponentGetValue2` nil-rejection & stale `EntityManager` retry; Fungal Shift fixes; Continue inventory protection; persistent run seeds & seed reconciliation; Steam lobby invites; crash backup `is_dead` fix; Holy Mountain exit tinkering restriction; auto-disable mod for single-player; Local's Entangled World branding; and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
