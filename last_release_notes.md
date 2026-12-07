## Local's Entangled World v1.6.36

Fix stale component cache `ComponentGetValue2` spam in `ewext`/`noita_api`:

- **Auto-refresh stale `EntityManager` component snapshots (`noita_api`, `ewext`)**:
  - Added `EntityHandle::refresh()` and `EntityHandle::evict_other()` so when Noita or a Lua script removes components from a tracked entity outside `EntityManager`, cached component loops (`SpriteComponent` animations on local/remote entities, `ew_synced_var`, `active`, `drops_gold`, `update_pending_authority`, `get_var_or_default_unknown`, die-roll sprites) break on the first missing component ID, rebuild the snapshot from Noita, and retry once instead of spamming `ComponentGetValue2 ... couldn't find component with id` every frame.
  - Fixed `check_all_phys_init()` refreshing in place rather than calling `clear_current()` while the `EntityHandle` is still active.
- **Keep `ew_immortal` and dead entities in sync with `EntityManager`**:
  - Added `ComponentTag::EwImmortal` and routed `ew_immortal` tagging/removal through `EntityHandle` (plus evicting held wands after stripping `ew_immortal` and calling `handle.forget()` on dead entities).
- Includes all `v1.6.35`–`v1.6.23` changes (Fungal Shift pre-conversion material names, custom banner for shifter, late-join `fungal_shift_iteration` sync, Continue inventory protection, persistent run seeds & automatic host-to-client seed reconciliation, global TWWE late-join fix, Steam lobby invites, persistent Steam/GOG mode switching, dead-state `is_dead` crash backup flag, per-player Holy Mountain exit tinkering restriction, auto-disable mod for single-player, Local's Entangled World branding, independent macOS release uploads, and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
