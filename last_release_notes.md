## Noita Entangled Worlds v1.6.27

Long-run `spawn_once` fix, smarter crash backups, HM collapse protection, synced fungal shift banners, and Teammate HUD customization:

- **`spawn_once` tail-starvation & unbounded growth fix (`ewext`)**:
  - Switched batch slicing to `len.div_ceil(20)` so tail entries (`len % 20`) are never starved, capped `spawn_once` at 2,048 entries (`prune_spawn_once`), and switched removal to O(1) `swap_remove`.
- **Early crash backups & proxy match indicator**:
  - Crash backups now trigger early (5s cooldown) on wand/spell/inventory changes and Holy Mountain entry in addition to perk pickups and the 20s periodic autosave.
  - `noita_proxy` now shows backup `#seq`, age, and whether the backup **`matches run`** or belongs to a **`different seed/world`** right beside **Restore Backup**.
- **Optional HM collapse hold until last player exits**:
  - New host setting **"Hold HM collapse until last player exits"** keeps a Holy Mountain open while any living teammate is still inside the shop/perk area, collapsing only once the last player exits.
- **Synced Fungal Shift banner & immediate late-join catch-up**:
  - Broadcasts who shifted and the exact translated materials (`From -> To`) to everyone, safely applies shifts even if a teammate is dead/polymorphed, and syncs prior fungal shifts immediately on spawn for late joiners.
- **Teammate HUD polish**:
  - Added Mod Settings for HUD corner (`Bottom Right` / `Top Right` / `Bottom Left` / `Top Left`), compact mode, and biome / `[HM]` tags (highlighting teammates inside a Holy Mountain in cyan).
- Includes all `v1.6.26`–`v1.6.23` changes (Chaos/Greed Die co-op fixes, opt-in fresh-joiner HM warp, Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
