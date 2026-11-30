## Noita Entangled Worlds v1.6.16

Rapid/powerful wand lag fixes and incremental crash-recovery autosave:

- **Incremental crash-recovery autosave (host & clients)**:
  - Periodically snapshots your local wands, spells, items, perks, HP, gold, and position to `player_backup.dat` (every 20 seconds, and within 5 seconds of perk pickups) using atomic file writes.
  - If Noita crashes mid-run and loses or rolls back your local `save00`, relaunching into the same run (`world_seed` + `world_num`) automatically recovers your gear, perks, HP, gold, and position. Clean Save & Quit resumes normally without overwriting Noita's save; cleared automatically on End Run, world reset, and Permadeath death.
- **Powerful / rapid-fire wand lag fixes**:
  - Cached static `config_explosion` fields once per projectile in `explosion_cuts.lua` instead of re-reading 7 fields every frame.
  - Deduplicated and budgeted `CellEaterComponent` (`cut_through_world_line` / `cut_through_world_circle`) and `MagicConvertMaterialComponent` cuts to 16/frame so Matter Eater, Black Hole, and Ground to Sand spam can no longer stall the host proxy.
  - Merged duplicate `LuaComponent` scans in `OnProjectileFired` and capped per-frame `ewext.sync_projectile` bursts to 16/frame so Divide-By/multicast wands don't flood DES.
  - Added an optional in-game mod setting (**misc → reduce teammate wand particles**, off by default) to disable particles and lights on remote teammates' projectiles during heavy wand spam.
- Includes all `v1.6.15` features (Holy Mountain gold revive with configurable HP %, toggleable global Tinker with Wands Everywhere, and cause-of-death fixes).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
