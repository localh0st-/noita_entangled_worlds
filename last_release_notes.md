## Local's Entangled World v1.6.33

Global Tinker with Wands Everywhere late-join sync fix:

- **Fixed late joiners missing global Tinker with Wands Everywhere (`global_twwe`)**:
  - Initialized `global_perks` (including `global_twwe` and `disabled_globals`) before `perk_fns.update_perks()` runs on initial network sync, so incoming `EDIT_WANDS_EVERYWHERE` perks from teammates on frame 1 are no longer dropped before `perk_fns.on_world_update()` initializes.
  - Added reactive backfill if `proxy_opt` updates after peer perks arrive, kept queued global perks intact while dead/polymorphed instead of clearing `to_spawn` prematurely, and broadcast perks immediately when a new player connects.
- Includes all `v1.6.32`–`v1.6.23` changes (Steam lobby invites via `InviteUserToLobby` + `GameRichPresenceJoinRequested`, persistent Steam/GOG mode switching, dead-state `is_dead` crash backup flag, per-player Holy Mountain exit tinkering restriction, auto-disable mod for single-player, Local's Entangled World branding, independent macOS release uploads, and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
