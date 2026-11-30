## Noita Entangled Worlds v1.6.14

Holy Mountain gold revive for Heart Statues, toggleable global Tinker with Wands Everywhere, and cause-of-death fixes:

- **Revive in Holy Mountain for gold (`LocalHealthMode::Alternate`)**:
  - Optional checkbox under **Local Health (Alternate)** (works with the existing *"Don't let Heart Statue run away"* checkbox).
  - Carrying a fallen teammate's Heart Statue inside a Holy Mountain shows a live HUD prompt with the gold cost; dropping/throwing it inside a Holy Mountain pays the gold and revives them (after a brief settle delay so throwing it at a **Full HP heart** still revives for free).
  - Automatic depth-tier + shared team escalation pricing (`100`–`1200` base by Holy Mountain depth × `1.6^team_revives`, persisted in `world_state` and synced to late joiners).
- **Toggleable global Tinker with Wands Everywhere**: Added a **"Share Tinker with Wands Everywhere globally"** checkbox under Shared global perks — off by default (keeps the original proximity aura), or turn on to share `EDIT_WANDS_EVERYWHERE` globally with all teammates.
- **Cause of death fixes**:
  - Ignore `damage <= 0` (heals / 0-damage ticks) and empty strings so they no longer overwrite the real cause of death in Local Health or Shared Health.
  - Show the translated killer enemy name in Local Health death chat when killed by an enemy.
  - Properly restore fake-polymorphed players (`notplayer` / `heart_statue`) in `do_game_over` and pass the last team death cause to the Game Over screen instead of always showing `"No players are alive"` or blank.

> **Note:** Because `GameSettings` includes new fields (`revive_in_hm_gold`, `global_twwe`), all players in a lobby should update to `v1.6.14`.

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
