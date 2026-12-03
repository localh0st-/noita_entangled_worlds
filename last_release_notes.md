## Noita Entangled Worlds v1.6.23

Disconnect resilience, auto crash recovery fixes, Holy Mountain late-join + in-game warp, and HUD layout polish:

- **Disconnect & Steam P2P stability fixes**:
  - Raised Steam P2P socket `SendBufferSize` from 512 KB to 4 MB, `SendRateMin`/`Max` to 512 KB–4 MB/s, and `TimeoutConnected` to 45s.
  - Fixed `SendBacklog::drain` falsely kicking/backing out players after 30s of sustained high-throughput traffic even while messages were actively draining (now tracks forward progress via `last_progress`), and non-host peer stalls on clients now reconnect just that P2P link instead of leaving the lobby.
  - Mid-run P2P reconnects on the same seed/world no longer wipe live client world/DES/flag state.
  - Raised loopback proxy↔Noita TCP write timeout from 10s to 30s, and stopped per-frame `Channel disconnected` stack-trace spam in `net.lua` (shows a single clean disconnect notice).
  - Fixed stale component cache errors in `des_item_thrown` (`ewext`).
- **Auto crash recovery fixes**:
  - Backups now save and restore **both** quick-bar wands/items and the full spell inventory (`inventory_full`), match reliably via `proxy_seed` (no longer broken by `world_num` resetting on host proxy restart), retry up to frame 120 if spawn/seed isn't ready yet, auto-restore on `New Game` / older `Continue` / fresh-spawn resets with 3s of `PROTECTION_ALL`, and log recovery decisions to `logger.txt`.
- **Holy Mountain late-join warp & in-game `[Warp to HM]` button**:
  - Tracks and syncs the team's most recently visited Holy Mountain (anchored at the safe portal landing pool, persisted in run globals, synced to late joiners on spawn).
  - Fresh late joiners auto-warp to a teammate in a Holy Mountain or the team's most recently visited Holy Mountain with 3s of `PROTECTION_ALL`.
  - Added a clickable **`[Warp to HM]`** button directly inside Noita's HUD (no alt-tabbing to `noita_proxy`, 5s cooldown).
- **Teammate Status HUD placement**:
  - Moved the Teammate Status HUD (and `[Warp to HM]` button) to the **bottom-right** corner, right-aligned and clear of the bottom-left in-game event log.
- Includes all `v1.6.22` / `v1.6.21` / `v1.6.19` changes (Wand/Item Radar ignoring teammates, per-player world wands, `host_world_priority` default `false`, and periodic dirty-chunk checkpointing).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
