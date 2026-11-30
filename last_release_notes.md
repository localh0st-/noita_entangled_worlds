## Noita Entangled Worlds v1.6.18

Fix for invulnerable (zero-damage) enemies in entity sync:

- **Fix invulnerable enemies (`ew_immortal` / HP sync)**:
  - Strip any leaked `ew_immortal` component (and reset `wait_for_kill_flag_on_death` / `physics_objects_damage`) when an entity becomes locally tracked or transferred, and strip `ew_immortal` from taken-over items/wands.
  - Added a self-healing guard in `immortal.lua` so if a locally owned entity (`ew_gid_lid.value_bool == true`) still carries `ew_immortal`, it immediately removes it and lets full damage through.
  - Updated `LocalDiffModelTracker::update_entity` and `SpawnOnce::Enemy` to look up `DamageModelComponent` including disabled components (and fall back to `entity.kill()` when absent on `SpawnOnce::Enemy`).
- **Fix per-frame Lua error spam / stale entity cache crashes**:
  - Guard `PhysicsBodyIDGetTransform` and `PhysicsBodyIDSetTransform` against Noita's invalid body sentinel (`2147483647` / `i32::MAX`) and negative IDs.
  - Evict stale `EntityManager` component caches on `ComponentGetValue2` errors (in `check_all_phys_init`, `RemoteDiffModel::apply_entities`, and `LocalDiffModel::update_tracked_entities`) so deleted component IDs are refreshed instead of throwing every frame.
- Includes all `v1.6.17` features (in-game Teammate Status HUD, optional Holy Mountain warp for late join / catch-up, per-save-slot crash backup UI, Hiisi Base duplicate prop fix, and boss/Stevari team event toasts).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
