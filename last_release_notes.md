## Local's Entangled World v1.6.32

Steam invite & lobby discovery fixes, dead-state crash backup preservation, Holy Mountain per-player exit fix, and macOS release pipeline reliability:

- **Fixed Steam invites & GOG/Spacewar mode mismatch**:
  - Switched `Invite` to send a true Steam Matchmaking lobby invite (`ISteamMatchmaking::InviteUserToLobby`) instead of only a Rich Presence game invite, AND added a `GameRichPresenceJoinRequested` callback alongside `GameLobbyJoinRequested` so accepting either a lobby invite or Steam Friends "Join Game" lands straight in the lobby inside `noita_proxy`.
  - Requested lobby metadata (`RequestLobbyData`) when scanning Friends' Lobbies so version/name/mode populate reliably.
  - Added an obvious **GOG / Spacewar mode (App 480)** warning + one-click **Switch to Steam mode** button on the Steam Connect screen, and made mode switching persist `spacewars` in saved settings so it doesn't revert to GOG/Spacewar on next launch.
- **Dead-state crash backup flag (`is_dead`)**:
  - Dying in any LocalHealth mode (Notplayer, Heart Statue, or PermaDeath) immediately snapshots your gear, perks, gold, and death position with `is_dead = true` instead of leaving a stale alive backup behind.
  - Rejoining via **Continue** while dead skips auto-restore and keeps you dead; manual **Restore Backup** is also blocked while dead.
  - Crashing while dead and rejoining via **New Game** restores your wands, perks, gold, and death position and transitions straight back into the dead state (Notplayer / Heart Statue / PermaDeath) — preventing accidental/exploited resurrection while preserving your gear for when teammates revive you.
  - Reviving immediately writes a fresh alive (`is_dead = false`) backup; full team game-over (`EndRun`) continues to purge the backup.
- **Removed `Hold HM collapse until last player exits`**:
  - Removed the `hold_hm_collapse` setting so exiting a Holy Mountain always disables wand tinkering immediately for the exiting player (teammates still inside retain their own local tinkering zones until they each exit, and physical rubble remains disabled in EW).
- **Independent macOS release artifact uploads**:
  - Updated `release-macos.yml` to run on version tags (`v*`) / manual dispatch with `fail-fast: false`, so `arm64` and `intel` macOS builds each attach their zip to the GitHub Release independently as soon as they finish.
- Includes all `v1.6.31`–`v1.6.23` changes (auto-disable mod for single-player, Local's Entangled World branding, smooth native Steam-rich Invite Friends UI with avatars & Noita/recent filter, automatic Friends' Lobbies, `spawn_once` fix, early wand/HM crash backups + match UI, synced fungal shift banners, Teammate HUD customization, Chaos/Greed Die sync fixes, opt-in fresh-joiner HM warp, and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
