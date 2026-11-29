## Noita Entangled Worlds v1.6.14

Fix stalled client chunk requests & authority handoffs on quiet chunks, plus proxy setting for host priority:

- Fix clients failing to request or receive updates for quiet chunks: process all locally seen chunks in `WorldManager::add_end` (not only pixel-dirty chunks) so untouched static chunks still request authority/listening, upgrade priority when approaching, notify listeners on authority priority changes, and complete `LoseAuthority` handoffs immediately (while still sending 0 pixel-delta bytes for quiet chunks).
- Add 3-second timeout recovery (`reconcile_stalled_states`) for chunks wedged in `WaitingForAuthority`, `Transfer`, or `WantToGetAuth`, and immediately re-request live chunks in `handle_peer_left` instead of leaving stale pixels stranded in `outbound_model`.
- Add `"prefer host authority for onscreen chunks"` toggle (`host_world_priority`, default on) in `noita_proxy` Game Settings, synced from host to clients.
- Includes all `v1.6.9`–`v1.6.13` fixes: 30/15/7.5 Hz onscreen world sync cadence, 2s wall-clock listener drift reconciliation, full-chunk liquid/fire reconciliation, Holy Mountain statue physics holds, Defender mitigations, and mod switcher.

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
