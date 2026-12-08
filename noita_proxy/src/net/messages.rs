use super::{omni::OmniPeerId, world::WorldNetMessage};
use crate::net::world::world_model::{ChunkCoord, ChunkData};
use crate::{GameSettings, player_cosmetics::PlayerPngDesc};
use bitcode::{Decode, Encode};
use rustc_hash::FxHashMap;

pub(crate) type Destination = shared::Destination<OmniPeerId>;

pub(crate) struct MessageRequest<T> {
    pub(crate) reliability: tangled::Reliability,
    pub(crate) dst: Destination,
    pub(crate) msg: T,
}

#[derive(Debug, Decode, Encode, Clone, Default, PartialEq, Eq)]
pub struct PlayerRunStatus {
    pub biome: String,
    pub orbs: u32,
    pub bosses: Vec<String>,
    pub perks: Vec<(String, u32)>,
    #[allow(dead_code)]
    pub in_hm: bool,
}

#[derive(Debug, Decode, Encode, Clone)]
pub struct CombatLogPayload {
    pub kind: u8,
    pub actor_peer_id: OmniPeerId,
    pub actor_name: String,
    pub amount: f32,
    pub hp_after: f32,
    pub max_hp: f32,
    pub hits: u32,
    pub biome: String,
    pub cause: String,
    pub source: String,
}

#[derive(Debug, Decode, Encode, Clone)]
pub(crate) enum NetMsg {
    Welcome,
    RequestMods,
    Mods { mods: Vec<String> },
    EndRun,
    Kick,
    PeerDisconnected { id: OmniPeerId },
    StartGame { settings: GameSettings, init: bool },
    ModRaw { data: Vec<u8> },
    ModCompressed { data: Vec<u8> },
    WorldMessage(WorldNetMessage),
    PlayerColor(PlayerPngDesc, bool, Option<OmniPeerId>, String),
    RemoteMsg(shared::RemoteMessage),
    ForwardDesToProxy(shared::des::DesToProxy),
    ForwardProxyToDes(shared::des::ProxyToDes),
    NoitaDisconnected,
    Flags(String),
    RespondFlagNormal(String, bool),
    RespondFlagSlow(usize, bool),
    RespondFlagMoon(i32, i32, bool),
    PlayerPosition(i32, i32, bool, bool),
    RespondFlagStevari(i32, i32, OmniPeerId),
    AudioData(Vec<Vec<u8>>, bool, i32, i32, f32),
    MapData(FxHashMap<ChunkCoord, ChunkData>),
    MatData(FxHashMap<u16, u32>),
    PlayerRunStatus(PlayerRunStatus),
    SyncWorldSeed(u64),
    CombatLogEvent(CombatLogPayload),
    CoopPause { paused: bool, by: String },
}

impl From<MessageRequest<WorldNetMessage>> for MessageRequest<NetMsg> {
    fn from(value: MessageRequest<WorldNetMessage>) -> Self {
        Self {
            msg: NetMsg::WorldMessage(value.msg),
            reliability: value.reliability,
            dst: value.dst,
        }
    }
}
