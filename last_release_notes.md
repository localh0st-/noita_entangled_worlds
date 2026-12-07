## Local's Entangled World v1.6.37

Fix recurring `ComponentGetValue2` nil-coercion stale component cache bug in `noita_api`/`ewext`:

- **Detect `nil` returns from `ComponentGetValue2` / `ComponentObjectGetValue2` (`noita_api`)**:
  - Previously, `LuaGetValue` silently coerced `nil` into `Ok(false)` / `Ok(0)` / `Ok(0.0)` / `Ok(vec![])` for non-optional primitive and `Vec` fields, so deleted cached components (like `PhysicsBody2Component::m_initialized`, `ItemComponent::play_hover_animation`, `DamageModelComponent::hp`, `StatusEffectDataComponent::stain_effects`, etc.) never returned `Err` and bypassed `EntityManager` stale-cache recovery every frame.
  - Added `LuaGetValue::accepts_nil()` (`true` only for `Option<...>`, `Option<EntityID>`, `Option<ComponentID>`, and `()`) and returned `Err` on unexpected `nil` in `raw::component_get_value` and `raw::component_object_get_value`.
- **Auto-refresh and retry on stale component errors (`ewext`)**:
  - `LocalDiffModel::update_tracked_entities` and `RemoteDiffModel::apply_entities` (`apply_cheap_pos`, `apply_pending_hp`, and `inner`) now refresh the entity's cached snapshot in `EntityManager` and retry once when a component read fails on a live entity, instead of untracking the entity or leaving deleted component IDs cached.
- Includes all `v1.6.36`–`v1.6.23` changes (stale `EntityManager` loop recovery & `ComponentTag::EwImmortal`, Fungal Shift pre-conversion material names & shifter banner & late-join shift count sync, Continue inventory protection, persistent run seeds & automatic host-to-client seed reconciliation, global TWWE late-join fix, Steam lobby invites, persistent Steam/GOG mode switching, dead-state `is_dead` crash backup flag, per-player Holy Mountain exit tinkering restriction, auto-disable mod for single-player, Local's Entangled World branding, independent macOS release uploads, and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
