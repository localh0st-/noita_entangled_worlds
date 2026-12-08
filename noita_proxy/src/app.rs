use std::{
    collections::HashMap,
    fmt::Display,
    fs, mem,
    net::SocketAddr,
    path::{Path, PathBuf},
    process::{Child, exit},
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use arboard::Clipboard;
use image::{DynamicImage::ImageRgba8, RgbaImage};
use mod_manager::Modmanager;
use self_update::SelfUpdateManager;
use serde::{Deserialize, Serialize};
use steamworks::{FriendState, LobbyId, SteamAPIInitError, SteamId};
use tangled::{Peer, Reliability};
use tokio::time;
use tracing::{error, info, warn};
use unic_langid::LanguageIdentifier;

use eframe::egui::{
    self, Align2, Button, Color32, Context, FontDefinitions, FontFamily, ImageButton,
    InnerResponse, Key, Layout, Margin, OpenUrl, Rect, RichText, ScrollArea, Slider,
    TextureOptions, ThemePreference, Ui, UiBuilder, Vec2, Visuals, Window,
};

use crate::{
    AudioSettings, DefaultSettings, GameSettings, ImageMap, NetManStopOnDrop, PlayerAppearance,
    bookkeeping::{
        mod_manager,
        noita_launcher::{
            LaunchTokenResult, NoitaLauncher, is_child_running, is_noita_running_on_system,
        },
        releases::Version,
        save_paths::SavePaths,
        save_slots::{SaveSlotManager, SlotSummary, format_relative_age},
        save_state::SaveState,
        self_restart::SelfRestarter,
        self_update,
        settings::Settings,
    },
    cli::Args,
    game_settings::{SettingsPreset, WorldSyncPerfPreset, show_presets_bar},
    lang::{set_current_locale, tr},
    lobby_code::{LobbyCode, LobbyError, LobbyKind},
    net::{
        CombatLogEntry, CombatLogKind, NetManager, NetManagerInit, NetManagerPaths, RunInfo,
        messages::{NetMsg, PlayerRunStatus},
        omni::{OmniPeerId, PeerVariant},
        steam_networking,
    },
    parse_connect_addr,
    paths::{self, Paths},
    player_cosmetics::{PlayerPngDesc, display_player_skin},
    steam_helper,
    util::steam_helper::LobbyExtraData,
};
use crate::{DEFAULT_PORT, lang::LANGS};

fn default_true() -> bool {
    true
}

enum AppState {
    Connect,
    ModManager,
    TangledConnecting {
        peer: Peer,
    },
    ConnectedLobby {
        netman: NetManStopOnDrop,
        noita_launcher: NoitaLauncher,
    },
    Error {
        message: String,
    },
    SelfUpdate,
    LangPick,
    GogModeIssue(LobbyCode),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConnectedMenu {
    Normal,
    Settings,
    Mods,
    BanList,
    Diagnostics,
    VoIP,
    Map,
    CombatLog,
    NoitaLog,
    ProxyLog,
}

#[derive(Default)]
enum SlotUiAction {
    #[default]
    None,
    Renaming(String),
    ConfirmReset,
    ConfirmDelete,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct AppSavedState {
    pub addr: String,
    pub nickname: Option<String>,
    pub times_started: u32,
    pub lang_id: Option<LanguageIdentifier>,
    #[serde(default)]
    pub game_settings: GameSettings,
    pub start_game_automatically: bool,
    #[serde(default)]
    pub show_extra_debug_stuff: bool,
    #[serde(default)]
    pub record_all: bool,
    pub spacewars: bool,
    pub random_ports: bool,
    pub public_lobby: bool,
    pub allow_friends: bool,
    #[serde(default = "default_true")]
    pub protect_singleplayer_save: bool,
    #[serde(default = "default_true")]
    pub auto_disable_mod_for_sp: bool,
    #[serde(default)]
    pub settings_presets: Vec<SettingsPreset>,
    #[serde(default)]
    pub world_sync_preset: WorldSyncPerfPreset,
    #[serde(default)]
    pub show_live_diag_bar: bool,
    #[serde(default)]
    pub recent_noita_friends: Vec<u64>,
}

impl Default for AppSavedState {
    fn default() -> Self {
        Self {
            addr: "127.0.0.1:5123".to_string(),
            nickname: None,
            times_started: 0,
            lang_id: None,
            game_settings: GameSettings::default(),
            start_game_automatically: false,
            show_extra_debug_stuff: false,
            record_all: false,
            spacewars: false,
            random_ports: false,
            public_lobby: false,
            allow_friends: true,
            protect_singleplayer_save: true,
            auto_disable_mod_for_sp: true,
            settings_presets: Vec::new(),
            world_sync_preset: WorldSyncPerfPreset::default(),
            show_live_diag_bar: false,
            recent_noita_friends: Vec::new(),
        }
    }
}

struct CombatLogFilters {
    player: Option<OmniPeerId>,
    show_taken: bool,
    show_dealt: bool,
    show_heals: bool,
    show_deaths: bool,
    search: String,
    min_amount: f32,
}

impl Default for CombatLogFilters {
    fn default() -> Self {
        Self {
            player: None,
            show_taken: true,
            show_dealt: true,
            show_heals: true,
            show_deaths: true,
            search: String::new(),
            min_amount: 0.0,
        }
    }
}

pub struct App {
    state: AppState,
    audio: AudioSettings,
    modmanager: Modmanager,
    steam_state: Result<steam_helper::SteamState, SteamAPIInitError>,
    app_saved_state: AppSavedState,
    save_slots: SaveSlotManager,
    custom_save_state_override: Option<PathBuf>,
    run_save_state: SaveState,
    detached_noita_process: Option<Child>,
    last_sys_noita_check: Option<(Instant, bool)>,
    noita_launched_this_session: bool,
    save_slot_status: Option<String>,
    slot_ui_action: SlotUiAction,
    self_update: SelfUpdateManager,
    lobby_id_field: String,
    args: Args,
    /// `true` if we haven't started noita automatically yet.
    can_start_automatically: bool,
    player_image: RgbaImage,
    end_run_button: EndRunButton,
    appearance: PlayerAppearance,
    connected_menu: ConnectedMenu,
    show_host_settings: bool,
    show_audio_settings: bool,
    preset_name_buf: String,
    slot_summaries_cache: HashMap<String, SlotSummary>,
    slot_summaries_refreshed: Option<Instant>,
    running_on_steamdeck: bool,
    copied_lobby: bool,
    my_lobby_kind: LobbyKind,
    show_lobby_list: bool,
    show_invite_friends: bool,
    show_all_online_friends: bool,
    invite_filter: String,
    invited_friends: HashMap<SteamId, Instant>,
    pending_steam_invite: Option<LobbyId>,
    cached_friend_lobbies: Vec<steam_helper::FriendLobby>,
    friend_lobbies_refreshed: Option<Instant>,
    cached_online_friends: Vec<steam_helper::OnlineFriend>,
    online_friends_refreshed: Option<Instant>,
    steam_avatars: HashMap<SteamId, egui::TextureHandle>,
    map: ImageMap,
    refresh_timer: time::Instant,
    noitalog_number: usize,
    noitalog: Vec<String>,
    proxylog: String,
    combat_log_filters: CombatLogFilters,
    clipboard: Option<Clipboard>,
    paths: Paths,
}

impl Drop for App {
    fn drop(&mut self) {
        self.set_settings();
        self.try_restore_singleplayer_if_idle();
    }
}
impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, args: Args) -> Self {
        cc.egui_ctx.set_visuals(Visuals::dark());
        cc.egui_ctx.set_theme(ThemePreference::Dark);
        let save_paths = SavePaths::new_with_maybe_override(
            args.settings_path.clone(),
            args.save_state_path.clone(),
        );
        let settings = save_paths.load_settings();
        let Settings {
            color: appearance,
            app: mut saved_state,
            audio,
            mut paths,
        } = settings;
        paths.proxy_settings = Some(save_paths.settings_path.clone());
        paths.proxy_save_state = Some(save_paths.save_state_path.clone());
        paths.steam_install = paths::get_steam_install();
        saved_state.times_started += 1;

        if paths.noita_exe.is_some() {
            paths::realize_noita_paths_from_noita_exe(&mut paths);
        }

        info!("Setting fonts...");
        Self::set_fonts(&cc.egui_ctx);
        let state = if let Some(lang_id) = &saved_state.lang_id {
            set_current_locale(lang_id.clone());
            AppState::ModManager
        } else {
            AppState::LangPick
        };

        info!("Installing image loaders...");
        egui_extras::install_image_loaders(&cc.egui_ctx);

        let my_lobby_kind = args.override_lobby_kind.unwrap_or({
            if saved_state.spacewars {
                LobbyKind::Gog
            } else {
                LobbyKind::Steam
            }
        });

        info!("Initializing steam state...");
        let steam_state = steam_helper::SteamState::new(my_lobby_kind == LobbyKind::Gog);

        info!("Checking if running on steam deck...");
        let running_on_steamdeck = steam_state
            .as_ref()
            .map(|steam| steam.client.utils().is_steam_running_on_steam_deck())
            .unwrap_or(false);
        let default_zoom_factor = if running_on_steamdeck { 0.3 } else { 1.0 };
        if running_on_steamdeck {
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(10.0, 10.0)));
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }

        cc.egui_ctx
            .set_zoom_factor(args.ui_zoom_factor.unwrap_or(default_zoom_factor));
        info!("Creating the app...");
        let slots_root = save_paths
            .save_state_path
            .parent()
            .unwrap_or(Path::new("."))
            .join("save_slots");
        let save_slots = SaveSlotManager::new(&slots_root, Some(&save_paths.save_state_path));
        let custom_save_state_override = args.save_state_path.clone();
        let active_save_state_path = custom_save_state_override
            .clone()
            .unwrap_or_else(|| save_slots.active_proxy_dir());
        let run_save_state = SaveState::new(&active_save_state_path);
        let player_image = if let Some(path) = &paths.noita_quantew_player_spritesheet
            && path.exists()
        {
            image::open(path)
                .unwrap_or(ImageRgba8(RgbaImage::new(20, 20)))
                .crop(1, 1, 7, 16)
                .into_rgba8()
        } else {
            RgbaImage::new(7, 17)
        };

        let mut me = Self {
            state,
            audio,
            modmanager: Modmanager::default(),
            steam_state,
            app_saved_state: saved_state,
            save_slots,
            custom_save_state_override,
            self_update: SelfUpdateManager::new(),
            lobby_id_field: "".to_string(),
            args,
            can_start_automatically: false,
            run_save_state,
            detached_noita_process: None,
            last_sys_noita_check: None,
            noita_launched_this_session: false,
            save_slot_status: None,
            slot_ui_action: SlotUiAction::None,
            player_image,
            end_run_button: EndRunButton::default(),
            appearance,
            connected_menu: ConnectedMenu::Normal,
            show_host_settings: false,
            show_audio_settings: false,
            preset_name_buf: String::new(),
            slot_summaries_cache: HashMap::new(),
            slot_summaries_refreshed: None,
            running_on_steamdeck,
            copied_lobby: true,
            my_lobby_kind,
            show_lobby_list: false,
            show_invite_friends: false,
            show_all_online_friends: false,
            invite_filter: String::new(),
            invited_friends: HashMap::new(),
            pending_steam_invite: None,
            cached_friend_lobbies: Vec::new(),
            friend_lobbies_refreshed: None,
            cached_online_friends: Vec::new(),
            online_friends_refreshed: None,
            steam_avatars: HashMap::new(),
            map: Default::default(),
            refresh_timer: time::Instant::now(),
            noitalog_number: 0,
            noitalog: Vec::new(),
            proxylog: String::new(),
            combat_log_filters: CombatLogFilters::default(),
            clipboard: Clipboard::new().ok(),
            paths,
        };

        if let Some(connect_to) = me.args.auto_connect_to {
            me.start_steam_connect(connect_to.code);
        }

        me
    }

    fn set_settings(&self) {
        let mut audio = self.audio.clone();
        audio.input_devices.clear();
        audio.output_devices.clear();

        let result = Settings {
            color: self.appearance.clone(),
            app: self.app_saved_state.clone(),
            paths: self.paths.clone(),
            audio,
        }
        .save(self.paths.proxy_settings());
        match result {
            Ok(()) => (),
            Err(e) => error!("Failed to save settings: {e}"),
        }
    }

    fn get_netman_init(&self) -> NetManagerInit {
        let my_nickname = self.nickname();
        let mut cosmetics = self.appearance.cosmetics;
        if let Some(path) = &self.paths.noita_save {
            let flags = path.join("save00/persistent/flags");
            let hat = flags.join("secret_hat").exists();
            let amulet = flags.join("secret_amulet").exists();
            let gem = flags.join("secret_amulet_gem").exists();
            if !hat {
                cosmetics.0 = false
            }
            if !amulet {
                cosmetics.1 = false
            }
            if !gem {
                cosmetics.2 = false
            }
        }
        let noita_port = if self.app_saved_state.random_ports {
            0
        } else {
            21251
        };

        let paths = NetManagerPaths::try_from_paths(&self.paths).expect("necessary paths are some");

        NetManagerInit {
            my_nickname,
            save_state: self.run_save_state.clone(),
            cosmetics,
            paths,
            player_png_desc: PlayerPngDesc {
                cosmetics: cosmetics.into(),
                colors: self.appearance.player_color,
                invert_border: self.appearance.invert_border,
            },
            noita_port,
        }
    }

    fn nickname(&self) -> String {
        let default = "no name found".to_string();
        let steam_nickname = if let Ok(steam) = &self.steam_state {
            let sid = steam.get_my_id();
            Some(steam.get_user_name(sid))
        } else {
            None
        };
        let mut my_nickname = self.app_saved_state.nickname.clone().or(steam_nickname);
        if let Some(n) = &my_nickname
            && n.trim().is_empty()
        {
            my_nickname = None;
        }

        my_nickname.unwrap_or(default)
    }

    fn change_state_to_netman(&mut self, netman: Arc<NetManager>, player_path: PathBuf) {
        self.copied_lobby = false;
        self.show_invite_friends = false;
        self.invite_filter.clear();
        self.invited_friends.clear();
        self.online_friends_refreshed = None;
        self.combat_log_filters.player = None;
        netman.set_world_sync_preset(self.app_saved_state.world_sync_preset);
        let handle = netman.clone().start(player_path);
        self.state = AppState::ConnectedLobby {
            netman: NetManStopOnDrop(netman, Some(handle)),
            noita_launcher: NoitaLauncher::new(
                &self.paths,
                self.args.launch_cmd.as_deref(),
                self.steam_state.as_mut().ok(),
            ),
        };
        self.can_start_automatically = true;
    }

    fn start_server(&mut self) {
        let bind_addr = SocketAddr::new("::".parse().unwrap(), DEFAULT_PORT);
        let peer = Peer::host(bind_addr, None).unwrap();
        let netman = NetManager::new(
            PeerVariant::Tangled(peer),
            self.get_netman_init(),
            self.audio.clone(),
        );
        self.set_netman_settings(&netman);
        self.change_state_to_netman(
            netman,
            self.paths.noita_quantew_player_spritesheet().clone(),
        );
    }

    fn set_netman_settings(&mut self, netman: &Arc<NetManager>) {
        let run_info: Option<RunInfo> = self.run_save_state.load();
        let mut settings = netman.settings.lock().unwrap();
        *settings = self.app_saved_state.game_settings.clone();
        if !self.app_saved_state.game_settings.use_constant_seed {
            if let Some(info) = run_info {
                settings.seed = info.seed;
                info!("Using saved seed: {}", settings.seed);
            } else {
                settings.seed = u64::from(rand::random::<u32>().max(1));
                info!("Using random seed: {}", settings.seed);
            }
        } else {
            info!("Using constant seed: {}", settings.seed);
        }
        settings.progress =
            mod_manager::get_progress(self.paths.noita_save.as_deref()).unwrap_or_default();
        *netman.pending_settings.lock().unwrap() = settings.clone();
    }

    fn start_connect(&mut self, addr: SocketAddr) {
        let peer = Peer::connect(addr, None).unwrap();
        self.state = AppState::TangledConnecting { peer };
    }

    fn start_connect_step_2(&mut self, peer: Peer) {
        let netman = NetManager::new(
            PeerVariant::Tangled(peer),
            self.get_netman_init(),
            self.audio.clone(),
        );
        self.change_state_to_netman(
            netman,
            self.paths.noita_quantew_player_spritesheet().clone(),
        );
    }

    fn start_steam_host(&mut self) {
        let lobby_type = if self.app_saved_state.public_lobby {
            steamworks::LobbyType::Public
        } else if self.app_saved_state.allow_friends {
            steamworks::LobbyType::FriendsOnly
        } else {
            steamworks::LobbyType::Private
        };
        let peer = steam_networking::SteamPeer::new_host(
            lobby_type,
            self.steam_state.as_ref().unwrap().client.clone(),
            self.app_saved_state
                .game_settings
                .max_players
                .unwrap_or(DefaultSettings::default().max_players),
            self.make_lobby_extra_data(),
        );
        let netman = NetManager::new(
            PeerVariant::Steam(peer),
            self.get_netman_init(),
            self.audio.clone(),
        );
        self.set_netman_settings(&netman);
        self.change_state_to_netman(
            netman,
            self.paths.noita_quantew_player_spritesheet().clone(),
        );
    }

    fn make_lobby_extra_data(&self) -> LobbyExtraData {
        LobbyExtraData {
            name: self.nickname(),
            game_mode: Some(
                self.app_saved_state
                    .game_settings
                    .game_mode
                    .unwrap_or(DefaultSettings::default().game_mode),
            ),
        }
    }

    fn notify_error(&mut self, error: impl Display) {
        self.state = AppState::Error {
            message: error.to_string(),
        }
    }

    fn start_steam_connect(&mut self, id: LobbyId) {
        let peer = steam_networking::SteamPeer::new_connect(
            id,
            self.steam_state.as_ref().unwrap().client.clone(),
        );

        let netman = NetManager::new(
            PeerVariant::Steam(peer),
            self.get_netman_init(),
            self.audio.clone(),
        );
        self.change_state_to_netman(
            netman,
            self.paths.noita_quantew_player_spritesheet().clone(),
        );
    }

    fn connect_screen(&mut self, ctx: &Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.app_saved_state.times_started.is_multiple_of(20) {
                let image = egui::Image::new(egui::include_image!("../assets/longleg.png"))
                    .texture_options(TextureOptions::NEAREST);
                image.paint_at(ui, ctx.screen_rect());
            } else {
                draw_bg(ui);
            }

            let group_shrink = ui.spacing().item_spacing.x * 0.5;
            let rect = ui.max_rect();
            let (rect, bottom_panel) =
                rect.split_top_bottom_at_y(rect.height() - (25.0 + group_shrink * 2.0));

            let (rect, right_b_panel) =
                rect.split_left_right_at_x(rect.width() - (50.0 + group_shrink * 2.0));
            let (settings_rect, right) = rect.split_left_right_at_fraction(0.5);
            let (steam_connect_rect, other_rect) = right.split_top_bottom_at_fraction(0.33);
            let (ip_connect_rect, info_rect) = other_rect.split_top_bottom_at_fraction(0.5);

            ui.allocate_new_ui(
                UiBuilder {
                    max_rect: Some(bottom_panel.shrink(group_shrink)),
                    ..Default::default()
                },
                |ui| {
                    filled_group(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        self.self_update.display_version(ui);

                        if self.self_update.request_update {
                            self.state = AppState::SelfUpdate;
                        }
                    });
                },
            );

            ui.allocate_new_ui(
                UiBuilder {
                    max_rect: Some(info_rect.shrink(group_shrink)),
                    ..Default::default()
                },
                |ui| {
                    filled_group(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                            self.show_save_slots_panel(ui);
                        });
                    });
                },
            );

            ui.allocate_new_ui(
                UiBuilder {
                    max_rect: Some(right_b_panel.shrink(group_shrink)),
                    ..Default::default()
                },
                |ui| {
                    filled_group(ui, |ui| {
                        ui.set_min_size(ui.available_size());

                        self.panel_right_bar(ui, ctx);
                    })
                },
            );

            ui.allocate_new_ui(
                UiBuilder {
                    max_rect: Some(settings_rect.shrink(group_shrink)),
                    ..Default::default()
                },
                |ui| {
                    filled_group(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                            self.show_local_settings(ui);
                            if ui.button("Show host settings").clicked() {
                                self.show_host_settings = !self.show_host_settings
                            }
                            if self.show_host_settings {
                                show_presets_bar(
                                    ui,
                                    &mut self.app_saved_state.game_settings,
                                    &mut self.app_saved_state.settings_presets,
                                    &mut self.preset_name_buf,
                                );
                                self.app_saved_state.game_settings.show_editor(ui, true)
                            }
                            if ui.button("Show audio settings").clicked() {
                                self.show_audio_settings = !self.show_audio_settings
                            }
                            if self.show_audio_settings {
                                self.audio.show_ui(ui, true);
                            }
                            if self.running_on_steamdeck && ui.button("Close Proxy").clicked() {
                                exit(0)
                            }
                        });
                    });
                },
            );
            ui.allocate_new_ui(
                UiBuilder {
                    max_rect: Some(steam_connect_rect.shrink(group_shrink)),
                    ..Default::default()
                },
                |ui| {
                    filled_group(ui, |ui| {
                        ui.set_min_size(ui.available_size());

                        self.panel_connect_by_steam(ui);
                    });
                },
            );
            ui.allocate_new_ui(
                UiBuilder {
                    max_rect: Some(ip_connect_rect.shrink(group_shrink)),
                    ..Default::default()
                },
                |ui| {
                    filled_group(ui, |ui| {
                        ui.set_min_size(ui.available_size());

                        self.panel_connect_by_ip(ui);
                    });
                },
            );
        });

        if self.show_lobby_list {
            let mut connect_to = None;
            Window::new(tr("Lobby-list"))
                .open(&mut self.show_lobby_list)
                .show(ctx, |ui| {
                    ui.set_min_height(100.0);
                    let steam_state = self.steam_state.as_mut().unwrap();
                    ui.horizontal(|ui| {
                        if ui.button(tr("Refresh")).clicked() {
                            steam_state.update_lobby_list(&mut self.refresh_timer);
                            self.friend_lobbies_refreshed = None;
                        }
                    });
                    ScrollArea::vertical().show(ui, |ui| {
                        let need_refresh = self
                            .friend_lobbies_refreshed
                            .is_none_or(|t| t.elapsed() >= Duration::from_secs(2));
                        if need_refresh {
                            self.cached_friend_lobbies = steam_state.friend_lobbies();
                            self.friend_lobbies_refreshed = Some(Instant::now());
                        }
                        if !self.cached_friend_lobbies.is_empty() {
                            ui.colored_label(Color32::from_rgb(130, 215, 255), "Friends' Lobbies");
                            for fl in &self.cached_friend_lobbies {
                                let info = steam_state.lobby_info(fl.lobby_id);
                                if info.is_noita_online {
                                    continue;
                                }
                                let version_ok =
                                    info.version.is_none_or(|v| v == Version::current());
                                ui.group(|ui| {
                                    ui.horizontal(|ui| {
                                        let label = if info.data.name.is_empty() {
                                            fl.friend_names.join(", ")
                                        } else {
                                            format!(
                                                "{} ({})",
                                                info.data.name,
                                                fl.friend_names.join(", ")
                                            )
                                        };
                                        ui.colored_label(Color32::WHITE, label);
                                        ui.with_layout(
                                            Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.add_enabled_ui(version_ok, |ui| {
                                                    if ui.small_button(tr("Join")).clicked() {
                                                        connect_to = Some(fl.lobby_id);
                                                    }
                                                });
                                                if info.member_count > 0 {
                                                    ui.small(format!(
                                                        "{}/{}",
                                                        info.member_count, info.member_limit
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                    if let Some(version) = info.version
                                        && !version_ok
                                    {
                                        ui.colored_label(Color32::RED, format!("EW {version}"));
                                    }
                                });
                            }
                            ui.separator();
                        }
                        match steam_state.list_lobbies(&mut self.refresh_timer) {
                            steam_helper::MaybeLobbyList::Pending => {
                                ui.label(tr("Lobby-list-pending"));
                            }
                            steam_helper::MaybeLobbyList::List(lobby_ids) => {
                                let mut shown_anything = false;
                                for id in lobby_ids.iter() {
                                    let info = steam_state.lobby_info(*id);
                                    if info.version != Some(Version::current()) {
                                        continue;
                                    }
                                    shown_anything = true;
                                    ui.group(|ui| {
                                        ui.set_max_height(50.0);
                                        ui.horizontal(|ui| {
                                            ui.colored_label(Color32::WHITE, info.data.name);
                                            ui.with_layout(
                                                Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(format!(
                                                        "{}/{}",
                                                        info.member_count, info.member_limit
                                                    ));
                                                    if let Some(game_mode) = &info.data.game_mode {
                                                        ui.label(" - ");
                                                        let color = game_mode.color();
                                                        ui.colored_label(
                                                            color,
                                                            tr(&format!("game_mode_{game_mode}")),
                                                        );
                                                    }
                                                },
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            let mut enabled = false;
                                            if let Some(version) = info.version {
                                                enabled = version == Version::current();
                                                let color = if enabled {
                                                    Color32::GRAY
                                                } else {
                                                    Color32::RED
                                                };
                                                ui.colored_label(color, format!("EW {version}"));
                                            } else if info.is_noita_online {
                                                ui.colored_label(
                                                    Color32::LIGHT_BLUE,
                                                    "Noita Online",
                                                );
                                            } else {
                                                ui.label(tr("Not-Entangled-Worlds-lobby"));
                                            }
                                            ui.with_layout(
                                                Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.add_enabled_ui(enabled, |ui| {
                                                        if ui.small_button(tr("Join")).clicked() {
                                                            connect_to = Some(*id);
                                                        }
                                                    });
                                                },
                                            );
                                        });
                                    });
                                }
                                if !shown_anything {
                                    ui.label(tr("No-public-lobbies-at-the-moment"));
                                }
                            }
                            steam_helper::MaybeLobbyList::Errored => {
                                ui.label("Failed to request lobby list");
                            }
                        }
                    });
                });
            if let Some(lobby) = connect_to {
                self.start_steam_connect(lobby);
            }
        }
    }

    fn panel_right_bar(&mut self, ui: &mut Ui, ctx: &Context) {
        let lang_label = self
            .app_saved_state
            .lang_id
            .clone()
            .unwrap_or_default()
            .language;
        if square_button_text(ui, &lang_label.to_string().to_uppercase(), 21.0)
            .on_hover_text(tr("button_set_lang"))
            .clicked()
        {
            self.state = AppState::LangPick;
        }
        if square_button_icon(
            ui,
            egui::Image::new(egui::include_image!("../assets/discord-mark-white.png")),
        )
        .on_hover_text(tr("button_open_discord"))
        .clicked()
        {
            ctx.open_url(OpenUrl::new_tab("https://discord.gg/uAK7utvVWN"));
        }
        let secret_active = ui.input(|i| i.modifiers.ctrl && i.key_down(Key::D));
        if secret_active && ui.button("reset all data").clicked() {
            self.app_saved_state = Default::default();
            self.paths = Default::default();
            self.state = AppState::LangPick;
        }
    }

    fn panel_connect_by_steam(&mut self, ui: &mut Ui) {
        heading_with_underline(ui, tr("connect_steam"));

        match &self.steam_state {
            Ok(_) => {
                let mut switch_to_steam = false;
                ScrollArea::vertical()
                    .id_salt("steam_connect_scroll")
                    .show(ui, |ui| {
                        if self.my_lobby_kind == LobbyKind::Gog {
                            let warn_txt = RichText::new(
                                "GOG / Spacewar mode (App 480) — Steam lobbies won't appear",
                            )
                            .small()
                            .color(Color32::from_rgb(240, 175, 70));
                            ui.label(warn_txt);
                            if ui.small_button("Switch to Steam mode").clicked() {
                                switch_to_steam = true;
                            }
                            ui.add_space(4.0);
                        }
                        if ui.button(tr("connect_steam_create")).clicked() {
                            self.set_settings();
                            self.start_steam_host();
                        }
                        ui.checkbox(
                            &mut self.app_saved_state.public_lobby,
                            tr("Make-lobby-public"),
                        );
                        ui.checkbox(&mut self.app_saved_state.allow_friends, "Allow friends");
                        if ui.button(tr("connect_steam_connect")).clicked() {
                            let id = self.clipboard.as_mut().and_then(|c| c.get_text().ok());
                            match id {
                                Some(id) => {
                                    self.set_settings();
                                    self.connect_to_steam_lobby(id);
                                }
                                None => self.notify_error(if self.clipboard.is_none() {
                                    "no clipboard"
                                } else {
                                    "clipboard failed"
                                }),
                            }
                        }
                        if ui.button(tr("Open-lobby-list")).clicked() {
                            self.show_lobby_list = true;
                        }

                        let mut join_friend_lobby = None;
                        if let Ok(steam_state) = &self.steam_state {
                            let need_refresh = self
                                .friend_lobbies_refreshed
                                .is_none_or(|t| t.elapsed() >= Duration::from_secs(2));
                            if need_refresh {
                                self.cached_friend_lobbies = steam_state.friend_lobbies();
                                self.friend_lobbies_refreshed = Some(Instant::now());
                            }
                            ui.add_space(6.0);
                            if self.cached_friend_lobbies.is_empty() {
                                let none_txt = RichText::new("Friends in lobbies: none");
                                ui.small(none_txt.color(Color32::GRAY));
                            } else {
                                let hdr = RichText::new("Friends in lobbies");
                                ui.small(hdr.color(Color32::from_rgb(130, 215, 255)));
                                for fl in &self.cached_friend_lobbies {
                                    let info = steam_state.lobby_info(fl.lobby_id);
                                    if info.is_noita_online {
                                        continue;
                                    }
                                    let version_ok =
                                        info.version.is_none_or(|v| v == Version::current());
                                    ui.horizontal(|ui| {
                                        let names = fl.friend_names.join(", ");
                                        ui.label(names);
                                        ui.with_layout(
                                            Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.add_enabled_ui(version_ok, |ui| {
                                                    if ui.small_button(tr("Join")).clicked() {
                                                        join_friend_lobby = Some(fl.lobby_id);
                                                    }
                                                });
                                            },
                                        );
                                    });
                                }
                            }
                        }
                        if let Some(lobby) = join_friend_lobby {
                            self.set_settings();
                            self.start_steam_connect(lobby);
                        }

                        if cfg!(target_os = "linux") {
                            ui.add_space(15.0);
                            ui.label(tr("connect_steam_workaround_label"));
                            ui.text_edit_singleline(&mut self.lobby_id_field);
                            if ui.button(tr("connect_steam_connect_2")).clicked() {
                                self.set_settings();
                                self.connect_to_steam_lobby(self.lobby_id_field.clone());
                            }
                        }
                    });
                if switch_to_steam {
                    self.app_saved_state.spacewars = false;
                    self.set_settings();
                    let Err(err) = SelfRestarter::new()
                        .and_then(|mut r| r.override_lobby_kind(LobbyKind::Steam).restart());
                    self.notify_error(format!("Failed to self-restart: {err}"));
                }
            }
            Err(err) => {
                ui.label(format!("Could not init steam networking: {err}"));
            }
        }
    }

    fn panel_connect_by_ip(&mut self, ui: &mut Ui) {
        heading_with_underline(ui, tr("connect_ip"));

        ui.label(tr("ip_note"));
        if ui.button(tr("ip_host")).clicked() {
            self.set_settings();
            self.start_server();
        }

        ui.text_edit_singleline(&mut self.app_saved_state.addr);
        ui.add_enabled_ui(!self.app_saved_state.addr.trim().is_empty(), |ui| {
            if ui.button(tr("ip_connect")).clicked() {
                match parse_connect_addr(&self.app_saved_state.addr) {
                    Ok(addr) => {
                        self.set_settings();
                        self.start_connect(addr);
                    }
                    Err(err) => self.notify_error(err),
                }
            }
        });
    }

    fn show_local_settings(&mut self, ui: &mut Ui) {
        heading_with_underline(ui, tr("connect_settings_local"));
        {
            let mut temp = self.app_saved_state.nickname.clone().unwrap_or(
                if let Ok(steam) = &self.steam_state {
                    steam.get_user_name(steam.get_my_id())
                } else {
                    "NO NICKNAME CHOSEN".to_string()
                },
            );
            if ui
                .horizontal(|ui| {
                    ui.label("nickname");
                    ui.text_edit_singleline(&mut temp)
                })
                .inner
                .changed()
            {
                self.app_saved_state.nickname = Some(temp)
            }
        }
        ui.checkbox(
            &mut self.app_saved_state.start_game_automatically,
            tr("connect_settings_autostart"),
        );
        ui.checkbox(
            &mut self.app_saved_state.spacewars,
            tr("connect_settings_spacewars"),
        );
        ui.checkbox(
            &mut self.app_saved_state.random_ports,
            tr("connect_settings_random_ports"),
        );
        show_world_sync_preset_selector(ui, &mut self.app_saved_state.world_sync_preset);
        if self.player_image.width() == 1 {
            self.player_image = image::open(self.paths.noita_quantew_player_spritesheet())
                .unwrap_or(ImageRgba8(RgbaImage::new(20, 20)))
                .crop(1, 1, 7, 16)
                .into_rgba8();
        }
        ui.add_space(20.0);
        self.appearance.mina_color_picker(
            ui,
            self.paths.noita_save.clone(),
            self.player_image.clone(),
            &mut self.clipboard,
        );
    }

    fn connect_to_steam_lobby(&mut self, lobby_id_raw: String) {
        let lobby_id_raw = lobby_id_raw
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>();
        let lobby = LobbyCode::parse(&lobby_id_raw);

        match lobby {
            Ok(lobby) => {
                if self.my_lobby_kind == lobby.kind {
                    self.start_steam_connect(lobby.code)
                } else {
                    self.state = AppState::GogModeIssue(lobby);
                }
            }
            Err(LobbyError::NotALobbyCode) => {
                self.notify_error(tr("connect_steam_connect_invalid_lobby_id"))
            }
            Err(LobbyError::CodeVersionMismatch) => self
                .notify_error("Lobby code was created by a newer version of proxy. Please update"),
        }
    }

    fn set_fonts(ctx: &Context) {
        let mut font_definitions = FontDefinitions::default();

        font_definitions.font_data.insert(
            "noto_sans".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/font/NotoSans-Regular.ttf"))
                .into(),
        );
        font_definitions.font_data.insert(
            "noto_sans_jp".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/font/NotoSansJP-Light.ttf"))
                .into(),
        );
        font_definitions.font_data.insert(
            "noto_sans_sc".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/font/MiSans-Light.ttf")).into(),
        );
        font_definitions.font_data.insert(
            "noto_sans_kr".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/font/NotoSansKR-Light.ttf"))
                .into(),
        );

        font_definitions
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("noto_sans".to_owned());
        font_definitions
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("noto_sans_jp".to_owned());

        font_definitions
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("noto_sans".to_owned());
        font_definitions
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("noto_sans_jp".to_owned());

        font_definitions
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("noto_sans_sc".to_owned());
        font_definitions
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("noto_sans_sc".to_owned());

        font_definitions
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("noto_sans_kr".to_owned());
        font_definitions
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("noto_sans_kr".to_owned());

        ctx.set_fonts(font_definitions);
    }

    fn switch_to_connect(&mut self) {
        self.state = AppState::Connect;
        self.reload_active_save_state();
        self.try_disable_ew_mod_if_idle(true);
    }

    fn set_ew_mod_enabled(&self, enabled: bool) {
        if let Some(noita_save) = self.paths.noita_save.as_deref()
            && let Err(err) = mod_manager::set_ew_mod_enabled(noita_save, enabled)
        {
            warn!("Failed to set quant.ew enabled={enabled} in mod_config.xml: {err}");
        }
    }

    fn try_disable_ew_mod_if_idle(&mut self, force_system_check: bool) {
        if self.app_saved_state.auto_disable_mod_for_sp
            && !self.is_any_noita_running(force_system_check)
        {
            self.set_ew_mod_enabled(false);
        }
    }

    fn reload_active_save_state(&mut self) {
        let path = self
            .custom_save_state_override
            .clone()
            .unwrap_or_else(|| self.save_slots.active_proxy_dir());
        self.run_save_state = SaveState::new(&path);
        self.slot_summaries_refreshed = None;
    }

    fn refresh_slot_summaries_if_needed(&mut self) {
        let stale = self
            .slot_summaries_refreshed
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(2));
        if !stale {
            return;
        }
        let noita_save = self.paths.noita_save.as_deref();
        self.slot_summaries_cache.clear();
        for slot in self.save_slots.slots() {
            let summary = self.save_slots.slot_summary(&slot.id, noita_save);
            self.slot_summaries_cache.insert(slot.id.clone(), summary);
        }
        self.slot_summaries_refreshed = Some(Instant::now());
    }

    fn is_detached_noita_running(&mut self) -> bool {
        is_child_running(&mut self.detached_noita_process)
    }

    fn is_system_noita_running(&mut self, force: bool) -> bool {
        let now = Instant::now();
        if !force
            && let Some((checked_at, was_running)) = self.last_sys_noita_check
            && now.saturating_duration_since(checked_at) < Duration::from_millis(1500)
        {
            return was_running;
        }
        let running = is_noita_running_on_system();
        self.last_sys_noita_check = Some((now, running));
        running
    }

    fn is_any_noita_running(&mut self, force_system_check: bool) -> bool {
        let lobby_running = if let AppState::ConnectedLobby {
            netman,
            noita_launcher,
        } = &mut self.state
        {
            noita_launcher.is_running() || netman.local_connected.load(Ordering::Relaxed)
        } else {
            false
        };
        if lobby_running || self.is_detached_noita_running() {
            return true;
        }
        self.save_slots.is_singleplayer_vaulted()
            && self.is_system_noita_running(force_system_check)
    }

    fn poll_noita_exit_and_restore(&mut self) {
        // Never auto-restore single-player save00 while inside a multiplayer lobby:
        // Noita restarts itself into a new process on New Game / End Run, so the
        // initial Child handle exiting must not restore SP underneath the new MP run.
        if matches!(self.state, AppState::ConnectedLobby { .. }) {
            return;
        }
        if self.noita_launched_this_session && !self.is_any_noita_running(false) {
            self.noita_launched_this_session = false;
            if self.save_slots.is_singleplayer_vaulted() {
                self.try_restore_singleplayer();
                self.reload_active_save_state();
            }
            self.try_disable_ew_mod_if_idle(false);
        }
    }

    fn try_restore_singleplayer_if_idle(&mut self) {
        let idle = !self.is_any_noita_running(true);
        if self.save_slots.is_singleplayer_vaulted() && idle {
            self.noita_launched_this_session = false;
            self.try_restore_singleplayer();
        }
        if idle && self.app_saved_state.auto_disable_mod_for_sp {
            self.set_ew_mod_enabled(false);
        }
    }

    fn try_restore_singleplayer(&mut self) {
        let Some(noita_save) = self.paths.noita_save.clone() else {
            warn!("Noita save path unknown; cannot restore single-player save00");
            return;
        };
        match self
            .save_slots
            .deactivate_and_restore_singleplayer(&noita_save)
        {
            Ok(true) => {
                self.save_slot_status = Some("Restored single-player save00.".to_string());
            }
            Ok(false) => {}
            Err(err) => {
                error!("Failed to restore single-player save00: {err}");
                self.save_slot_status = Some(format!("Restore failed: {err}"));
            }
        }
    }

    fn on_run_ended(&mut self, clear_mounted_save00: bool) {
        let noita_save = self.paths.noita_save.as_deref();
        let slots = &self.save_slots;
        if let Err(err) = slots.clear_noita_run(noita_save, clear_mounted_save00) {
            warn!("Failed to clear Noita save for ended run: {err}");
            self.save_slot_status = Some(format!("Failed to clear ended run save: {err}"));
        } else {
            self.save_slot_status = Some("Ended run: cleared slot save.".to_string());
        }
    }

    fn show_save_slots_panel(&mut self, ui: &mut Ui) {
        heading_with_underline(ui, "Save Slots");
        self.refresh_slot_summaries_if_needed();

        let active_id = self.save_slots.active_slot_id().to_string();
        let active_name = self.save_slots.active_slot().name.clone();
        let active_summary = self
            .slot_summaries_cache
            .get(&active_id)
            .cloned()
            .unwrap_or_default();
        let format_slot_label = |name: &str, summary: &SlotSummary| {
            if let Some(seed) = summary.seed {
                format!("{name} (Seed: {seed})")
            } else if summary.has_noita_save {
                format!("{name} (Saved run)")
            } else {
                format!("{name} (Empty)")
            }
        };

        let mut newly_selected: Option<String> = None;
        egui::ComboBox::from_id_salt("save_slot_selector")
            .selected_text(format_slot_label(&active_name, &active_summary))
            .width(ui.available_width().max(160.0))
            .show_ui(ui, |ui| {
                for slot in self.save_slots.slots() {
                    let summary = self
                        .slot_summaries_cache
                        .get(&slot.id)
                        .cloned()
                        .unwrap_or_default();
                    let label = format_slot_label(&slot.name, &summary);
                    if ui.selectable_label(slot.id == active_id, label).clicked()
                        && slot.id != active_id
                    {
                        newly_selected = Some(slot.id.clone());
                    }
                }
            });

        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut meta_parts = Vec::new();
        if let Some(seed) = active_summary.seed {
            meta_parts.push(format!("Seed: {seed}"));
        }
        if let Some(orbs) = active_summary.orb_count {
            meta_parts.push(format!("Orbs: {orbs}"));
        }
        if let Some(ts) = active_summary.last_played_secs {
            meta_parts.push(format!("Played: {}", format_relative_age(ts, now_secs)));
        }
        if meta_parts.is_empty() {
            ui.small("Fresh slot - ready for a new run");
        } else {
            ui.small(meta_parts.join("  |  "));
        }

        if let Some(new_id) = newly_selected {
            self.save_slots.select_slot(&new_id);
            self.reload_active_save_state();
            self.slot_ui_action = SlotUiAction::None;
            self.save_slot_status = None;
        }

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("+ New").clicked() {
                let created = self.save_slots.create_slot("");
                self.reload_active_save_state();
                self.slot_ui_action = SlotUiAction::Renaming(created.name);
                self.save_slot_status = None;
            }
            if ui.button("Rename").clicked() {
                self.slot_ui_action = if matches!(self.slot_ui_action, SlotUiAction::Renaming(_)) {
                    SlotUiAction::None
                } else {
                    SlotUiAction::Renaming(self.save_slots.active_slot().name.clone())
                };
            }

            let is_mounted = self
                .save_slots
                .active_session()
                .is_some_and(|m| m.slot_id == self.save_slots.active_slot_id());
            if !matches!(self.slot_ui_action, SlotUiAction::ConfirmReset) {
                if ui
                    .add_enabled(!is_mounted, Button::new("Reset Run"))
                    .on_disabled_hover_text("Restore single-player save before resetting this slot")
                    .clicked()
                {
                    self.slot_ui_action = SlotUiAction::ConfirmReset;
                }
            } else if ui
                .add(Button::new("Confirm Reset").fill(Color32::DARK_RED))
                .clicked()
            {
                let id = self.save_slots.active_slot_id().to_string();
                match self.save_slots.reset_slot(&id) {
                    Ok(()) => {
                        self.reload_active_save_state();
                        self.save_slot_status = Some("Slot run cleared.".to_string());
                    }
                    Err(err) => {
                        self.save_slot_status = Some(format!("Reset failed: {err}"));
                    }
                }
                self.slot_ui_action = SlotUiAction::None;
            }

            let can_delete = self.save_slots.slots().len() > 1 && !is_mounted;
            if !matches!(self.slot_ui_action, SlotUiAction::ConfirmDelete) {
                if ui
                    .add_enabled(can_delete, Button::new("Delete"))
                    .on_disabled_hover_text("Cannot delete the last slot or a mounted slot")
                    .clicked()
                {
                    self.slot_ui_action = SlotUiAction::ConfirmDelete;
                }
            } else if ui
                .add(Button::new("Confirm Delete").fill(Color32::DARK_RED))
                .clicked()
            {
                let id = self.save_slots.active_slot_id().to_string();
                match self.save_slots.delete_slot(&id) {
                    Ok(()) => {
                        self.reload_active_save_state();
                        self.save_slot_status = Some("Slot deleted.".to_string());
                    }
                    Err(err) => {
                        self.save_slot_status = Some(err.to_string());
                    }
                }
                self.slot_ui_action = SlotUiAction::None;
            }
        });

        let mut commit_rename = false;
        let mut cancel_rename = false;
        if let SlotUiAction::Renaming(buf) = &mut self.slot_ui_action {
            ui.horizontal(|ui| {
                let resp = ui.text_edit_singleline(buf);
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if enter || ui.button("Save").clicked() {
                    commit_rename = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel_rename = true;
                }
            });
        }
        if commit_rename
            && let SlotUiAction::Renaming(new_name) = mem::take(&mut self.slot_ui_action)
        {
            let id = self.save_slots.active_slot_id().to_string();
            self.save_slots.rename_slot(&id, &new_name);
        } else if cancel_rename {
            self.slot_ui_action = SlotUiAction::None;
        }

        ui.add_space(6.0);
        ui.checkbox(
            &mut self.app_saved_state.protect_singleplayer_save,
            "Protect single-player save (save00)",
        )
        .on_hover_text(
            "Automatically backs up your single-player save00 run files when launching Noita from the proxy, \
             mounts the selected slot's save, and restores single-player when Noita exits. \
             Your persistent unlocks/progress stay shared. (Disable Steam Cloud for Noita if it conflicts.)",
        );
        ui.checkbox(
            &mut self.app_saved_state.auto_disable_mod_for_sp,
            "Auto-disable EW mod for single-player",
        )
        .on_hover_text(
            "Enables quant.ew only while launching Noita from noita_proxy, and disables it again \
             in mod_config.xml when Noita exits so vanilla single-player & achievements stay untouched.",
        );

        if let Some(marker) = self.save_slots.active_session().cloned() {
            let mounted_name = self
                .save_slots
                .slot_name(&marker.slot_id)
                .unwrap_or(&marker.slot_id)
                .to_string();
            ui.add_space(4.0);
            ui.colored_label(
                Color32::YELLOW,
                format!("Single-player save is backed up (slot '{mounted_name}' is in save00)."),
            );
            if self.is_any_noita_running(false) {
                ui.label("Waiting for Noita to close to restore automatically...");
            } else if ui.button("Restore Single-Player Save Now").clicked() {
                self.try_restore_singleplayer();
                self.reload_active_save_state();
            }
        }

        if let Some(status) = &self.save_slot_status {
            ui.add_space(2.0);
            ui.small(status);
        }
    }

    fn show_lobby(&mut self, ctx: &Context) {
        let AppState::ConnectedLobby {
            netman,
            noita_launcher,
        } = &mut self.state
        else {
            panic!("Called in incorrect state");
        };
        let mut goto_menu = false;
        let stopped = netman.stopped.load(Ordering::Relaxed);
        let accept_local = netman.accept_local.load(Ordering::Relaxed);
        let local_connected = netman.local_connected.load(Ordering::Relaxed);
        egui::TopBottomPanel::bottom("noita_status").show(ctx, |ui| {
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                if accept_local {
                    if local_connected {
                        ui.colored_label(Color32::GREEN, tr("noita_connected"));
                    } else {
                        ui.colored_label(Color32::YELLOW, tr("noita_can_connect"));
                    }
                } else {
                    ui.label(tr("noita_not_yet"));
                }
                let paused_by = netman.coop_pause.lock().unwrap().clone();
                if let Some(by) = paused_by {
                    ui.separator();
                    let label = format!("PAUSED by {by}");
                    let col = Color32::from_rgb(255, 210, 90);
                    ui.label(RichText::new(label).strong().color(col));
                }
                if self.app_saved_state.show_live_diag_bar {
                    let diag = netman.diagnostics.lock().unwrap().clone();
                    ui.separator();
                    ui.small(format!(
                        "Chunks A:{} L:{} P:{} | In: {}/s | Decode: {:.1}ms ({}q) | DES: {}",
                        diag.chunks_authority,
                        diag.chunks_listening,
                        diag.chunks_pending,
                        diag.noita_updates_per_sec,
                        diag.decode_last_ms,
                        diag.decode_pending,
                        diag.des_stored_entities,
                    ));
                }
            });
        });
        egui::SidePanel::left("players")
            .resizable(false)
            .exact_width(230.0)
            .show(ctx, |ui| {
                ui.add_space(3.0);
                show_player_list(ui, netman);
            });
        let mut update_lobby_data = false;
        let mut run_ended = netman.run_ended_signal.swap(false, Ordering::Relaxed);
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                let last = self.connected_menu;
                ui.selectable_value(&mut self.connected_menu, ConnectedMenu::Normal, "Lobby");
                ui.selectable_value(
                    &mut self.connected_menu,
                    ConnectedMenu::Settings,
                    "Game Settings",
                );
                ui.selectable_value(
                    &mut self.connected_menu,
                    ConnectedMenu::VoIP,
                    "VoIP Settings",
                );
                ui.selectable_value(&mut self.connected_menu, ConnectedMenu::Map, "Chunk Map");
                let death_count = netman
                    .combat_log
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|e| e.kind == CombatLogKind::Death)
                    .count();
                let combat_label = if death_count > 0 {
                    format!("Combat Log ({death_count})")
                } else {
                    "Combat Log".to_string()
                };
                ui.selectable_value(
                    &mut self.connected_menu,
                    ConnectedMenu::CombatLog,
                    combat_label,
                );
                ui.selectable_value(
                    &mut self.connected_menu,
                    ConnectedMenu::NoitaLog,
                    "Noita Log",
                );
                ui.selectable_value(
                    &mut self.connected_menu,
                    ConnectedMenu::ProxyLog,
                    "Proxy Log",
                );
                ui.selectable_value(
                    &mut self.connected_menu,
                    ConnectedMenu::Diagnostics,
                    "Diagnostics",
                );
                if !netman.ban_list.lock().unwrap().is_empty() {
                    ui.selectable_value(
                        &mut self.connected_menu,
                        ConnectedMenu::BanList,
                        "Ban List",
                    );
                }
                if !netman.active_mods.lock().unwrap().is_empty() {
                    ui.selectable_value(&mut self.connected_menu, ConnectedMenu::Mods, "Mod List");
                }
                if last == ConnectedMenu::Settings && last != self.connected_menu {
                    let new_settings = self.app_saved_state.game_settings.clone();
                    *netman.pending_settings.lock().unwrap() = new_settings.clone();
                    update_lobby_data = true;
                    let mut old_settings = netman.settings.lock().unwrap().clone();
                    old_settings.progress.clear();
                    old_settings.seed = new_settings.seed;
                    old_settings.world_num = new_settings.world_num;
                    netman
                        .dirty
                        .store(old_settings != new_settings, Ordering::Relaxed)
                }
                ui.add_space(ui.available_width() - 56.0);
                if ui.button("Back out").clicked() {
                    goto_menu = true
                }
            });
            ui.separator();
            if stopped {
                ui.colored_label(Color32::LIGHT_RED, "Netmanager thread has stopped");
                if let Some(err) = netman.error.lock().unwrap().as_ref() {
                    ui.label("With the following error:");
                    ui.label(err.to_string());
                }
                ui.separator();
            }
            if let Some(game) = self.paths.noita_exe().parent()
                && let Ok(s) = fs::read_to_string(game.join("logger.txt")) {
                    let l = self.noitalog.len();
                    if l != 0 && s.len() >= self.noitalog[l - 1].len() {
                        if s.len() != self.noitalog[l - 1].len() {
                            self.noitalog[l - 1] = s
                        }
                    } else {
                        self.noitalog_number = self.noitalog.len();
                        self.noitalog.push(s);
                    }
                }
            match self.connected_menu {
                ConnectedMenu::Normal => {
                    if let Some(inv_lobby) = self.pending_steam_invite {
                        if netman.peer.lobby_id() == Some(inv_lobby) {
                            self.pending_steam_invite = None;
                        } else {
                            ui.horizontal(|ui| {
                                ui.colored_label(
                                    Color32::from_rgb(130, 215, 255),
                                    "Steam invite received",
                                );
                                if ui.small_button("Join Invited Lobby").clicked() {
                                    goto_menu = true;
                                }
                                if ui.small_button("Dismiss").clicked() {
                                    self.pending_steam_invite = None;
                                }
                            });
                        }
                    }
                    if netman.peer.is_steam() {
                        if let Some(id) = netman.peer.lobby_id() {
                            ui.horizontal(|ui| {
                                if ui.button(tr("netman_save_lobby")).clicked()
                                    || !self.copied_lobby
                                {
                                    let lobby_code = LobbyCode {
                                        kind: self.my_lobby_kind,
                                        code: id,
                                    };
                                    if let Some(clipboard) = self.clipboard.as_mut() {
                                        let _ = clipboard.set_text(lobby_code.serialize());
                                    }
                                    self.copied_lobby = true;
                                }
                                if ui.button("Invite Friends").clicked() {
                                    self.show_invite_friends = !self.show_invite_friends;
                                    if self.show_invite_friends {
                                        self.online_friends_refreshed = None;
                                    }
                                }
                            });
                        } else {
                            ui.label("No lobby created yet");
                        }
                    }
                    self.appearance.mina_color_picker(
                        ui,
                        self.paths.noita_save.clone(),
                        self.player_image.clone(),
                        &mut self.clipboard,
                    );
                    ui.add_space(15.0);
                    ui.horizontal(|ui| {
                        if ui.button("save colors").clicked() {
                            let desc = self
                                .appearance
                                .create_png_desc(self.paths.noita_save.clone());
                            netman.new_desc(desc, self.player_image.clone());
                            *netman.new_desc.lock().unwrap() = Some(desc);
                        };
                        ui.label("requires noita restart")
                    });
                    ui.add_space(15.0);
                    show_run_progress_card(ui, netman);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(format!("Save slot: {}", self.save_slots.active_slot().name));
                        if self.app_saved_state.protect_singleplayer_save {
                            ui.small("(single-player save00 protected)");
                        }
                    });
                    ui.horizontal(|ui| {
                        let backup_secs = netman.last_backup_secs.load(Ordering::Relaxed);
                        if backup_secs > 0 {
                            let now_secs = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map(|d| d.as_secs())
                                .unwrap_or(0);
                            let age = format_relative_age(backup_secs, now_secs);
                            let meta = netman.last_backup_meta.lock().unwrap().clone();
                            let (cur_seed, cur_wn, const_seed) = {
                                let s = netman.settings.lock().unwrap();
                                (s.seed, s.world_num as u32, s.use_constant_seed)
                            };
                            if let Some(m) = meta {
                                let seed_ok = m.proxy_seed == cur_seed;
                                let wn_ok = !const_seed || m.world_num == cur_wn;
                                let matches = seed_ok && wn_ok;
                                let (tag, col) = if matches {
                                    ("matches run", Color32::from_rgb(110, 215, 120))
                                } else {
                                    ("different seed/world", Color32::from_rgb(235, 175, 70))
                                };
                                ui.small(format!("Crash backup #{} ({age})", m.seq));
                                ui.label(RichText::new(tag).small().color(col));
                            } else {
                                ui.small(format!("Crash backup: {age}"));
                            }
                            if ui
                                .add_enabled(local_connected, Button::new("Restore Backup"))
                                .on_hover_text(
                                    "Restore your last autosaved wands, perks, HP, and position.",
                                )
                                .clicked()
                            {
                                netman.request_restore_backup();
                            }
                        } else {
                            ui.small("Crash backup: none yet");
                        }
                    });
                    if let Some(status) = &self.save_slot_status {
                        ui.small(status);
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let paused_by = netman.coop_pause.lock().unwrap().clone();
                        let resume_col = Color32::from_rgb(55, 130, 65);
                        let (btn_text, btn_fill, can_click) = match &paused_by {
                            Some(_) => ("Resume Game", Some(resume_col), true),
                            None => ("Pause Game", None, local_connected),
                        };
                        let mut btn = Button::new(btn_text);
                        if let Some(fill) = btn_fill {
                            btn = btn.fill(fill);
                        }
                        let tip = "Pause or resume the game for all players \
                                   (in-game key: Pause/Break, rebindable in Mod Settings).";
                        let resp = ui.add_enabled(can_click, btn).on_hover_text(tip);
                        if resp.clicked() {
                            netman.toggle_coop_pause();
                        }
                        if let Some(by) = paused_by {
                            let msg = format!("Paused by {by}");
                            let col = Color32::from_rgb(255, 210, 90);
                            ui.label(RichText::new(msg).strong().color(col));
                        }
                    });
                    ui.add_space(6.0);
                    if accept_local && !local_connected {
                        match noita_launcher.launch_token() {
                            LaunchTokenResult::Ok(mut token) => {
                                let start_auto = self.can_start_automatically
                                    && self.app_saved_state.start_game_automatically;
                                if start_auto || ui.button(tr("launcher_start_game")).clicked() {
                                    self.can_start_automatically = false;
                                    let ready = if self.app_saved_state.protect_singleplayer_save {
                                        if let Some(noita_save) = self.paths.noita_save.as_deref() {
                                            match self.save_slots.activate_slot_for_launch(noita_save)
                                            {
                                                Ok(()) => {
                                                    self.save_slot_status = Some(format!(
                                                        "Mounted slot '{}' (single-player save backed up)",
                                                        self.save_slots.active_slot().name
                                                    ));
                                                    true
                                                }
                                                Err(err) => {
                                                    error!(
                                                        "Failed to prepare save slot for launch: {err}"
                                                    );
                                                    self.save_slot_status = Some(format!(
                                                        "Failed to backup save00: {err}"
                                                    ));
                                                    false
                                                }
                                            }
                                        } else {
                                            warn!(
                                                "Noita save path unknown; skipping save00 single-player protection"
                                            );
                                            true
                                        }
                                    } else {
                                        true
                                    };
                                    if ready {
                                        if self.app_saved_state.auto_disable_mod_for_sp
                                            && let Some(save) = self.paths.noita_save.as_deref()
                                            && let Err(err) =
                                                mod_manager::set_ew_mod_enabled(save, true)
                                        {
                                            warn!(
                                                "Failed to enable quant.ew in mod_config.xml: {err}"
                                            );
                                        }
                                        info!("Starting the game now");
                                        token.start_game(
                                            netman.actual_noita_port.load(Ordering::Relaxed),
                                        );
                                        self.noita_launched_this_session = true;
                                    }
                                }
                            }
                            LaunchTokenResult::AlreadyStarted => {
                                ui.label(tr("launcher_already_started"));
                            }
                            LaunchTokenResult::CantStart => {
                                ui.label(tr("launcher_no_command"));
                                ui.label(tr("launcher_no_command_2"));
                                ui.label(tr("launcher_no_command_3"));
                            }
                        }
                    } else {
                        ui.label(tr("launcher_only_when_awaiting"));
                    }
                    if netman.peer.is_host() {
                        ui.add_space(15.0);
                        if self.end_run_button.show(ui, netman) {
                            run_ended = true;
                        }
                        ui.add_space(15.0);
                        {
                            let mut temp = netman.no_more_players.load(Ordering::Relaxed);
                            if ui
                                .checkbox(&mut temp, "don't let more players join")
                                .changed()
                            {
                                netman.no_more_players.store(temp, Ordering::Relaxed);
                            }
                        }
                        {
                            let mut temp = netman.no_chunkmap_to_players.load(Ordering::Relaxed);
                            if ui
                                .checkbox(&mut temp, "don't send chunk map to players")
                                .changed()
                            {
                                netman.no_chunkmap_to_players.store(temp, Ordering::Relaxed);
                            }
                        }
                        {
                            let mut temp = netman.no_chunkmap.load(Ordering::Relaxed);
                            if ui.checkbox(&mut temp, "don't save chunk map, chunkmap is disabled by default do to current implementation ram/vram leaking on long runs").changed() {
                                netman.no_chunkmap.store(temp, Ordering::Relaxed);
                            }
                        }
                    }
                }
                ConnectedMenu::Mods => {
                    let mods_list = netman.active_mods.lock().unwrap();
                    for mods in mods_list.iter() {
                        ui.label(mods);
                    }
                    if mods_list.is_empty() {
                        self.connected_menu = ConnectedMenu::Normal
                    }
                }
                ConnectedMenu::Map => self.map.ui(ui, netman, ctx),
                ConnectedMenu::CombatLog => show_combat_log_ui(
                    ui,
                    ctx,
                    netman,
                    &mut self.combat_log_filters,
                    &mut self.clipboard,
                ),
                ConnectedMenu::BanList => {
                    let mut ban_list = netman.ban_list.lock().unwrap();
                    let mut i = ban_list.len();
                    while i != 0 {
                        i -= 1;
                        if ui.button(format!("unban {}", ban_list[i])).clicked() {
                            ban_list.remove(i);
                        }
                    }
                    if ban_list.is_empty() {
                        self.connected_menu = ConnectedMenu::Normal
                    }
                }
                ConnectedMenu::Settings => {
                    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                        if netman.peer.is_host() {
                            show_presets_bar(
                                ui,
                                &mut self.app_saved_state.game_settings,
                                &mut self.app_saved_state.settings_presets,
                                &mut self.preset_name_buf,
                            );
                            self.app_saved_state.game_settings.show_editor(ui, true);
                        } else {
                            netman.settings.lock().unwrap().show_editor(ui, false);
                        }
                    });
                }
                ConnectedMenu::Diagnostics => {
                    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                        ui.heading("World Sync & Performance");
                        if show_world_sync_preset_selector(
                            ui,
                            &mut self.app_saved_state.world_sync_preset,
                        ) {
                            netman.set_world_sync_preset(self.app_saved_state.world_sync_preset);
                        }
                        ui.checkbox(
                            &mut self.app_saved_state.show_live_diag_bar,
                            "Show live diagnostics in bottom status bar",
                        );
                        ui.add_space(6.0);
                        let diag = netman.diagnostics.lock().unwrap().clone();
                        egui::Grid::new("sync_diag_grid")
                            .striped(true)
                            .show(ui, |ui| {
                                ui.label("Chunks (Authority / Listening / Pending)");
                                ui.label(format!(
                                    "{} / {} / {}",
                                    diag.chunks_authority,
                                    diag.chunks_listening,
                                    diag.chunks_pending
                                ));
                                ui.end_row();
                                ui.label("Host stored chunks");
                                ui.label(format!("{}", diag.chunks_stored));
                                ui.end_row();
                                ui.label("Proxy -> Noita chunk rate");
                                ui.label(format!("{} chunks/s", diag.noita_updates_per_sec));
                                ui.end_row();
                                ui.label("Noita decode mode");
                                ui.label(if diag.decode_native { "Native" } else { "Lua" });
                                ui.end_row();
                                ui.label("Noita decode queue / rate");
                                ui.label(format!(
                                    "{} queued ({} chunks/s)",
                                    diag.decode_pending, diag.decode_chunks_per_sec
                                ));
                                ui.end_row();
                                ui.label("Noita last decode time / budget");
                                ui.label(format!(
                                    "{:.1} ms / {:.1} ms",
                                    diag.decode_last_ms, diag.decode_budget_ms
                                ));
                                ui.end_row();
                                ui.label("DES entities (stored / active owners)");
                                ui.label(format!(
                                    "{} / {}",
                                    diag.des_stored_entities, diag.des_active_authorities
                                ));
                                ui.end_row();
                            });
                        ui.add_space(12.0);
                        ui.heading("Network / Connection Info");
                        match &netman.peer {
                            PeerVariant::Tangled(_) => {
                                ui.label("Per-peer Steam stats unavailable in IP (Tangled) mode.");
                            }
                            PeerVariant::Steam(peer) => {
                                let steam = self.steam_state.as_ref().unwrap();
                                let report = peer.generate_report();
                                egui::Grid::new("Conn status grid")
                                    .striped(true)
                                    .show(ui, |ui| {
                                        add_per_status_ui(&report, steam, ui);
                                    });
                            }
                        }
                        ctx.request_repaint_after(Duration::from_millis(250));
                    });
                }
                ConnectedMenu::VoIP => {
                    let mut save = self.audio.show_ui(ui, false);
                    for peer in netman.peer.iter_peer_ids() {
                        if netman.peer.my_id() != peer {
                            ui.label(format!(
                                "volume for {}",
                                netman
                                    .nicknames
                                    .lock()
                                    .unwrap()
                                    .get(&peer)
                                    .unwrap_or(&peer.to_string())
                            ));
                            if ui
                                .add(Slider::new(
                                    self.audio.volume.entry(peer).or_insert(1.0),
                                    0.0..=8.0,
                                ))
                                .changed()
                            {
                                save = true;
                            }
                        }
                    }
                    if save {
                        *netman.audio.lock().unwrap() = self.audio.clone()
                    }
                }
                ConnectedMenu::NoitaLog => {
                    if !self.noitalog.is_empty() {
                        let mut s = self.noitalog[self.noitalog_number].clone() + "\n";
                        ui.horizontal(|ui| {
                            let l = self.noitalog.len();
                            if l > 1 {
                                ui.add(Slider::new(&mut self.noitalog_number, 0..=l - 1));
                            }
                            if let Some(clipboard) = self.clipboard.as_mut()
                                && ui.button("save to clipboard").clicked() {
                                    let _ = clipboard.set_text(&s);
                                }
                        });
                        ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut s)
                                        .font(egui::TextStyle::Monospace)
                                        .desired_width(f32::INFINITY)
                                        .lock_focus(true),
                                );
                            });
                    }
                }
                ConnectedMenu::ProxyLog => {
                    if let Ok(s) = fs::read_to_string(if let Ok(path) = std::env::current_exe() {
                        path.parent().unwrap().join(paths::DEFAULT_PROXY_LOG_NAME)
                    } else {
                        paths::DEFAULT_PROXY_LOG_NAME.into()
                    })
                        && s.len() > self.proxylog.len() {
                            self.proxylog = s
                        }
                    let mut s = self.proxylog.clone() + "\n";
                    ScrollArea::vertical()
                        .auto_shrink([false; 2])
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut s)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(f32::INFINITY)
                                    .lock_focus(true),
                            );
                        });
                }
            }
            if self.app_saved_state.show_extra_debug_stuff {
                ui.checkbox(
                    &mut self.app_saved_state.record_all,
                    tr("Record-everything-sent-to-noita"),
                );
            }
        });
        let current_lobby_id = netman.peer.lobby_id();
        let steam_peers: Vec<u64> = if netman.peer.is_steam() {
            let me = netman.peer.my_id();
            netman
                .peer
                .iter_peer_ids()
                .into_iter()
                .filter(|p| *p != me)
                .map(|p| p.0)
                .collect()
        } else {
            Vec::new()
        };
        goto_menu |= netman.back_out.load(Ordering::Relaxed);
        netman
            .enable_recorder
            .store(self.app_saved_state.record_all, Ordering::Relaxed);
        if let Ok(steam_state) = &self.steam_state {
            for raw_id in steam_peers {
                if !self.app_saved_state.recent_noita_friends.contains(&raw_id) {
                    self.app_saved_state.recent_noita_friends.push(raw_id);
                    if self.app_saved_state.recent_noita_friends.len() > 64 {
                        self.app_saved_state.recent_noita_friends.remove(0);
                    }
                    steam_state.mark_played_with(SteamId::from_raw(raw_id));
                }
            }
        }
        if self.show_invite_friends
            && let Some(lobby_id) = current_lobby_id
            && let Ok(steam_state) = &self.steam_state
        {
            let mut open = self.show_invite_friends;
            Window::new("Invite Steam Friends")
                .open(&mut open)
                .default_width(340.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let edit = egui::TextEdit::singleline(&mut self.invite_filter);
                        ui.add(edit.hint_text("Filter friends..."));
                        if ui.button("Refresh").clicked() {
                            self.online_friends_refreshed = None;
                        }
                    });
                    ui.checkbox(&mut self.show_all_online_friends, "Show all online friends");
                    ui.small("Friends with noita_proxy open join with 1 click.");
                    ui.separator();
                    let need_refresh = self
                        .online_friends_refreshed
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(3));
                    if need_refresh {
                        self.cached_online_friends =
                            steam_state.online_friends(&self.app_saved_state.recent_noita_friends);
                        self.online_friends_refreshed = Some(Instant::now());
                    }
                    let filter = self.invite_filter.trim().to_lowercase();
                    let show_all = self.show_all_online_friends || !filter.is_empty();
                    ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        let mut shown = false;
                        for f in &self.cached_online_friends {
                            if !show_all && !f.in_noita && !f.played_noita_recently {
                                continue;
                            }
                            if !filter.is_empty() && !f.name.to_lowercase().contains(&filter) {
                                continue;
                            }
                            shown = true;
                            if !self.steam_avatars.contains_key(&f.id)
                                && let Some(rgba) = steam_state.friend_small_avatar(f.id)
                                && rgba.len() == 32 * 32 * 4
                            {
                                let img = egui::ColorImage::from_rgba_unmultiplied([32, 32], &rgba);
                                let tex = ctx.load_texture(
                                    format!("steam_avatar_{}", f.id.raw()),
                                    img,
                                    TextureOptions::LINEAR,
                                );
                                self.steam_avatars.insert(f.id, tex);
                            }
                            let (status_color, status_text) = if f.in_noita {
                                let sub = if f.in_lobby {
                                    "Playing Noita · In a lobby"
                                } else {
                                    "Playing Noita"
                                };
                                (Color32::from_rgb(138, 224, 107), sub)
                            } else {
                                match f.state {
                                    FriendState::Away => (Color32::from_rgb(229, 180, 84), "Away"),
                                    FriendState::Snooze => {
                                        (Color32::from_rgb(229, 180, 84), "Snooze")
                                    }
                                    FriendState::Busy => (Color32::from_rgb(224, 120, 107), "Busy"),
                                    _ => {
                                        let sub = if f.played_noita_recently {
                                            "Online · Played Noita recently"
                                        } else {
                                            "Online"
                                        };
                                        (Color32::from_rgb(107, 199, 255), sub)
                                    }
                                }
                            };
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    if let Some(tex) = self.steam_avatars.get(&f.id) {
                                        let img = egui::Image::new(tex);
                                        ui.add(img.fit_to_exact_size(Vec2::splat(28.0)));
                                    }
                                    ui.vertical(|ui| {
                                        ui.colored_label(status_color, &f.name);
                                        ui.small(status_text);
                                    });
                                    ui.with_layout(
                                        Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let on_cooldown = self
                                                .invited_friends
                                                .get(&f.id)
                                                .is_some_and(|t| t.elapsed().as_secs() < 5);
                                            if on_cooldown {
                                                ui.colored_label(
                                                    Color32::from_rgb(110, 215, 120),
                                                    "Invited",
                                                );
                                            } else if ui.button("Invite").clicked() {
                                                steam_state.invite_friend_to_lobby(f.id, lobby_id);
                                                self.invited_friends.insert(f.id, Instant::now());
                                                let recent =
                                                    &mut self.app_saved_state.recent_noita_friends;
                                                let raw_id = f.id.raw();
                                                if !recent.contains(&raw_id) {
                                                    recent.push(raw_id);
                                                }
                                            }
                                        },
                                    );
                                });
                            });
                        }
                        if !shown {
                            let msg = if show_all {
                                "No matching online Steam friends."
                            } else {
                                "No Noita or recent friends online. Search or check 'Show all online friends'."
                            };
                            ui.small(msg);
                        }
                    });
                });
            self.show_invite_friends = open;
        }
        if update_lobby_data {
            let data = self.make_lobby_extra_data();
            if let AppState::ConnectedLobby { netman, .. } = &mut self.state {
                netman.update_lobby_data(data);
            }
        }
        if run_ended {
            self.on_run_ended(!local_connected);
        }
        if goto_menu {
            if let AppState::ConnectedLobby {
                mut noita_launcher, ..
            } = mem::replace(&mut self.state, AppState::Connect)
                && let Some(child) = noita_launcher.take_process()
            {
                self.detached_noita_process = Some(child);
            }
            self.reload_active_save_state();
            self.try_restore_singleplayer_if_idle();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(500));
        self.poll_noita_exit_and_restore();
        if let Ok(steam_state) = &self.steam_state
            && let Some(lobby) = steam_state.poll_join_request()
        {
            self.pending_steam_invite = Some(lobby);
        }
        match &mut self.state {
            AppState::Connect => {
                if let Some(lobby) = self.pending_steam_invite.take() {
                    self.set_settings();
                    self.start_steam_connect(lobby);
                    return;
                }
                self.connect_screen(ctx);
            }
            AppState::ConnectedLobby {
                netman,
                noita_launcher: _,
            } => {
                if let steam_networking::ExtraPeerState::CouldNotConnect(err) = netman.peer.state()
                {
                    self.notify_error(err);
                    return;
                }
                self.show_lobby(ctx);
            }
            AppState::Error { message } => {
                let add_contents = |ui: &mut Ui| {
                    ui.heading(tr("error_occured"));
                    ui.label(&*message);
                    ui.button(tr("button_back")).clicked()
                };
                if egui::CentralPanel::default().show(ctx, add_contents).inner {
                    self.state = AppState::Connect;
                }
            }
            AppState::ModManager => {
                egui::CentralPanel::default().show(ctx, draw_bg);
                Window::new(tr("modman"))
                    .auto_sized()
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.set_max_width(600.0);
                        self.modmanager.update(
                            ctx,
                            ui,
                            &mut self.paths,
                            self.steam_state.as_mut().ok(),
                            &self.args,
                        )
                    });
                if self.modmanager.is_done() {
                    self.switch_to_connect();
                }
            }
            AppState::SelfUpdate => {
                egui::CentralPanel::default().show(ctx, draw_bg);
                Window::new(tr("selfupdate"))
                    .auto_sized()
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.set_max_width(600.0);
                        self.self_update.self_update(ui);
                    });
            }
            AppState::LangPick => {
                if let Some(lang) = &self.args.language {
                    let li: LanguageIdentifier = lang.parse().unwrap();
                    self.app_saved_state.lang_id = Some(li.clone());
                    set_current_locale(li);
                    self.state = AppState::ModManager;
                    return;
                }
                egui::CentralPanel::default().show(ctx, draw_bg);
                Window::new(tr("lang_picker"))
                    .auto_sized()
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        for lang in &LANGS {
                            ui.set_max_width(200.0);
                            ui.vertical_centered_justified(|ui| {
                                if ui.button(lang.name()).clicked() {
                                    self.app_saved_state.lang_id = Some(lang.id());
                                    set_current_locale(lang.id())
                                }
                            });
                        }
                        if ui.button(tr("button_confirm")).clicked() {
                            self.state = AppState::ModManager;
                        }
                    });
            }
            AppState::TangledConnecting { peer } => {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.label(tr("ip_wait_for_connection"));
                });
                if peer.state() == tangled::PeerState::Disconnected {
                    self.state = AppState::Error {
                        message: tr("ip_could_not_connect"),
                    };
                    return;
                }
                if peer.my_id().is_some() {
                    let AppState::TangledConnecting { peer } =
                        mem::replace(&mut self.state, AppState::Connect)
                    else {
                        unreachable!();
                    };
                    self.start_connect_step_2(peer);
                }
            }
            AppState::GogModeIssue(target_lobby) => {
                let mut button_back = false;
                let mut button_restart = false;
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.label(format!(
                        "Mismatching modes: Host is in {:?} mode, you're in {:?} mode",
                        target_lobby.kind, self.my_lobby_kind
                    ));
                    button_restart = ui
                        .add(Button::new(tr("Switch-mode-and-restart")).fill(Color32::RED))
                        .clicked();
                    button_back = ui.button(tr("button_back")).clicked();
                });
                if button_restart {
                    let target = *target_lobby;
                    self.app_saved_state.spacewars = target.kind == LobbyKind::Gog;
                    self.set_settings();
                    let Err(err) = SelfRestarter::new().and_then(|mut r| {
                        r.override_lobby_kind(target.kind)
                            .connect_to(target)
                            .restart()
                    });
                    self.notify_error(format!("Failed to self-restart: {err}"));
                }
                if button_back {
                    self.state = AppState::Connect;
                }
            }
        };
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.state = AppState::Connect;
        self.set_settings();
    }
}

#[derive(Default)]
struct EndRunButton {
    end_run_confirmation: bool,
}

impl EndRunButton {
    fn show(&mut self, ui: &mut Ui, netman: &mut NetManStopOnDrop) -> bool {
        let mut confirmed = false;
        ui.horizontal(|ui| {
            let dirty = netman.dirty.load(Ordering::Relaxed);
            let button = Button::new(tr("launcher_end_run"))
                .small()
                .fill(Color32::LIGHT_RED);
            if !self.end_run_confirmation
                && if dirty {
                    ui.add(button).clicked()
                } else {
                    ui.button(tr("launcher_end_run")).clicked()
                }
            {
                self.end_run_confirmation = true
            } else if self.end_run_confirmation
                && ui.button(tr("launcher_end_run_confirm")).clicked()
            {
                self.end_run_confirmation = false;
                netman.end_run.store(true, Ordering::Relaxed);
                confirmed = true;
            };
            if dirty {
                ui.label("PENDING SETTINGS NOT SET UNTIL RUN ENDS");
            }
        });
        confirmed
    }
}

fn filled_group<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let style = ui.style();
    let frame = egui::Frame {
        inner_margin: Margin::same(6), // same and symmetric looks best in corners when nesting groups
        stroke: style.visuals.widgets.noninteractive.bg_stroke,
        fill: Color32::from_rgba_premultiplied(20, 20, 20, 180),
        ..Default::default()
    };
    frame.show(ui, add_contents)
}

fn heading_with_underline(ui: &mut Ui, text: impl Into<RichText>) {
    ui.vertical_centered_justified(|ui| {
        ui.heading(text);
    });
    ui.separator();
}

fn square_button_text(ui: &mut Ui, text: &str, size: f32) -> egui::Response {
    let side = ui.available_width();
    ui.add_sized([side, side], Button::new(RichText::new(text).size(size)))
}

fn square_button_icon(ui: &mut Ui, icon: egui::Image) -> egui::Response {
    let side = ui.available_width();
    ui.add_sized(
        [side, side],
        ImageButton::new(icon), // Somewhy it doesnt inherit style correctly
    )
}

fn draw_bg(ui: &mut Ui) {
    let image = egui::Image::new(egui::include_image!("../assets/noita_ew_logo_sq.webp"))
        .texture_options(TextureOptions::NEAREST);

    let rect = ui.ctx().screen_rect();
    let aspect_ratio = 1.0;
    let new_height = f32::max(rect.width() * aspect_ratio, rect.height());
    let new_width = new_height / aspect_ratio;
    let rect = Rect::from_center_size(rect.center(), Vec2::new(new_width, new_height));

    image.paint_at(ui, rect);
}

fn show_player_list(ui: &mut Ui, netman: &mut NetManStopOnDrop) {
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let nicknames = netman.nicknames.lock().unwrap().clone();
        let minas = netman.minas.lock().unwrap().clone();
        let statuses = netman.player_run_status.lock().unwrap().clone();
        for peer in netman.peer.iter_peer_ids().clone() {
            let role = peer_role(peer, netman);
            let peer_str = peer.to_string().clone();
            let username = nicknames.get(&peer).unwrap_or(&peer_str);
            let mina = minas.get(&peer);
            let status = statuses.get(&peer);
            ui.group(|ui| {
                if let Some(img) = mina {
                    display_with_labels(img.clone(), ui, username, &role, status, netman, peer)
                } else {
                    ui.label(username);
                    if let Some(st) = status {
                        ui.small(&st.biome);
                    }
                    if peer != netman.peer.my_id() {
                        ui.horizontal(|ui| {
                            if mina.is_some() {
                                ui.add_space(5.0);
                            }
                            if netman.peer.is_host() {
                                if ui.button("Kick").clicked() {
                                    netman.kick_list.lock().unwrap().push(peer)
                                }
                                if ui.button("Ban").clicked() {
                                    netman.ban_list.lock().unwrap().push(peer)
                                }
                            }
                            if ui.button("Mods").clicked() {
                                netman.send(peer, &NetMsg::RequestMods, Reliability::Reliable);
                            }
                        });
                    }
                    if let Some(st) = status {
                        show_player_perks_dropdown(ui, peer, st);
                    }
                }
            });
        }
    });
}

fn display_with_labels(
    img: RgbaImage,
    ui: &mut Ui,
    label_top: &str,
    label_bottom: &str,
    status: Option<&PlayerRunStatus>,
    netman: &mut NetManStopOnDrop,
    peer: OmniPeerId,
) {
    ui.scope(|ui| {
        ui.set_min_width(200.0);
        ui.horizontal(|ui| {
            display_player_skin(ui, img, 4.0);
            ui.vertical(|ui| {
                if netman.peer.my_id() != peer {
                    ui.horizontal(|ui| {
                        if netman.peer.is_host() {
                            if ui.button("Kick").clicked() {
                                netman.kick_list.lock().unwrap().push(peer)
                            }
                            if ui.button("Ban").clicked() {
                                netman.ban_list.lock().unwrap().push(peer)
                            }
                        }
                        if ui.button("Mods").clicked() {
                            netman.send(peer, &NetMsg::RequestMods, Reliability::Reliable);
                        }
                    });
                }
                ui.label(RichText::new(label_top).size(14.0));
                ui.label(RichText::new(label_bottom).size(11.0));
                if let Some(st) = status {
                    ui.label(
                        RichText::new(&st.biome)
                            .size(11.0)
                            .color(Color32::LIGHT_GRAY),
                    );
                }
            });
        });
        if let Some(st) = status {
            show_player_perks_dropdown(ui, peer, st);
        }
    });
}

fn format_perk_name(id: &str) -> String {
    id.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!(
                    "{}{}",
                    first.to_ascii_uppercase(),
                    chars.as_str().to_ascii_lowercase()
                ),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn show_player_perks_dropdown(ui: &mut Ui, peer: OmniPeerId, status: &PlayerRunStatus) {
    let total: u32 = status.perks.iter().map(|(_, c)| *c).sum();
    if total == 0 {
        return;
    }
    ui.push_id(("perks", peer), |ui| {
        ui.collapsing(format!("Perks ({total})"), |ui| {
            for (perk_id, count) in &status.perks {
                let name = format_perk_name(perk_id);
                if *count > 1 {
                    ui.small(format!("{name} x{count}"));
                } else {
                    ui.small(name);
                }
            }
        });
    });
}

const TRACKED_BOSSES: &[(&str, &str)] = &[
    ("alchemist", "Alchemist"),
    ("dragon", "Dragon"),
    ("pit", "Squidward"),
    ("limbs", "Pyramid"),
    ("wizard", "Master of Masters"),
    ("ghost", "Forgotten"),
    ("gate", "Gate Guardian"),
    ("meat", "Meat Boss"),
    ("robot", "Mecha-Kolmi"),
    ("fish", "Leviathan"),
    ("deer", "Deer Boss"),
    ("kolmi", "Kolmisilma"),
];

fn show_run_progress_card(ui: &mut Ui, netman: &NetManStopOnDrop) {
    let (max_orbs, defeated_mask) = {
        let statuses = netman.player_run_status.lock().unwrap();
        if statuses.is_empty() {
            return;
        }
        let mut max_orbs = 0;
        let mut mask: u16 = 0;
        for st in statuses.values() {
            max_orbs = max_orbs.max(st.orbs);
            for boss in &st.bosses {
                if let Some(idx) = TRACKED_BOSSES.iter().position(|(id, _)| *id == boss) {
                    mask |= 1 << idx;
                }
            }
        }
        (max_orbs, mask)
    };
    let boss_count = defeated_mask.count_ones() as usize;
    ui.collapsing(
        format!(
            "Run Progress - Orbs: {max_orbs} | Bosses: {boss_count}/{}",
            TRACKED_BOSSES.len()
        ),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                for (idx, (_, name)) in TRACKED_BOSSES.iter().enumerate() {
                    let killed = (defeated_mask & (1 << idx)) != 0;
                    let color = if killed {
                        Color32::LIGHT_GREEN
                    } else {
                        Color32::GRAY
                    };
                    let prefix = if killed { "[x] " } else { "[ ] " };
                    ui.colored_label(color, format!("{prefix}{name}"));
                }
            });
        },
    );
}

fn show_world_sync_preset_selector(ui: &mut Ui, preset: &mut WorldSyncPerfPreset) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("World-sync performance:");
        egui::ComboBox::from_id_salt("world_sync_perf_preset")
            .selected_text(preset.label())
            .show_ui(ui, |ui| {
                for option in [
                    WorldSyncPerfPreset::Smooth,
                    WorldSyncPerfPreset::Balanced,
                    WorldSyncPerfPreset::Fast,
                ] {
                    if ui
                        .selectable_value(preset, option, option.label())
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
    })
    .response
    .on_hover_text(
        "Local performance tuning: Smooth reduces CPU spikes during big explosions; \
         Balanced is the default; Fast updates terrain more frequently on high-end PCs.",
    );
    changed
}
fn add_per_status_ui(
    report: &steam_networking::ConnectionStatusReport,
    steam: &steam_helper::SteamState,
    ui: &mut Ui,
) {
    ui.label("Name");
    ui.label("Status");
    ui.label("Ping");
    ui.label("LocQ❓")
        .on_hover_text("Local Connection Quality (percentage of packets we delivered).");
    ui.label("RemQ❓")
        .on_hover_text("Remote Connection Quality (percentage of packets delivered to us).");
    ui.label("In");
    ui.label("Out");
    ui.label("MaxSendRate");
    ui.label("PenUnr❓")
        .on_hover_text("Pending unreliable messages");
    ui.label("PenRel❓")
        .on_hover_text("Pending reliable messages");
    ui.label("UnAck❓").on_hover_text(
        "Amount of reliable packages that were sent but weren't confirmed as received yet.",
    );
    ui.end_row();

    for steam_networking::PerPeerStatusEntry { peer, status } in &report.per_peer_statuses {
        let name = steam.get_user_name((*peer).into());
        ui.label(&name);
        match status {
            steam_networking::PerPeerStatus::Connected { realtimeinfo } => {
                ui.label("Ok❓").on_hover_text("Connected");
                ui.label(format!("{}ms", realtimeinfo.ping()));
                ui.label(format!(
                    "{:.2}%",
                    realtimeinfo.connection_quality_local() * 100.0
                ));
                ui.label(format!(
                    "{:.2}%",
                    realtimeinfo.connection_quality_remote() * 100.0
                ));
                ui.label(format!("{}by/s", realtimeinfo.in_bytes_per_sec()));
                ui.label(format!("{}by/s", realtimeinfo.out_bytes_per_sec()));
                ui.label(format!("{}by/s", realtimeinfo.send_rate_bytes_per_sec()));
                ui.label(format!("{}", realtimeinfo.pending_unreliable()));
                ui.label(format!("{}", realtimeinfo.pending_reliable()));
                ui.label(format!("{}", realtimeinfo.sent_unacked_reliable()));
            }
            steam_networking::PerPeerStatus::AwaitingIncoming => {
                ui.label("Awa❓")
                    .on_hover_text("Awaiting incoming connection from this peer.");
            }
            steam_networking::PerPeerStatus::ConnectionPending => {
                ui.label("Pen❓").on_hover_text("Connection pending.");
            }
            steam_networking::PerPeerStatus::NoFurtherInfo => {
                ui.label("NoI❓")
                    .on_hover_text("Connected, but no further info available.");
            }
        }
        ui.end_row();
    }
}

fn peer_role(peer: OmniPeerId, netman: &Arc<NetManager>) -> String {
    if peer == netman.peer.host_id() {
        tr("player_host")
    } else if peer == netman.peer.my_id() {
        tr("player_me")
    } else {
        tr("player_player")
    }
}

fn format_elapsed(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn format_combat_hp(val: f32) -> String {
    let rounded = (val * 10.0).round() / 10.0;
    if rounded.fract().abs() < 0.05 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    }
}

fn format_cause_source(entry: &CombatLogEntry) -> String {
    if entry.kind == CombatLogKind::DamageDealt {
        return match (entry.cause.is_empty(), entry.source.is_empty()) {
            (false, false) => format!("{} -> {}", entry.cause, entry.source),
            (false, true) => entry.cause.clone(),
            (true, false) => entry.source.clone(),
            (true, true) => "Enemy".to_string(),
        };
    }
    match (entry.cause.is_empty(), entry.source.is_empty()) {
        (false, false) => format!("{} ({})", entry.cause, entry.source),
        (false, true) => entry.cause.clone(),
        (true, false) => entry.source.clone(),
        (true, true) => "Unknown".to_string(),
    }
}

fn format_combat_event_label(entry: &CombatLogEntry) -> String {
    match entry.kind {
        CombatLogKind::Damage => {
            let amt = format_combat_hp(entry.amount);
            if entry.hits > 1 {
                format!("-{amt} (x{})", entry.hits)
            } else {
                format!("-{amt}")
            }
        }
        CombatLogKind::DamageDealt => {
            let amt = format_combat_hp(entry.amount);
            let kill = entry.max_hp > 0.0 && entry.hp_after <= 0.05;
            match (entry.hits > 1, kill) {
                (true, true) => format!("-> {amt} (x{}) KILL", entry.hits),
                (true, false) => format!("-> {amt} (x{})", entry.hits),
                (false, true) => format!("-> {amt} KILL"),
                (false, false) => format!("-> {amt}"),
            }
        }
        CombatLogKind::Heal => {
            let amt = format_combat_hp(entry.amount);
            if entry.hits > 1 {
                format!("+{amt} (x{})", entry.hits)
            } else {
                format!("+{amt}")
            }
        }
        CombatLogKind::Death => "DEATH".to_string(),
        CombatLogKind::Revive => "REVIVED".to_string(),
    }
}

struct PlayerCombatSummary {
    peer_id: OmniPeerId,
    name: String,
    is_me: bool,
    dealt: f32,
    taken: f32,
    healed: f32,
    deaths: usize,
}

fn resolve_combat_actor_name(
    peer_id: OmniPeerId,
    fallback: &str,
    my_id: OmniPeerId,
    my_name: &str,
    nicknames: &HashMap<OmniPeerId, String>,
) -> String {
    if let Some(n) = nicknames.get(&peer_id).filter(|s| !s.is_empty()) {
        return n.clone();
    }
    if peer_id == my_id && !my_name.is_empty() {
        return my_name.to_string();
    }
    if !fallback.is_empty() {
        return fallback.to_string();
    }
    peer_id.to_string()
}

fn ensure_combat_summary<'a>(
    map: &'a mut HashMap<OmniPeerId, PlayerCombatSummary>,
    peer_id: OmniPeerId,
    fallback: &str,
    my_id: OmniPeerId,
    my_name: &str,
    nicknames: &HashMap<OmniPeerId, String>,
) -> &'a mut PlayerCombatSummary {
    map.entry(peer_id).or_insert_with(|| {
        let name = resolve_combat_actor_name(peer_id, fallback, my_id, my_name, nicknames);
        PlayerCombatSummary {
            peer_id,
            name,
            is_me: peer_id == my_id,
            dealt: 0.0,
            taken: 0.0,
            healed: 0.0,
            deaths: 0,
        }
    })
}

fn show_combat_log_ui(
    ui: &mut Ui,
    ctx: &Context,
    netman: &Arc<NetManager>,
    filters: &mut CombatLogFilters,
    clipboard: &mut Option<Clipboard>,
) {
    let entries: Vec<_> = {
        let guard = netman.combat_log.lock().unwrap();
        guard.iter().cloned().collect()
    };
    let nicknames: HashMap<OmniPeerId, String> = netman.nicknames.lock().unwrap().clone();
    let my_id = netman.peer.my_id();
    let my_name = netman.init_settings.my_nickname.as_str();

    let mut summary_map: HashMap<OmniPeerId, PlayerCombatSummary> = HashMap::new();
    ensure_combat_summary(&mut summary_map, my_id, my_name, my_id, my_name, &nicknames);
    for peer in netman.peer.iter_peer_ids() {
        ensure_combat_summary(&mut summary_map, peer, "", my_id, my_name, &nicknames);
    }

    let mut total_dealt = 0.0f32;
    let mut total_taken = 0.0f32;
    let mut total_heal = 0.0f32;
    let mut death_count = 0usize;
    let mut last_death: Option<&CombatLogEntry> = None;

    for e in &entries {
        let st = ensure_combat_summary(
            &mut summary_map,
            e.actor_peer_id,
            &e.actor_name,
            my_id,
            my_name,
            &nicknames,
        );
        match e.kind {
            CombatLogKind::DamageDealt => st.dealt += e.amount,
            CombatLogKind::Damage => st.taken += e.amount,
            CombatLogKind::Heal => st.healed += e.amount,
            CombatLogKind::Death => st.deaths += 1,
            CombatLogKind::Revive => {}
        }
        let matches_player = filters.player.is_none_or(|p| p == e.actor_peer_id);
        if matches_player {
            match e.kind {
                CombatLogKind::DamageDealt => total_dealt += e.amount,
                CombatLogKind::Damage => total_taken += e.amount,
                CombatLogKind::Heal => total_heal += e.amount,
                CombatLogKind::Death => {
                    death_count += 1;
                    last_death = Some(e);
                }
                CombatLogKind::Revive => {}
            }
        }
    }

    let mut summaries: Vec<PlayerCombatSummary> = summary_map.into_values().collect();
    summaries.sort_by(|a, b| {
        b.is_me
            .cmp(&a.is_me)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    ui.horizontal_wrapped(|ui| {
        ui.heading("Combat & Death Log");
        ui.separator();
        let dealt_str = format!("Dealt: {}", format_combat_hp(total_dealt));
        let dealt_col = Color32::from_rgb(245, 200, 95);
        ui.label(RichText::new(dealt_str).color(dealt_col));
        ui.separator();
        let dmg_str = format!("Taken: {}", format_combat_hp(total_taken));
        let dmg_col = Color32::from_rgb(245, 110, 110);
        ui.label(RichText::new(dmg_str).color(dmg_col));
        ui.separator();
        let heal_str = format!("Healed: {}", format_combat_hp(total_heal));
        let heal_col = Color32::from_rgb(110, 220, 130);
        ui.label(RichText::new(heal_str).color(heal_col));
        ui.separator();
        let death_col = if death_count > 0 {
            Color32::from_rgb(255, 90, 90)
        } else {
            Color32::GRAY
        };
        let death_str = format!("Deaths: {death_count}");
        ui.label(RichText::new(death_str).color(death_col));
    });

    let has_activity = summaries
        .iter()
        .any(|s| s.dealt > 0.0 || s.taken > 0.0 || s.healed > 0.0 || s.deaths > 0);
    if summaries.len() > 1 || has_activity {
        ui.add_space(4.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            egui::Grid::new("combat_log_scoreboard")
                .striped(true)
                .num_columns(5)
                .spacing([14.0, 2.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Player (click to filter)").strong());
                    ui.label(RichText::new("Dealt").strong());
                    ui.label(RichText::new("Taken").strong());
                    ui.label(RichText::new("Healed").strong());
                    ui.label(RichText::new("Deaths").strong());
                    ui.end_row();

                    for st in &summaries {
                        let selected = filters.player == Some(st.peer_id);
                        let label = if st.is_me {
                            format!("{} (Me)", st.name)
                        } else {
                            st.name.clone()
                        };
                        if ui.selectable_label(selected, label).clicked() {
                            if selected {
                                filters.player = None;
                            } else {
                                filters.player = Some(st.peer_id);
                            }
                        }
                        let d_col = Color32::from_rgb(245, 200, 95);
                        let t_col = Color32::from_rgb(245, 110, 110);
                        let h_col = Color32::from_rgb(110, 220, 130);
                        let k_col = if st.deaths > 0 {
                            Color32::from_rgb(255, 90, 90)
                        } else {
                            Color32::GRAY
                        };
                        ui.label(RichText::new(format_combat_hp(st.dealt)).color(d_col));
                        ui.label(RichText::new(format_combat_hp(st.taken)).color(t_col));
                        ui.label(RichText::new(format_combat_hp(st.healed)).color(h_col));
                        ui.label(RichText::new(st.deaths.to_string()).color(k_col));
                        ui.end_row();
                    }
                });
        });
    }

    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        let selected_label = match filters.player {
            None => "All players".to_string(),
            Some(pid) => {
                let n = resolve_combat_actor_name(pid, "", my_id, my_name, &nicknames);
                if pid == my_id {
                    format!("{n} (Me)")
                } else {
                    n
                }
            }
        };
        egui::ComboBox::from_id_salt("combat_log_player_filter")
            .selected_text(selected_label)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut filters.player, None, "All players");
                for st in &summaries {
                    let label = if st.is_me {
                        format!("{} (Me)", st.name)
                    } else {
                        st.name.clone()
                    };
                    ui.selectable_value(&mut filters.player, Some(st.peer_id), label);
                }
            });
        ui.checkbox(&mut filters.show_dealt, "Dealt");
        ui.checkbox(&mut filters.show_taken, "Taken");
        ui.checkbox(&mut filters.show_heals, "Heals");
        ui.checkbox(&mut filters.show_deaths, "Deaths/Revives");
        if ui.button("Deaths only").clicked() {
            filters.show_dealt = false;
            filters.show_taken = false;
            filters.show_heals = false;
            filters.show_deaths = true;
        }
        if ui.button("Reset").clicked() {
            *filters = CombatLogFilters::default();
        }
    });

    let search_lower = filters.search.trim().to_lowercase();
    let filtered: Vec<&CombatLogEntry> = entries
        .iter()
        .filter(|e| {
            if filters.player.is_some_and(|pid| e.actor_peer_id != pid) {
                return false;
            }
            let kind_ok = match e.kind {
                CombatLogKind::DamageDealt => filters.show_dealt,
                CombatLogKind::Damage => filters.show_taken,
                CombatLogKind::Heal => filters.show_heals,
                CombatLogKind::Death | CombatLogKind::Revive => filters.show_deaths,
            };
            if !kind_ok {
                return false;
            }
            let is_life_event = matches!(e.kind, CombatLogKind::Death | CombatLogKind::Revive);
            if !is_life_event && filters.min_amount > 0.0 && e.amount < filters.min_amount {
                return false;
            }
            if !search_lower.is_empty() {
                let actor = resolve_combat_actor_name(
                    e.actor_peer_id,
                    &e.actor_name,
                    my_id,
                    my_name,
                    &nicknames,
                );
                let hit = actor.to_lowercase().contains(&search_lower)
                    || e.cause.to_lowercase().contains(&search_lower)
                    || e.source.to_lowercase().contains(&search_lower)
                    || e.biome.to_lowercase().contains(&search_lower);
                if !hit {
                    return false;
                }
            }
            true
        })
        .collect();

    ui.horizontal_wrapped(|ui| {
        ui.label("Search:");
        let edit = egui::TextEdit::singleline(&mut filters.search)
            .hint_text("enemy, cause, biome, player...")
            .desired_width(180.0);
        ui.add(edit);
        ui.label("Min HP:");
        let min_drag = egui::DragValue::new(&mut filters.min_amount)
            .range(0.0..=10000.0)
            .speed(1.0);
        ui.add(min_drag);
        if ui.button("Copy").clicked() {
            let mut out = String::new();
            for e in &filtered {
                let time = format_elapsed(e.elapsed_secs);
                let actor = resolve_combat_actor_name(
                    e.actor_peer_id,
                    &e.actor_name,
                    my_id,
                    my_name,
                    &nicknames,
                );
                let ev = format_combat_event_label(e);
                let cs = format_cause_source(e);
                let hp_cur = format_combat_hp(e.hp_after);
                let hp_max = format_combat_hp(e.max_hp);
                let hp = format!("{hp_cur}/{hp_max}");
                let b = e.biome.as_str();
                let biome = if b.is_empty() { "-" } else { b };
                let line = format!("[{time}] {actor} | {ev} | HP {hp} | {cs} | {biome}\n");
                out.push_str(&line);
            }
            if let Some(cb) = clipboard.as_mut() {
                let _ = cb.set_text(out);
            }
        }
        if ui.button("Clear").clicked() {
            netman.combat_log.lock().unwrap().clear();
        }
        let count_str = format!("Showing {} / {}", filtered.len(), entries.len());
        ui.small(count_str);
    });

    if let Some(death) = last_death {
        ui.add_space(4.0);
        egui::Frame::group(ui.style())
            .fill(Color32::from_rgb(55, 18, 18))
            .show(ui, |ui| {
                let time = format_elapsed(death.elapsed_secs);
                let actor = resolve_combat_actor_name(
                    death.actor_peer_id,
                    &death.actor_name,
                    my_id,
                    my_name,
                    &nicknames,
                );
                let cs = format_cause_source(death);
                let loc = if death.biome.is_empty() {
                    String::new()
                } else {
                    format!(" in {}", death.biome)
                };
                let msg = format!("Last death [{time}] {actor}: {cs}{loc}");
                let col = Color32::from_rgb(255, 120, 120);
                ui.label(RichText::new(msg).strong().color(col));
            });
    }

    ui.add_space(4.0);

    if filtered.is_empty() {
        let empty_msg = if entries.is_empty() {
            "No combat events recorded yet. Damage dealt, damage taken, heals, deaths, \
             and revives for you and your teammates will appear here while playing."
        } else {
            "No combat events match the current filters."
        };
        ui.label(RichText::new(empty_msg).weak());
    } else {
        ScrollArea::vertical()
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                egui::Grid::new("combat_log_grid")
                    .striped(true)
                    .num_columns(6)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Time").strong());
                        ui.label(RichText::new("Player").strong());
                        ui.label(RichText::new("Event").strong());
                        ui.label(RichText::new("HP").strong());
                        ui.label(RichText::new("Cause / Target").strong());
                        ui.label(RichText::new("Biome").strong());
                        ui.end_row();

                        for entry in filtered {
                            let color = match entry.kind {
                                CombatLogKind::Damage => Color32::from_rgb(245, 110, 110),
                                CombatLogKind::DamageDealt => Color32::from_rgb(245, 200, 95),
                                CombatLogKind::Heal => Color32::from_rgb(110, 220, 130),
                                CombatLogKind::Death => Color32::from_rgb(255, 80, 80),
                                CombatLogKind::Revive => Color32::from_rgb(110, 210, 245),
                            };
                            let time = format_elapsed(entry.elapsed_secs);
                            ui.label(RichText::new(time).monospace());
                            let actor = resolve_combat_actor_name(
                                entry.actor_peer_id,
                                &entry.actor_name,
                                my_id,
                                my_name,
                                &nicknames,
                            );
                            let mut actor_text = RichText::new(actor);
                            if entry.actor_peer_id == my_id {
                                actor_text = actor_text.strong();
                            }
                            ui.label(actor_text);
                            let ev = format_combat_event_label(entry);
                            let mut ev_text = RichText::new(ev).color(color);
                            if matches!(entry.kind, CombatLogKind::Death | CombatLogKind::Revive) {
                                ev_text = ev_text.strong();
                            }
                            ui.label(ev_text);
                            let hp_str = if entry.max_hp > 0.0 {
                                let cur = format_combat_hp(entry.hp_after);
                                let max = format_combat_hp(entry.max_hp);
                                format!("{cur} / {max}")
                            } else {
                                "-".to_string()
                            };
                            ui.label(RichText::new(hp_str).monospace());
                            let cs = format_cause_source(entry);
                            ui.label(RichText::new(cs).color(color));
                            let b = entry.biome.as_str();
                            let biome = if b.is_empty() { "-" } else { b };
                            ui.label(biome);
                            ui.end_row();
                        }
                    });
            });
    }

    ctx.request_repaint_after(Duration::from_millis(500));
}
