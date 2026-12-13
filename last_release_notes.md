## Local's Entangled World v1.6.44

Fixed Apotheosis Void & timed Tinker Everywhere / buff loss and corruption on death/revive:

- **Fixed Apotheosis Void (`APOTHEOSIS_VOID`) & timed Tinker Everywhere on death/revive**:
  - Updated `remove_stuff()` in `local_health.lua` so reviving no longer deletes `EDIT_WANDS_EVERYWHERE` (such as Void's 20-minute `effect_tinker_with_wands_temporary.xml`), `RESPAWN`, or long (>= 60s) beneficial protection/utility `GameEffectComponent` buffs while still clearing harmful debuffs, stains, fire, and projectiles.
  - Tagged EW's proximity Tinker Everywhere aura (`twwe.xml`) with `ew_twwe_aura` and updated `player_sync.lua` to only remove EW's own aura entity on revive instead of blindly deleting any non-`perk_entity` `EDIT_WANDS_EVERYWHERE` child.
  - Updated `perk_fns.lua` and `local_health.lua` to skip `one_off_effect` perks (and explicitly ignore `APOTHEOSIS_VOID`) when applying perks to zombies and remote player entities, preventing `APOTHEOSIS_VOID_COUNT` from multiplying on every death or leaking to teammates' worlds.
  - Added `EDIT_WANDS_EVERYWHERE` to `game_effect_sync.lua`'s `IGNORE_EFFECTS` so timed tinker effects aren't cloned onto remote player entities.
- Includes all `v1.6.43`–`v1.6.23` changes (2× highest living teammate HP % zombie scaling; Synced Co-op Pause via Pause/Break keybind, on-screen overlay & proxy Pause/Resume button; Team Combat Log with outgoing damage, per-player scoreboard & filters; Apotheosis Attunium teammate homing fix; polymorph pre-spawn guard; dead-entity guards in `apply_init`/`init_remote_entity`; Chaos/Greed Die wrapper fix; `ComponentGetValue2` nil-rejection & stale `EntityManager` retry; Fungal Shift fixes; Continue inventory protection; persistent run seeds & seed reconciliation; Steam lobby invites; crash backup `is_dead` fix; Holy Mountain exit tinkering restriction; auto-disable mod for single-player; Local's Entangled World branding; and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
