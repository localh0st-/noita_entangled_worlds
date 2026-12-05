## Local's Entangled World v1.6.34

Continue-save inventory protection, persistent run seeds, and automatic host-to-client seed reconciliation:

- **Fixed Continue wiping inventory items/spells (`ewext`)**:
  - `entity_sync` (`on_new_entity(..., kill = true)`) no longer kills items or spells inside the local player's inventory (`item_in_my_inventory`) when loading a saved run via **Continue**; stale `ew_des` tags are stripped instead.
  - Also strips `ew_des` from child spells inside wands when an item is picked up or taken over.
- **Fixed run seed changing across Save & Quit / proxy restarts / updates**:
  - Host now persists `RunInfo { seed }` immediately when Noita connects (`on_ms_connection`), drops `ConnectedLobby` before reloading save state in `switch_to_connect()`, and flushes run state cleanly on window close (`on_exit()`).
  - Random seeds now generate in Noita's native 32-bit range so proxy Save Slot seeds match Noita's pause-menu world seed 1-to-1.
- **Automatic world seed reconciliation for existing runs**:
  - When the host loads a saved world whose real `world_seed` differs from the proxy's seed (e.g. an existing run that drifted before `v1.6.34`), the host mod reports the real loaded seed to the host proxy, which updates & persists `RunInfo` and broadcasts `NetMsg::SyncWorldSeed` to all connected clients.
  - Crash backup matching also checks the backup's real `world_seed` against the reconciled `proxy_seed` so pre-`v1.6.34` backups stay valid.
- Includes all `v1.6.33`–`v1.6.23` changes (global TWWE late-join fix, Steam lobby invites via `InviteUserToLobby` + `GameRichPresenceJoinRequested`, persistent Steam/GOG mode switching, dead-state `is_dead` crash backup flag, per-player Holy Mountain exit tinkering restriction, auto-disable mod for single-player, Local's Entangled World branding, independent macOS release uploads, and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
