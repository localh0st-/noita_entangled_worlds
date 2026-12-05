use std::{
    env,
    ffi::{CStr, c_void},
    sync::Arc,
    thread,
    time::Duration,
};

use crossbeam::channel;
use eframe::egui::{self, RichText, TextureHandle, Ui};
use steamworks::{
    Callback, CallbackHandle, FriendFlags, FriendState, GameLobbyJoinRequested, LobbyId, SResult,
    SteamAPIInitError, SteamId,
};
use tokio::time;
use tracing::{error, info, warn};

use crate::{game_settings::GameMode, releases::Version};

pub struct SteamUserAvatar {
    avatar: TextureHandle,
}

impl SteamUserAvatar {
    pub fn display_with_labels(&self, ui: &mut Ui, label_top: &str, label_bottom: &str) {
        let image = egui::Image::new(&self.avatar).fit_to_exact_size([32.0, 32.0].into());
        ui.scope(|ui| {
            ui.set_min_width(200.0);
            ui.horizontal(|ui| {
                ui.add(image);
                ui.vertical(|ui| {
                    ui.label(RichText::new(label_top).size(14.0));
                    ui.label(RichText::new(label_bottom).size(11.0));
                });
            });
        });
    }
}

pub(crate) enum MaybeLobbyList {
    Pending,
    List(Arc<Vec<LobbyId>>),
    Errored,
}

enum LobbyListState {
    None,
    Pending {
        list: Arc<Vec<LobbyId>>,
        receiver: tokio::sync::oneshot::Receiver<SResult<Vec<LobbyId>>>,
    },
    List {
        list: Arc<Vec<LobbyId>>,
    },
    Errored,
}

impl LobbyListState {
    fn is_none(&self) -> bool {
        matches!(self, LobbyListState::None)
    }
    fn try_resolve(&mut self) -> MaybeLobbyList {
        match self {
            LobbyListState::None => MaybeLobbyList::Pending,
            LobbyListState::Pending { list, receiver } => {
                let r = if list.is_empty() {
                    MaybeLobbyList::Pending
                } else {
                    MaybeLobbyList::List(list.clone())
                };
                if let Ok(lst) = receiver.try_recv() {
                    match lst {
                        Ok(list) => *self = LobbyListState::List { list: list.into() },
                        Err(err) => {
                            warn!("Failed to get lobby list: {:?}", err);
                            *self = LobbyListState::Errored
                        }
                    }
                }
                r
            }
            LobbyListState::List { list } => MaybeLobbyList::List(list.clone()),
            LobbyListState::Errored => MaybeLobbyList::Errored,
        }
    }
}

pub struct LobbyInfo {
    pub member_count: usize,
    pub member_limit: usize,
    pub version: Option<Version>,
    pub data: LobbyExtraData,
    pub is_noita_online: bool,
}

#[derive(Clone)]
pub struct FriendLobby {
    pub lobby_id: LobbyId,
    pub friend_names: Vec<String>,
}

#[derive(Clone)]
pub struct OnlineFriend {
    pub id: SteamId,
    pub name: String,
    pub state: FriendState,
    pub in_noita: bool,
    pub in_lobby: bool,
    pub played_noita_recently: bool,
}

struct RichPresenceJoinRequested {
    friend_steam_id: SteamId,
    connect: String,
}

unsafe impl Callback for RichPresenceJoinRequested {
    const ID: i32 = 300 + 37;
    const SIZE: i32 =
        std::mem::size_of::<steamworks::sys::GameRichPresenceJoinRequested_t>() as i32;

    unsafe fn from_raw(raw: *mut c_void) -> Self {
        let val = unsafe { &*(raw as *const steamworks::sys::GameRichPresenceJoinRequested_t) };
        let friend_steam_id =
            SteamId::from_raw(unsafe { val.m_steamIDFriend.m_steamid.m_unAll64Bits });
        let connect = unsafe { CStr::from_ptr(val.m_rgchConnect.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        Self {
            friend_steam_id,
            connect,
        }
    }
}

fn parse_connect_lobby(connect: &str) -> Option<LobbyId> {
    let mut parts = connect.split_whitespace();
    while let Some(part) = parts.next() {
        if part == "+connect_lobby" {
            return parts.next()?.parse::<u64>().ok().map(LobbyId::from_raw);
        }
    }
    None
}

pub struct SteamState {
    pub client: steamworks::Client,
    lobby_state: LobbyListState,
    join_requests: channel::Receiver<LobbyId>,
    _join_callback: CallbackHandle,
    _rich_join_callback: CallbackHandle,
}

pub struct LobbyExtraData {
    pub name: String,
    pub game_mode: Option<GameMode>,
}

impl SteamState {
    pub(crate) fn new(spacewars: bool) -> Result<Self, SteamAPIInitError> {
        if env::var_os("NP_DISABLE_STEAM").is_some() {
            return Err(SteamAPIInitError::FailedGeneric(
                "Disabled by env variable".to_string(),
            ));
        }
        let app_id = env::var("NP_APPID").ok().and_then(|x| x.parse().ok());
        info!("Initializing steam client...");
        let (client, single) =
            steamworks::Client::init_app(app_id.unwrap_or(if spacewars { 480 } else { 881100 }))?;
        info!("Initializing relay network accesss...");
        client.networking_utils().init_relay_network_access();
        if let Err(err) = client.networking_sockets().init_authentication() {
            error!("Failed to init_authentication: {}", err)
        }

        let (join_tx, join_rx) = channel::unbounded();
        let lobby_tx = join_tx.clone();
        let join_cb = client.register_callback(move |ev: GameLobbyJoinRequested| {
            info!(
                "Steam GameLobbyJoinRequested: lobby={:?} from={:?}",
                ev.lobby_steam_id, ev.friend_steam_id
            );
            let _ = lobby_tx.send(ev.lobby_steam_id);
        });
        let rich_join_cb = client.register_callback(move |ev: RichPresenceJoinRequested| {
            info!(
                "Steam GameRichPresenceJoinRequested: from={:?} connect={:?}",
                ev.friend_steam_id, ev.connect
            );
            if let Some(lobby) = parse_connect_lobby(&ev.connect) {
                let _ = join_tx.send(lobby);
            }
        });

        thread::spawn(move || {
            info!("Spawned steam callback thread");
            loop {
                single.run_callbacks();
                thread::sleep(Duration::from_millis(3));
            }
        });

        Ok(SteamState {
            client,
            lobby_state: LobbyListState::None,
            join_requests: join_rx,
            _join_callback: join_cb,
            _rich_join_callback: rich_join_cb,
        })
    }

    pub(crate) fn poll_join_request(&self) -> Option<LobbyId> {
        self.join_requests.try_recv().ok()
    }

    pub(crate) fn friend_lobbies(&self) -> Vec<FriendLobby> {
        let my_app = self.client.utils().app_id();
        let friends = self.client.friends();
        let mut lobbies: Vec<FriendLobby> = Vec::new();
        for friend in friends.get_friends(FriendFlags::IMMEDIATE) {
            if let Some(game) = friend.game_played()
                && game.game.app_id() == my_app
                && game.lobby.raw() != 0
            {
                let name = friend.name();
                if let Some(existing) = lobbies.iter_mut().find(|l| l.lobby_id == game.lobby) {
                    existing.friend_names.push(name);
                } else {
                    lobbies.push(FriendLobby {
                        lobby_id: game.lobby,
                        friend_names: vec![name],
                    });
                }
            }
        }
        for lobby in &mut lobbies {
            lobby.friend_names.sort_by_key(|n| n.to_lowercase());
            unsafe {
                let mm = steamworks::sys::SteamAPI_SteamMatchmaking_v009();
                if !mm.is_null() {
                    steamworks::sys::SteamAPI_ISteamMatchmaking_RequestLobbyData(
                        mm,
                        lobby.lobby_id.raw(),
                    );
                }
            }
        }
        lobbies.sort_by_key(|l| {
            l.friend_names
                .first()
                .map(|n| n.to_lowercase())
                .unwrap_or_default()
        });
        lobbies
    }

    pub(crate) fn online_friends(&self, recent_ids: &[u64]) -> Vec<OnlineFriend> {
        let my_app = self.client.utils().app_id();
        let friends = self.client.friends();
        let mut list: Vec<OnlineFriend> = friends
            .get_friends(FriendFlags::IMMEDIATE)
            .into_iter()
            .filter(|f| f.state() != FriendState::Offline)
            .map(|f| {
                let id = f.id();
                let game = f.game_played();
                let in_noita = game.as_ref().is_some_and(|g| g.game.app_id() == my_app);
                let in_lobby = in_noita && game.as_ref().is_some_and(|g| g.lobby.raw() != 0);
                let played_noita_recently =
                    f.coplay_game_played() == my_app || recent_ids.contains(&id.raw());
                OnlineFriend {
                    id,
                    name: f.name(),
                    state: f.state(),
                    in_noita,
                    in_lobby,
                    played_noita_recently,
                }
            })
            .collect();
        list.sort_by(|a, b| {
            b.in_noita
                .cmp(&a.in_noita)
                .then_with(|| b.played_noita_recently.cmp(&a.played_noita_recently))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        list
    }

    pub(crate) fn friend_small_avatar(&self, id: SteamId) -> Option<Vec<u8>> {
        self.client.friends().get_friend(id).small_avatar()
    }

    pub(crate) fn mark_played_with(&self, friend_id: SteamId) {
        let friends = self.client.friends();
        friends.get_friend(friend_id).set_played_with();
    }

    pub(crate) fn invite_friend_to_lobby(&self, friend_id: SteamId, lobby_id: LobbyId) {
        let invited = unsafe {
            let mm = steamworks::sys::SteamAPI_SteamMatchmaking_v009();
            !mm.is_null()
                && steamworks::sys::SteamAPI_ISteamMatchmaking_InviteUserToLobby(
                    mm,
                    lobby_id.raw(),
                    friend_id.raw(),
                )
        };
        if !invited {
            let connect = format!("+connect_lobby {}", lobby_id.raw());
            self.client
                .friends()
                .get_friend(friend_id)
                .invite_user_to_game(&connect);
        }
    }

    pub fn get_user_name(&self, id: SteamId) -> String {
        let friends = self.client.friends();
        friends.get_friend(id).name()
    }

    pub(crate) fn get_my_id(&self) -> SteamId {
        self.client.user().steam_id()
    }

    pub(crate) fn update_lobby_list(&mut self, timer: &mut time::Instant) {
        *timer = time::Instant::now();
        let (s, r) = tokio::sync::oneshot::channel();
        let matchmaking = self.client.matchmaking();
        matchmaking.set_request_lobby_list_distance_filter(steamworks::DistanceFilter::Worldwide);
        matchmaking.request_lobby_list(|res| {
            let _ = s.send(res);
        });
        let list = match &self.lobby_state {
            LobbyListState::List { list } => list.clone(),
            LobbyListState::Pending { list, receiver: _ } => list.clone(),
            _ => Arc::new(Vec::new()),
        };
        self.lobby_state = LobbyListState::Pending { list, receiver: r }
    }

    pub(crate) fn list_lobbies(&mut self, timer: &mut time::Instant) -> MaybeLobbyList {
        if self.lobby_state.is_none() || timer.elapsed().as_secs() > 8 {
            self.update_lobby_list(timer);
        }
        self.lobby_state.try_resolve()
    }

    pub(crate) fn lobby_info(&self, lobby: LobbyId) -> LobbyInfo {
        let matchmaking = self.client.matchmaking();
        let version = matchmaking
            .lobby_data(lobby, "ew_version")
            .and_then(Version::parse_from_diplay);
        let is_noita_online = matchmaking
            .lobby_data(lobby, "System")
            .map(|s| s.starts_with("NoitaOnline"))
            .unwrap_or(false);
        LobbyInfo {
            member_count: matchmaking.lobby_member_count(lobby),
            member_limit: matchmaking.lobby_member_limit(lobby).unwrap_or(250),
            version,
            data: LobbyExtraData {
                name: matchmaking
                    .lobby_data(lobby, "name")
                    .unwrap_or_default()
                    .to_owned(),
                game_mode: matchmaking
                    .lobby_data(lobby, "game_mode")
                    .and_then(|s| s.parse().ok()),
            },
            is_noita_online,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_connect_lobby_from_rich_presence() {
        assert_eq!(
            parse_connect_lobby("+connect_lobby 109775241000000123"),
            Some(LobbyId::from_raw(109775241000000123))
        );
        assert_eq!(
            parse_connect_lobby("--foo +connect_lobby 42 --bar"),
            Some(LobbyId::from_raw(42))
        );
        assert_eq!(parse_connect_lobby("+connect_lobby nope"), None);
        assert_eq!(parse_connect_lobby(""), None);
    }
}
