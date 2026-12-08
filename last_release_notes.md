## Local's Entangled World v1.6.41

Team-wide Combat Log with outgoing damage, scoreboard & filters, plus a Local Health zombie HP scaling option:

- **Combat Log: Teammates, Outgoing Damage, Scoreboard & Filters (`Combat Log` tab)**:
  - Tracks outgoing damage dealt to enemies, bosses, minibosses, and target dummies without double-counting (the enemy's owning peer credits the attacking player accurately even for remote teammates' projectiles, batching rapid hits every 15 frames and flushing immediately on kills).
  - Syncs combat events across all lobby peers via `NetMsg::CombatLogEvent` so you see damage dealt, damage taken, heals, deaths, and revives for yourself and every teammate.
  - Added a clickable per-player scoreboard (`Dealt / Taken / Healed / Deaths`), player dropdown (`All players`, `Me`, or any teammate), event-type checkboxes (`Dealt`, `Taken`, `Heals`, `Deaths/Revives`), `Deaths only` & `Reset` buttons, live `Search`, `Min HP` threshold filter, and filtered `Copy` export.
- **Local Health (Normal / Zombie mode): Match highest living teammate HP %**:
  - New host setting **Zombie HP matches highest teammate HP %** (under Local Health -> Normal): when enabled, a downed player's zombie spawns at the same HP % as the healthiest living teammate instead of 100% HP (with a 1 HP floor and 100% fallback if no living teammates remain).
- Includes all `v1.6.40`–`v1.6.23` changes (Personal Combat Log, Apotheosis Attunium teammate homing fix, polymorph pre-spawn guard, dead-entity guards in `apply_init`/`init_remote_entity`, Chaos/Greed Die wrapper fix, `ComponentGetValue2` nil-rejection & stale `EntityManager` retry, `ComponentTag::EwImmortal`, Fungal Shift material/banner/sync fixes, Continue inventory protection, persistent run seeds & seed reconciliation, Steam lobby invites, crash backup `is_dead` fix, Holy Mountain exit tinkering restriction, auto-disable mod for single-player, Local's Entangled World branding, and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
