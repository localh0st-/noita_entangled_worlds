## Local's Entangled World v1.6.39

Fix `EntityAddComponent2` dead-entity errors in `ewext.netmanager_recv`:

- **Guard dead/unloaded entities in `RemoteDiffModel::apply_init` & `init_remote_entity` (`ewext`)**:
  - `RemoteDiffModel::apply_init` now checks `ent.is_alive()` before inserting entities from `waiting_for_lid` into `tracked` and calling `init_remote_entity`, evicting dead entities from `EntityManager` instead of trying to attach components to unloaded IDs.
  - `init_remote_entity`, `LocalizeEntity`, and `entity_grabbed` also bail out cleanly when `!entity.is_alive()`.
- Includes all `v1.6.38`–`v1.6.23` changes (Chaos/Greed Die recursive `shoot_projectile` wrapper fix & remote kick/damage forwarding, `ComponentGetValue2` nil-rejection & automatic stale `EntityManager` refresh/retry, `ComponentTag::EwImmortal`, Fungal Shift pre-conversion material names & shifter banner & late-join shift count sync, Continue inventory protection, persistent run seeds & automatic host-to-client seed reconciliation, global TWWE late-join fix, Steam lobby invites, persistent Steam/GOG mode switching, dead-state `is_dead` crash backup flag, per-player Holy Mountain exit tinkering restriction, auto-disable mod for single-player, Local's Entangled World branding, independent macOS release uploads, and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
