## Local's Entangled World v1.6.31

Auto-disable mod for single-player, cleaner invite UI, and rebrand to Local's Entangled World:

- **Auto-disable mod unless launched via proxy**:
  - Added **"Auto-disable EW mod for single-player"** (enabled by default): `noita_proxy` automatically enables the mod in `save00/mod_config.xml` right before launching Noita, and disables it again when Noita exits, you leave a lobby, or the proxy closes — keeping vanilla single-player runs and Steam achievements untouched.
  - Added an in-mod crash safety net (`init.lua`, `no_default_death_handling.lua`, `has_flag_hook.lua`): if Noita is launched without `NP_NOITA_ADDR` (not via proxy), the mod stays inactive and passes death/flag hooks straight through to vanilla.
- **Cleaner Invite Friends cooldown**:
  - Removed the countdown timer text on the Invite button; shows a clean green **`Invited`** during the 5-second cooldown before silently re-enabling **Invite**.
- **Rebranded to Local's Entangled World**:
  - Updated the Noita Mods menu name to **Local's Entangled World** and the proxy window title to **Local's Entangled World Proxy** (internal `quant.ew` mod ID preserved for full compatibility with existing saves/settings).
- Includes all `v1.6.30`–`v1.6.23` changes (smooth native Steam-rich Invite Friends UI with avatars & Noita/recent filter, automatic Friends' Lobbies, `spawn_once` fix, early wand/HM crash backups + match UI, optional HM collapse hold, synced fungal shift banners, Teammate HUD customization, Chaos/Greed Die sync fixes, opt-in fresh-joiner HM warp, and Steam P2P stability).

## Installation

Download and unpack `noita_proxy-win.zip` or `noita_proxy-linux.zip`, depending on your OS. After that, launch the proxy.

Proxy is able to download and install the mod automatically. There is no need to download the mod (`quant.ew.zip`) manually.

You'll be prompted for a path to `noita.exe` when launching the proxy for the first time.
It should be detected automatically as long as you use steam version of the game and steam is launched.

## Updating

There is a button in bottom-left corner on noita_proxy's main screen that allows to auto-update to a new version when one is available.
