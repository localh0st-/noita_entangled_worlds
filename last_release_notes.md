## Noita Entangled Worlds v1.6.28

Native Steam invites & automatic Friends' Lobbies discovery:

- **Automatic Friends' Lobbies list**:
  - Automatically detects Steam friends playing Noita in Entangled Worlds lobbies (works for **Friends-Only** and **Public** lobbies with zero lobby codes).
  - Shows a **"Friends in lobbies"** 1-click **Join** list right on the main Steam Connect panel and a **"Friends' Lobbies"** section at the top of the Lobby List window.
- **Native Steam Invites & Rich Presence**:
  - Added an **"Invite Friends"** button next to **Copy lobby ID** inside Steam lobbies, opening a searchable online Steam friends list (`(In Noita)` friends pinned first) with 1-click native Steam invites and a **Steam Overlay** fallback button.
  - Publishes Steam Rich Presence (`+connect_lobby <id>`) while in a lobby so friends see Steam's native **Join Game** option.
- **1-click Steam Invite Accept (`GameLobbyJoinRequested`) & `+connect_lobby` CLI**:
  - Accepting a Steam invite while `noita_proxy` is open automatically joins the lobby from the main menu (or shows a **Join Invited Lobby** banner if you're already in another lobby).
  - Also supports Steam's `+connect_lobby <id>` launch argument.
- Includes all `v1.6.27`–`v1.6.23` changes (`spawn_once` fix, early wand/HM crash backups + match UI, optional HM collapse hold, synced fungal shift banners, Teammate HUD customization, Chaos/Greed Die sync fixes, opt-in fresh-joiner HM warp, and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
