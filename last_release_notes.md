## Noita Entangled Worlds v1.6.13

Co-op gameplay settings UX, shared gold drops, richer pings, run progress, and live diagnostics:

- **Shared gold drops (first pickup wins)**: Optional host setting right under **Share Gold** (off by default). Dropped gold nuggets from enemies and chests appear for all players, but each nugget can only be picked up once — eliminating gold duping on Share Gold (with deferred spawning for out-of-range peers and deterministic same-frame pickup tie-breaking).
- **Shared global perks checklist + `EXTRA_PERK` global**:
  - Replaced manual ID typing with a 2-column **Shared global perks** checklist (plus **Share all** / **Ignore all** buttons) synced with the raw CSV box for modded IDs.
  - Added **Extra Perk in Holy Mountain (`EXTRA_PERK`)** to built-in global perks right alongside `EXTRA_SHOP_ITEM` (uncheck it in the checklist to revert).
- **Settings presets**: Built-in presets (*Standard Co-op*, *Shared Health*, *Hardcore Permadeath*, *PvP Arena*) plus save/overwrite/delete custom presets in both Host Settings and Lobby Game Settings (preserves current seed and world counter).
- **Richer player pings**: Pings now show the pinger's nickname and distance in meters (clamped on-screen), with modifier types: `Shift + Ping` for red `[!]` danger and `Ctrl + Ping` for gold `[$]` loot.
- **Run progress & perk inspector**: Player list now shows each player's current biome and collapsible perk list; lobby panel adds a collapsible **Run Progress** card tracking collected orbs and 12 major/miniboss kills.
- **Richer Save Slot metadata**: Save slots display seed, orb count, and last-played relative age (including live `save00` stats for the mounted slot).
- **Diagnostics & World Sync Performance Presets**:
  - Upgraded the lobby Connection Info tab into a full **Diagnostics** tab (available in both Steam and IP modes) with live chunk updates/sec, inbound world-decode queue & frame time, tracked DES entities/authorities, and an optional 1-line live diagnostics summary in the bottom status bar.
  - Added **World Sync Performance Presets** (*Smooth*, *Balanced*, *Fast*) adjustable live from Local Settings or Diagnostics without restarting the lobby.

> **Note:** Because `GameSettings` and `NetMsg` include new fields (`shared_gold_drops`, `PlayerRunStatus`), all players in a lobby should update to `v1.6.13`.

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
