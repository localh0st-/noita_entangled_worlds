## Noita Entangled Worlds v1.6.17

Teammate HUD, optional Holy Mountain warp, per-slot crash-backup recovery UI, duplicate prop fixes, and team event toasts:

- **In-game Teammate Status HUD**:
  - Compact bottom-left overlay showing each teammate's color-coded HP, `[STATUE]` / `[DEAD]` / `[DC]` status, and distance in meters.
  - Toggleable at runtime via in-game mod settings (**misc → teammate status hud**, on by default).
- **Optional Holy Mountain Warp (late join & catch-up)**:
  - New host setting (**Allow Holy Mountain warp (late join)**, off by default).
  - Adds a **Warp** button next to living teammates inside a Holy Mountain in the proxy player list (works across all Noita languages), plus automatic warp for fresh late joiners spawning at the surface while a teammate is deeper inside a Holy Mountain, with 2 seconds of `PROTECTION_ALL` on arrival.
- **Per-Save-Slot Crash Backups & Recovery UI**:
  - Shows **Crash backup: \<age\>** and a manual **Restore Backup** button in the Lobby tab; resetting a save slot also clears that slot's `player_backup.dat`.
- **Hiisi Base Duplicate Props Fix & Team Event Toasts**:
  - Kills orphaned chunk-reloaded `ew_des` ghost props and spatially deduplicates newly spawned `ew_synced` physics props (e.g. Hiisi Base beds/props) spawned on top of already-tracked remote props.
  - Broadcasts reliable team-wide in-game notifications when a boss is defeated (`Boss defeated: <Name>!`) or a teammate angers the gods in a Holy Mountain (`<Name> angered the gods!`).
- Includes all `v1.6.16` features (powerful/rapid-fire wand lag fixes and incremental crash-recovery autosave).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
