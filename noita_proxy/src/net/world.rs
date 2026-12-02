use bitcode::{Decode, Encode};
use image::RgbaImage;
use rand::{Rng, rng};
use rayon::iter::IntoParallelIterator;
use rayon::iter::ParallelIterator;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::mpsc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use std::{cmp, env, mem, thread};
use tracing::{debug, info, warn};
use wide::f32x8;
use world_model::{
    CHUNK_SIZE, ChunkCoord, ChunkData, ChunkDelta, WorldModel,
    chunk::{Chunk, Pixel},
};

pub use world_model::encoding::NoitaWorldUpdate;

use crate::bookkeeping::save_state::{SaveState, SaveStateEntry};

use super::{
    CellType, ExplosionData,
    messages::{Destination, MessageRequest},
    omni::OmniPeerId,
};

pub mod world_model;

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct WorldDiagnostics {
    pub chunks_authority: usize,
    pub chunks_listening: usize,
    pub chunks_pending: usize,
    pub chunks_stored: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum WorldUpdateKind {
    Update(NoitaWorldUpdate),
    End,
}

#[derive(Debug, Decode, Encode, Clone)]
pub(crate) enum WorldNetMessage {
    // Authority request
    RequestAuthority {
        chunk: ChunkCoord,
        priority: u8,
        can_wait: bool,
    },
    // have peer make Authority request
    AskForAuthority {
        chunk: ChunkCoord,
        priority: u8,
    },
    // asks peer for chunk for storage for explosion logic
    GetChunk {
        chunk: ChunkCoord,
        priority: u8,
    },
    // switch peer to temp authority
    LoseAuthority {
        chunk: ChunkCoord,
        new_priority: u8,
        new_authority: OmniPeerId,
    },
    // Change priority
    ChangePriority {
        chunk: ChunkCoord,
        priority: u8,
    },
    // When got authority
    GotAuthority {
        chunk: ChunkCoord,
        chunk_data: Option<ChunkData>,
        priority: u8,
    },
    // Tell host that someone is losing authority
    RelinquishAuthority {
        chunk: ChunkCoord,
        chunk_data: Option<ChunkData>,
        world_num: i32,
    },
    // Tell how to update a chunk storage
    UpdateStorage {
        chunk: ChunkCoord,
        chunk_data: Option<ChunkData>,
        world_num: i32,
        priority: Option<u8>,
    },
    // When listening
    AuthorityAlreadyTaken {
        chunk: ChunkCoord,
        authority: OmniPeerId,
    },
    ListenRequest {
        chunk: ChunkCoord,
    },
    ListenStopRequest {
        chunk: ChunkCoord,
    },
    UnloadChunk {
        chunk: ChunkCoord,
    },
    // Listen responses/messages
    ListenInitialResponse {
        chunk: ChunkCoord,
        chunk_data: Option<ChunkData>,
        priority: u8,
    },
    ListenUpdate {
        delta: ChunkDelta,
        priority: u8,
        take_auth: bool,
    },
    ChunkPacket {
        chunkpacket: Vec<(ChunkDelta, u8)>,
    },
    ListenAuthorityRelinquished {
        chunk: ChunkCoord,
    },
    // Authority transfer stuff (due to priority)
    GetAuthorityFrom {
        chunk: ChunkCoord,
        current_authority: OmniPeerId,
    },
    RequestAuthorityTransfer {
        chunk: ChunkCoord,
    },
    TransferOk {
        chunk: ChunkCoord,
        chunk_data: Option<ChunkData>,
        listeners: FxHashSet<OmniPeerId>,
    },
    TransferFailed {
        chunk: ChunkCoord,
    },
    NotifyNewAuthority {
        chunk: ChunkCoord,
    },
}

#[derive(Debug, PartialEq, Eq)]
enum ChunkState {
    /// Chunk isn't synced yet, but will request authority for it.
    RequestAuthority { priority: u8, can_wait: bool },
    /// Transitioning into Listening or Authority state.
    WaitingForAuthority,
    /// Listening for chunk updates from this peer.
    Listening { authority: OmniPeerId, priority: u8 },
    /// Sending chunk updates to these listeners.
    Authority {
        listeners: FxHashSet<OmniPeerId>,
        priority: u8,
        new_authority: Option<(OmniPeerId, u8)>,
        sent_take_auth: bool,
    },
    /// Chunk is to be cleaned up.
    UnloadPending,
    /// We've requested to take authority from someone else, and waiting for transfer to complete.
    Transfer { from: OmniPeerId },
    /// Has higher priority and is waiting for next chunk update
    WantToGetAuth {
        authority: OmniPeerId,
        auth_priority: u8,
        my_priority: u8,
    },
}
impl ChunkState {
    fn authority(priority: u8) -> ChunkState {
        ChunkState::Authority {
            listeners: Default::default(),
            priority,
            new_authority: None,
            sent_take_auth: false,
        }
    }
}
// TODO handle exits.
pub(crate) struct WorldManager {
    pub nice_terraforming: bool,
    pub is_host: bool,
    my_pos: (i32, i32),
    cam_pos: (i32, i32),
    is_notplayer: bool,
    my_peer_id: OmniPeerId,
    pub save_state: SaveState,
    /// We receive changes from other clients here, intending to send them to Noita.
    inbound_model: WorldModel,
    /// We use that to create changes to be sent to other clients.
    outbound_model: WorldModel,
    /// Stores chunks that aren't under any authority.
    chunk_storage: FxHashMap<ChunkCoord, ChunkData>,
    /// Host-only: which peer first generated a chunk's authoritative terrain
    /// (`None` means loaded from a previous session's save state). Used to
    /// suppress duplicate/misplaced Wang spawns from divergent local tiles on
    /// other peers.
    chunk_generator: FxHashMap<ChunkCoord, Option<OmniPeerId>>,
    /// Who is the current chunk authority.
    authority_map: FxHashMap<ChunkCoord, (OmniPeerId, u8)>,
    /// Chunk states, according to docs/distributed_world_sync.drawio
    chunk_state: FxHashMap<ChunkCoord, ChunkState>,
    emitted_messages: Vec<MessageRequest<WorldNetMessage>>,
    /// Which update it is?
    /// Incremented every time `add_end()` gets called.
    current_update: u64,
    /// Update number in which chunk has been updated locally.
    /// Used to track which chunks can be unloaded.
    chunk_last_update: FxHashMap<ChunkCoord, u64>,
    /// Stores last priority we used for that chunk, in case transfer fails and we'll need to request authority normally.
    last_request_priority: FxHashMap<ChunkCoord, u8>,
    /// Monotonic epoch incremented whenever a whole-chunk snapshot is emitted to
    /// Noita for a chunk we are becoming authority of. `add_update()` ignores
    /// stale pre-snapshot frames for that chunk until Noita echoes `world_ack`
    /// for at least the recorded epoch (or a fallback update window elapses).
    next_apply_epoch: u64,
    acked_apply_epoch: u64,
    pending_noita_apply: FxHashMap<ChunkCoord, (u64, u64)>,
    /// Tracks Listening chunks whose local Noita pixels (`outbound_model`)
    /// diverged from the authority's cached chunk (`inbound_model`) without an
    /// inbound update from the authority. After `LISTENER_DRIFT_RECONCILE_DELAY`
    /// of total authority silence, `inbound_model` re-asserts the chunk once so
    /// phantom local fires or stray dynamic liquids do not persist and later
    /// respawn on authority transfer.
    listener_drift_since: FxHashMap<ChunkCoord, Instant>,
    /// Chunks received from Noita via `add_update()` since the last `add_end()`,
    /// regardless of whether any pixel differed from `outbound_model`. Ensures
    /// quiet chunks still enter `chunk_state`, upgrade priority, and complete
    /// `LoseAuthority` handoffs instead of stalling until a pixel moves.
    seen_local_chunks: FxHashSet<ChunkCoord>,
    /// Wall-clock entry time for transient handshake states
    /// (`WaitingForAuthority`, `Transfer`, `WantToGetAuth`). If a peer drops
    /// or races mid-handshake, `reconcile_stalled_states` recovers after
    /// `PENDING_STATE_TIMEOUT` instead of leaving the client wedged forever.
    pending_state_since: FxHashMap<ChunkCoord, Instant>,
    /// Authority chunks with local pixel edits not yet checkpointed to host
    /// `chunk_storage`. Periodically flushed so a sudden client disconnect and
    /// reconnect does not overwrite newly dug tunnels back to solid rock.
    dirty_storage_since: FxHashMap<ChunkCoord, Instant>,
    world_num: i32,
    pub materials: FxHashMap<u16, (u32, u32, CellType, u32)>,
    is_storage_recent: FxHashSet<ChunkCoord>,
    explosion_pointer: FxHashMap<ChunkCoord, Vec<usize>>,
    explosion_data: Vec<(usize, usize, ExTarget, u64)>,
    explosion_heap: Vec<ExplosionData>,
    tx: Sender<(ChunkCoord, ChunkData)>,
}

#[derive(Copy, Clone, PartialEq)]
pub(crate) enum ExTarget {
    Ray(u64),
    Radius(u64),
    RayRad((u64, u64)),
}

impl WorldManager {
    /// Fallback bound on how many `add_end()` ticks a chunk waits for a
    /// `world_ack` before accepting Noita updates again, so a dropped ack or
    /// mod reload can never wedge a chunk permanently.
    const APPLY_ACK_FALLBACK_UPDATES: u64 = 60;
    /// Wall-clock silence window before reconciling a quiet `Listening` chunk
    /// whose local simulation diverged from the authority's cached state.
    /// Must comfortably exceed the slowest ring cadence (Ring 3 ~800ms + RTT)
    /// so actively moving smoke and falling water never snap back between real
    /// authority updates.
    const LISTENER_DRIFT_RECONCILE_DELAY: Duration = Duration::from_secs(2);
    /// Maximum time a chunk may stay in a transient authority/listen handshake
    /// (`WaitingForAuthority`, `Transfer`, `WantToGetAuth`) before retrying.
    const PENDING_STATE_TIMEOUT: Duration = Duration::from_secs(3);
    /// How often dirty authority chunks are checkpointed to host `chunk_storage`
    /// so brief disconnects or crashes don't roll back recent mining.
    const STORAGE_CHECKPOINT_INTERVAL: Duration = Duration::from_secs(2);
    const MAX_STORAGE_CHECKPOINTS_PER_TICK: usize = 4;

    #[allow(clippy::type_complexity)]
    pub(crate) fn new(
        is_host: bool,
        my_peer_id: OmniPeerId,
        save_state: SaveState,
    ) -> (
        Self,
        Receiver<(ChunkCoord, RgbaImage)>,
        Receiver<(ChunkCoord, ChunkData)>,
        Sender<FxHashMap<u16, u32>>,
        Sender<(ChunkCoord, ChunkData)>,
    ) {
        let (send, rx) = mpsc::channel::<(ChunkCoord, RgbaImage)>();
        let (sendm, rxm) = mpsc::channel::<FxHashMap<u16, u32>>();
        let (tx, recv) = mpsc::channel::<(ChunkCoord, ChunkData)>();
        let (tsx, recv2) = mpsc::channel::<(ChunkCoord, ChunkData)>();
        thread::spawn(move || {
            let mut mats = Default::default();
            let mut chunks = Vec::new();
            loop {
                while let Ok(mat) = rxm.try_recv() {
                    mats = mat;
                }
                while let Ok((c, data)) = recv.try_recv() {
                    if is_host {
                        let _ = tsx.send((c, data.clone()));
                    }
                    chunks.push((c, data));
                }
                if !mats.is_empty() {
                    for (c, data) in chunks.drain(..) {
                        let _ = send.send((c, create_image(data, &mats)));
                    }
                }
                thread::sleep(Duration::from_millis(16));
            }
        });
        let chunk_storage: FxHashMap<ChunkCoord, ChunkData> = save_state.load().unwrap_or_default();
        let chunk_generator: FxHashMap<ChunkCoord, Option<OmniPeerId>> = chunk_storage
            .keys()
            .copied()
            .map(|coord| (coord, None))
            .collect();
        for (ch, c) in chunk_storage.iter() {
            let _ = tx.send((*ch, c.clone()));
        }
        let (fx, _) = mpsc::channel::<(ChunkCoord, ChunkData)>();
        let (manager_tx, returned_tx) = if is_host { (tx, fx) } else { (fx, tx) };
        (
            WorldManager {
                nice_terraforming: true,
                is_host,
                my_pos: (i32::MIN / 2, i32::MIN / 2),
                cam_pos: (i32::MIN / 2, i32::MIN / 2),
                is_notplayer: false,
                my_peer_id,
                save_state,
                inbound_model: Default::default(),
                outbound_model: Default::default(),
                authority_map: Default::default(),
                chunk_storage,
                chunk_generator,
                chunk_state: Default::default(),
                emitted_messages: Default::default(),
                current_update: 0,
                chunk_last_update: Default::default(),
                last_request_priority: Default::default(),
                next_apply_epoch: 1,
                acked_apply_epoch: 0,
                pending_noita_apply: Default::default(),
                listener_drift_since: Default::default(),
                seen_local_chunks: Default::default(),
                pending_state_since: Default::default(),
                dirty_storage_since: Default::default(),
                world_num: 0,
                materials: Default::default(),
                is_storage_recent: Default::default(),
                explosion_pointer: Default::default(),
                explosion_data: Default::default(),
                explosion_heap: Default::default(),
                tx: manager_tx,
            },
            rx,
            recv2,
            sendm,
            returned_tx,
        )
    }

    pub(crate) fn get_chunks(&self) -> FxHashMap<ChunkCoord, ChunkData> {
        self.chunk_storage.clone()
    }

    pub(crate) fn add_update(&mut self, update: NoitaWorldUpdate) {
        let coord = ChunkCoord(
            update.header.x.div_euclid(CHUNK_SIZE as i32),
            update.header.y.div_euclid(CHUNK_SIZE as i32),
        );
        if let Some(&(needed_epoch, created_at)) = self.pending_noita_apply.get(&coord) {
            if self.acked_apply_epoch < needed_epoch
                && self.current_update.saturating_sub(created_at) < Self::APPLY_ACK_FALLBACK_UPDATES
            {
                // Ignore pre-snapshot frames still in flight from Noita so our
                // unsynced local Wang tile cannot overwrite the authoritative
                // snapshot we just sent to Noita on GotAuthority / TransferOk.
                return;
            }
            self.pending_noita_apply.remove(&coord);
        }
        self.seen_local_chunks.insert(coord);
        self.outbound_model
            .apply_noita_update(&update, &mut self.is_storage_recent);
    }

    pub(crate) fn handle_world_ack(&mut self, epoch: u64) {
        if epoch > self.acked_apply_epoch {
            self.acked_apply_epoch = epoch;
        }
        self.pending_noita_apply
            .retain(|_, &mut (needed, _)| needed > self.acked_apply_epoch);
    }

    pub(crate) fn on_noita_reconnected(&mut self) {
        self.pending_noita_apply.clear();
        self.listener_drift_since.clear();
        self.seen_local_chunks.clear();
        self.pending_state_since.clear();
        self.dirty_storage_since.clear();
    }

    /// Re-emits a chunk's full inbound snapshot to Noita after Noita reports
    /// that the chunk is now loaded locally (having deferred decoding earlier).
    pub(crate) fn resync_chunk(&mut self, chunk: ChunkCoord) {
        let state = self.chunk_state.get(&chunk);
        if matches!(state, None | Some(ChunkState::UnloadPending)) {
            return;
        }
        let re_queued = self.inbound_model.mark_full_write(chunk);
        if re_queued && matches!(state, Some(ChunkState::Authority { .. })) {
            self.pending_noita_apply
                .insert(chunk, (self.next_apply_epoch, self.current_update));
        }
    }

    /// Returns whether `source` is allowed to run a Wang tile spawn hook at
    /// `(x, y)`. Once another peer (or a loaded save) has generated that
    /// chunk's authoritative terrain, local Wang hooks on latecomers come from
    /// temporary divergent local tiles that `world_sync` is about to overwrite.
    pub(crate) fn allow_wang_spawn(&self, source: OmniPeerId, x: i32, y: i32) -> bool {
        if !self.is_host {
            return true;
        }
        let chunk = ChunkCoord(
            x.div_euclid(CHUNK_SIZE as i32),
            y.div_euclid(CHUNK_SIZE as i32),
        );
        match self.chunk_generator.get(&chunk) {
            None => true,
            Some(Some(gen_peer)) => *gen_peer == source,
            Some(None) => false,
        }
    }

    fn should_kill_pos(
        my_pos: (i32, i32),
        cam_pos: (i32, i32),
        is_notplayer: bool,
        chunk: ChunkCoord,
    ) -> bool {
        let (x, y) = my_pos;
        let (cx, cy) = cam_pos;
        let (chx, chy) = (chunk.0, chunk.1);
        // Always retain ±2 around the camera as well as the player radius
        // so chunks ahead of mouse look-ahead stay synced before scrolling onscreen.
        let near_cam = chx <= cx + 2 && chx >= cx - 2 && chy <= cy + 2 && chy >= cy - 2;
        let player_radius = if (x - cx).abs() > 2 || (y - cy).abs() > 2 || is_notplayer {
            2
        } else {
            3
        };
        let near_player = chx <= x + player_radius
            && chx >= x - player_radius
            && chy <= y + player_radius
            && chy >= y - player_radius;
        !(near_player || near_cam)
    }

    fn should_kill_chunk(&self, chunk: ChunkCoord) -> bool {
        Self::should_kill_pos(self.my_pos, self.cam_pos, self.is_notplayer, chunk)
    }

    pub(crate) fn add_end(&mut self, priority: u8, pos: &[i32]) {
        // Parse position and world_num up front before touching updated_chunks.
        // Doing this inside chunk_updated_locally meant my_pos stayed stale
        // (or at i32::MIN/2 on startup) whenever a tick had no dirty pixels,
        // causing update()'s should_kill check to immediately unload newly
        // entered chunks.
        if pos.len() == 6 {
            self.my_pos = (pos[0], pos[1]);
            self.cam_pos = (pos[2], pos[3]);
            self.is_notplayer = pos[4] == 1;
            if self.world_num != pos[5] {
                self.world_num = pos[5];
                self.reset();
                return;
            }
        } else if let Some(&world_num) = pos.first()
            && self.world_num != world_num
        {
            self.world_num = world_num;
            self.reset();
            return;
        }
        let mut active_chunks = mem::take(&mut self.seen_local_chunks);
        active_chunks.extend(self.outbound_model.updated_chunks().iter().copied());
        let active_chunks: Vec<ChunkCoord> = active_chunks.into_iter().collect();
        self.current_update += 1;
        let chunks_to_send: Vec<Vec<(OmniPeerId, u8)>> = active_chunks
            .iter()
            .map(|&chunk| {
                let is_pixel_dirty = self.outbound_model.updated_chunks().contains(&chunk);
                self.chunk_updated_locally(chunk, priority, is_pixel_dirty)
            })
            .collect();
        let mut chunk_packet: HashMap<OmniPeerId, Vec<(ChunkDelta, u8)>> = HashMap::new();
        for (chunk, who_sending) in active_chunks.iter().zip(chunks_to_send.iter()) {
            if who_sending.is_empty() {
                continue;
            }
            let Some(delta) = self.outbound_model.get_chunk_delta(*chunk, false) else {
                continue;
            };
            for (peer, pri) in who_sending {
                chunk_packet
                    .entry(*peer)
                    .or_default()
                    .push((delta.clone(), *pri));
            }
        }
        let mut emit_queue = Vec::new();
        for (peer, chunkpacket) in chunk_packet {
            emit_queue.push((
                Destination::Peer(peer),
                WorldNetMessage::ChunkPacket { chunkpacket },
            ));
        }
        for (dst, msg) in emit_queue {
            self.emit_msg(dst, msg)
        }
        self.outbound_model.reset_change_tracking();
    }

    fn chunk_updated_locally(
        &mut self,
        chunk: ChunkCoord,
        priority: u8,
        is_pixel_dirty: bool,
    ) -> Vec<(OmniPeerId, u8)> {
        let entry = self.chunk_state.entry(chunk).or_insert_with(|| {
            debug!("Created entry for {chunk:?}");
            ChunkState::RequestAuthority {
                priority,
                can_wait: true,
            }
        });
        let mut emit_queue = Vec::new();
        self.chunk_last_update.insert(chunk, self.current_update);
        let mut chunks_to_send = Vec::new();
        match entry {
            ChunkState::Listening {
                authority,
                priority: pri,
            } if *pri > priority => {
                self.listener_drift_since.remove(&chunk);
                self.pending_state_since.insert(chunk, Instant::now());
                let cs = ChunkState::WantToGetAuth {
                    authority: *authority,
                    auth_priority: *pri,
                    my_priority: priority,
                };
                emit_queue.push((
                    Destination::Peer(*authority),
                    WorldNetMessage::LoseAuthority {
                        chunk,
                        new_priority: priority,
                        new_authority: self.my_peer_id,
                    },
                ));
                self.chunk_state.insert(chunk, cs);
            }
            ChunkState::Listening { .. } => {
                if is_pixel_dirty || self.listener_drift_since.contains_key(&chunk) {
                    if self
                        .inbound_model
                        .chunk_differs_from(&self.outbound_model, chunk)
                    {
                        self.listener_drift_since
                            .entry(chunk)
                            .or_insert_with(Instant::now);
                    } else {
                        self.listener_drift_since.remove(&chunk);
                    }
                }
            }
            ChunkState::WantToGetAuth {
                authority,
                auth_priority: auth_pri,
                my_priority: my_pri,
            } if *my_pri != priority => {
                let authority = *authority;
                let auth_pri = *auth_pri;
                *my_pri = priority;
                if auth_pri <= priority {
                    // Cancel our pending LoseAuthority request on the authority.
                    emit_queue.push((
                        Destination::Peer(authority),
                        WorldNetMessage::LoseAuthority {
                            chunk,
                            new_priority: priority,
                            new_authority: authority,
                        },
                    ));
                    let cs = ChunkState::Listening {
                        authority,
                        priority: auth_pri,
                    };
                    self.pending_state_since.remove(&chunk);
                    self.chunk_state.insert(chunk, cs);
                } else {
                    self.pending_state_since.insert(chunk, Instant::now());
                    emit_queue.push((
                        Destination::Peer(authority),
                        WorldNetMessage::LoseAuthority {
                            chunk,
                            new_priority: priority,
                            new_authority: self.my_peer_id,
                        },
                    ));
                }
            }
            ChunkState::Authority {
                listeners,
                priority: pri,
                new_authority,
                sent_take_auth,
            } => {
                if is_pixel_dirty {
                    self.dirty_storage_since
                        .entry(chunk)
                        .or_insert_with(Instant::now);
                }
                let priority_changed = *pri != priority;
                if priority_changed {
                    *pri = priority;
                    emit_queue.push((
                        Destination::Host,
                        WorldNetMessage::ChangePriority { chunk, priority },
                    ));
                }
                let mut new_auth = None;
                if let Some(new) = new_authority {
                    if new.1 >= priority {
                        *new_authority = None;
                        *sent_take_auth = false;
                    } else {
                        new_auth = Some(new.0)
                    }
                } else {
                    *sent_take_auth = false;
                }
                if !listeners.is_empty() {
                    let mut take_auth_delta = None;
                    for &listener in listeners.iter() {
                        // The listener taking authority gets the delta inline as
                        // a ListenUpdate once (with take_auth = true), even if
                        // no pixels changed locally so quiet chunks still hand
                        // off promptly. Everyone else receives ChunkPacket deltas
                        // when pixels changed or authority priority changed.
                        if new_auth == Some(listener) && !*sent_take_auth {
                            if take_auth_delta.is_none() {
                                take_auth_delta = self.outbound_model.get_chunk_delta(chunk, false);
                            }
                            if let Some(delta) = take_auth_delta.as_ref() {
                                *sent_take_auth = true;
                                emit_queue.push((
                                    Destination::Peer(listener),
                                    WorldNetMessage::ListenUpdate {
                                        delta: delta.clone(),
                                        priority,
                                        take_auth: true,
                                    },
                                ));
                            }
                        } else if is_pixel_dirty || priority_changed {
                            chunks_to_send.push((listener, priority));
                        }
                    }
                }
            }
            _ => {}
        }
        for (dst, msg) in emit_queue {
            self.emit_msg(dst, msg)
        }
        chunks_to_send
    }

    pub(crate) fn update(&mut self) {
        let mut emit_queue = Vec::new();
        let my_pos = self.my_pos;
        let cam_pos = self.cam_pos;
        let is_notplayer = self.is_notplayer;
        let should_kill =
            |chunk: ChunkCoord| Self::should_kill_pos(my_pos, cam_pos, is_notplayer, chunk);
        for (&chunk, state) in self.chunk_state.iter_mut() {
            let chunk_last_update = self
                .chunk_last_update
                .get(&chunk)
                .copied()
                .unwrap_or_default();
            match state {
                ChunkState::RequestAuthority { priority, can_wait } => {
                    let priority = *priority;
                    emit_queue.push((
                        Destination::Host,
                        WorldNetMessage::RequestAuthority {
                            chunk,
                            priority,
                            can_wait: *can_wait,
                        },
                    ));
                    *state = ChunkState::WaitingForAuthority;
                    self.last_request_priority.insert(chunk, priority);
                    debug!("Requested authority for {chunk:?}")
                }
                // This state doesn't have much to do.
                ChunkState::WaitingForAuthority => {
                    if should_kill(chunk) {
                        *state = ChunkState::UnloadPending;
                    }
                }
                ChunkState::Listening { authority, .. } => {
                    if should_kill(chunk) {
                        debug!("Unloading [listening] chunk {chunk:?}");
                        emit_queue.push((
                            Destination::Peer(*authority),
                            WorldNetMessage::ListenStopRequest { chunk },
                        ));
                        *state = ChunkState::UnloadPending;
                    }
                }
                ChunkState::Authority { new_authority, .. } => {
                    if should_kill(chunk) {
                        if let Some(new) = new_authority {
                            emit_queue.push((
                                Destination::Peer(new.0),
                                WorldNetMessage::AskForAuthority {
                                    chunk,
                                    priority: new.1,
                                },
                            ));
                        }
                        debug!(
                            "Unloading [authority] chunk {chunk:?} (updates: {chunk_last_update} {})",
                            self.current_update
                        );
                        emit_queue.push((
                            Destination::Host,
                            WorldNetMessage::RelinquishAuthority {
                                chunk,
                                chunk_data: self.outbound_model.get_chunk_data(chunk),
                                world_num: self.world_num,
                            },
                        ));
                        *state = ChunkState::UnloadPending;
                    }
                }
                ChunkState::WantToGetAuth { authority, .. } => {
                    if should_kill(chunk) {
                        debug!("Unloading [want to get auth] chunk {chunk:?}");
                        emit_queue.push((
                            Destination::Peer(*authority),
                            WorldNetMessage::ListenStopRequest { chunk },
                        ));
                        emit_queue.push((
                            Destination::Peer(*authority),
                            WorldNetMessage::LoseAuthority {
                                chunk,
                                new_priority: u8::MAX,
                                new_authority: *authority,
                            },
                        ));
                        *state = ChunkState::UnloadPending;
                    }
                }
                ChunkState::Transfer { .. } => {
                    if should_kill(chunk) {
                        debug!("Unloading [transfer] chunk {chunk:?}");
                        emit_queue.push((
                            Destination::Host,
                            WorldNetMessage::RelinquishAuthority {
                                chunk,
                                chunk_data: None,
                                world_num: self.world_num,
                            },
                        ));
                        *state = ChunkState::UnloadPending;
                    }
                }
                ChunkState::UnloadPending => {}
            }
        }

        for (dst, msg) in emit_queue {
            self.emit_msg(dst, msg)
        }
        self.chunk_state.retain(|chunk, state| {
            let retain = *state != ChunkState::UnloadPending;
            if !retain {
                // Models are basically caches, no need to keep the chunk around in them.
                self.inbound_model.forget_chunk(*chunk);
                self.outbound_model.forget_chunk(*chunk);
                self.pending_noita_apply.remove(chunk);
                self.listener_drift_since.remove(chunk);
                self.pending_state_since.remove(chunk);
                self.dirty_storage_since.remove(chunk);
            }
            retain
        });

        let now = Instant::now();
        self.reconcile_stalled_states(now);
        self.reconcile_listener_drift(now);
        self.checkpoint_dirty_storage(now);
    }

    fn last_request_priority(&self, chunk: ChunkCoord) -> u8 {
        self.last_request_priority
            .get(&chunk)
            .copied()
            .unwrap_or(255)
    }

    /// Recovers chunks wedged in transient authority/listen handshakes
    /// (`WaitingForAuthority`, `Transfer`, `WantToGetAuth`) after
    /// `PENDING_STATE_TIMEOUT` so a dropped peer or authority race cannot stop
    /// a client from requesting current chunk updates.
    fn reconcile_stalled_states(&mut self, now: Instant) {
        self.pending_state_since.retain(|chunk, _| {
            matches!(
                self.chunk_state.get(chunk),
                Some(
                    ChunkState::WaitingForAuthority
                        | ChunkState::Transfer { .. }
                        | ChunkState::WantToGetAuth { .. }
                )
            )
        });
        let mut timed_out_wait = Vec::new();
        let mut timed_out_transfer = Vec::new();
        let mut timed_out_want = Vec::new();
        for (&chunk, state) in self.chunk_state.iter() {
            match state {
                ChunkState::WaitingForAuthority => {
                    let since = *self.pending_state_since.entry(chunk).or_insert(now);
                    if now.saturating_duration_since(since) >= Self::PENDING_STATE_TIMEOUT {
                        timed_out_wait.push(chunk);
                    }
                }
                ChunkState::Transfer { .. } => {
                    let since = *self.pending_state_since.entry(chunk).or_insert(now);
                    if now.saturating_duration_since(since) >= Self::PENDING_STATE_TIMEOUT {
                        timed_out_transfer.push(chunk);
                    }
                }
                ChunkState::WantToGetAuth {
                    authority,
                    auth_priority,
                    ..
                } => {
                    let since = *self.pending_state_since.entry(chunk).or_insert(now);
                    if now.saturating_duration_since(since) >= Self::PENDING_STATE_TIMEOUT {
                        timed_out_want.push((chunk, *authority, *auth_priority));
                    }
                }
                _ => {}
            }
        }
        for chunk in timed_out_wait {
            self.pending_state_since.remove(&chunk);
            let priority = self.last_request_priority(chunk);
            debug!("Retrying stalled WaitingForAuthority for {chunk:?}");
            self.chunk_state.insert(
                chunk,
                ChunkState::RequestAuthority {
                    priority,
                    can_wait: true,
                },
            );
        }
        for chunk in timed_out_transfer {
            self.pending_state_since.remove(&chunk);
            let priority = self.last_request_priority(chunk);
            debug!("Retrying stalled Transfer for {chunk:?}");
            self.chunk_state.insert(
                chunk,
                ChunkState::RequestAuthority {
                    priority,
                    can_wait: true,
                },
            );
            self.emit_msg(
                Destination::Host,
                WorldNetMessage::RelinquishAuthority {
                    chunk,
                    chunk_data: None,
                    world_num: self.world_num,
                },
            );
        }
        for (chunk, authority, auth_priority) in timed_out_want {
            self.pending_state_since.remove(&chunk);
            debug!("Resetting stalled WantToGetAuth for {chunk:?} back to Listening");
            self.chunk_state.insert(
                chunk,
                ChunkState::Listening {
                    authority,
                    priority: auth_priority,
                },
            );
        }
    }

    fn reconcile_listener_drift(&mut self, now: Instant) {
        let mut to_reconcile = Vec::new();
        self.listener_drift_since.retain(|&chunk, &mut since| {
            if !matches!(
                self.chunk_state.get(&chunk),
                Some(ChunkState::Listening { .. })
            ) {
                return false;
            }
            if !self
                .inbound_model
                .chunk_differs_from(&self.outbound_model, chunk)
            {
                return false;
            }
            if now.saturating_duration_since(since) >= Self::LISTENER_DRIFT_RECONCILE_DELAY {
                to_reconcile.push(chunk);
                false
            } else {
                true
            }
        });
        for chunk in to_reconcile {
            self.inbound_model.mark_full_write(chunk);
        }
    }

    fn checkpoint_dirty_storage(&mut self, now: Instant) {
        self.dirty_storage_since.retain(|chunk, _| {
            matches!(self.chunk_state.get(chunk), Some(ChunkState::Authority { .. }))
        });
        let mut due = Vec::new();
        for (&chunk, &since) in self.dirty_storage_since.iter() {
            if now.saturating_duration_since(since) >= Self::STORAGE_CHECKPOINT_INTERVAL {
                due.push(chunk);
                if due.len() >= Self::MAX_STORAGE_CHECKPOINTS_PER_TICK {
                    break;
                }
            }
        }
        for chunk in due {
            self.dirty_storage_since.remove(&chunk);
            let Some(chunk_data) = self.outbound_model.get_chunk_data(chunk) else {
                continue;
            };
            if self.is_host {
                let _ = self.tx.send((chunk, chunk_data.clone()));
                self.chunk_storage.insert(chunk, chunk_data);
                self.chunk_generator
                    .entry(chunk)
                    .or_insert(Some(self.my_peer_id));
            } else {
                self.emit_msg(
                    Destination::Host,
                    WorldNetMessage::UpdateStorage {
                        chunk,
                        chunk_data: Some(chunk_data),
                        world_num: self.world_num,
                        priority: None,
                    },
                );
            }
        }
    }

    pub(crate) fn diagnostics(&self) -> WorldDiagnostics {
        let mut chunks_authority = 0;
        let mut chunks_listening = 0;
        let mut chunks_pending = 0;
        for state in self.chunk_state.values() {
            match state {
                ChunkState::Authority { .. } => chunks_authority += 1,
                ChunkState::Listening { .. } | ChunkState::WantToGetAuth { .. } => {
                    chunks_listening += 1;
                }
                ChunkState::RequestAuthority { .. }
                | ChunkState::WaitingForAuthority
                | ChunkState::Transfer { .. } => {
                    chunks_pending += 1;
                }
                ChunkState::UnloadPending => {}
            }
        }
        WorldDiagnostics {
            chunks_authority,
            chunks_listening,
            chunks_pending,
            chunks_stored: self.chunk_storage.len(),
        }
    }

    pub(crate) fn has_pending_ack_epoch(&self) -> bool {
        self.pending_noita_apply
            .values()
            .any(|&(epoch, _)| epoch == self.next_apply_epoch)
    }

    pub(crate) fn get_noita_updates(&mut self) -> (Vec<Vec<u8>>, Option<u64>) {
        // Sends random data to noita to check if it crashes.
        if env::var_os("NP_WORLD_SYNC_TEST").is_some() && self.current_update.is_multiple_of(10) {
            let chunk_data = ChunkData::make_random();
            self.inbound_model
                .apply_chunk_data(ChunkCoord(0, 0), &chunk_data)
        }
        let updates = self.inbound_model.get_all_noita_updates();
        self.inbound_model.reset_change_tracking();
        let ack_epoch = if self
            .pending_noita_apply
            .values()
            .any(|&(epoch, _)| epoch == self.next_apply_epoch)
        {
            let epoch = self.next_apply_epoch;
            self.next_apply_epoch += 1;
            Some(epoch)
        } else {
            None
        };
        (updates, ack_epoch)
    }

    pub(crate) fn reset(&mut self) {
        self.inbound_model.reset();
        self.outbound_model.reset();
        self.chunk_storage.clear();
        self.chunk_generator.clear();
        self.authority_map.clear();
        self.chunk_last_update.clear();
        self.chunk_state.clear();
        self.last_request_priority.clear();
        self.pending_noita_apply.clear();
        self.listener_drift_since.clear();
        self.seen_local_chunks.clear();
        self.pending_state_since.clear();
        self.dirty_storage_since.clear();
        self.is_storage_recent.clear();
        self.explosion_pointer.clear();
        self.explosion_data.clear();
        self.explosion_heap.clear();
    }

    pub(crate) fn get_emitted_msgs(&mut self) -> Vec<MessageRequest<WorldNetMessage>> {
        mem::take(&mut self.emitted_messages)
    }

    fn emit_msg(&mut self, dst: Destination, msg: WorldNetMessage) {
        // Short-circuit for messages intended for myself
        if (self.is_host && dst == Destination::Host) || dst == Destination::Peer(self.my_peer_id) {
            self.handle_msg(self.my_peer_id, msg);
            return;
        }
        // Also handle broadcast messages this way.
        if dst == Destination::Broadcast {
            self.handle_msg(self.my_peer_id, msg.clone());
        }

        self.emitted_messages.push(MessageRequest {
            reliability: tangled::Reliability::Reliable,
            dst,
            msg,
        })
    }

    fn emit_got_authority(&mut self, chunk: ChunkCoord, source: OmniPeerId, priority: u8) {
        let auth = self.authority_map.get(&chunk);
        let chunk_data = if auth
            .map(|a| a.0 != source) //TODO doesn't work
            .unwrap_or(self.chunk_storage.contains_key(&chunk))
        {
            if self.explosion_pointer.contains_key(&chunk) {
                self.cut_through_world_explosion_chunk(chunk);
            }
            self.chunk_storage.get(&chunk).cloned()
        } else if self.explosion_pointer.contains_key(&chunk) {
            if !self.chunk_storage.contains_key(&chunk) {
                self.emit_msg(
                    Destination::Peer(source),
                    WorldNetMessage::GetChunk { chunk, priority },
                );
                return;
            } else {
                self.cut_through_world_explosion_chunk(chunk);
            }
            self.chunk_storage.get(&chunk).cloned()
        } else {
            None
        };
        self.chunk_generator.entry(chunk).or_insert(Some(source));
        self.authority_map.insert(chunk, (source, priority));
        self.emit_msg(
            Destination::Peer(source),
            WorldNetMessage::GotAuthority {
                chunk,
                chunk_data,
                priority,
            },
        );
    }

    fn emit_transfer_authority(
        &mut self,
        chunk: ChunkCoord,
        source: OmniPeerId,
        priority: u8,
        current_authority: OmniPeerId,
    ) {
        self.authority_map.insert(chunk, (source, priority));
        self.emit_msg(
            Destination::Peer(source),
            WorldNetMessage::GetAuthorityFrom {
                chunk,
                current_authority,
            },
        );
    }

    pub(crate) fn handle_msg(&mut self, source: OmniPeerId, msg: WorldNetMessage) {
        match msg {
            WorldNetMessage::RequestAuthority {
                chunk,
                priority,
                can_wait,
            } => {
                if !self.is_host {
                    warn!("{} sent RequestAuthority to not-host.", source);
                    return;
                }
                let current_authority = self.authority_map.get(&chunk).copied();
                match current_authority {
                    Some((authority, priority_state)) => {
                        if source == authority {
                            debug!("{source} already has authority of {chunk:?}");
                            self.emit_got_authority(chunk, source, priority);
                        } else if priority_state > priority && !can_wait {
                            debug!("{source} is gaining priority over {chunk:?} from {authority}");
                            self.emit_transfer_authority(chunk, source, priority, authority);
                        } else {
                            debug!(
                                "{source} requested authority for {chunk:?}, but it's already taken by {authority}"
                            );
                            self.emit_msg(
                                Destination::Peer(source),
                                WorldNetMessage::AuthorityAlreadyTaken { chunk, authority },
                            );
                        }
                    }
                    None => {
                        debug!("Granting {source} authority of {chunk:?}");
                        self.emit_got_authority(chunk, source, priority);
                    }
                }
            }
            WorldNetMessage::GetChunk { chunk, priority } => self.emit_msg(
                Destination::Host,
                WorldNetMessage::UpdateStorage {
                    chunk,
                    chunk_data: self.outbound_model.get_chunk_data(chunk),
                    world_num: self.world_num,
                    priority: Some(priority),
                },
            ),
            WorldNetMessage::AskForAuthority { chunk, priority } => {
                self.last_request_priority.insert(chunk, priority);
                self.emit_msg(
                    Destination::Host,
                    WorldNetMessage::RequestAuthority {
                        chunk,
                        priority,
                        can_wait: false,
                    },
                );
                self.chunk_state
                    .insert(chunk, ChunkState::WaitingForAuthority);
            }
            WorldNetMessage::LoseAuthority {
                chunk,
                new_authority,
                new_priority,
            } => {
                if let Some(ChunkState::Authority {
                    new_authority: new_auth,
                    sent_take_auth,
                    ..
                }) = self.chunk_state.get_mut(&chunk)
                {
                    if new_authority == self.my_peer_id {
                        *new_auth = None;
                        *sent_take_auth = false;
                    } else if let Some(new) = new_auth {
                        if new.0 == new_authority || new.1 > new_priority {
                            *new_auth = Some((new_authority, new_priority));
                            *sent_take_auth = false;
                        }
                    } else {
                        *new_auth = Some((new_authority, new_priority));
                        *sent_take_auth = false;
                    }
                }
            }
            WorldNetMessage::ChangePriority { chunk, priority } => {
                if !self.is_host {
                    warn!("{} sent RequestAuthority to not-host.", source);
                    return;
                }
                let current_authority = self.authority_map.get(&chunk).copied();
                match current_authority {
                    Some((authority, _)) => {
                        if source == authority {
                            self.authority_map.insert(chunk, (source, priority));
                        } else {
                            debug!(
                                "{source} requested authority for {chunk:?}, but it's already taken by {authority}"
                            );
                        }
                    }
                    None => {
                        debug!("Granting {source} authority of {chunk:?}");
                    }
                }
            }
            WorldNetMessage::GotAuthority {
                chunk,
                chunk_data,
                priority,
            } => {
                self.last_request_priority.remove(&chunk);
                match self.chunk_state.get_mut(&chunk) {
                    None | Some(ChunkState::UnloadPending) => {
                        // We already walked away while waiting for authority; relinquish immediately
                        // rather than becoming a ghost authority.
                        self.emit_msg(
                            Destination::Host,
                            WorldNetMessage::RelinquishAuthority {
                                chunk,
                                chunk_data: None,
                                world_num: self.world_num,
                            },
                        );
                        return;
                    }
                    Some(ChunkState::Authority { priority: pri, .. }) => {
                        // Already authority: preserve existing listeners instead of wiping them.
                        *pri = priority;
                    }
                    _ => {
                        self.chunk_state
                            .insert(chunk, ChunkState::authority(priority));
                    }
                }
                if let Some(chunk_data) = chunk_data {
                    self.inbound_model.apply_chunk_data(chunk, &chunk_data);
                    self.outbound_model
                        .apply_chunk_data_silent(chunk, &chunk_data);
                    self.pending_noita_apply
                        .insert(chunk, (self.next_apply_epoch, self.current_update));
                } else {
                    self.emit_msg(
                        Destination::Host,
                        WorldNetMessage::UpdateStorage {
                            chunk,
                            chunk_data: self.outbound_model.get_chunk_data(chunk),
                            world_num: self.world_num,
                            priority: None,
                        },
                    )
                }
            }
            WorldNetMessage::UpdateStorage {
                chunk,
                chunk_data,
                world_num,
                priority,
            } => {
                if !self.is_host {
                    warn!("{} sent UpdateStorage to not-host.", source);
                    return;
                }
                if world_num != self.world_num {
                    return;
                }
                if let Some(p) = priority {
                    // Response to a deferred-explosion GetChunk. Another peer may have
                    // already claimed authority while GetChunk was in flight, so check
                    // authority_map before updating storage or granting authority.
                    if let Some(&(authority, _)) = self.authority_map.get(&chunk)
                        && authority != source
                    {
                        self.emit_msg(
                            Destination::Peer(source),
                            WorldNetMessage::AuthorityAlreadyTaken { chunk, authority },
                        );
                        return;
                    }
                    if let Some(chunk_data) = chunk_data {
                        let _ = self.tx.send((chunk, chunk_data.clone()));
                        self.chunk_storage.insert(chunk, chunk_data);
                        self.chunk_generator.entry(chunk).or_insert(Some(source));
                        self.cut_through_world_explosion_chunk(chunk);
                        self.emit_got_authority(chunk, source, p);
                    } else {
                        warn!(
                            "{source} sent GetChunk reply without chunk data; granting authority without cutting"
                        );
                        self.chunk_generator.entry(chunk).or_insert(Some(source));
                        self.authority_map.insert(chunk, (source, p));
                        let existing = self.chunk_storage.get(&chunk).cloned();
                        self.emit_msg(
                            Destination::Peer(source),
                            WorldNetMessage::GotAuthority {
                                chunk,
                                chunk_data: existing,
                                priority: p,
                            },
                        );
                    }
                } else if let Some(chunk_data) = chunk_data {
                    let _ = self.tx.send((chunk, chunk_data.clone()));
                    self.chunk_storage.insert(chunk, chunk_data);
                    self.chunk_generator.entry(chunk).or_insert(Some(source));
                }
            }
            WorldNetMessage::RelinquishAuthority {
                chunk,
                chunk_data,
                world_num,
            } => {
                if !self.is_host {
                    warn!("{} sent RelinquishAuthority to not-host.", source);
                    return;
                }
                if world_num != self.world_num {
                    return;
                }
                if let Some(state) = self.authority_map.get(&chunk)
                    && state.0 != source
                {
                    debug!(
                        "{source} sent RelinquishAuthority for {chunk:?}, but isn't currently an authority"
                    );
                    return;
                }
                let had_authority = self.authority_map.remove(&chunk).is_some();
                if let Some(chunk_data) = chunk_data {
                    let _ = self.tx.send((chunk, chunk_data.clone()));
                    self.chunk_storage.insert(chunk, chunk_data);
                }
                if had_authority {
                    self.emit_msg(
                        Destination::Broadcast,
                        WorldNetMessage::ListenAuthorityRelinquished { chunk },
                    );
                }
            }
            WorldNetMessage::UnloadChunk { chunk } => {
                if matches!(
                    self.chunk_state.get(&chunk),
                    Some(
                        ChunkState::WaitingForAuthority
                            | ChunkState::Listening { .. }
                            | ChunkState::WantToGetAuth { .. }
                    )
                ) {
                    self.chunk_state.insert(chunk, ChunkState::UnloadPending {});
                }
            }

            WorldNetMessage::AuthorityAlreadyTaken { chunk, authority } => {
                self.last_request_priority.remove(&chunk);
                if matches!(
                    self.chunk_state.get(&chunk),
                    None | Some(ChunkState::UnloadPending)
                ) {
                    return;
                }
                self.emit_msg(
                    Destination::Peer(authority),
                    WorldNetMessage::ListenRequest { chunk },
                );
            }
            WorldNetMessage::ListenRequest { chunk } => {
                let Some(ChunkState::Authority {
                    listeners,
                    priority,
                    ..
                }) = self.chunk_state.get_mut(&chunk)
                else {
                    self.emit_msg(
                        Destination::Peer(source),
                        WorldNetMessage::UnloadChunk { chunk },
                    );
                    //warn!("Can't listen for {chunk:?} - not an authority");
                    return;
                };
                listeners.insert(source);
                let chunk_data = self.outbound_model.get_chunk_data(chunk);
                let priority = *priority;
                self.emit_msg(
                    Destination::Peer(source),
                    WorldNetMessage::ListenInitialResponse {
                        chunk,
                        chunk_data,
                        priority,
                    },
                );
            }
            WorldNetMessage::ListenStopRequest { chunk } => {
                let Some(ChunkState::Authority { listeners, .. }) =
                    self.chunk_state.get_mut(&chunk)
                else {
                    //warn!("Can't stop listen for {chunk:?} - not an authority");
                    return;
                };
                listeners.remove(&source);
            }
            WorldNetMessage::ListenInitialResponse {
                chunk,
                chunk_data,
                priority,
            } => {
                if matches!(
                    self.chunk_state.get(&chunk),
                    None | Some(ChunkState::UnloadPending)
                ) {
                    self.emit_msg(
                        Destination::Peer(source),
                        WorldNetMessage::ListenStopRequest { chunk },
                    );
                    return;
                }
                self.chunk_state.insert(
                    chunk,
                    ChunkState::Listening {
                        authority: source,
                        priority,
                    },
                );
                if let Some(chunk_data) = chunk_data {
                    self.inbound_model.apply_chunk_data(chunk, &chunk_data);
                    self.listener_drift_since.remove(&chunk);
                } else {
                    warn!(
                        "Initial listen response has None chunk_data. It's generally supposed to have some."
                    );
                }
            }
            WorldNetMessage::ListenUpdate {
                delta,
                priority,
                take_auth,
            } => {
                match self.chunk_state.get_mut(&delta.chunk_coord) {
                    Some(ChunkState::Listening { priority: pri, .. }) => {
                        *pri = priority;
                        if take_auth {
                            self.emit_msg(
                                Destination::Peer(source),
                                WorldNetMessage::LoseAuthority {
                                    chunk: delta.chunk_coord,
                                    new_priority: priority,
                                    new_authority: source,
                                },
                            );
                        }
                    }
                    Some(ChunkState::WantToGetAuth {
                        authority,
                        my_priority,
                        ..
                    }) => {
                        let authority = *authority;
                        let my_priority = *my_priority;
                        if priority > my_priority {
                            if take_auth {
                                self.last_request_priority
                                    .insert(delta.chunk_coord, my_priority);
                                let rq = WorldNetMessage::RequestAuthority {
                                    chunk: delta.chunk_coord,
                                    priority: my_priority,
                                    can_wait: false,
                                };
                                self.emit_msg(Destination::Host, rq);
                                self.chunk_state
                                    .insert(delta.chunk_coord, ChunkState::WaitingForAuthority);
                            }
                        } else {
                            let cs = ChunkState::Listening {
                                authority,
                                priority,
                            };
                            self.chunk_state.insert(delta.chunk_coord, cs);
                        }
                    }
                    _ if take_auth => {
                        self.emit_msg(
                            Destination::Peer(source),
                            WorldNetMessage::LoseAuthority {
                                chunk: delta.chunk_coord,
                                new_priority: priority,
                                new_authority: source,
                            },
                        );
                    }
                    _ => return,
                }
                self.inbound_model.apply_chunk_delta(&delta);
                self.listener_drift_since.remove(&delta.chunk_coord);
                self.is_storage_recent.remove(&delta.chunk_coord);
            }
            WorldNetMessage::ChunkPacket { chunkpacket } => {
                for (delta, priority) in chunkpacket {
                    match self.chunk_state.get_mut(&delta.chunk_coord) {
                        Some(ChunkState::Listening { priority: pri, .. }) => {
                            *pri = priority;
                        }
                        Some(ChunkState::WantToGetAuth {
                            authority,
                            my_priority,
                            ..
                        }) => {
                            if priority <= *my_priority {
                                let cs = ChunkState::Listening {
                                    authority: *authority,
                                    priority,
                                };
                                self.chunk_state.insert(delta.chunk_coord, cs);
                            }
                        }
                        _ => continue,
                    }
                    self.inbound_model.apply_chunk_delta(&delta);
                    self.listener_drift_since.remove(&delta.chunk_coord);
                    self.is_storage_recent.remove(&delta.chunk_coord);
                }
            }
            WorldNetMessage::ListenAuthorityRelinquished { chunk } => {
                // Only listeners should react to a relinquish broadcast; overwriting
                // Authority/WaitingForAuthority/Transfer would silently drop ownership
                // while Host's authority_map still points to us.
                let new_state = match self.chunk_state.get(&chunk) {
                    Some(ChunkState::Listening { priority, .. }) => {
                        if self.should_kill_chunk(chunk) {
                            Some(ChunkState::UnloadPending)
                        } else {
                            Some(ChunkState::RequestAuthority {
                                priority: *priority,
                                can_wait: true,
                            })
                        }
                    }
                    Some(ChunkState::WantToGetAuth { my_priority, .. }) => {
                        if self.should_kill_chunk(chunk) {
                            Some(ChunkState::UnloadPending)
                        } else {
                            Some(ChunkState::RequestAuthority {
                                priority: *my_priority,
                                can_wait: true,
                            })
                        }
                    }
                    _ => None,
                };
                if let Some(state) = new_state {
                    self.chunk_state.insert(chunk, state);
                }
            }
            WorldNetMessage::GetAuthorityFrom {
                chunk,
                current_authority,
            } => {
                if !matches!(
                    self.chunk_state.get(&chunk),
                    None | Some(ChunkState::UnloadPending)
                ) {
                    debug!("Will request authority transfer");
                    self.chunk_state.insert(
                        chunk,
                        ChunkState::Transfer {
                            from: current_authority,
                        },
                    );
                    self.emit_msg(
                        Destination::Peer(current_authority),
                        WorldNetMessage::RequestAuthorityTransfer { chunk },
                    );
                } else {
                    self.emit_msg(
                        Destination::Host,
                        WorldNetMessage::RelinquishAuthority {
                            chunk,
                            chunk_data: None,
                            world_num: self.world_num,
                        },
                    );
                }
            }
            WorldNetMessage::RequestAuthorityTransfer { chunk } => {
                debug!("Got a request for authority transfer");
                if let Some(ChunkState::Authority { listeners, .. }) = self.chunk_state.get(&chunk)
                {
                    let mut transferred_listeners = listeners.clone();
                    transferred_listeners.remove(&source);
                    let stay_listening = !self.should_kill_chunk(chunk);
                    if stay_listening {
                        transferred_listeners.insert(self.my_peer_id);
                    }
                    let chunk_data = self.outbound_model.get_chunk_data(chunk);
                    self.emit_msg(
                        Destination::Peer(source),
                        WorldNetMessage::TransferOk {
                            chunk,
                            chunk_data: chunk_data.clone(),
                            listeners: transferred_listeners,
                        },
                    );
                    if stay_listening {
                        // Seed inbound_model with the chunk we just handed off so
                        // subsequent deltas from the new authority apply on top of the
                        // current terrain rather than an older pre-authority copy.
                        if let Some(ref data) = chunk_data {
                            self.inbound_model.apply_chunk_data_silent(chunk, data);
                        }
                        self.listener_drift_since.remove(&chunk);
                        self.chunk_state.insert(
                            chunk,
                            ChunkState::Listening {
                                authority: source,
                                priority: 0,
                            },
                        );
                    } else {
                        self.chunk_state.insert(chunk, ChunkState::UnloadPending);
                    }
                    self.emit_msg(
                        Destination::Host,
                        WorldNetMessage::UpdateStorage {
                            chunk,
                            chunk_data,
                            world_num: self.world_num,
                            priority: None,
                        },
                    );
                } else {
                    self.emit_msg(
                        Destination::Peer(source),
                        WorldNetMessage::TransferFailed { chunk },
                    );
                }
            }
            WorldNetMessage::TransferOk {
                chunk,
                chunk_data,
                mut listeners,
            } => {
                debug!("Transfer ok");
                listeners.remove(&self.my_peer_id);
                if matches!(
                    self.chunk_state.get(&chunk),
                    None | Some(ChunkState::UnloadPending)
                ) {
                    self.last_request_priority.remove(&chunk);
                    self.emit_msg(
                        Destination::Host,
                        WorldNetMessage::RelinquishAuthority {
                            chunk,
                            chunk_data,
                            world_num: self.world_num,
                        },
                    );
                    return;
                }
                if let Some(chunk_data) = chunk_data {
                    self.inbound_model.apply_chunk_data(chunk, &chunk_data);
                    self.outbound_model
                        .apply_chunk_data_silent(chunk, &chunk_data);
                    self.pending_noita_apply
                        .insert(chunk, (self.next_apply_epoch, self.current_update));
                }
                for listener in listeners.iter() {
                    self.emit_msg(
                        Destination::Peer(*listener),
                        WorldNetMessage::NotifyNewAuthority { chunk },
                    );
                }
                self.chunk_state.insert(
                    chunk,
                    ChunkState::Authority {
                        listeners,
                        priority: self.last_request_priority.remove(&chunk).unwrap_or(0),
                        new_authority: None,
                        sent_take_auth: false,
                    },
                );
            }
            WorldNetMessage::TransferFailed { chunk } => {
                debug!("Transfer failed, requesting authority normally");
                let priority = self.last_request_priority(chunk);
                self.chunk_state.insert(
                    chunk,
                    ChunkState::RequestAuthority {
                        priority,
                        can_wait: true,
                    },
                );
                self.emit_msg(
                    Destination::Host,
                    WorldNetMessage::RelinquishAuthority {
                        chunk,
                        chunk_data: None,
                        world_num: self.world_num,
                    },
                );
            }
            WorldNetMessage::NotifyNewAuthority { chunk } => {
                debug!("Notified of new authority");
                match self.chunk_state.get_mut(&chunk) {
                    Some(ChunkState::Listening { authority, .. })
                    | Some(ChunkState::WantToGetAuth { authority, .. }) => {
                        *authority = source;
                    }
                    _ => {
                        debug!("Got notified of new authority, but not a listener");
                    }
                }
            }
        }
    }

    /// Should be called when player disconnects.
    /// This frees up any authority that player had.
    pub(crate) fn handle_peer_left(&mut self, source: OmniPeerId) {
        let mut to_rerequest = Vec::new();
        let mut aborted_transfers = Vec::new();
        for (c, chunk) in self.chunk_state.iter_mut() {
            match chunk {
                ChunkState::RequestAuthority { .. } => {}
                ChunkState::WaitingForAuthority => {}
                ChunkState::Listening {
                    authority,
                    priority,
                } => {
                    if authority == &source {
                        to_rerequest.push((*c, *priority))
                    }
                }
                ChunkState::Authority {
                    listeners,
                    new_authority,
                    sent_take_auth,
                    ..
                } => {
                    if new_authority.map(|(p, _)| p == source).unwrap_or(false) {
                        *new_authority = None;
                        *sent_take_auth = false;
                    }
                    listeners.retain(|p| p != &source);
                }
                ChunkState::UnloadPending => {}
                ChunkState::Transfer { from } => {
                    if from == &source {
                        aborted_transfers.push(*c);
                    }
                }
                ChunkState::WantToGetAuth {
                    authority,
                    my_priority,
                    ..
                } => {
                    if authority == &source {
                        to_rerequest.push((*c, *my_priority))
                    }
                }
            }
        }
        for (c, priority) in to_rerequest {
            self.listener_drift_since.remove(&c);
            self.pending_state_since.remove(&c);
            if self.should_kill_chunk(c) {
                self.chunk_state.remove(&c);
                self.inbound_model.forget_chunk(c);
                self.outbound_model.forget_chunk(c);
            } else {
                self.chunk_state.insert(
                    c,
                    ChunkState::RequestAuthority {
                        priority,
                        can_wait: true,
                    },
                );
            }
        }
        for c in aborted_transfers {
            self.pending_state_since.remove(&c);
            let priority = self.last_request_priority(c);
            self.chunk_state.insert(
                c,
                ChunkState::RequestAuthority {
                    priority,
                    can_wait: true,
                },
            );
            self.emit_msg(
                Destination::Host,
                WorldNetMessage::RelinquishAuthority {
                    chunk: c,
                    chunk_data: None,
                    world_num: self.world_num,
                },
            );
        }
        if !self.is_host {
            return;
        }
        let mut pending_messages = Vec::new();

        for (&chunk, peer) in self.authority_map.iter() {
            if peer.0 == source {
                info!("Removing authority from disconnected peer: {chunk:?}");
                pending_messages.push(WorldNetMessage::ListenAuthorityRelinquished { chunk });
            }
        }
        self.authority_map.retain(|_, peer| peer.0 != source);

        for message in pending_messages {
            self.emit_msg(Destination::Broadcast, message)
        }
    }

    pub(crate) fn cut_through_world(&mut self, x: i32, y_min: i32, y_max: i32, radius: i32) {
        let max_wiggle = 5;
        let interval = 300.0;

        let min_cx = (x - radius - max_wiggle).div_euclid(CHUNK_SIZE as i32);
        let max_cx = (x + radius + max_wiggle).div_euclid(CHUNK_SIZE as i32);
        let max_cy = y_max.div_euclid(CHUNK_SIZE as i32);
        let min_cy = y_min.div_euclid(CHUNK_SIZE as i32);
        let start = x - radius;
        let end = x + radius;

        let air_pixel = Pixel {
            flags: PixelFlags::Normal,
            material: 0,
        };
        let chunk_storage: Vec<(ChunkCoord, ChunkData)> = self
            .chunk_storage
            .clone()
            .into_par_iter()
            .filter(|(coord, _)| {
                min_cx <= coord.0 && max_cx >= coord.0 && coord.1 <= max_cy && coord.1 >= min_cy
            })
            .map(|(chunk_coord, chunk_encoded)| {
                let chunk_start_x = chunk_coord.0 * CHUNK_SIZE as i32;
                let chunk_end_x = chunk_start_x + CHUNK_SIZE as i32;
                let chunk_start_y = chunk_coord.1 * CHUNK_SIZE as i32;
                let mut chunk = Chunk::default();
                chunk_encoded.apply_to_chunk(&mut chunk);
                for in_chunk_y in 0..(CHUNK_SIZE as i32) {
                    let global_y = in_chunk_y + chunk_start_y;
                    let wiggle = -(global_y as f32 / interval * TAU).cos() * max_wiggle as f32;
                    let wiggle = wiggle.round() as i32;
                    let in_chunk_x_range = ((start + wiggle).clamp(chunk_start_x, chunk_end_x)
                        - chunk_start_x)
                        ..((end + wiggle).clamp(chunk_start_x, chunk_end_x) - chunk_start_x);
                    for in_chunk_x in in_chunk_x_range {
                        chunk.set_pixel(
                            (in_chunk_y as usize) * CHUNK_SIZE + (in_chunk_x as usize),
                            air_pixel,
                        );
                    }
                }
                (chunk_coord, chunk.to_chunk_data())
            })
            .collect();
        for entry in chunk_storage.into_iter() {
            self.chunk_storage.insert(entry.0, entry.1);
        }
    }
    pub(crate) fn cut_through_world_line(
        &mut self,
        x: i32,
        y: i32,
        lx: i32,
        ly: i32,
        r: i32,
        chance: u8,
    ) {
        if chance == 0 {
            return;
        }
        let (min_cx, max_cx) = if x < lx {
            (
                (x - r).div_euclid(CHUNK_SIZE as i32),
                (lx + r).div_euclid(CHUNK_SIZE as i32),
            )
        } else {
            (
                (lx - r).div_euclid(CHUNK_SIZE as i32),
                (x + r).div_euclid(CHUNK_SIZE as i32),
            )
        };
        let (min_cy, max_cy) = if y < ly {
            (
                (y - r).div_euclid(CHUNK_SIZE as i32),
                (ly + r).div_euclid(CHUNK_SIZE as i32),
            )
        } else {
            (
                (ly - r).div_euclid(CHUNK_SIZE as i32),
                (y + r).div_euclid(CHUNK_SIZE as i32),
            )
        };

        let dmx = lx - x;
        let dmy = ly - y;
        if dmx == 0 && dmy == 0 {
            self.cut_through_world_circle(x, y, r, None, chance);
            return;
        }
        if dmx.abs() > 8 * 512 || dmy.abs() > 8 * 512 {
            warn!("unusually large cut, {} {} {} {} {}", x, y, lx, ly, r)
        }
        let dm2 = ((dmx.unsigned_abs() as u64 * dmx.unsigned_abs() as u64
            + dmy.unsigned_abs() as u64 * dmy.unsigned_abs() as u64) as f64)
            .recip();
        let air_pixel = Pixel {
            flags: PixelFlags::Normal,
            material: 0,
        };
        let close_check = max_cx == min_cx || max_cy == min_cy;
        let iter_check = [
            (x + r, y),
            (x - r, y),
            (x, y + r),
            (x, y - r),
            (lx + r, ly),
            (lx - r, ly),
            (lx, ly + r),
            (lx, ly - r),
        ]
        .into_iter();
        let r = r as u64 * r as u64;
        let chunk_storage: Vec<(ChunkCoord, ChunkData, bool)> = (min_cx..=max_cx)
            .into_par_iter()
            .flat_map(|chunk_x| {
                (min_cy..=max_cy)
                    .into_par_iter()
                    .map(move |chunk_y| (chunk_x, chunk_y))
            })
            .filter(|&(chunk_x, chunk_y)| {
                let chunk_start_x = chunk_x * CHUNK_SIZE as i32;
                let chunk_start_y = chunk_y * CHUNK_SIZE as i32;
                close_check
                    || [
                        (chunk_start_x, chunk_start_y),
                        (
                            chunk_start_x + CHUNK_SIZE as i32 - 1,
                            chunk_start_y + CHUNK_SIZE as i32 - 1,
                        ),
                        (chunk_start_x + CHUNK_SIZE as i32 - 1, chunk_start_y),
                        (chunk_start_x, chunk_start_y + CHUNK_SIZE as i32 - 1),
                    ]
                    .iter()
                    .any(|(cx, cy)| {
                        let dcx = cx - x;
                        let dcy = cy - y;
                        let m = ((dcx.unsigned_abs() as u64 * dmx.unsigned_abs() as u64
                            + dcy.unsigned_abs() as u64 * dmy.unsigned_abs() as u64)
                            as f64
                            * dm2)
                            .clamp(0.0, 1.0);
                        let dx = dcx.abs_diff((m * dmx as f64) as i32) as u64;
                        let dy = dcy.abs_diff((m * dmy as f64) as i32) as u64;
                        dx * dx + dy * dy <= r
                    })
                    || {
                        let (end_x, end_y) = (
                            chunk_start_x + CHUNK_SIZE as i32 - 1,
                            chunk_start_y + CHUNK_SIZE as i32 - 1,
                        );
                        iter_check.clone().any(|(x, y)| {
                            end_x >= x && x >= chunk_start_x && end_y >= y && y >= chunk_start_y
                        })
                    }
            })
            .filter_map(|(chunk_x, chunk_y)| {
                let chunk_start_x = chunk_x * CHUNK_SIZE as i32;
                let chunk_start_y = chunk_y * CHUNK_SIZE as i32;
                let mut chunk = Chunk::default();
                let coord = ChunkCoord(chunk_x, chunk_y);
                let mut del = false;
                let mut no_info = false;
                if self.is_storage_recent.contains(&coord) {
                    if let Some(chunk_encoded) = self.chunk_storage.get(&coord) {
                        chunk_encoded.apply_to_chunk(&mut chunk)
                    }
                } else if let Some(chunk_encoded) = self
                    .outbound_model
                    .get_chunk_data(coord)
                    .or(self.inbound_model.get_chunk_data(coord))
                {
                    del = true;
                    chunk_encoded.apply_to_chunk(&mut chunk);
                } else if let Some(chunk_encoded) = self.chunk_storage.get(&coord) {
                    chunk_encoded.apply_to_chunk(&mut chunk)
                } else if !self.nice_terraforming {
                    return None;
                } else {
                    no_info = true;
                }
                let mut changed = false;
                let mut rng = rng();
                for icx in 0..CHUNK_SIZE as i32 {
                    let cx = chunk_start_x + icx;
                    let dcx = cx - x;
                    let dx2 = dcx.unsigned_abs() as u64 * dmx.unsigned_abs() as u64;
                    for icy in 0..CHUNK_SIZE as i32 {
                        let cy = chunk_start_y + icy;
                        let dcy = cy - y;
                        let m = ((dx2 + dcy.unsigned_abs() as u64 * dmy.unsigned_abs() as u64)
                            as f64
                            * dm2)
                            .clamp(0.0, 1.0);
                        let dx = dcx.abs_diff((m * dmx as f64) as i32) as u64;
                        let dy = dcy.abs_diff((m * dmy as f64) as i32) as u64;
                        if dx * dx + dy * dy <= r {
                            let px = icy as usize * CHUNK_SIZE + icx as usize;
                            if (no_info
                                || chunk.pixel(px).flags == PixelFlags::Unknown
                                || self
                                    .materials
                                    .get(&chunk.pixel(px).material)
                                    .map(|(_, _, cell, _)| cell.can_remove(true, false))
                                    .unwrap_or(true))
                                && (chance == 100
                                    || rng.random_bool((chance as f64 / 100.0).clamp(0.0, 1.0)))
                            {
                                changed = true;
                                chunk.set_pixel(px, air_pixel);
                            }
                        }
                    }
                }
                if changed {
                    Some((coord, chunk.to_chunk_data(), del))
                } else {
                    None
                }
            })
            .collect();
        for entry in chunk_storage.into_iter() {
            self.chunk_storage.insert(entry.0, entry.1);
            if entry.2 {
                self.is_storage_recent.insert(entry.0);
            }
        }
    }
    pub(crate) fn cut_through_world_circle(
        &mut self,
        x: i32,
        y: i32,
        r: i32,
        mat: Option<u16>,
        chance: u8,
    ) {
        if chance == 0 {
            return;
        }
        let (min_cx, max_cx) = (
            (x - r).div_euclid(CHUNK_SIZE as i32),
            (x + r).div_euclid(CHUNK_SIZE as i32),
        );
        let (min_cy, max_cy) = (
            (y - r).div_euclid(CHUNK_SIZE as i32),
            (y + r).div_euclid(CHUNK_SIZE as i32),
        );
        let air_pixel = Pixel {
            flags: PixelFlags::Normal,
            material: mat.unwrap_or(0),
        };
        let (chunkx, chunky) = (
            x.div_euclid(CHUNK_SIZE as i32),
            y.div_euclid(CHUNK_SIZE as i32),
        );
        let do_continue = mat.unwrap_or(0) != 0;
        let rs = r as u64 * r as u64;
        let chunk_storage: Vec<(ChunkCoord, ChunkData, bool)> = (min_cx..=max_cx)
            .into_par_iter()
            .flat_map(|chunk_x| {
                (min_cy..=max_cy)
                    .into_par_iter()
                    .map(move |chunk_y| (chunk_x, chunk_y))
            })
            .filter(|&(chunk_x, chunk_y)| {
                r <= CHUNK_SIZE as i32 || min_dist(x, y, chunkx, chunky, chunk_x, chunk_y) <= rs
            })
            .filter_map(|(chunk_x, chunk_y)| {
                let coord = ChunkCoord(chunk_x, chunk_y);
                let chunk_start_x = chunk_x * CHUNK_SIZE as i32;
                let chunk_start_y = chunk_y * CHUNK_SIZE as i32;
                let mut chunk = Chunk::default();
                let mut del = false;
                let mut no_info = false;
                if self.is_storage_recent.contains(&coord) {
                    if let Some(chunk_encoded) = self.chunk_storage.get(&coord) {
                        chunk_encoded.apply_to_chunk(&mut chunk)
                    }
                } else if let Some(chunk_encoded) = self
                    .outbound_model
                    .get_chunk_data(coord)
                    .or(self.inbound_model.get_chunk_data(coord))
                {
                    del = true;
                    chunk_encoded.apply_to_chunk(&mut chunk);
                } else if let Some(chunk_encoded) = self.chunk_storage.get(&coord) {
                    chunk_encoded.apply_to_chunk(&mut chunk)
                } else if do_continue || !self.nice_terraforming {
                    return None;
                } else {
                    no_info = true;
                }
                let mut changed = false;
                let mut rng = rng();
                for icx in 0..CHUNK_SIZE as i32 {
                    let cx = chunk_start_x + icx;
                    let dx = cx.abs_diff(x) as u64;
                    let dd = dx * dx;
                    for icy in 0..CHUNK_SIZE as i32 {
                        let cy = chunk_start_y + icy;
                        let dy = cy.abs_diff(y) as u64;
                        if dd + dy * dy <= rs {
                            let px = icy as usize * CHUNK_SIZE + icx as usize;
                            if (no_info
                                || chunk.pixel(px).flags == PixelFlags::Unknown
                                || self
                                    .materials
                                    .get(&chunk.pixel(px).material)
                                    .map(|(_, _, cell, _)| cell.can_remove(true, false))
                                    .unwrap_or(true))
                                && (chance == 100
                                    || rng.random_bool((chance as f64 / 100.0).clamp(0.0, 1.0)))
                            {
                                changed = true;
                                chunk.set_pixel(px, air_pixel);
                            }
                        }
                    }
                }
                if changed {
                    Some((coord, chunk.to_chunk_data(), del))
                } else {
                    None
                }
            })
            .collect();
        for entry in chunk_storage.into_iter() {
            self.chunk_storage.insert(entry.0, entry.1);
            if entry.2 {
                self.is_storage_recent.insert(entry.0);
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::type_complexity)]
    fn do_ray(
        &self,
        mut x: i32,
        mut y: i32,
        end_x: i32,
        end_y: i32,
        mut ray: u64,
        d: u32,
        mult: f32,
    ) -> (Option<(i32, i32)>, u64, Option<ChunkCoord>) {
        //Bresenham's line algorithm
        let dx = (end_x - x).abs();
        let dy = (end_y - y).abs();
        if (dx == 0 && dy == 0) || ray == 0 {
            return (None, 0, None);
        }
        let sx = if x < end_x { 1 } else { -1 };
        let sy = if y < end_y { 1 } else { -1 };
        let mut err = if dx > dy { dx } else { -dy } / 2;
        let mut e2;
        let mut working_chunk = Chunk::default();
        let mut last_co = ChunkCoord(
            x.div_euclid(CHUNK_SIZE as i32),
            y.div_euclid(CHUNK_SIZE as i32),
        );
        if self.is_storage_recent.contains(&last_co) {
            if let Some(c) = self.chunk_storage.get(&last_co) {
                c.apply_to_chunk(&mut working_chunk);
            } else {
                return (None, 0, None);
            }
        } else if let Some(c) = self
            .outbound_model
            .get_chunk_data(last_co)
            .or(self.inbound_model.get_chunk_data(last_co))
        {
            c.apply_to_chunk(&mut working_chunk);
        } else if let Some(c) = self.chunk_storage.get(&last_co) {
            c.apply_to_chunk(&mut working_chunk);
        } else {
            return (None, ray, None);
        };
        let mut last_coord = None;
        let mut ret = 0;
        while x != end_x || y != end_y {
            if ret == 0 {
                let co = ChunkCoord(
                    x.div_euclid(CHUNK_SIZE as i32),
                    y.div_euclid(CHUNK_SIZE as i32),
                );
                if co != last_co {
                    if self.is_storage_recent.contains(&co) {
                        if let Some(c) = self.chunk_storage.get(&co) {
                            c.apply_to_chunk(&mut working_chunk);
                        } else {
                            return (None, 0, None);
                        }
                    } else if let Some(c) = self
                        .outbound_model
                        .get_chunk_data(co)
                        .or(self.inbound_model.get_chunk_data(co))
                    {
                        c.apply_to_chunk(&mut working_chunk)
                    } else if let Some(c) = self.chunk_storage.get(&co) {
                        c.apply_to_chunk(&mut working_chunk)
                    } else {
                        ret = 17;
                        continue;
                    };
                    last_co = co;
                }
                let icx = x.rem_euclid(CHUNK_SIZE as i32);
                let icy = y.rem_euclid(CHUNK_SIZE as i32);
                let px = icy as usize * CHUNK_SIZE + icx as usize;
                let pixel = working_chunk.pixel(px);
                if let Some(stats) = self.materials.get(&pixel.material) {
                    let h = (stats.1 as f64 * mult as f64) as u64;
                    if stats.0 > d || ray < h {
                        return (last_coord, 0, None);
                    }
                    ray = ray.saturating_sub(h);
                }
                last_coord = Some((x, y));
            } else if ret != 1 {
                ret -= 1;
            } else {
                return (Some((x, y)), ray, Some(last_co));
            }

            e2 = err;
            if e2 > -dx {
                err -= dy;
                x += sx;
            }
            if e2 < dy {
                err += dx;
                y += sy;
            }
        }
        (Some((x, y)), 0, None)
    }

    #[allow(clippy::type_complexity)]
    fn interior_iter(&self, ex: ExplosionData) -> (Vec<ExRet>, Vec<u64>) {
        let ExplosionData {
            x,
            y,
            r,
            d,
            ray,
            hole,
            liquid,
            mat,
            prob,
        } = ex;
        let rays = get_ray(r);
        let t = TAU / rays as f32;
        let results: Vec<(u64, u64, Option<ChunkCoord>)> = (0..rays)
            .into_par_iter()
            .map(|n| {
                let theta = t * (n as f32 + 0.5);
                let end_x = x + (r as f64 * theta.cos() as f64) as i32;
                let end_y = y + (r as f64 * theta.sin() as f64) as i32;
                let mult = (((theta + TAU / 8.0) % (TAU / 4.0)) - TAU / 8.0)
                    .cos()
                    .recip();
                let (u, v, c) = self.do_ray(x, y, end_x, end_y, ray, d, mult);
                (
                    if let Some((ex, ey)) = u {
                        let dx = ex.abs_diff(x) as u64;
                        let dy = ey.abs_diff(y) as u64;
                        if dx != 0 || dy != 0 {
                            dx * dx + dy * dy
                        } else {
                            0
                        }
                    } else {
                        0
                    },
                    v,
                    c,
                )
            })
            .collect();
        let lst = results.iter().map(|(_, b, _)| *b).collect();
        (
            self.cut_through_world_explosion_list(
                x, y, d, rays, results, hole, liquid, mat, prob, r,
            ),
            lst,
        )
    }

    #[allow(clippy::type_complexity)]
    pub(crate) fn cut_through_world_explosion(&mut self, exp: Vec<ExplosionData>) {
        let resres: Vec<((Vec<ExRet>, Vec<u64>), ExplosionData)> = exp
            .into_par_iter()
            .map(|ex| (self.interior_iter(ex), ex))
            .collect();
        for ((chunks, raydata), ex) in resres {
            let m = self.explosion_heap.len();
            self.explosion_heap.push(ex);
            let mut data = FxHashMap::default();
            let mut exists = false;
            for entry in chunks {
                if let Some(entry) = entry.loaded {
                    if entry.3 {
                        self.chunk_storage.insert(entry.0, entry.1);
                    } else {
                        self.chunk_storage
                            .entry(entry.0)
                            .and_modify(|c| c.apply_delta(entry.1));
                    }
                    if entry.2 {
                        self.is_storage_recent.insert(entry.0);
                    }
                }
                if let Some((coord, rays)) = entry.unloaded
                    && self.nice_terraforming
                {
                    exists = true;
                    let lst = rays
                        .iter()
                        .filter_map(|i| {
                            if raydata[*i] == 0 {
                                None
                            } else if let Some(n) = data.get(i) {
                                Some(*n)
                            } else {
                                let n = self.explosion_data.len();
                                self.explosion_data
                                    .push((m, *i, ExTarget::Ray(raydata[*i]), 0));
                                data.insert(*i, n);
                                Some(n)
                            }
                        })
                        .collect::<Vec<usize>>();
                    if !lst.is_empty() {
                        self.explosion_pointer.entry(coord).or_default().extend(lst)
                    }
                }
            }
            if !exists {
                self.explosion_heap.pop();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cut_through_world_explosion_list(
        &self,
        x: i32,
        y: i32,
        d: u32,
        rays: u64,
        list: Vec<(u64, u64, Option<ChunkCoord>)>,
        hole: bool,
        liquid: bool,
        mat: Pixel,
        prob: u8,
        r: u64,
    ) -> Vec<ExRet> {
        let rads = list.iter().map(|(a, _, _)| *a).collect::<Vec<u64>>();
        let rs = *rads.iter().max().unwrap_or(&0);
        if r == 0 {
            return Vec::new();
        }
        let (min_cx, max_cx) = (
            (x - r as i32).div_euclid(CHUNK_SIZE as i32),
            (x + r as i32).div_euclid(CHUNK_SIZE as i32),
        );
        let (min_cy, max_cy) = (
            (y - r as i32).div_euclid(CHUNK_SIZE as i32),
            (y + r as i32).div_euclid(CHUNK_SIZE as i32),
        );
        let air_pixel = Pixel {
            flags: PixelFlags::Normal,
            material: 0,
        };
        let (chunkx, chunky) = (
            x.div_euclid(CHUNK_SIZE as i32),
            y.div_euclid(CHUNK_SIZE as i32),
        );
        fn is_contained(sx: i32, sy: i32, ix: i32, iy: i32, cx: i32, cy: i32) -> bool {
            if ix == cx && iy == cy {
                false
            } else {
                let a = if ix > sx { cx >= ix } else { cx <= ix };
                let b = if iy > sy { cy >= iy } else { cy <= iy };
                a && b
            }
        }
        (min_cx..=max_cx)
            .into_par_iter()
            .flat_map(|chunk_x| {
                (min_cy..=max_cy)
                    .into_par_iter()
                    .map(move |chunk_y| (chunk_x, chunk_y))
            })
            .filter_map(|(chunk_x, chunk_y)| {
                let coord = ChunkCoord(chunk_x, chunk_y);
                let storage = if let Some(s) = self.chunk_storage.get(&coord) {
                    s
                } else if !self.nice_terraforming
                    || min_dist(x, y, chunkx, chunky, chunk_x, chunk_y) > r * r
                {
                    return None;
                } else {
                    let lst: Vec<usize> = if (chunkx, chunky) == (chunk_x, chunk_y) {
                        (0..list.len()).collect()
                    } else {
                        let (i, j) = find_rays(x, y, chunkx, chunky, chunk_x, chunk_y, rays);
                        list.iter()
                            .enumerate()
                            .filter_map(|(n, (_, r, _))| {
                                if (i..=j).contains(&n) && r != &0 {
                                    Some(n)
                                } else {
                                    None
                                }
                            })
                            .collect()
                    };
                    return if lst.is_empty() {
                        None
                    } else {
                        Some(ExRet {
                            loaded: None,
                            unloaded: Some((coord, lst)),
                        })
                    };
                };
                if !should_process_chunk(chunk_x, chunk_y, x, y, r, &rads, chunkx, chunky, rays, rs)
                {
                    return if !self.nice_terraforming {
                        None
                    } else {
                        let (i, j) = find_rays(x, y, chunkx, chunky, chunk_x, chunk_y, rays);
                        let lst: Vec<usize> = list
                            .iter()
                            .enumerate()
                            .filter_map(|(n, (_, r, _))| {
                                if (i..=j).contains(&n) && r != &0 {
                                    Some(n)
                                } else {
                                    None
                                }
                            })
                            .collect();
                        if lst.is_empty() {
                            None
                        } else {
                            Some(ExRet {
                                loaded: None,
                                unloaded: Some((coord, lst)),
                            })
                        }
                    };
                }
                let unloaded = if self.nice_terraforming && (chunkx, chunky) != (chunk_x, chunk_y) {
                    let (i, j) = find_rays(x, y, chunkx, chunky, chunk_x, chunk_y, rays);
                    let lst: Vec<usize> = list
                        .iter()
                        .enumerate()
                        .filter_map(|(n, (_, r, c))| {
                            if let Some(c) = c {
                                if (i..=j).contains(&n)
                                    && r != &0
                                    && is_contained(chunkx, chunky, c.0, c.1, chunk_x, chunk_y)
                                {
                                    Some(n)
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        })
                        .collect();
                    if lst.is_empty() {
                        None
                    } else {
                        Some((coord, lst))
                    }
                } else {
                    None
                };
                let mut chunk = Chunk::default();
                let mut chunk_delta = Chunk::default();
                let mut del = false;
                if self.is_storage_recent.contains(&coord) {
                    storage.apply_to_chunk(&mut chunk);
                } else if let Some(chunk_encoded) = self
                    .outbound_model
                    .get_chunk_data(coord)
                    .or(self.inbound_model.get_chunk_data(coord))
                {
                    del = true;
                    chunk_encoded.apply_to_chunk(&mut chunk);
                } else {
                    storage.apply_to_chunk(&mut chunk);
                }
                let chunk_start_x = chunk_x * CHUNK_SIZE as i32;
                let chunk_start_y = chunk_y * CHUNK_SIZE as i32;
                let mut all = true;
                let mut none = true;
                let mut rng = rng();
                let atan: Vec<f32> = compute_atans(chunk_start_x, chunk_start_y, rays as f32, x, y);
                for icx in 0..CHUNK_SIZE as i32 {
                    let cx = chunk_start_x + icx;
                    let dx = cx.abs_diff(x) as u64;
                    let dd = dx * dx;
                    for icy in 0..CHUNK_SIZE as i32 {
                        let cy = chunk_start_y + icy;
                        let dy = cy.abs_diff(y) as u64;
                        let px = icy as usize * CHUNK_SIZE + icx as usize;
                        if (dx == 0 && dy == 0) || {
                            let i = (atan[px] % rays as f32) as usize;
                            dd + dy * dy <= list[i].0
                        } {
                            if self
                                .materials
                                .get(&chunk.pixel(px).material)
                                .map(|(dur, _, cell, _)| *dur <= d && cell.can_remove(hole, liquid))
                                .unwrap_or(true)
                            {
                                if prob != 0
                                    && (prob == 100
                                        || rng.random_bool((prob as f64 / 100.0).clamp(0.0, 1.0)))
                                {
                                    chunk_delta.set_pixel(px, mat);
                                } else {
                                    chunk_delta.set_pixel(px, air_pixel);
                                }
                                none = false;
                            } else {
                                all = false
                            }
                        } else {
                            all = false
                        }
                    }
                }
                if none {
                    unloaded.map(|unloaded| ExRet {
                        loaded: None,
                        unloaded: Some(unloaded),
                    })
                } else {
                    Some(ExRet {
                        loaded: Some((coord, chunk_delta.to_chunk_data(), del, all)),
                        unloaded,
                    })
                }
            })
            .collect()
    }

    #[allow(clippy::type_complexity)]
    fn interior_iter_chunk(
        &self,
        ex: ExplosionData,
        data: (usize, usize, ExTarget, u64),
        chunk: ChunkCoord,
        a: f32,
    ) -> Option<(Option<u64>, ExTarget, u64)> {
        let ExplosionData {
            x,
            y,
            mut r,
            d,
            ray: _,
            hole: _,
            liquid: _,
            mat: _,
            prob: _,
        } = ex;
        let rays = get_ray(r);
        if let ExTarget::Radius(p) = data.2 {
            r = p
        } else if let ExTarget::RayRad((_, p)) = data.2 {
            r = p
        }
        if r == 0 {
            return None;
        }
        let t = TAU / rays as f32;
        let theta = t * (data.1 as f32 + a);
        let end_x = x + (r as f64 * theta.cos() as f64) as i32;
        let end_y = y + (r as f64 * theta.sin() as f64) as i32;
        let mult = (((theta + TAU / 8.0) % (TAU / 4.0)) - TAU / 8.0)
            .cos()
            .recip();
        if let Some((enx, eny, ur, dd)) =
            self.do_ray_chunk(x, y, end_x, end_y, data.2, d, mult, chunk, data.3, r)
        {
            let dx = enx.abs_diff(x) as u64;
            let dy = eny.abs_diff(y) as u64;
            if dx != 0 || dy != 0 {
                Some((Some(dx * dx + dy * dy), ur, dd))
            } else {
                Some((None, ur, dd))
            }
        } else if a != 0.5 || (end_x.abs_diff(x) == 0 && end_y.abs_diff(y) == 0) {
            None
        } else {
            self.interior_iter_chunk(ex, data, chunk, 1.0)
                .or(self.interior_iter_chunk(ex, data, chunk, 0.0))
                .or(self.interior_iter_chunk(ex, data, chunk, 0.75))
                .or(self.interior_iter_chunk(ex, data, chunk, 0.25))
                .or(Some((None, data.2, 0)))
        }
    }

    #[allow(clippy::type_complexity)]
    pub(crate) fn cut_through_world_explosion_chunk(&mut self, chunk: ChunkCoord) {
        let exp: Vec<(usize, (usize, usize, ExTarget, u64))> = self
            .explosion_pointer
            .remove(&chunk)
            .unwrap_or_default()
            .iter()
            .map(|i| (*i, self.explosion_data[*i]))
            .collect();
        let data: Vec<(usize, Option<(Option<u64>, ExTarget, u64)>)> = exp
            .into_par_iter()
            .map(|ex| {
                (
                    ex.0,
                    self.interior_iter_chunk(self.explosion_heap[ex.1.0], ex.1, chunk, 0.5),
                )
            })
            .collect();
        let ch = self.explosion_chunk(&data, chunk);
        if let Some(ch) = ch {
            if ch.1 {
                self.chunk_storage.insert(chunk, ch.0);
            } else {
                self.chunk_storage
                    .entry(chunk)
                    .and_modify(|c| c.apply_delta(ch.0));
            }
            self.is_storage_recent.insert(chunk);
        }
        for (i, ch) in data {
            if let Some((_, u, dd)) = ch {
                self.explosion_data[i].2 = u;
                if dd > self.explosion_data[i].3 {
                    self.explosion_data[i].3 = dd
                }
            } else {
                self.explosion_data[i].2 = ExTarget::Radius(0)
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::type_complexity)]
    pub(crate) fn explosion_chunk(
        &self,
        data: &[(usize, Option<(Option<u64>, ExTarget, u64)>)],
        coord: ChunkCoord,
    ) -> Option<(ChunkData, bool)> {
        let data: Vec<(usize, usize, u64)> = data
            .iter()
            .filter_map(|(i, a)| {
                if let Some(a) = a {
                    if let Some(b) = a.0 {
                        let ex = self.explosion_data[*i];
                        Some((ex.0, ex.1, b))
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .collect();
        let mut grouped: HashMap<usize, Vec<(usize, u64)>> = HashMap::new();
        for (key, a, b) in data {
            grouped.entry(key).or_default().push((a, b));
        }
        let data: Vec<(usize, Vec<(usize, u64)>)> = grouped.into_iter().collect();
        let air_pixel = Pixel {
            flags: PixelFlags::Normal,
            material: 0,
        };
        let mut chunk = Chunk::default();
        let mut chunk_delta = Chunk::default();
        self.chunk_storage.get(&coord)?.apply_to_chunk(&mut chunk);
        let chunk_start_x = coord.0 * CHUNK_SIZE as i32;
        let chunk_start_y = coord.1 * CHUNK_SIZE as i32;
        let mut all = true;
        let mut none = true;
        let mut rng = rng();
        let data: Vec<(usize, &Vec<(usize, u64)>, Vec<f32>)> = data
            .iter()
            .map(|(i, data)| {
                let ex = self.explosion_heap[*i];
                let ExplosionData {
                    x,
                    y,
                    r,
                    d: _,
                    ray: _,
                    hole: _,
                    liquid: _,
                    mat: _,
                    prob: _,
                } = ex;
                let rays = get_ray(r);
                (
                    *i,
                    data,
                    compute_atans(chunk_start_x, chunk_start_y, rays as f32, x, y),
                )
            })
            .collect();
        for icx in 0..CHUNK_SIZE as i32 {
            let cx = chunk_start_x + icx;
            'up: for icy in 0..CHUNK_SIZE as i32 {
                let cy = chunk_start_y + icy;
                let px = icy as usize * CHUNK_SIZE + icx as usize;
                for (i, data, atan) in &data {
                    let ex = self.explosion_heap[*i];
                    let ExplosionData {
                        x,
                        y,
                        r,
                        d,
                        ray: _,
                        hole,
                        liquid,
                        mat,
                        prob,
                    } = ex;
                    let dx = cx.abs_diff(x) as u64;
                    let dy = cy.abs_diff(y) as u64;
                    if ((dx == 0 && dy == 0) || {
                        let rays = get_ray(r);
                        let j = (atan[px] % rays as f32) as usize;
                        let dd = dx * dx + dy * dy;
                        data.iter().any(|(i, r)| j == *i && dd <= *r)
                    }) && self
                        .materials
                        .get(&chunk.pixel(px).material)
                        .map(|(dur, _, cell, _)| *dur <= d && cell.can_remove(hole, liquid))
                        .unwrap_or(true)
                    {
                        if prob != 0
                            && (prob == 100
                                || rng.random_bool((prob as f64 / 100.0).clamp(0.0, 1.0)))
                        {
                            chunk_delta.set_pixel(px, mat);
                        } else {
                            chunk_delta.set_pixel(px, air_pixel);
                        }
                        none = false;
                        continue 'up;
                    }
                }
                all = false
            }
        }
        if none {
            None
        } else {
            Some((chunk_delta.to_chunk_data(), all))
        }
    }
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::type_complexity)]
    fn do_ray_chunk(
        &self,
        stx: i32,
        sty: i32,
        end_x: i32,
        end_y: i32,
        rayn: ExTarget,
        d: u32,
        mult: f32,
        chunk: ChunkCoord,
        sd: u64,
        r: u64,
    ) -> Option<(i32, i32, ExTarget, u64)> {
        //Bresenham's line algorithm
        if r == 0
            || min_dist(
                stx,
                sty,
                stx.div_euclid(CHUNK_SIZE as i32),
                sty.div_euclid(CHUNK_SIZE as i32),
                chunk.0,
                chunk.1,
            ) > r * r
        {
            return None;
        }
        let mut ray = match rayn {
            ExTarget::Ray(ray) => ray,
            ExTarget::Radius(_) => u64::MAX,
            ExTarget::RayRad((ray, _)) => ray,
        };
        if ray == 0 {
            return None;
        }
        let mut x = stx;
        let mut y = sty;
        let dx = end_x.abs_diff(x) as i32;
        let dy = end_y.abs_diff(y) as i32;
        if (dx == 0 && dy == 0) || ray == 0 {
            return None;
        }
        let sx = if x < end_x { 1 } else { -1 };
        let sy = if y < end_y { 1 } else { -1 };
        let mut err = if dx > dy { dx } else { -dy } / 2;
        let mut e2;
        let mut working_chunk = Chunk::default();
        self.chunk_storage
            .get(&chunk)?
            .apply_to_chunk(&mut working_chunk);
        let mut count = 0;
        let mut avg = 0;
        let mut count2 = 0;
        let mut last_dd = None;
        while x != end_x || y != end_y {
            let co = ChunkCoord(
                x.div_euclid(CHUNK_SIZE as i32),
                y.div_euclid(CHUNK_SIZE as i32),
            );
            if co == chunk {
                let dx = stx.abs_diff(x) as u64;
                let dy = sty.abs_diff(y) as u64;
                let dd = dx * dx + dy * dy;
                if sd < dd {
                    let icx = x.rem_euclid(CHUNK_SIZE as i32);
                    let icy = y.rem_euclid(CHUNK_SIZE as i32);
                    let px = icy as usize * CHUNK_SIZE + icx as usize;
                    let pixel = working_chunk.pixel(px);
                    if let Some(stats) = self.materials.get(&pixel.material) {
                        let h = (stats.1 as f64 * mult as f64) as u64;
                        avg += h;
                        count2 += 1;
                        if stats.0 > d || ray < h + ((count * avg) / count2) {
                            let nr = (dx as f64).hypot(dy as f64) as u64;
                            return if count2 == 1 {
                                Some((0, 0, ExTarget::RayRad((ray, nr)), 0))
                            } else {
                                Some((x, y, ExTarget::Radius(nr), dd))
                            };
                        };
                        ray = ray.saturating_sub(h);
                    }
                }
                last_dd = Some(dd)
            } else if let Some(dd) = last_dd {
                return if let ExTarget::Ray(_) = rayn {
                    Some((
                        i32::MAX / 4,
                        i32::MAX / 4,
                        ExTarget::Ray(ray.saturating_sub((count * avg) / count2.max(1))),
                        dd,
                    ))
                } else if let ExTarget::RayRad((_, r)) = rayn {
                    Some((
                        i32::MAX / 4,
                        i32::MAX / 4,
                        ExTarget::RayRad((ray.saturating_sub((count * avg) / count2.max(1)), r)),
                        dd,
                    ))
                } else {
                    Some((i32::MAX / 4, i32::MAX / 4, rayn, dd))
                };
            } else if !self.chunk_storage.contains_key(&co) {
                let dx = stx.abs_diff(x) as u64;
                let dy = sty.abs_diff(y) as u64;
                let dd = dx * dx + dy * dy;
                if sd < dd {
                    count += 1
                }
            }
            e2 = err;
            if e2 > -dx {
                err -= dy;
                x += sx;
            }
            if e2 < dy {
                err += dx;
                y += sy;
            }
        }
        if let Some(dd) = last_dd {
            if let ExTarget::Ray(_) = rayn {
                Some((
                    x,
                    y,
                    ExTarget::Ray(ray.saturating_sub((count * avg) / count2.max(1))),
                    dd,
                ))
            } else if let ExTarget::RayRad((_, r)) = rayn {
                Some((
                    x,
                    y,
                    ExTarget::RayRad((ray.saturating_sub((count * avg) / count2.max(1)), r)),
                    dd,
                ))
            } else {
                Some((x, y, rayn, dd))
            }
        } else {
            None
        }
    }

    #[cfg(test)]
    pub(crate) fn _create_image(&self, image: &mut image::GrayImage, w: u32) {
        let mut working_chunk = Chunk::default();
        let mut last_co = ChunkCoord(i32::MIN, i32::MIN);
        for (i, px) in image.pixels_mut().enumerate() {
            let x = i % w as usize;
            let x = x as i32 - (w as i32 / 2);
            let y = i / w as usize;
            let y = y as i32 - (w as i32 / 2);
            let coord = ChunkCoord(
                x.div_euclid(CHUNK_SIZE as i32),
                y.div_euclid(CHUNK_SIZE as i32),
            );
            let icx = x.rem_euclid(CHUNK_SIZE as i32);
            let icy = y.rem_euclid(CHUNK_SIZE as i32);
            if last_co != coord {
                if let Some(c) = self.outbound_model.get_chunk_data(coord) {
                    c.apply_to_chunk(&mut working_chunk)
                } else if let Some(c) = self.chunk_storage.get(&coord) {
                    c.apply_to_chunk(&mut working_chunk)
                }
                last_co = coord
            }
            let p = icy as usize * CHUNK_SIZE + icx as usize;
            *px = image::Luma([
                ((working_chunk.pixel(p).material * 255) as usize / self.materials.len()) as u8
            ])
        }
    }
}
fn create_image(chunk: ChunkData, materials: &FxHashMap<u16, u32>) -> RgbaImage {
    let mut working_chunk = Chunk::default();
    chunk.apply_to_chunk(&mut working_chunk);
    let w = 128;
    let mut image = RgbaImage::new(w as u32, w as u32);
    for (i, px) in image.pixels_mut().enumerate() {
        let x = i % w as usize;
        let y = i / w as usize;
        let p = y * CHUNK_SIZE + x;
        let m = working_chunk.pixel(p);
        if m.flags != PixelFlags::Unknown
            && let Some(c) = materials.get(&m.material)
        {
            let a = (c >> 24) & 0xFFu32;
            let r = (c >> 16) & 0xFFu32;
            let g = (c >> 8) & 0xFFu32;
            let b = c & 0xFF;
            *px = image::Rgba([r as u8, g as u8, b as u8, a as u8])
        }
    }
    image
}
#[allow(clippy::too_many_arguments)]
fn should_process_chunk(
    chunk_x: i32,
    chunk_y: i32,
    x: i32,
    y: i32,
    r: u64,
    list: &[u64],
    chunkx: i32,
    chunky: i32,
    rays: u64,
    rs: u64,
) -> bool {
    r <= CHUNK_SIZE as u64 || (chunkx, chunky) == (chunk_x, chunk_y) || {
        {
            let d = min_dist(x, y, chunkx, chunky, chunk_x, chunk_y);
            d <= rs && {
                let (i, j) = find_rays(x, y, chunkx, chunky, chunk_x, chunk_y, rays);
                let r = list[i..=j].iter().max().unwrap_or(&0);
                d <= *r
            }
        }
    }
}
impl Drop for WorldManager {
    fn drop(&mut self) {
        if self.is_host {
            self.save_state.save(&self.chunk_storage);
            info!("Saved chunk data");
        }
    }
}
impl SaveStateEntry for FxHashMap<ChunkCoord, ChunkData> {
    const FILENAME: &'static str = "world_chunks";
}
pub(crate) struct ExRet {
    loaded: Option<(ChunkCoord, ChunkData, bool, bool)>,
    unloaded: Option<(ChunkCoord, Vec<usize>)>,
}
fn find_rays(
    x: i32,
    y: i32,
    chunkx: i32,
    chunky: i32,
    chunk_x: i32,
    chunk_y: i32,
    rays: u64,
) -> (usize, usize) {
    let (adj_x1, adj_x2) = (
        chunk_x * CHUNK_SIZE as i32,
        (chunk_x + 1) * CHUNK_SIZE as i32 - 1,
    );
    let (adj_y1, adj_y2) = if (chunk_x < chunkx) == (chunk_y < chunky) {
        (
            (chunk_y + 1) * CHUNK_SIZE as i32 - 1,
            chunk_y * CHUNK_SIZE as i32,
        )
    } else {
        (
            chunk_y * CHUNK_SIZE as i32,
            (chunk_y + 1) * CHUNK_SIZE as i32 - 1,
        )
    };
    let adj_dx = adj_x1 - x;
    let adj_dy = adj_y1 - y;
    let i =
        ((rays as f32 * (1.0 + (adj_dy as f32).atan2(adj_dx as f32) / TAU)) % rays as f32) as usize;
    let adj_dx = adj_x2 - x;
    let adj_dy = adj_y2 - y;
    let j =
        ((rays as f32 * (1.0 + (adj_dy as f32).atan2(adj_dx as f32) / TAU)) % rays as f32) as usize;
    (i.min(j), j.max(i))
}
fn min_dist(x: i32, y: i32, chunkx: i32, chunky: i32, chunk_x: i32, chunk_y: i32) -> u64 {
    let close_x = match chunkx.cmp(&chunk_x) {
        cmp::Ordering::Equal => x,
        cmp::Ordering::Greater => (chunk_x + 1) * CHUNK_SIZE as i32 - 1,
        cmp::Ordering::Less => chunk_x * CHUNK_SIZE as i32,
    };
    let close_y = match chunky.cmp(&chunk_y) {
        cmp::Ordering::Equal => y,
        cmp::Ordering::Greater => (chunk_y + 1) * CHUNK_SIZE as i32 - 1,
        cmp::Ordering::Less => chunk_y * CHUNK_SIZE as i32,
    };
    let dx = close_x.abs_diff(x) as u64;
    let dy = close_y.abs_diff(y) as u64;
    dx * dx + dy * dy
}
fn compute_atans(
    chunk_start_x: i32,
    chunk_start_y: i32,
    rays: f32,
    x_offset: i32,
    y_offset: i32,
) -> Vec<f32> {
    let mut result = Vec::with_capacity(CHUNK_SIZE * CHUNK_SIZE);
    for icy in 0..CHUNK_SIZE as i32 {
        let dy = chunk_start_y + icy - y_offset;
        let y = f32x8::splat(dy as f32);
        for icx in (0..CHUNK_SIZE as i32).step_by(8) {
            let dx = chunk_start_x + icx - x_offset;
            let x = f32x8::from([
                dx as f32,
                (dx + 1) as f32,
                (dx + 2) as f32,
                (dx + 3) as f32,
                (dx + 4) as f32,
                (dx + 5) as f32,
                (dx + 6) as f32,
                (dx + 7) as f32,
            ]);
            let atan_values = rays * (1.0 + y.atan2(x) / TAU);
            result.extend_from_slice(&atan_values.to_array());
        }
    }
    result
}
fn get_ray(r: u64) -> u64 {
    let c = r.saturating_mul(15708) / 10000; // tau/4
    (c - c % 8).clamp(1 << 4, 1 << 11)
}
/*#[cfg(test)]
#[test]
#[serial]
fn test_explosion_img() {
    let (mut world, _, _, _, _) = WorldManager::new(
        true,
        OmniPeerId(0),
        SaveState::new("/tmp/ew_tmp_save".parse().unwrap()),
    );
    world
        .materials
        .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid)));
    world
        .materials
        .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static)));
    world
        .materials
        .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static)));
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);
    let w = 48;
    for i in -w..w {
        for j in -w..w {
            if (-4..=-3).contains(&i) && (-4..=4).contains(&j) {
                //world.outbound_model.apply_chunk_data(ChunkCoord(i, j), &_brickwork.clone());
                world
                    .chunk_storage
                    .insert(ChunkCoord(i, j), _brickwork.clone());
            } else {
                world.chunk_storage.insert(ChunkCoord(i, j), _dirt.clone());
            }
        }
    }
    let pixels = (w * 2 * CHUNK_SIZE as i32) as u32;
    //let mut img = image::GrayImage::new(pixels, pixels);
    //world._create_image(&mut img, pixels);
    //img.save("/tmp/ew_tmp_save/img1.png").unwrap();

    let timer = std::time::Instant::now();
    world.cut_through_world_explosion(vec![
        ExplosionData::new(
            2 * CHUNK_SIZE as i32,
            -2 * CHUNK_SIZE as i32,
            1048,
            12,
            10_000_000,
            true,
            true,
            1,
            4,
        ),
        ExplosionData::new(
            -2 * CHUNK_SIZE as i32,
            2 * CHUNK_SIZE as i32,
            1048,
            12,
            10_000_000,
            true,
            true,
            1,
            4,
        ),
        ExplosionData::new(
            -4 * CHUNK_SIZE as i32,
            2 * CHUNK_SIZE as i32,
            1048,
            12,
            10_000_000,
            true,
            true,
            1,
            4,
        ),
        ExplosionData::new(
            -5 * CHUNK_SIZE as i32,
            -2 * CHUNK_SIZE as i32,
            1048,
            12,
            10_000_000,
            true,
            true,
            1,
            4,
        ),
        ExplosionData::new(
            -42 * CHUNK_SIZE as i32,
            -42 * CHUNK_SIZE as i32,
            1048,
            12,
            10_000_000,
            true,
            true,
            1,
            4,
        ),
    ]);
    println!("total img micros {}", timer.elapsed().as_micros());

    let mut img = image::GrayImage::new(pixels, pixels);
    world._create_image(&mut img, pixels);
    img.save("/tmp/ew_tmp_save/img_ex.png").unwrap();
}
#[cfg(test)]
#[test]
#[serial]
fn test_explosion_img_big() {
    let (mut world, _, _, _, _) = WorldManager::new(
        true,
        OmniPeerId(0),
        SaveState::new("/tmp/ew_tmp_save".parse().unwrap()),
    );
    world
        .materials
        .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid)));
    world
        .materials
        .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static)));
    world
        .materials
        .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static)));
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);
    let w = 20;
    for i in -w..w {
        for j in -w..w {
            if (-4..=-3).contains(&i) && (-4..=4).contains(&j) {
                //world.outbound_model.apply_chunk_data(ChunkCoord(i, j), &_brickwork.clone());
                world.chunk_storage.insert(ChunkCoord(i, j), _dirt.clone());
            } else {
                world.chunk_storage.insert(ChunkCoord(i, j), _dirt.clone());
            }
        }
    }
    //let mut img = image::GrayImage::new(pixels, pixels);
    //world._create_image(&mut img, pixels);
    //img.save("/tmp/ew_tmp_save/img1.png").unwrap();

    let timer = std::time::Instant::now();
    world.cut_through_world_explosion(vec![ExplosionData::new(
        0,
        0,
        4096,
        15,
        1_024_000_000,
        true,
        true,
        1,
        4,
    )]);
    let w = 48;
    let mut rng = rng();
    let mut iter = (-w..w)
        .flat_map(|i| (-w..w).map(|j| (i, j)).collect::<Vec<(i32, i32)>>())
        .collect::<Vec<(i32, i32)>>();
    iter.shuffle(&mut rng);
    for (i, j) in iter {
        let c = ChunkCoord(i, j);
        if let std::collections::hash_map::Entry::Vacant(e) = world.chunk_storage.entry(c) {
            e.insert(_brickwork.clone());
        }
        if world.explosion_pointer.contains_key(&c) {
            world.cut_through_world_explosion_chunk(c)
        }
    }
    println!("total img micros {}", timer.elapsed().as_micros());

    let pixels = (w * 2 * CHUNK_SIZE as i32) as u32;
    let mut img = image::GrayImage::new(pixels, pixels);
    world._create_image(&mut img, pixels);
    img.save("/tmp/ew_tmp_save/img_ex_bigger.png").unwrap();
}
#[cfg(test)]
#[test]
#[serial]
fn test_explosion_img_big_br() {
    let (mut world, _, _, _, _) = WorldManager::new(
        true,
        OmniPeerId(0),
        SaveState::new("/tmp/ew_tmp_save".parse().unwrap()),
    );
    world
        .materials
        .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid)));
    world
        .materials
        .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static)));
    world
        .materials
        .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static)));
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);
    let w = 20;
    for i in -w..w {
        for j in -w..w {
            if (4..=6).contains(&i) && (4..=6).contains(&j) {
                continue;
            }
            if (-4..=-3).contains(&i) && (-4..=4).contains(&j) {
                //world.outbound_model.apply_chunk_data(ChunkCoord(i, j), &_brickwork.clone());
                world.chunk_storage.insert(ChunkCoord(i, j), _dirt.clone());
            } else {
                world.chunk_storage.insert(ChunkCoord(i, j), _dirt.clone());
            }
        }
    }
    //let mut img = image::GrayImage::new(pixels, pixels);
    //world._create_image(&mut img, pixels);
    //img.save("/tmp/ew_tmp_save/img1.png").unwrap();

    let timer = std::time::Instant::now();
    world.cut_through_world_explosion(vec![ExplosionData::new(
        0,
        0,
        4096,
        15,
        256_000_000,
        true,
        true,
        1,
        4,
    )]);
    let w = 48;
    let mut rng = rng();
    let mut iter = (-w..w)
        .flat_map(|i| (-w..w).map(|j| (i, j)).collect::<Vec<(i32, i32)>>())
        .collect::<Vec<(i32, i32)>>();
    iter.shuffle(&mut rng);
    for (i, j) in iter {
        let c = ChunkCoord(i, j);
        if let std::collections::hash_map::Entry::Vacant(e) = world.chunk_storage.entry(c) {
            e.insert(if rng.random_bool(0.2) {
                _brickwork.clone()
            } else {
                _dirt.clone()
            });
        }
        if world.explosion_pointer.contains_key(&c) {
            world.cut_through_world_explosion_chunk(c)
        }
    }
    println!("total img micros {}", timer.elapsed().as_micros());

    let pixels = (w * 2 * CHUNK_SIZE as i32) as u32;
    let mut img = image::GrayImage::new(pixels, pixels);
    world._create_image(&mut img, pixels);
    img.save("/tmp/ew_tmp_save/img_ex_bigger_br.png").unwrap();
}
#[cfg(test)]
#[test]
#[serial]
fn test_explosion_img_big_empty() {
    let (mut world, _, _, _, _) = WorldManager::new(
        true,
        OmniPeerId(0),
        SaveState::new("/tmp/ew_tmp_save".parse().unwrap()),
    );
    world
        .materials
        .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid)));
    world
        .materials
        .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static)));
    world
        .materials
        .insert(2, (14, 2_000, CellType::Liquid(LiquidType::Static)));
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);

    let timer = std::time::Instant::now();
    world.cut_through_world_explosion(vec![ExplosionData::new(
        0,
        0,
        4096,
        15,
        2_000_000_000,
        true,
        true,
        1,
        4,
    )]);
    let w = 48;
    let mut rng = rng();
    let mut iter = (-w..w)
        .flat_map(|i| (-w..w).map(|j| (i, j)).collect::<Vec<(i32, i32)>>())
        .collect::<Vec<(i32, i32)>>();
    iter.shuffle(&mut rng);
    for (i, j) in iter {
        let c = ChunkCoord(i, j);
        if let std::collections::hash_map::Entry::Vacant(e) = world.chunk_storage.entry(c) {
            e.insert(if rng.random_bool(0.2) {
                _brickwork.clone()
            } else {
                _dirt.clone()
            });
        }
        if world.explosion_pointer.contains_key(&c) {
            world.cut_through_world_explosion_chunk(c)
        }
    }
    println!("total img micros {}", timer.elapsed().as_micros());

    let pixels = (w * 2 * CHUNK_SIZE as i32) as u32;
    let mut img = image::GrayImage::new(pixels, pixels);
    world._create_image(&mut img, pixels);
    img.save("/tmp/ew_tmp_save/img_ex_big.png").unwrap();
}
#[cfg(test)]
#[test]
#[serial]
fn test_explosion_large() {
    let (mut world, _, _, _, _) = WorldManager::new(
        true,
        OmniPeerId(0),
        SaveState::new("/tmp/ew_tmp_save".parse().unwrap()),
    );
    world.nice_terraforming = false;
    world
        .materials
        .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid)));
    world
        .materials
        .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static)));
    world
        .materials
        .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static)));
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);
    let w = 1024;
    for i in -w..w {
        for j in -w..w {
            world.chunk_storage.insert(ChunkCoord(i, j), _dirt.clone());
        }
    }
    //let mut img = image::GrayImage::new(pixels, pixels);
    //world._create_image(&mut img, pixels);
    //img.save("/tmp/ew_tmp_save/img1.png").unwrap();

    let timer = std::time::Instant::now();
    world.cut_through_world_explosion(vec![ExplosionData::new(
        0,
        0,
        65536,
        15,
        2_000_000_000,
        true,
        true,
        1,
        4,
    )]);
    println!("total large ex milli {}", timer.elapsed().as_millis());
}
#[cfg(test)]
#[test]
#[serial]
fn test_cut_img() {
    let (mut world, _, _, _, _) = WorldManager::new(
        true,
        OmniPeerId(0),
        SaveState::new("/tmp/ew_tmp_save".parse().unwrap()),
    );
    world
        .materials
        .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid)));
    world
        .materials
        .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static)));
    world
        .materials
        .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static)));
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);
    let w = 48;
    for i in -w..w {
        for j in -w..w {
            if (-4..=-3).contains(&i) && (-4..=4).contains(&j) {
                //world.outbound_model.apply_chunk_data(ChunkCoord(i, j), &_brickwork.clone());
                world
                    .chunk_storage
                    .insert(ChunkCoord(i, j), _brickwork.clone());
            } else {
                world.chunk_storage.insert(ChunkCoord(i, j), _dirt.clone());
            }
        }
    }
    let pixels = (w * 2 * CHUNK_SIZE as i32) as u32;

    let timer = std::time::Instant::now();
    world.cut_through_world(0, i32::MIN, 0, 128);
    println!("total img micros {}", timer.elapsed().as_micros());

    let mut img = image::GrayImage::new(pixels, pixels);
    world._create_image(&mut img, pixels);
    img.save("/tmp/ew_tmp_save/img_cut.png").unwrap();
}
#[cfg(test)]
#[test]
#[serial]
fn test_line_img() {
    let (mut world, _, _, _, _) = WorldManager::new(
        true,
        OmniPeerId(0),
        SaveState::new("/tmp/ew_tmp_save".parse().unwrap()),
    );
    world
        .materials
        .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid)));
    world
        .materials
        .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static)));
    world
        .materials
        .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static)));
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);
    let w = 24;
    for i in -w..w {
        for j in -w..w {
            if (-4..=-3).contains(&i) && (-4..=4).contains(&j) {
                //world.outbound_model.apply_chunk_data(ChunkCoord(i, j), &_brickwork.clone());
                world
                    .chunk_storage
                    .insert(ChunkCoord(i, j), _brickwork.clone());
            } else {
                world.chunk_storage.insert(ChunkCoord(i, j), _dirt.clone());
            }
        }
    }

    let timer = std::time::Instant::now();
    world.cut_through_world_line(
        128 * -50,
        128 * -50 + 512,
        128 * 50,
        128 * 50 + 512,
        128,
        98,
    );
    for i in 0..64 {
        let sx = 128 * -50;
        let sy = 128 * 50 + 512;
        world.cut_through_world_line(
            sx + (i - 1) * 100,
            sy - (i - 1) * 100,
            sx + i * 100,
            sy - i * 100,
            128,
            98,
        );
    }
    world.cut_through_world_line(0, 0, 126, 64, 20, 50);
    world.cut_through_world_line(100, 0, 226, -164, 20, 0);
    world.cut_through_world_line(-100, 0, 26, 164, 20, 100);
    println!("total img micros {}", timer.elapsed().as_micros());

    let w = 48;
    for i in -w..w {
        for j in -w..w {
            if (-24..24).contains(&j) && (-24..24).contains(&i) {
                continue;
            }
            let c = ChunkCoord(i, j);
            if let Some(ch) = world.chunk_storage.get(&c) {
                world
                    .outbound_model
                    .apply_chunk_data(c, &_brickwork.clone());
                world.outbound_model.apply_chunk_data(c, ch);
                world
                    .chunk_storage
                    .insert(c, world.outbound_model.get_chunk_data(c).unwrap().clone());
                world.outbound_model.forget_chunk(c);
            } else {
                world.chunk_storage.insert(c, _brickwork.clone());
            }
        }
    }
    let pixels = (w * 2 * CHUNK_SIZE as i32) as u32;

    let mut img = image::GrayImage::new(pixels, pixels);
    world._create_image(&mut img, pixels);
    img.save("/tmp/ew_tmp_save/img_line.png").unwrap();
}
#[cfg(test)]
#[test]
#[serial]
fn test_circ_img() {
    let (mut world, _, _, _, _) = WorldManager::new(
        true,
        OmniPeerId(0),
        SaveState::new("/tmp/ew_tmp_save".parse().unwrap()),
    );
    world
        .materials
        .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid)));
    world
        .materials
        .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static)));
    world
        .materials
        .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static)));
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);
    let w = 48;
    for i in -w..w {
        for j in -w..w {
            if (-4..=-3).contains(&i) && (-4..=4).contains(&j) {
                //world.outbound_model.apply_chunk_data(ChunkCoord(i, j), &_brickwork.clone());
                world
                    .chunk_storage
                    .insert(ChunkCoord(i, j), _brickwork.clone());
            } else {
                world.chunk_storage.insert(ChunkCoord(i, j), _dirt.clone());
            }
        }
    }
    let pixels = (w * 2 * CHUNK_SIZE as i32) as u32;

    let timer = std::time::Instant::now();
    world.cut_through_world_circle(0, 0, 540, None, 80);
    println!("total img micros {}", timer.elapsed().as_micros());

    let mut img = image::GrayImage::new(pixels, pixels);
    world._create_image(&mut img, pixels);
    img.save("/tmp/ew_tmp_save/img_circ.png").unwrap();
}
#[cfg(test)]
#[test]
#[serial]
fn test_explosion_img_big_many() {
    let (mut world, _, _, _, _) = WorldManager::new(
        true,
        OmniPeerId(0),
        SaveState::new("/tmp/ew_tmp_save".parse().unwrap()),
    );
    world
        .materials
        .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid)));
    world
        .materials
        .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static)));
    world
        .materials
        .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static)));
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);
    let w = 20;
    for i in -w..w {
        for j in -w..w {
            if i != -10 {
                if (-4..=-3).contains(&i) && (-4..=4).contains(&j) {
                    //world.outbound_model.apply_chunk_data(ChunkCoord(i, j), &_brickwork.clone());
                    world.chunk_storage.insert(ChunkCoord(i, j), _dirt.clone());
                } else {
                    world.chunk_storage.insert(ChunkCoord(i, j), _dirt.clone());
                }
            }
        }
    }

    //let mut img = image::GrayImage::new(pixels, pixels);
    //world._create_image(&mut img, pixels);
    //img.save("/tmp/ew_tmp_save/img1.png").unwrap();

    let timer = std::time::Instant::now();
    world.cut_through_world_explosion(vec![
        ExplosionData::new(
            0,
            0,
            128,
            15,
            100_000_000,
            true,
            true,
            1,
            4,
        );
        16
    ]);
    world.cut_through_world_explosion(vec![
        ExplosionData::new(1000, 5000, 128, 15, 100_000_000, true, true, 1, 4),
        ExplosionData::new(-1000, -5000, 128, 15, 100_000_000, true, true, 1, 4),
    ]);
    world.cut_through_world_explosion(vec![
        ExplosionData::new(0, 0, 4096, 15, 256_000_000, true, true, 1, 4),
        ExplosionData::new(128 * 48, 128 * 48, 4096, 15, 256_000_000, true, true, 1, 4),
    ]);
    world.cut_through_world_explosion(
        (-48..48)
            .flat_map(|a| (-48..48).map(|b| (a, b)).collect::<Vec<(i32, i32)>>())
            .map(|(a, b)| {
                ExplosionData::new(a * 128, b * 128, 64, 15, 256_000_000, true, true, 1, 4)
            })
            .collect(),
    );
    let w = 48;
    let mut rng = rng();
    let mut iter = (-w..w)
        .flat_map(|i| (-w..w).map(|j| (i, j)).collect::<Vec<(i32, i32)>>())
        .collect::<Vec<(i32, i32)>>();
    iter.shuffle(&mut rng);
    for (i, j) in iter {
        let c = ChunkCoord(i, j);
        if let std::collections::hash_map::Entry::Vacant(e) = world.chunk_storage.entry(c) {
            e.insert(if rng.random_bool(0.2) {
                _brickwork.clone()
            } else {
                _dirt.clone()
            });
        }
        if world.explosion_pointer.contains_key(&c) {
            world.cut_through_world_explosion_chunk(c)
        }
    }
    println!("total img micros {}", timer.elapsed().as_micros());

    let pixels = (w * 2 * CHUNK_SIZE as i32) as u32;
    let mut img = image::GrayImage::new(pixels, pixels);
    world._create_image(&mut img, pixels);
    img.save("/tmp/ew_tmp_save/img_ex_bigger_test.png").unwrap();
}*/
#[cfg(test)]
use crate::net::LiquidType;
use crate::net::world::world_model::chunk::PixelFlags;
#[cfg(test)]
use rand::seq::SliceRandom;
#[cfg(test)]
use serial_test::serial;
#[cfg(test)]
#[test]
#[serial]
fn test_explosion_perf() {
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);

    let mut total = 0;
    let iters = 64;
    for _ in 0..iters {
        let (mut world, _, _, _, _) =
            WorldManager::new(true, OmniPeerId(0), SaveState::new("/tmp/ew_tmp_save"));
        world
            .materials
            .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid), 0));
        world
            .materials
            .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static), 0));
        world
            .materials
            .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static), 0));
        let w = 48;
        for i in -w..w {
            for j in -w..w {
                world
                    .chunk_storage
                    .insert(ChunkCoord(i, j), _brickwork.clone());
            }
        }
        let timer = std::time::Instant::now();
        world.cut_through_world_explosion(vec![
            ExplosionData::new(
                0,
                0,
                8,
                14,
                2_000_000_000,
                true,
                true,
                1,
                50
            );
            16
        ]);
        total += timer.elapsed().as_micros();
    }
    println!("total micros: {}", total / iters);
}
#[cfg(test)]
#[test]
#[serial]
fn test_explosion_perf_unloaded() {
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);

    let mut total = 0;
    let iters = 4;
    let mut n = 0;
    for _ in 0..iters {
        let (mut world, _, _, _, _) =
            WorldManager::new(true, OmniPeerId(0), SaveState::new("/tmp/ew_tmp_save"));
        world
            .materials
            .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid), 0));
        world
            .materials
            .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static), 0));
        world
            .materials
            .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static), 0));
        let w = 4;
        for i in -w..w {
            for j in -w..w {
                world
                    .chunk_storage
                    .insert(ChunkCoord(i, j), _brickwork.clone());
            }
        }
        world.cut_through_world_explosion(vec![ExplosionData::new(
            0,
            0,
            1024,
            14,
            2_000_000_000,
            true,
            true,
            1,
            50,
        )]);
        let w = 8;
        let mut rng = rng();
        let mut iter = (-w..w)
            .flat_map(|i| (-w..w).map(|j| (i, j)).collect::<Vec<(i32, i32)>>())
            .collect::<Vec<(i32, i32)>>();
        iter.shuffle(&mut rng);
        for (i, j) in iter {
            let c = ChunkCoord(i, j);
            if let std::collections::hash_map::Entry::Vacant(e) = world.chunk_storage.entry(c) {
                e.insert(if rng.random_bool(0.2) {
                    _brickwork.clone()
                } else {
                    _dirt.clone()
                });
            }
            if world.explosion_pointer.contains_key(&c) {
                let timer = std::time::Instant::now();
                world.cut_through_world_explosion_chunk(c);
                total += timer.elapsed().as_micros();
                n += 1;
            }
        }
    }
    println!("total micros: {}", total / n);
}
#[cfg(test)]
#[test]
#[serial]
fn test_explosion_perf_large() {
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);

    let mut total = 0;
    let iters = 16;
    for _ in 0..iters {
        let (mut world, _, _, _, _) =
            WorldManager::new(true, OmniPeerId(0), SaveState::new("/tmp/ew_tmp_save"));
        world
            .materials
            .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid), 0));
        world
            .materials
            .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static), 0));
        world
            .materials
            .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static), 0));
        let w = 48;
        for i in -w..w {
            for j in -w..w {
                world
                    .chunk_storage
                    .insert(ChunkCoord(i, j), _brickwork.clone());
            }
        }
        let timer = std::time::Instant::now();
        world.cut_through_world_explosion(vec![
            ExplosionData::new(
                0,
                0,
                380,
                14,
                2_000_000_000,
                true,
                true,
                1,
                50
            );
            4
        ]);
        total += timer.elapsed().as_micros();
    }
    println!("total micros: {}", total / iters);
}
#[cfg(test)]
#[test]
#[serial]
fn test_line_perf() {
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);

    let mut total = 0;
    let iters = 64;
    for _ in 0..iters {
        let (mut world, _, _, _, _) =
            WorldManager::new(true, OmniPeerId(0), SaveState::new("/tmp/ew_tmp_save"));
        world
            .materials
            .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid), 0));
        world
            .materials
            .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static), 0));
        world
            .materials
            .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static), 0));
        let w = 48;
        for i in -w..w {
            for j in -w..w {
                world
                    .chunk_storage
                    .insert(ChunkCoord(i, j), _brickwork.clone());
            }
        }
        let timer = std::time::Instant::now();
        world.cut_through_world_line(0, 0, 64, 64, 64, 50);
        total += timer.elapsed().as_micros();
    }
    println!("total micros: {}", total / iters);
}

#[cfg(test)]
#[test]
#[serial]
fn test_circle_perf() {
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);

    let mut total = 0;
    let iters = 64;
    for _ in 0..iters {
        let (mut world, _, _, _, _) =
            WorldManager::new(true, OmniPeerId(0), SaveState::new("/tmp/ew_tmp_save"));
        world
            .materials
            .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid), 0));
        world
            .materials
            .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static), 0));
        world
            .materials
            .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static), 0));
        let w = 48;
        for i in -w..w {
            for j in -w..w {
                world
                    .chunk_storage
                    .insert(ChunkCoord(i, j), _brickwork.clone());
            }
        }
        let timer = std::time::Instant::now();
        world.cut_through_world_circle(0, 0, 512, None, 80);
        total += timer.elapsed().as_micros();
    }
    println!("total micros: {}", total / iters);
}

#[cfg(test)]
#[test]
#[serial]
fn test_cut_perf() {
    let _dirt = ChunkData::new(1);
    let _brickwork = ChunkData::new(2);

    let mut total = 0;
    let iters = 64;
    for _ in 0..iters {
        let (mut world, _, _, _, _) =
            WorldManager::new(true, OmniPeerId(0), SaveState::new("/tmp/ew_tmp_save"));
        world
            .materials
            .insert(0, (0, 100, CellType::Liquid(LiquidType::Liquid), 0));
        world
            .materials
            .insert(1, (6, 2000, CellType::Liquid(LiquidType::Static), 0));
        world
            .materials
            .insert(2, (14, 1_000_000, CellType::Liquid(LiquidType::Static), 0));
        let w = 48;
        for i in -w..w {
            for j in -w..w {
                world
                    .chunk_storage
                    .insert(ChunkCoord(i, j), _brickwork.clone());
            }
        }
        let timer = std::time::Instant::now();
        world.cut_through_world(0, i32::MIN, i32::MAX, 128);
        total += timer.elapsed().as_micros();
    }
    println!("total micros: {}", total / iters);
}

#[cfg(test)]
mod state_machine_tests {
    use super::*;

    fn make_world(is_host: bool, peer_id: u64) -> WorldManager {
        let (world, _, _, _, _) = WorldManager::new(
            is_host,
            OmniPeerId(peer_id),
            SaveState::new("/tmp/ew_world_state_test_unused"),
        );
        world
    }

    #[test]
    fn add_end_updates_pos_even_without_dirty_chunks() {
        let mut world = make_world(false, 2);
        let chunk = ChunkCoord(10, 20);
        // Update position with no dirty chunks in outbound_model.
        world.add_end(0, &[10, 20, 10, 20, 0, 0]);
        assert_eq!(world.my_pos, (10, 20));
        assert_eq!(world.cam_pos, (10, 20));

        // WaitingForAuthority at (10, 20) must NOT be killed by should_kill.
        world
            .chunk_state
            .insert(chunk, ChunkState::WaitingForAuthority);
        world.update();
        assert_eq!(
            world.chunk_state.get(&chunk),
            Some(&ChunkState::WaitingForAuthority)
        );
    }

    #[test]
    fn listen_authority_relinquished_preserves_authority_and_re_requests_for_listener() {
        let mut auth_peer = make_world(false, 2);
        let mut listener_peer = make_world(false, 3);
        let chunk = ChunkCoord(0, 0);

        auth_peer.add_end(0, &[0, 0, 0, 0, 0, 0]);
        listener_peer.add_end(0, &[0, 0, 0, 0, 0, 0]);

        auth_peer
            .chunk_state
            .insert(chunk, ChunkState::authority(0));
        listener_peer.chunk_state.insert(
            chunk,
            ChunkState::Listening {
                authority: OmniPeerId(1),
                priority: 1,
            },
        );

        auth_peer.handle_msg(
            OmniPeerId(1),
            WorldNetMessage::ListenAuthorityRelinquished { chunk },
        );
        listener_peer.handle_msg(
            OmniPeerId(1),
            WorldNetMessage::ListenAuthorityRelinquished { chunk },
        );

        assert!(matches!(
            auth_peer.chunk_state.get(&chunk),
            Some(ChunkState::Authority { .. })
        ));
        assert_eq!(
            listener_peer.chunk_state.get(&chunk),
            Some(&ChunkState::RequestAuthority {
                priority: 1,
                can_wait: true,
            })
        );
    }

    #[test]
    fn transfer_recovers_when_previous_authority_disconnects() {
        let mut peer = make_world(false, 2);
        let old_auth = OmniPeerId(3);
        let chunk = ChunkCoord(5, 5);
        peer.add_end(0, &[5, 5, 5, 5, 0, 0]);
        peer.last_request_priority.insert(chunk, 0);
        peer.chunk_state
            .insert(chunk, ChunkState::Transfer { from: old_auth });

        peer.handle_peer_left(old_auth);

        assert_eq!(
            peer.chunk_state.get(&chunk),
            Some(&ChunkState::RequestAuthority {
                priority: 0,
                can_wait: true,
            })
        );
        let msgs = peer.get_emitted_msgs();
        assert!(msgs.iter().any(|m| matches!(
            (&m.dst, &m.msg),
            (
                Destination::Host,
                WorldNetMessage::RelinquishAuthority {
                    chunk: c,
                    chunk_data: None,
                    ..
                }
            ) if *c == chunk
        )));
    }

    #[test]
    fn transfer_ok_strips_self_from_listeners_and_does_not_dirty_outbound() {
        let mut peer = make_world(false, 2);
        let chunk = ChunkCoord(1, 2);
        peer.add_end(0, &[1, 2, 1, 2, 0, 0]);
        peer.last_request_priority.insert(chunk, 1);
        peer.chunk_state.insert(
            chunk,
            ChunkState::Transfer {
                from: OmniPeerId(3),
            },
        );
        let mut listeners = FxHashSet::default();
        listeners.insert(OmniPeerId(2));
        listeners.insert(OmniPeerId(4));

        peer.handle_msg(
            OmniPeerId(3),
            WorldNetMessage::TransferOk {
                chunk,
                chunk_data: Some(ChunkData::new(5)),
                listeners,
            },
        );

        assert!(peer.outbound_model.updated_chunks().is_empty());
        match peer.chunk_state.get(&chunk) {
            Some(ChunkState::Authority {
                listeners,
                priority,
                ..
            }) => {
                assert!(!listeners.contains(&OmniPeerId(2)));
                assert!(listeners.contains(&OmniPeerId(4)));
                assert_eq!(*priority, 1);
            }
            other => panic!("expected Authority, got {other:?}"),
        }
    }

    #[test]
    fn reset_clears_deferred_explosions_and_priorities() {
        let mut world = make_world(true, 1);
        world.explosion_pointer.insert(ChunkCoord(0, 0), vec![0]);
        world.last_request_priority.insert(ChunkCoord(0, 0), 0);
        world
            .chunk_generator
            .insert(ChunkCoord(0, 0), Some(OmniPeerId(1)));
        world.reset();
        assert!(world.explosion_pointer.is_empty());
        assert!(world.last_request_priority.is_empty());
        assert!(world.chunk_generator.is_empty());
    }

    #[test]
    fn stale_pre_snapshot_update_ignored_until_world_ack() {
        use super::world_model::encoding::{Header, PixelRun, RawPixel};

        let mut peer = make_world(false, 2);
        let chunk = ChunkCoord(1, 0);
        peer.add_end(0, &[1, 0, 1, 0, 0, 0]);
        peer.chunk_state
            .insert(chunk, ChunkState::WaitingForAuthority);

        // Host grants authority with Peer 1's snapshot (material 5 = e.g. wood wall).
        peer.handle_msg(
            OmniPeerId(1),
            WorldNetMessage::GotAuthority {
                chunk,
                chunk_data: Some(ChunkData::new(5)),
                priority: 0,
            },
        );
        let (updates, ack_epoch) = peer.get_noita_updates();
        assert_eq!(updates.len(), 1);
        let epoch = ack_epoch.expect("GotAuthority(Some) must request a world_ack epoch");

        // Before Noita echoes world_ack, an in-flight pre-snapshot frame with
        // Peer 2's divergent local terrain (material 9) must be ignored.
        let stale = NoitaWorldUpdate {
            header: Header {
                x: 128,
                y: 0,
                w: 127,
                h: 127,
                run_count: 1,
            },
            runs: vec![PixelRun {
                length: (CHUNK_SIZE * CHUNK_SIZE) as u32,
                data: RawPixel {
                    material: 9,
                    flags: 0,
                },
            }],
        };
        peer.add_update(stale);
        assert!(
            peer.outbound_model.updated_chunks().is_empty(),
            "stale pre-snapshot frame must not dirty outbound_model"
        );

        // Once Noita echoes world_ack, real local edits must flow normally.
        peer.handle_world_ack(epoch);
        let post_ack = NoitaWorldUpdate {
            header: Header {
                x: 128,
                y: 0,
                w: 127,
                h: 127,
                run_count: 1,
            },
            runs: vec![PixelRun {
                length: (CHUNK_SIZE * CHUNK_SIZE) as u32,
                data: RawPixel {
                    material: 7,
                    flags: 0,
                },
            }],
        };
        peer.add_update(post_ack);
        assert!(peer.outbound_model.updated_chunks().contains(&chunk));
    }

    #[test]
    fn resync_chunk_re_emits_full_inbound_snapshot() {
        let mut peer = make_world(false, 2);
        let chunk = ChunkCoord(0, 0);
        peer.add_end(0, &[0, 0, 0, 0, 0, 0]);
        peer.chunk_state
            .insert(chunk, ChunkState::WaitingForAuthority);
        peer.handle_msg(
            OmniPeerId(1),
            WorldNetMessage::ListenInitialResponse {
                chunk,
                chunk_data: Some(ChunkData::new(11)),
                priority: 0,
            },
        );
        let (first_updates, _) = peer.get_noita_updates();
        assert_eq!(first_updates.len(), 1);
        assert!(peer.get_noita_updates().0.is_empty());

        // Simulate Noita deferring decode while chunk was unloaded, then asking
        // for a resync once DoesWorldExistAt turns true.
        peer.resync_chunk(chunk);
        let (resync_updates, _) = peer.get_noita_updates();
        assert_eq!(resync_updates.len(), 1);
    }

    #[test]
    fn allow_wang_spawn_blocks_other_peer_after_chunk_generated() {
        let mut host = make_world(true, 1);
        let peer_a = OmniPeerId(2);
        let peer_b = OmniPeerId(3);
        let chunk = ChunkCoord(2, -1); // x in [256..384), y in [-128..0)

        // Before anyone claims the chunk, either peer may generate it.
        assert!(host.allow_wang_spawn(peer_a, 300, -50));
        assert!(host.allow_wang_spawn(peer_b, 300, -50));

        // Peer A claims authority first.
        host.handle_msg(
            peer_a,
            WorldNetMessage::RequestAuthority {
                chunk,
                priority: 0,
                can_wait: true,
            },
        );

        // Peer A remains allowed; Peer B's divergent local Wang hooks are blocked.
        assert!(host.allow_wang_spawn(peer_a, 300, -50));
        assert!(!host.allow_wang_spawn(peer_b, 300, -50));

        // After reset (e.g. NG+ / new world), chunks can be generated anew.
        host.reset();
        assert!(host.allow_wang_spawn(peer_b, 300, -50));
    }

    #[test]
    fn should_kill_keeps_camera_ahead_chunks_during_normal_aim() {
        let mut peer = make_world(false, 2);
        // Player at (0, 0), camera looking 2 chunks ahead at (2, 0).
        peer.add_end(0, &[0, 0, 2, 0, 0, 0]);
        // Chunk (4, 0) is cx + 2 (visible on the leading edge of the screen).
        assert!(!peer.should_kill_chunk(ChunkCoord(4, 0)));
        // Chunk (5, 0) is beyond both player ±3 and camera ±2.
        assert!(peer.should_kill_chunk(ChunkCoord(5, 0)));
    }

    #[test]
    fn silent_listener_drift_reconciles_after_grace_window() {
        use super::world_model::encoding::{Header, PixelRun, RawPixel};
        let mut peer = make_world(false, 2);
        let chunk = ChunkCoord(0, 0);
        peer.add_end(0, &[0, 0, 0, 0, 0, 0]);
        peer.chunk_state
            .insert(chunk, ChunkState::WaitingForAuthority);
        // Authority sends a chunk of unburned wood (material 10).
        peer.handle_msg(
            OmniPeerId(1),
            WorldNetMessage::ListenInitialResponse {
                chunk,
                chunk_data: Some(ChunkData::new(10)),
                priority: 0,
            },
        );
        let (initial, _) = peer.get_noita_updates();
        assert_eq!(initial.len(), 1);

        // Listener locally burns a pixel to air (material 0) while authority is quiet.
        let local_burn = NoitaWorldUpdate {
            header: Header {
                x: 0,
                y: 0,
                w: 0,
                h: 0,
                run_count: 1,
            },
            runs: vec![PixelRun {
                length: 1,
                data: RawPixel {
                    material: 0,
                    flags: 0,
                },
            }],
        };
        peer.add_update(local_burn);
        peer.add_end(0, &[0, 0, 0, 0, 0, 0]);

        let started = *peer
            .listener_drift_since
            .get(&chunk)
            .expect("drift timestamp should be recorded");

        // Rapid 8ms update ticks inside the 2s window must NOT snap back
        // moving smoke or falling water between real authority updates.
        for ms in (8..2000).step_by(50) {
            peer.reconcile_listener_drift(started + Duration::from_millis(ms));
            assert!(
                peer.get_noita_updates().0.is_empty(),
                "must not prematurely snap back at {ms}ms"
            );
        }

        // Once the full silence window elapses with no authority delta,
        // inbound_model re-asserts the authoritative chunk once.
        peer.reconcile_listener_drift(started + WorldManager::LISTENER_DRIFT_RECONCILE_DELAY);
        let (reconciled, _) = peer.get_noita_updates();
        assert_eq!(reconciled.len(), 1);
        let decoded = NoitaWorldUpdate::load(&reconciled[0]);
        assert_eq!(decoded.runs[0].data.material, 10);
        assert!(peer.listener_drift_since.is_empty());
    }

    #[test]
    fn quiet_chunk_still_requests_authority_and_completes_handoff() {
        use super::world_model::encoding::{Header, PixelRun, RawPixel};
        let chunk = ChunkCoord(0, 0);
        let make_static_update = || NoitaWorldUpdate {
            header: Header {
                x: 0,
                y: 0,
                w: 127,
                h: 127,
                run_count: 1,
            },
            runs: vec![PixelRun {
                length: (CHUNK_SIZE * CHUNK_SIZE) as u32,
                data: RawPixel {
                    material: 5,
                    flags: 1,
                },
            }],
        };

        // 1. A peer whose outbound_model already matches Noita (0 dirty pixels)
        //    must still request authority if chunk_state doesn't hold the chunk.
        let mut client = make_world(false, 2);
        client.add_update(make_static_update());
        client.add_end(4, &[0, 0, 0, 0, 0, 0]);
        client.chunk_state.remove(&chunk);
        client.add_update(make_static_update()); // identical pixels -> 0 dirty
        client.add_end(4, &[0, 0, 0, 0, 0, 0]);
        assert!(matches!(
            client.chunk_state.get(&chunk),
            Some(ChunkState::RequestAuthority { priority: 4, .. })
        ));

        // 2. A quiet authority with a pending LoseAuthority must still send
        //    ListenUpdate { take_auth: true } even when 0 pixels changed locally.
        let mut auth = make_world(false, 3);
        auth.add_update(make_static_update());
        auth.add_end(4, &[0, 0, 0, 0, 0, 0]);
        let mut listeners = FxHashSet::default();
        listeners.insert(OmniPeerId(1));
        auth.chunk_state.insert(
            chunk,
            ChunkState::Authority {
                listeners,
                priority: 4,
                new_authority: Some((OmniPeerId(1), 0)),
                sent_take_auth: false,
            },
        );
        auth.get_emitted_msgs();
        auth.add_update(make_static_update()); // 0 dirty pixels
        auth.add_end(4, &[0, 0, 0, 0, 0, 0]);
        let msgs = auth.get_emitted_msgs();
        assert!(msgs.iter().any(|m| matches!(
            m.msg,
            WorldNetMessage::ListenUpdate {
                take_auth: true,
                ..
            }
        )));
    }

    #[test]
    fn stalled_waiting_for_authority_recovers_after_timeout() {
        let mut peer = make_world(false, 2);
        let chunk = ChunkCoord(0, 0);
        peer.add_end(4, &[0, 0, 0, 0, 0, 0]);
        peer.last_request_priority.insert(chunk, 4);
        peer.chunk_state
            .insert(chunk, ChunkState::WaitingForAuthority);

        let t0 = Instant::now();
        peer.reconcile_stalled_states(t0);
        assert_eq!(
            peer.chunk_state.get(&chunk),
            Some(&ChunkState::WaitingForAuthority)
        );

        peer.reconcile_stalled_states(t0 + WorldManager::PENDING_STATE_TIMEOUT);
        assert_eq!(
            peer.chunk_state.get(&chunk),
            Some(&ChunkState::RequestAuthority {
                priority: 4,
                can_wait: true,
            })
        );
    }

    #[test]
    fn transfer_to_listening_seeds_inbound_model() {
        use std::sync::Arc;

        use super::world_model::chunk::PixelFlags;
        use super::world_model::encoding::{Header, PixelRun, RawPixel};
        let mut peer = make_world(false, 2);
        let chunk = ChunkCoord(0, 0);
        peer.add_end(4, &[0, 0, 0, 0, 0, 0]);

        // Seed stale dirt (material 5) in inbound_model from an earlier listen period.
        let c5 = ChunkData::new(5);
        peer.inbound_model.apply_chunk_data(chunk, &c5);
        peer.get_noita_updates();

        // Peer becomes Authority and digs pixel 0 to air (material 0).
        peer.outbound_model.apply_chunk_data_silent(chunk, &c5);
        peer.add_update(NoitaWorldUpdate {
            header: Header {
                x: 0,
                y: 0,
                w: 0,
                h: 0,
                run_count: 1,
            },
            runs: vec![PixelRun {
                length: 1,
                data: RawPixel {
                    material: 0,
                    flags: 0,
                },
            }],
        });
        peer.chunk_state.insert(
            chunk,
            ChunkState::Authority {
                listeners: FxHashSet::default(),
                priority: 4,
                new_authority: None,
                sent_take_auth: false,
            },
        );

        // Transfer authority to peer 1 while staying in range (stay_listening == true).
        peer.handle_msg(
            OmniPeerId(1),
            WorldNetMessage::RequestAuthorityTransfer { chunk },
        );

        // New authority sends an unrelated delta on pixel 1; full-chunk inbound
        // emission must preserve pixel 0 as air (0) instead of respawning dirt (5).
        let delta = ChunkDelta {
            chunk_coord: chunk,
            runs: Arc::new(vec![
                PixelRun {
                    length: 1,
                    data: None,
                },
                PixelRun {
                    length: 1,
                    data: Some(
                        Pixel {
                            material: 7,
                            flags: PixelFlags::Normal,
                        }
                        .to_compact(),
                    ),
                },
                PixelRun {
                    length: (CHUNK_SIZE * CHUNK_SIZE - 2) as u32,
                    data: None,
                },
            ]),
        };
        peer.handle_msg(
            OmniPeerId(1),
            WorldNetMessage::ChunkPacket {
                chunkpacket: vec![(delta, 0)],
            },
        );
        let (updates, _) = peer.get_noita_updates();
        assert_eq!(updates.len(), 1);
        let decoded = NoitaWorldUpdate::load(&updates[0]);
        assert_eq!(decoded.runs[0].data.material, 0);
        assert_eq!(decoded.runs[1].data.material, 7);
    }

    #[test]
    fn dirty_authority_chunks_checkpoint_to_host_storage() {
        use super::world_model::encoding::{Header, PixelRun, RawPixel};
        let mut client = make_world(false, 2);
        let chunk = ChunkCoord(3, 4);
        client.chunk_state.insert(chunk, ChunkState::authority(0));

        let c5 = ChunkData::new(5);
        client.outbound_model.apply_chunk_data_silent(chunk, &c5);
        client.add_update(NoitaWorldUpdate {
            header: Header {
                x: chunk.0 * CHUNK_SIZE as i32,
                y: chunk.1 * CHUNK_SIZE as i32,
                w: (CHUNK_SIZE - 1) as u8,
                h: (CHUNK_SIZE - 1) as u8,
            },
            runs: vec![
                PixelRun {
                    length: 1,
                    data: RawPixel {
                        material: 0,
                        flags: 0,
                    },
                },
                PixelRun {
                    length: (CHUNK_SIZE * CHUNK_SIZE - 1) as u32,
                    data: RawPixel {
                        material: 5,
                        flags: 0,
                    },
                },
            ],
        });
        client.add_end(0, &[0, 0, 0, 0, 0, 0]);
        let _ = client.get_emitted_msgs();
        assert!(client.dirty_storage_since.contains_key(&chunk));

        let later = Instant::now() + WorldManager::STORAGE_CHECKPOINT_INTERVAL;
        client.checkpoint_dirty_storage(later);
        assert!(!client.dirty_storage_since.contains_key(&chunk));
        let msgs = client.get_emitted_msgs();
        assert!(msgs.iter().any(|m| matches!(
            m.msg,
            WorldNetMessage::UpdateStorage {
                chunk: c,
                chunk_data: Some(_),
                priority: None,
                ..
            } if c == chunk
        )));
    }
}
