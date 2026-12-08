## Local's Entangled World v1.6.42

Synced Co-op Pause (in-game `Pause` keybind + proxy Pause/Resume button):

- **Co-op Pause (`Pause` / `Break` key + proxy button)**:
  - Press **`Pause` / `Break`** in-game (rebindable under **Mod Settings → Keybinds → Co-op pause button**) or click **Pause Game / Resume Game** in `noita_proxy`'s Lobby tab to pause or resume the world simulation for everyone simultaneously.
  - Uses NoitaPatcher's pause bit (`32`) + `OnPausePreUpdate()` to freeze gameplay cleanly without opening the Esc menu while keeping networking, the Pause keybind, and an on-screen **`GAME PAUSED` / `[ Resume ]`** overlay active.
  - Automatically syncs active pause state to late-joining / reconnecting players and clears pause on run reset / end run.
- Includes all `v1.6.41`–`v1.6.23` changes (Team Combat Log with outgoing damage, per-player scoreboard & filters; Local Health zombie HP matching highest living teammate HP %; Apotheosis Attunium teammate homing fix; polymorph pre-spawn guard; dead-entity guards in `apply_init`/`init_remote_entity`; Chaos/Greed Die wrapper fix; `ComponentGetValue2` nil-rejection & stale `EntityManager` retry; Fungal Shift fixes; Continue inventory protection; persistent run seeds & seed reconciliation; Steam lobby invites; crash backup `is_dead` fix; Holy Mountain exit tinkering restriction; auto-disable mod for single-player; Local's Entangled World branding; and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
