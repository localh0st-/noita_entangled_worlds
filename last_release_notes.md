## Local's Entangled World v1.6.40

Personal Combat & Death Log in `noita_proxy`, Apotheosis Attunium homing fix, and pre-spawn polymorph fix:

- **Personal Combat & Death Log in `noita_proxy` (`Combat Log` tab)**:
  - New `combat_log` mod system streams personal incoming damage, healing, deaths (both Local Health & Shared Health), and revives to the proxy with real HP amounts, remaining/max HP, damage cause, attacker/source/teammate/`Self`, and biome.
  - Groups rapid consecutive damage/heal ticks from the same source within `1.2s` (e.g. `-24 (x6)` for fire/toxic/acid), highlights your **Last death** at the top of the tab, shows total damage/healing/death counts, and includes **Show heals** / **Deaths & revives only** filters plus **Copy** and **Clear** buttons.
- **Fixed Apotheosis Attunium homing on teammates**:
  - Appended `attunium_homing_fix.lua` to `attunium_homing_shoot.lua` and added a runtime `HomingComponent` safety net in `init.lua` so projectiles fired by players (local or remote teammates) that lack the `"projectile_player"` tag target `"homing_target"` (enemies) at player homing strength (`100`) instead of falling back to `"prey"` (players).
- **Fixed `polymorph.lua` nil `ctx.my_player` error on world load**:
  - Guarded `ctx.my_player ~= nil` in `polymorph.on_projectile_fired` when world/mod scripts fire projectiles before the local player spawns.
- Includes all `v1.6.39`–`v1.6.23` changes (dead-entity guards in `apply_init`/`init_remote_entity`, Chaos/Greed Die recursive `shoot_projectile` wrapper fix & remote kick/damage forwarding, `ComponentGetValue2` nil-rejection & automatic stale `EntityManager` refresh/retry, `ComponentTag::EwImmortal`, Fungal Shift pre-conversion material names & shifter banner & late-join shift count sync, Continue inventory protection, persistent run seeds & automatic host-to-client seed reconciliation, global TWWE late-join fix, Steam lobby invites, persistent Steam/GOG mode switching, dead-state `is_dead` crash backup flag, per-player Holy Mountain exit tinkering restriction, auto-disable mod for single-player, Local's Entangled World branding, independent macOS release uploads, and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
