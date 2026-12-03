## Noita Entangled Worlds v1.6.30

Smooth native Steam-rich Invite Friends UI, 5s invite resend cooldown, and improved Friends' Lobbies:

- **Smooth native Steam-rich Invite Friends list** (replaces laggy Steam Overlay dialog):
  - Renders real 32×32 **Steam avatars** (lazy-loaded once and GPU-cached), Steam status colors, and rich subtitles (`Playing Noita`, `Playing Noita · In a lobby`, `Online · Played Noita recently`, `Away`, `Snooze`, `Busy`) with 1-click native Steam invites.
  - **5-second invite resend cooldown**: shows a live **`Invited (5s)`** countdown after inviting someone, then re-enables **Invite** so you can resend if they missed it without spam.
  - Defaults to showing only online friends currently running Noita / `noita_proxy` or played with recently (Steam `coplay` + remembered co-op teammates in `proxy_settings.ron`), with a **"Show all online friends"** toggle and search box.
  - Caches Steam friend & lobby queries (2–3s TTL + **Refresh** button) so scrolling and typing stay silky smooth.
- **Always-visible, scrollable Friends in lobbies**:
  - Wrapped the **Connect by Steam** panel in a `ScrollArea` so friends' lobbies never clip on smaller windows and displays a live `Friends in lobbies: none` indicator when empty.
- Includes all `v1.6.28`–`v1.6.23` changes (native Steam invite accept & Rich Presence, `spawn_once` fix, early wand/HM crash backups + match UI, optional HM collapse hold, synced fungal shift banners, Teammate HUD customization, Chaos/Greed Die sync fixes, opt-in fresh-joiner HM warp, and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
