## Local's Entangled World v1.6.43

Updated Local Health zombie HP scaling to 2× highest living teammate HP % (capped at 100%):

- **Local Health (Normal / Zombie mode): `Zombie HP = 2x highest teammate HP % (max 100%)`**:
  - When enabled, downed players' zombies now spawn at `min(100%, 2 × highest living teammate HP %)` (with a 1 HP floor and 100% fallback if no living teammates remain).
  - Updated the Game Settings checkbox label and tooltip to reflect the 2× scaling.
- Includes all `v1.6.42`–`v1.6.23` changes (Synced Co-op Pause via Pause/Break keybind, on-screen overlay & proxy Pause/Resume button; Team Combat Log with outgoing damage, per-player scoreboard & filters; Apotheosis Attunium teammate homing fix; polymorph pre-spawn guard; dead-entity guards in `apply_init`/`init_remote_entity`; Chaos/Greed Die wrapper fix; `ComponentGetValue2` nil-rejection & stale `EntityManager` retry; Fungal Shift fixes; Continue inventory protection; persistent run seeds & seed reconciliation; Steam lobby invites; crash backup `is_dead` fix; Holy Mountain exit tinkering restriction; auto-disable mod for single-player; Local's Entangled World branding; and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
