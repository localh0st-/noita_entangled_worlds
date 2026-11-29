## Noita Entangled Worlds v1.6.11

World sync, dynamic liquid/fire reconciliation, and Holy Mountain statue fixes:

- Fix `'struct EncodedAreaHeader' has no member named 'w'` runtime error in `world_sync.lua` (`header.width` / `header.height`), which broke inbound world chunk decoding in `v1.6.10`.
- Fix dynamic liquid volume mismatches and one-sided burning/respawning: reconcile full authoritative chunks on inbound deltas (fixing liquid duplication from upstream delta-only writes when listeners' local cellular automata drift) and add grace-window silent drift reconciliation for quiet `Listening` chunks so un-synced local fires or stray liquids do not burn/accumulate locally and later respawn.
- Fix Holy Mountain statues (and other dynamic Box2D props) falling through floors into the biome below: hold dynamic `PhysicsBodyComponent` / `PhysicsBody2Component` entities static until terrain underneath them is loaded and within active Box2D range, retry `phys_later` while Box2D bodies finish initializing, and widen floor streaming checks for `spawn_statue`.
- Includes all `v1.6.9`–`v1.6.10` changes: Windows Defender `Wacatac.B!ml` false-positive mitigations, `scripts/switch_ew_mod.ps1` mod switcher, cell `is_burning` / `is_static` sync, chunk loading / pop-in fixes, and wand/shop placement fixes.

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
