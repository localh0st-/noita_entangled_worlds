use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use eframe::egui::{self, Color32, DragValue, Slider, TextEdit, Ui};

use std::collections::BTreeSet;
use std::fmt::Display;
use std::str::FromStr;

use super::tr;

pub const KNOWN_GLOBAL_PERKS: &[(&str, &str)] = &[
    ("NO_MORE_SHUFFLE", "No More Shuffle"),
    ("UNLIMITED_SPELLS", "Unlimited Spells"),
    ("TRICK_BLOOD_MONEY", "Trick Blood Money"),
    ("GOLD_IS_FOREVER", "Gold Is Forever"),
    ("EXTRA_MONEY", "Greed (Extra Money)"),
    ("EXTRA_MONEY_TRICK_KILL", "Trick Greed"),
    ("PEACE_WITH_GODS", "Peace With Gods"),
    ("EXTRA_SHOP_ITEM", "Extra Item in Holy Mountain"),
    ("EXTRA_PERK", "Extra Perk in Holy Mountain"),
    ("GENOME_MORE_LOVE", "More Love"),
    ("GENOME_MORE_HATRED", "More Hatred"),
    ("GLOBAL_GORE", "More Blood (Global Gore)"),
];

const HM_GOLD_REVIVE_HINT: &str = "Drop a teammate's Heart Statue inside a Holy Mountain to revive them for gold (scales with depth and total team revives). Full HP hearts still revive for free.";

const GLOBAL_TWWE_HINT: &str = "Off (default): proximity aura when standing next to a teammate with the perk. On: grants Tinker with Wands Everywhere globally to everyone.";

const HM_WARP_HINT: &str = "Shows a one-time [Warp to HM] button at spawn for fresh late joiners so they can choose to warp to the team's most recent Holy Mountain.";

const PER_PLAYER_WANDS_HINT: &str = "Each player gets their own copy of world-spawned pedestal wands in the selected biomes. Holy Mountain shop wands stay shared, and dropped wands still sync normally.";

const ZOMBIE_HP_MATCH_HINT: &str = "When enabled, a downed player's zombie spawns at 2x the highest living teammate's HP % (capped at 100%) instead of always 100% HP.";

const FIRST_TWO_WAND_BIOMES: &str = "COALMINE,COALMINE_ALT,EXCAVATIONSITE,FUNGICAVE";

const DEFAULT_WAND_BIOMES: &str = "COALMINE,COALMINE_ALT,EXCAVATIONSITE,FUNGICAVE,SNOWCAVE";

pub const KNOWN_WAND_BIOMES: &[(&str, &str)] = &[
    ("COALMINE", "Mines"),
    ("COALMINE_ALT", "Collapsed Mines"),
    ("EXCAVATIONSITE", "Coal Pits"),
    ("FUNGICAVE", "Fungal Caverns"),
    ("SNOWCAVE", "Snowy Depths"),
    ("SNOWCASTLE", "Hiisi Base"),
    ("RAINFOREST", "Underground Jungle"),
    ("RAINFOREST_DARK", "Lukki Lair"),
    ("VAULT", "The Vault"),
    ("CRYPT", "Temple of the Art"),
];

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorldSyncPerfPreset {
    Smooth,
    #[default]
    Balanced,
    Fast,
}

impl WorldSyncPerfPreset {
    pub fn as_u8(self) -> u8 {
        match self {
            Self::Smooth => 0,
            Self::Balanced => 1,
            Self::Fast => 2,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Smooth,
            2 => Self::Fast,
            _ => Self::Balanced,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Smooth => "Smooth (low CPU)",
            Self::Balanced => "Balanced",
            Self::Fast => "Fast (high fidelity)",
        }
    }

    pub fn proxy_flush_ms(self) -> u64 {
        match self {
            Self::Smooth => 40,
            Self::Balanced => 25,
            Self::Fast => 16,
        }
    }

    pub fn decode_budget_ms(self) -> f32 {
        match self {
            Self::Smooth => 2.5,
            Self::Balanced => 4.0,
            Self::Fast => 7.0,
        }
    }

    pub fn hot_chunk_cap(self) -> u32 {
        match self {
            Self::Smooth => 2,
            Self::Balanced => 4,
            Self::Fast => 6,
        }
    }

    pub fn world_sync_interval(self) -> u32 {
        match self {
            Self::Smooth => 6,
            // 0 = defer to the player's in-game `quant.ew.world_sync` mod setting.
            Self::Balanced => 0,
            Self::Fast => 2,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct SettingsPreset {
    pub name: String,
    pub settings: GameSettings,
}

pub fn builtin_settings_presets() -> Vec<SettingsPreset> {
    vec![
        SettingsPreset {
            name: "Standard Co-op".to_string(),
            settings: GameSettings::default(),
        },
        SettingsPreset {
            name: "Shared Health".to_string(),
            settings: GameSettings {
                game_mode: Some(GameMode::SharedHealth),
                share_gold: Some(true),
                ..Default::default()
            },
        },
        SettingsPreset {
            name: "Hardcore Permadeath".to_string(),
            settings: GameSettings {
                game_mode: Some(GameMode::LocalHealth(LocalHealthMode::PermaDeath)),
                friendly_fire: Some(true),
                ..Default::default()
            },
        },
        SettingsPreset {
            name: "PvP Arena".to_string(),
            settings: GameSettings {
                game_mode: Some(GameMode::LocalHealth(LocalHealthMode::PvP)),
                friendly_fire: Some(true),
                ..Default::default()
            },
        },
    ]
}

pub fn parse_csv_ids(raw: &str) -> BTreeSet<String> {
    raw.split(',')
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn format_csv_ids(ids: &BTreeSet<String>) -> String {
    ids.iter().cloned().collect::<Vec<_>>().join(",")
}

pub fn set_csv_id(raw: &str, id: &str, present: bool) -> String {
    let mut set = parse_csv_ids(raw);
    let upper = id.trim().to_ascii_uppercase();
    if present {
        set.insert(upper);
    } else {
        set.remove(&upper);
    }
    format_csv_ids(&set)
}

pub fn show_presets_bar(
    ui: &mut Ui,
    game_settings: &mut GameSettings,
    custom_presets: &mut Vec<SettingsPreset>,
    preset_name_buf: &mut String,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Presets:");
        egui::ComboBox::from_id_salt("game_settings_preset_combo")
            .selected_text("Load preset...")
            .show_ui(ui, |ui| {
                let builtins = builtin_settings_presets();
                ui.label("Built-in");
                for preset in &builtins {
                    if ui.selectable_label(false, &preset.name).clicked() {
                        let seed = game_settings.seed;
                        let world_num = game_settings.world_num;
                        *game_settings = preset.settings.clone();
                        game_settings.seed = seed;
                        game_settings.world_num = world_num;
                    }
                }
                if !custom_presets.is_empty() {
                    ui.separator();
                    ui.label("Saved");
                    for preset in custom_presets.iter() {
                        if ui.selectable_label(false, &preset.name).clicked() {
                            let seed = game_settings.seed;
                            let world_num = game_settings.world_num;
                            *game_settings = preset.settings.clone();
                            game_settings.seed = seed;
                            game_settings.world_num = world_num;
                            *preset_name_buf = preset.name.clone();
                        }
                    }
                }
            });
        ui.add_sized(
            [130.0, 20.0],
            TextEdit::singleline(preset_name_buf).hint_text("Preset name..."),
        );
        let trimmed = preset_name_buf.trim().to_string();
        if ui
            .add_enabled(!trimmed.is_empty(), egui::Button::new("Save"))
            .clicked()
        {
            let mut saved = game_settings.clone();
            saved.seed = 0;
            saved.world_num = 0;
            if let Some(existing) = custom_presets.iter_mut().find(|p| p.name == trimmed) {
                existing.settings = saved;
            } else {
                custom_presets.push(SettingsPreset {
                    name: trimmed.clone(),
                    settings: saved,
                });
            }
        }
        if let Some(pos) = custom_presets.iter().position(|p| p.name == trimmed)
            && ui.button("Delete").clicked()
        {
            custom_presets.remove(pos);
            preset_name_buf.clear();
        }
    });
    ui.separator();
}

#[derive(Debug, Decode, Encode, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct GameSettings {
    pub seed: u64,
    pub world_num: u16,
    pub debug_mode: Option<bool>,
    pub use_constant_seed: bool,
    pub duplicate: Option<bool>,
    pub enemy_hp_mult: Option<f32>,
    pub game_mode: Option<GameMode>,
    pub friendly_fire: Option<bool>,
    pub randomize_perks: Option<bool>,
    pub progress: Vec<String>,
    pub max_players: Option<u32>,
    pub health_per_player: Option<u32>,
    pub health_lost_on_revive: Option<u32>,
    pub no_material_damage: Option<bool>,
    pub global_hp_loss: Option<bool>,
    pub perk_ban_list: Option<String>,
    pub disabled_globals: Option<String>,
    pub spell_ban_list: Option<String>,
    pub physics_damage: Option<bool>,
    pub share_gold: Option<bool>,
    pub shared_gold_drops: Option<bool>,
    pub nice_terraforming: Option<bool>,
    pub host_world_priority: Option<bool>,
    pub same_loadout: Option<bool>,
    pub disable_kummitus: Option<bool>,
    pub give_host_sampo: Option<bool>,
    pub home_on_players: Option<bool>,
    pub pvp_kill_steal: Option<u32>,
    pub dont_steal: Option<bool>,
    pub wait_on_players: Option<bool>,
    pub time_in_hm: Option<u32>,
    pub time_out_hm: Option<u32>,
    pub chest_on_win: Option<bool>,
    pub wait_for_time: Option<bool>,
    pub timed: Option<bool>,
    pub local_health_alternate_dont_run: Option<bool>,
    pub revive_on_drop: Option<bool>,
    pub revive_in_hm_gold: Option<bool>,
    pub revive_in_hm_hp_pct: Option<u32>,
    pub global_twwe: Option<bool>,
    pub allow_hm_warp: Option<bool>,
    pub per_player_wands: Option<bool>,
    pub per_player_wand_biomes: Option<String>,
    pub zombie_hp_match_teammate: Option<bool>,
}

pub struct DefaultSettings {
    pub debug_mode: bool,
    //item_dedup: bool,
    pub enemy_hp_mult: f32,
    pub game_mode: GameMode,
    pub friendly_fire: bool,
    pub randomize_perks: bool,
    pub max_players: u32,
    pub health_per_player: u32,
    pub health_lost_on_revive: u32,
    pub no_material_damage: bool,
    pub global_hp_loss: bool,
    pub perk_ban_list: String,
    pub disabled_globals: String,
    pub spell_ban_list: String,
    pub physics_damage: bool,
    pub share_gold: bool,
    pub shared_gold_drops: bool,
    pub nice_terraforming: bool,
    pub host_world_priority: bool,
    pub same_loadout: bool,
    pub duplicate: bool,
    pub disable_kummitus: bool,
    pub give_host_sampo: bool,
    pub home_on_players: bool,
    pub pvp_kill_steal: u32,
    pub dont_steal: bool,
    pub wait_on_players: bool,
    pub time_in_hm: u32,
    pub time_out_hm: u32,
    pub chest_on_win: bool,
    pub wait_for_time: bool,
    pub timed: bool,
    pub local_health_alternate_dont_run: bool,
    pub revive_on_drop: bool,
    pub revive_in_hm_gold: bool,
    pub revive_in_hm_hp_pct: u32,
    pub global_twwe: bool,
    pub allow_hm_warp: bool,
    pub per_player_wands: bool,
    pub per_player_wand_biomes: String,
    pub zombie_hp_match_teammate: bool,
}

impl Default for DefaultSettings {
    fn default() -> Self {
        DefaultSettings {
            debug_mode: false,
            //item_dedup: true,
            randomize_perks: true,
            enemy_hp_mult: 1.0,
            game_mode: GameMode::LocalHealth(LocalHealthMode::Normal),
            friendly_fire: false,
            max_players: 250,
            health_per_player: 100,
            health_lost_on_revive: 0,
            no_material_damage: false,
            global_hp_loss: false,
            perk_ban_list: String::new(),
            disabled_globals: String::new(),
            spell_ban_list: String::new(),
            physics_damage: true,
            share_gold: false,
            shared_gold_drops: false,
            nice_terraforming: true,
            host_world_priority: false,
            same_loadout: false,
            duplicate: false,
            disable_kummitus: false,
            give_host_sampo: false,
            home_on_players: false,
            pvp_kill_steal: 50,
            dont_steal: true,
            wait_on_players: true,
            time_in_hm: 300,
            time_out_hm: 600,
            chest_on_win: true,
            wait_for_time: false,
            timed: true,
            local_health_alternate_dont_run: false,
            revive_on_drop: false,
            revive_in_hm_gold: false,
            revive_in_hm_hp_pct: 25,
            global_twwe: false,
            allow_hm_warp: false,
            per_player_wands: false,
            per_player_wand_biomes: DEFAULT_WAND_BIOMES.to_string(),
            zombie_hp_match_teammate: false,
        }
    }
}

#[derive(Debug, Decode, Encode, Clone, Serialize, Deserialize, PartialEq, Eq, Copy)]
pub enum LocalHealthMode {
    Normal,
    Alternate,
    PermaDeath,
    PvP,
}

#[derive(Debug, Decode, Encode, Clone, Serialize, Deserialize, PartialEq, Eq, Copy)]
pub enum GameMode {
    SharedHealth,
    LocalHealth(LocalHealthMode),
    // MestariMina, // TODO later
}
impl GameMode {
    pub fn color(&self) -> Color32 {
        match self {
            GameMode::SharedHealth => Color32::LIGHT_BLUE,
            GameMode::LocalHealth(LocalHealthMode::Normal) => Color32::GOLD,
            GameMode::LocalHealth(LocalHealthMode::Alternate) => Color32::GREEN,
            GameMode::LocalHealth(LocalHealthMode::PermaDeath) => Color32::ORANGE,
            GameMode::LocalHealth(LocalHealthMode::PvP) => Color32::RED,
        }
    }
}

impl Display for GameMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let desc = match self {
            GameMode::SharedHealth => "Shared",
            GameMode::LocalHealth(LocalHealthMode::Normal) => "LocalNormal",
            GameMode::LocalHealth(LocalHealthMode::Alternate) => "LocalAlternate",
            GameMode::LocalHealth(LocalHealthMode::PermaDeath) => "LocalPermadeath",
            GameMode::LocalHealth(LocalHealthMode::PvP) => "PvP",
        };
        write!(f, "{desc}")
    }
}

impl FromStr for GameMode {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "Shared" => Ok(GameMode::SharedHealth),
            "LocalNormal" => Ok(GameMode::LocalHealth(LocalHealthMode::Normal)),
            "LocalAlternate" => Ok(GameMode::LocalHealth(LocalHealthMode::Alternate)),
            "LocalPermadeath" => Ok(GameMode::LocalHealth(LocalHealthMode::PermaDeath)),
            "PvP" => Ok(GameMode::LocalHealth(LocalHealthMode::PvP)),
            _ => Err(()),
        }
    }
}

impl GameSettings {
    pub fn show_editor(&mut self, ui: &mut Ui, enabled: bool) {
        ui.add_enabled_ui(enabled, |ui| {
            let def = DefaultSettings::default();
            let game_settings = self;
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    let mut temp = game_settings.game_mode.unwrap_or(def.game_mode);
                    ui.label(tr("Game-mode"));
                    if ui
                        .radio_value(&mut temp, GameMode::SharedHealth, tr("Shared-health"))
                        .changed()
                        || ui
                            .radio_value(
                                &mut temp,
                                GameMode::LocalHealth(LocalHealthMode::Normal),
                                tr("Local-health"),
                            )
                            .changed()
                        || ui
                            .radio_value(
                                &mut temp,
                                GameMode::LocalHealth(LocalHealthMode::Alternate),
                                tr("Local-health-alt"),
                            )
                            .changed()
                        || ui
                            .radio_value(
                                &mut temp,
                                GameMode::LocalHealth(LocalHealthMode::PermaDeath),
                                tr("Local-health-perma"),
                            )
                            .changed()
                        || ui
                            .radio_value(
                                &mut temp,
                                GameMode::LocalHealth(LocalHealthMode::PvP),
                                "PvP",
                            )
                            .changed()
                    {
                        game_settings.game_mode = Some(temp)
                    }
                });
                ui.vertical(|ui| {
                    ui.set_height(220.0);
                    match game_settings.game_mode.unwrap_or(def.game_mode) {
                        GameMode::SharedHealth => {
                            ui.label(tr("shared_health_desc_1"));
                            ui.label(tr("shared_health_desc_2"));
                            ui.label(tr("shared_health_desc_3"));
                            ui.add_space(5.0);
                            ui.label(tr("Health-per-player"));
                            let mut temp = game_settings
                                .health_per_player
                                .unwrap_or(def.health_per_player);
                            if ui.add(Slider::new(&mut temp, 0..=100)).changed() {
                                game_settings.health_per_player = Some(temp)
                            }
                        }
                        GameMode::LocalHealth(mode) => match mode {
                            LocalHealthMode::Normal => {
                                ui.label(tr("local_health_desc_1"));
                                ui.add_space(5.0);
                                ui.label(tr("Health-percent-lost-on-reviving"));
                                {
                                    let mut temp = game_settings
                                        .health_lost_on_revive
                                        .unwrap_or(def.health_lost_on_revive);
                                    if ui.add(Slider::new(&mut temp, 0..=100)).changed() {
                                        game_settings.health_lost_on_revive = Some(temp)
                                    }
                                }
                                {
                                    let mut temp =
                                        game_settings.global_hp_loss.unwrap_or(def.global_hp_loss);
                                    if ui.checkbox(&mut temp, tr("global_hp_loss")).changed() {
                                        game_settings.global_hp_loss = Some(temp)
                                    }
                                }
                                {
                                    let mut temp = game_settings
                                        .no_material_damage
                                        .unwrap_or(def.no_material_damage);
                                    if ui.checkbox(&mut temp, tr("no_material_damage")).changed() {
                                        game_settings.no_material_damage = Some(temp)
                                    }
                                }
                                ui.add_space(1.0);
                                {
                                    let mut temp =
                                        game_settings.physics_damage.unwrap_or(def.physics_damage);
                                    if ui.checkbox(&mut temp, tr("physics_damage")).changed() {
                                        game_settings.physics_damage = Some(temp)
                                    }
                                }
                                {
                                    let mut temp = game_settings
                                        .zombie_hp_match_teammate
                                        .unwrap_or(def.zombie_hp_match_teammate);
                                    if ui
                                        .checkbox(
                                            &mut temp,
                                            "Zombie HP = 2x highest teammate HP % (max 100%)",
                                        )
                                        .on_hover_text(ZOMBIE_HP_MATCH_HINT)
                                        .changed()
                                    {
                                        game_settings.zombie_hp_match_teammate = Some(temp);
                                    }
                                }
                            }
                            LocalHealthMode::Alternate => {
                                ui.label(tr("local_health_desc_1"));
                                ui.add_space(5.0);
                                ui.label(tr("Health-percent-lost-on-reviving"));
                                {
                                    let mut temp = game_settings
                                        .health_lost_on_revive
                                        .unwrap_or(def.health_lost_on_revive);
                                    if ui.add(Slider::new(&mut temp, 0..=100)).changed() {
                                        game_settings.health_lost_on_revive = Some(temp)
                                    }
                                }
                                {
                                    let mut temp =
                                        game_settings.global_hp_loss.unwrap_or(def.global_hp_loss);
                                    if ui.checkbox(&mut temp, tr("global_hp_loss")).changed() {
                                        game_settings.global_hp_loss = Some(temp)
                                    }
                                }
                                {
                                    let mut temp =
                                        game_settings.local_health_alternate_dont_run.unwrap_or(def.local_health_alternate_dont_run);
                                    if ui.checkbox(&mut temp, tr("local_health_alternate_dont_run")).changed() {
                                        game_settings.local_health_alternate_dont_run = Some(temp)
                                    }
                                }
                                {
                                    let mut temp =
                                        game_settings.revive_on_drop.unwrap_or(def.revive_on_drop);
                                    if ui.checkbox(&mut temp, tr("revive_on_drop")).changed() {
                                        game_settings.revive_on_drop = Some(temp)
                                    }
                                }
                                {
                                    let mut temp = game_settings
                                        .revive_in_hm_gold
                                        .unwrap_or(def.revive_in_hm_gold);
                                    if ui
                                        .checkbox(&mut temp, "Revive in Holy Mountain (gold)")
                                        .on_hover_text(HM_GOLD_REVIVE_HINT)
                                        .changed()
                                    {
                                        game_settings.revive_in_hm_gold = Some(temp)
                                    }
                                    if temp {
                                        ui.label("Gold revive HP %");
                                        let mut pct = game_settings
                                            .revive_in_hm_hp_pct
                                            .unwrap_or(def.revive_in_hm_hp_pct);
                                        if ui.add(Slider::new(&mut pct, 1..=100)).changed() {
                                            game_settings.revive_in_hm_hp_pct = Some(pct);
                                        }
                                    }
                                }
                            }
                            LocalHealthMode::PermaDeath => {
                                ui.label(tr("local_health_desc_1"));
                            }

                            LocalHealthMode::PvP => {
                                ui.label("round based pvp mode");
                                ui.add_space(5.0);
                                {
                                    ui.label("% money stolen on kill");
                                    let mut temp =
                                        game_settings.pvp_kill_steal.unwrap_or(def.pvp_kill_steal);
                                    if ui.add(Slider::new(&mut temp, 0..=100)).changed() {
                                        game_settings.pvp_kill_steal = Some(temp)
                                    }
                                }
                                {
                                    let mut temp =
                                        game_settings.dont_steal.unwrap_or(def.dont_steal);
                                    if ui
                                        .checkbox(&mut temp, "just gain money instead of stealing")
                                        .changed()
                                    {
                                        game_settings.dont_steal = Some(temp)
                                    }
                                }
                                {
                                    let mut temp =
                                        game_settings.chest_on_win.unwrap_or(def.chest_on_win);
                                    if ui.checkbox(&mut temp, "spawns chest on win").changed() {
                                        game_settings.chest_on_win = Some(temp)
                                    }
                                }
                                let mut timed = game_settings.timed.unwrap_or(def.timed);
                                if ui.checkbox(&mut timed, "timed rounds/hm").changed() {
                                    game_settings.timed = Some(timed)
                                }
                                if timed {
                                    {
                                        let mut temp = game_settings
                                            .wait_for_time
                                            .unwrap_or(def.wait_for_time);
                                        if ui
                                            .checkbox(&mut temp, "wait on time to finish round")
                                            .changed()
                                        {
                                            game_settings.wait_for_time = Some(temp)
                                        }
                                    }
                                    {
                                        ui.label("time in hm");
                                        let mut temp =
                                            game_settings.time_in_hm.unwrap_or(def.time_in_hm);
                                        if ui.add(Slider::new(&mut temp, 30..=1200)).changed() {
                                            game_settings.time_in_hm = Some(temp)
                                        }
                                    }
                                    {
                                        ui.label("time in round");
                                        let mut temp =
                                            game_settings.time_out_hm.unwrap_or(def.time_out_hm);
                                        if ui.add(Slider::new(&mut temp, 30..=1200)).changed() {
                                            game_settings.time_out_hm = Some(temp)
                                        }
                                    }
                                } else {
                                    let mut temp = game_settings
                                        .wait_on_players
                                        .unwrap_or(def.wait_on_players);
                                    if ui
                                        .checkbox(
                                            &mut temp,
                                            "wait on players to finish round to start next round",
                                        )
                                        .changed()
                                    {
                                        game_settings.wait_on_players = Some(temp)
                                    }
                                }
                            }
                        },
                    }
                });
            });
            if cfg!(debug_assertions) {
                ui.add_space(10.0);
                ui.label(tr("connect_settings_debug"));
                {
                    let mut temp = game_settings.debug_mode.unwrap_or(def.debug_mode);
                    if ui
                        .checkbox(&mut temp, tr("connect_settings_debug_en"))
                        .changed()
                    {
                        game_settings.debug_mode = Some(temp)
                    }
                }
            }
            ui.add_space(10.0);
            ui.label("World generation");
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut game_settings.use_constant_seed,
                    tr("connect_settings_debug_fixed_seed"),
                );
                ui.add_space(10.0);
                if game_settings.use_constant_seed {
                    ui.label(tr("connect_settings_seed"));
                    ui.add(DragValue::new(&mut game_settings.seed));
                }
            });
            {
                let mut temp = game_settings.duplicate.unwrap_or(def.duplicate);
                if ui
                    .checkbox(&mut temp, "duplicate synced entities")
                    .changed()
                {
                    game_settings.duplicate = Some(temp)
                }
            }
            {
                let mut temp = game_settings
                    .nice_terraforming
                    .unwrap_or(def.nice_terraforming);
                if ui
                    .checkbox(
                        &mut temp,
                        "fix blackholes/explosions to work in unseen chunks",
                    )
                    .changed()
                {
                    game_settings.nice_terraforming = Some(temp)
                }
            }
            {
                let mut temp = game_settings
                    .host_world_priority
                    .unwrap_or(def.host_world_priority);
                if ui
                    .checkbox(&mut temp, "prefer host authority for onscreen chunks")
                    .changed()
                {
                    game_settings.host_world_priority = Some(temp)
                }
            }
            {
                let mut temp = game_settings
                    .disable_kummitus
                    .unwrap_or(def.disable_kummitus);
                if ui
                    .checkbox(&mut temp, "disable kummitus on non hosts")
                    .changed()
                {
                    game_settings.disable_kummitus = Some(temp)
                }
            }
            {
                let mut temp = game_settings.give_host_sampo.unwrap_or(def.give_host_sampo);
                if ui
                    .checkbox(&mut temp, "give host sampo on collection")
                    .changed()
                {
                    game_settings.give_host_sampo = Some(temp)
                }
            }
            {
                let mut temp = game_settings.enemy_hp_mult.unwrap_or(def.enemy_hp_mult);
                if ui
                    .add(
                        Slider::new(&mut temp, 1.0..=1000.0)
                            .logarithmic(true)
                            .text(tr("connect_settings_enemy_hp_scale")),
                    )
                    .changed()
                {
                    game_settings.enemy_hp_mult = Some(temp)
                }
            }
            {
                let mut temp = game_settings
                    .spell_ban_list
                    .clone()
                    .unwrap_or(def.spell_ban_list);
                ui.label("spell ban list, by internal names, comma separated");
                if ui
                    .add_sized(
                        [ui.available_width() - 30.0, 20.0],
                        TextEdit::singleline(&mut temp),
                    )
                    .changed()
                {
                    game_settings.spell_ban_list = Some(temp)
                }
            }
            ui.add_space(10.0);
            ui.label("Player settings");
            ui.horizontal(|ui| {
                ui.label(tr("connect_settings_max_players"));
                let mut temp = game_settings.max_players.unwrap_or(def.max_players);
                if ui.add(Slider::new(&mut temp, 2..=250)).changed() {
                    game_settings.max_players = Some(temp)
                }
            });
            {
                let mut temp = game_settings.friendly_fire.unwrap_or(def.friendly_fire);
                if ui.checkbox(&mut temp, tr("Enable-friendly-fire")).changed() {
                    game_settings.friendly_fire = Some(temp)
                }
            }
            {
                let mut temp = game_settings.share_gold.unwrap_or(def.share_gold);
                if ui.checkbox(&mut temp, "Share Gold").changed() {
                    game_settings.share_gold = Some(temp)
                }
            }
            {
                let mut temp = game_settings
                    .shared_gold_drops
                    .unwrap_or(def.shared_gold_drops);
                if ui
                    .checkbox(&mut temp, "Shared gold drops (first pickup wins)")
                    .on_hover_text(
                        "Dropped gold nuggets appear for all players, but each nugget can only be picked up once. Recommended with Share Gold to prevent duping.",
                    )
                    .changed()
                {
                    game_settings.shared_gold_drops = Some(temp)
                }
            }
            {
                let mut temp = game_settings.same_loadout.unwrap_or(def.same_loadout);
                if ui
                    .checkbox(&mut temp, tr("Player-have-same-starting-loadout"))
                    .changed()
                {
                    game_settings.same_loadout = Some(temp)
                }
            }
            {
                let mut temp = game_settings.home_on_players.unwrap_or(def.home_on_players);
                if ui
                    .checkbox(&mut temp, "have homing home on players")
                    .changed()
                {
                    game_settings.home_on_players = Some(temp)
                }
            }
            {
                let mut temp = game_settings.allow_hm_warp.unwrap_or(def.allow_hm_warp);
                if ui
                    .checkbox(&mut temp, "Allow Holy Mountain warp (late join)")
                    .on_hover_text(HM_WARP_HINT)
                    .changed()
                {
                    game_settings.allow_hm_warp = Some(temp);
                }
            }
            {
                let mut enabled_wands = game_settings
                    .per_player_wands
                    .unwrap_or(def.per_player_wands);
                if ui
                    .checkbox(&mut enabled_wands, "Per-player world wands")
                    .on_hover_text(PER_PLAYER_WANDS_HINT)
                    .changed()
                {
                    game_settings.per_player_wands = Some(enabled_wands);
                }
                if enabled_wands {
                    let raw_biomes = game_settings
                        .per_player_wand_biomes
                        .clone()
                        .unwrap_or(def.per_player_wand_biomes);
                    let biome_set = parse_csv_ids(&raw_biomes);
                    ui.indent("per_player_wand_biomes_indent", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Biomes:");
                            if ui.small_button("First 2").clicked() {
                                game_settings.per_player_wand_biomes =
                                    Some(FIRST_TWO_WAND_BIOMES.to_string());
                            }
                            if ui.small_button("First 3").clicked() {
                                game_settings.per_player_wand_biomes =
                                    Some(DEFAULT_WAND_BIOMES.to_string());
                            }
                            if ui.small_button("All").clicked() {
                                let all: BTreeSet<String> = KNOWN_WAND_BIOMES
                                    .iter()
                                    .map(|(id, _)| (*id).to_string())
                                    .collect();
                                game_settings.per_player_wand_biomes = Some(format_csv_ids(&all));
                            }
                            if ui.small_button("None").clicked() {
                                game_settings.per_player_wand_biomes = Some(String::new());
                            }
                        });
                        egui::Grid::new("per_player_wand_biomes_grid")
                            .num_columns(2)
                            .spacing([12.0, 2.0])
                            .show(ui, |ui| {
                                for (idx, (id, label)) in KNOWN_WAND_BIOMES.iter().enumerate() {
                                    let mut checked = biome_set.contains(*id);
                                    if ui.checkbox(&mut checked, *label).changed() {
                                        let updated = set_csv_id(&raw_biomes, id, checked);
                                        game_settings.per_player_wand_biomes = Some(updated);
                                    }
                                    if idx % 2 == 1 {
                                        ui.end_row();
                                    }
                                }
                            });
                    });
                }
            }
            ui.add_space(10.0);
            ui.label("Perks");
            {
                let mut temp = game_settings.randomize_perks.unwrap_or(def.randomize_perks);
                if ui
                    .checkbox(
                        &mut temp,
                        tr("Have-perk-pools-be-independent-of-each-other"),
                    )
                    .changed()
                {
                    game_settings.randomize_perks = Some(temp)
                }
            }
            {
                let mut temp = game_settings
                    .perk_ban_list
                    .clone()
                    .unwrap_or(def.perk_ban_list);
                ui.label("perk ban list, by internal names, comma separated");
                if ui
                    .add_sized(
                        [ui.available_width() - 30.0, 20.0],
                        TextEdit::singleline(&mut temp),
                    )
                    .changed()
                {
                    game_settings.perk_ban_list = Some(temp)
                }
            }
            {
                let raw_disabled = game_settings
                    .disabled_globals
                    .clone()
                    .unwrap_or(def.disabled_globals);
                let disabled_set = parse_csv_ids(&raw_disabled);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Shared global perks:");
                    if ui.small_button("Share all").clicked() {
                        let mut updated = disabled_set.clone();
                        for (id, _) in KNOWN_GLOBAL_PERKS {
                            updated.remove(*id);
                        }
                        game_settings.disabled_globals = Some(format_csv_ids(&updated));
                    }
                    if ui.small_button("Ignore all").clicked() {
                        let mut updated = disabled_set.clone();
                        for (id, _) in KNOWN_GLOBAL_PERKS {
                            updated.insert((*id).to_string());
                        }
                        game_settings.disabled_globals = Some(format_csv_ids(&updated));
                    }
                });
                egui::Grid::new("global_perks_checklist")
                    .num_columns(2)
                    .spacing([12.0, 2.0])
                    .show(ui, |ui| {
                        for (idx, (id, label)) in KNOWN_GLOBAL_PERKS.iter().enumerate() {
                            let mut shared = !disabled_set.contains(*id);
                            if ui.checkbox(&mut shared, *label).changed() {
                                let updated = set_csv_id(&raw_disabled, id, !shared);
                                game_settings.disabled_globals = Some(updated);
                            }
                            if idx % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
                {
                    let mut temp = game_settings.global_twwe.unwrap_or(def.global_twwe);
                    if ui
                        .checkbox(&mut temp, "Share Tinker with Wands globally")
                        .on_hover_text(GLOBAL_TWWE_HINT)
                        .changed()
                    {
                        game_settings.global_twwe = Some(temp);
                    }
                }
                let mut temp = game_settings.disabled_globals.clone().unwrap_or_default();
                ui.label("Global perks to ignore (raw CSV, supports modded IDs):");
                if ui
                    .add_sized(
                        [ui.available_width() - 30.0, 20.0],
                        TextEdit::singleline(&mut temp),
                    )
                    .changed()
                {
                    game_settings.disabled_globals = Some(temp)
                }
            }
            if ui.button(tr("apply_default_settings")).clicked() {
                *game_settings = GameSettings::default()
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_id_helpers_toggle_and_normalize() {
        let s = set_csv_id("no_more_shuffle, PEACE_WITH_GODS ", "EXTRA_MONEY", true);
        let set = parse_csv_ids(&s);
        assert!(set.contains("NO_MORE_SHUFFLE"));
        assert!(set.contains("PEACE_WITH_GODS"));
        assert!(set.contains("EXTRA_MONEY"));

        let removed = set_csv_id(&s, "peace_with_gods", false);
        let set2 = parse_csv_ids(&removed);
        assert!(!set2.contains("PEACE_WITH_GODS"));
        assert!(set2.contains("NO_MORE_SHUFFLE"));
    }

    #[test]
    fn world_sync_perf_preset_roundtrip() {
        for preset in [
            WorldSyncPerfPreset::Smooth,
            WorldSyncPerfPreset::Balanced,
            WorldSyncPerfPreset::Fast,
        ] {
            assert_eq!(WorldSyncPerfPreset::from_u8(preset.as_u8()), preset);
            assert!(preset.decode_budget_ms() > 0.0);
            assert!(preset.proxy_flush_ms() > 0);
        }
    }
}
