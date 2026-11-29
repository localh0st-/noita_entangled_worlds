use std::mem;

use bitcode::{Decode, Encode};
use rstar::{RTree, primitives::GeomWithData};
use rustc_hash::FxHashMap;
use shared::des::{
    DesToProxy, FullEntityData, Gid, ProxyToDes, REQUEST_AUTHORITY_RADIUS, UpdateOrUpload,
    UpdatePosition,
};
use tracing::{info, warn};

use crate::bookkeeping::save_state::{SaveState, SaveStateEntry};

use super::omni::OmniPeerId;

#[derive(Encode, Decode, Default)]
struct EntityStorage {
    entities: FxHashMap<Gid, FullEntityData>,
}

impl SaveStateEntry for EntityStorage {
    const FILENAME: &'static str = "des_entity_storage";
}

pub(crate) struct DesManager {
    is_host: bool,
    entity_storage: EntityStorage,
    rtree: RTree<GeomWithData<[i64; 2], Gid>>,
    authority: FxHashMap<Gid, OmniPeerId>,
    pending_messages: Vec<(OmniPeerId, ProxyToDes)>,
    save_state: SaveState,
}

impl DesManager {
    pub(crate) fn new(is_host: bool, save_state: SaveState) -> Self {
        info!("Loading EntityStorage...");
        let entity_storage: EntityStorage = save_state.load().unwrap_or_default();

        info!("Preparing elements...");
        let elements: Vec<_> = entity_storage
            .entities
            .iter()
            .map(|(&gid, ent)| GeomWithData::new(ent.pos.as_array(), gid))
            .collect();
        info!("Building RTree of {} elements...", elements.len());
        let rtree = RTree::bulk_load(elements);
        info!("DesManager created!");
        Self {
            entity_storage,
            rtree,
            authority: Default::default(),
            pending_messages: Vec::new(),
            save_state,
            is_host,
        }
    }

    fn remove_gid_from_tree(&mut self, gid: Gid) {
        if let Some(entity) = self.entity_storage.entities.get(&gid) {
            self.rtree
                .remove(&GeomWithData::new(entity.pos.as_array(), gid));
        }
    }

    fn add_gid_to_tree(&mut self, gid: Gid) {
        if let Some(entity) = self.entity_storage.entities.get(&gid) {
            let t = GeomWithData::new(entity.pos.as_array(), gid);
            self.rtree.remove(&t); // Makes sure there isn't a way to add the same point twice somehow.
            self.rtree.insert(t);
        }
    }

    fn handle_update(&mut self, update: UpdateOrUpload, source: OmniPeerId) {
        match update {
            UpdateOrUpload::Upload(full_entity_data) => {
                // Remove any previous RTree entry at an old position before replacing
                // the stored entity, otherwise a stale RTree entry can grant dual authority.
                self.remove_gid_from_tree(full_entity_data.gid);
                self.authority.insert(full_entity_data.gid, source);
                self.entity_storage
                    .entities
                    .insert(full_entity_data.gid, full_entity_data);
            }
            UpdateOrUpload::Update(update) => {
                let UpdatePosition {
                    gid,
                    pos,
                    counter,
                    is_charmed,
                    hp,
                    max_hp,
                    phys,
                    synced_var,
                } = update;
                // Only the current authority may update an entity; a late update from a
                // former owner must not remove an unowned entity from the RTree or clobber
                // the new owner's position.
                if self.authority.get(&gid) != Some(&source) {
                    return;
                }
                self.remove_gid_from_tree(gid);
                if let Some(entity) = self.entity_storage.entities.get_mut(&gid) {
                    entity.pos = pos;
                    entity.is_charmed = is_charmed;
                    entity.hp = hp;
                    entity.max_hp = max_hp;
                    entity.counter = counter;
                    entity.phys = phys;
                    entity.synced_var = synced_var;
                } else {
                    warn!("Failed to find entity {gid:?} to update");
                }
            }
        }
    }

    pub(crate) fn handle_noita_msg(&mut self, source: OmniPeerId, msg: DesToProxy) {
        match msg {
            DesToProxy::UpdateWand(gid, wand) => {
                if self.authority.get(&gid) == Some(&source) {
                    self.entity_storage
                        .entities
                        .entry(gid)
                        .and_modify(|data| data.wand = wand);
                }
            }
            DesToProxy::DeleteEntity(gid, ent) => {
                if self.entity_storage.entities.contains_key(&gid) {
                    // Remove from RTree *before* removing from entities, since
                    // remove_gid_from_tree reads the entity's position from entities.
                    self.remove_gid_from_tree(gid);
                    self.authority.remove(&gid);
                    self.entity_storage.entities.remove(&gid);
                } else if let Some(ent) = ent {
                    self.pending_messages
                        .push((source, ProxyToDes::DeleteEntity(ent)));
                }
            }
            DesToProxy::ReleaseAuthority(gid) => {
                if self.authority.get(&gid) == Some(&source) {
                    self.authority.remove(&gid);
                    self.add_gid_to_tree(gid);
                }
            }
            DesToProxy::RequestAuthority { pos } => {
                // drain_within_distance panics without this check. Funny.
                if self.rtree.size() == 0 {
                    return;
                }
                let radius = REQUEST_AUTHORITY_RADIUS;
                let mut auths = Vec::new();
                for point in self
                    .rtree
                    .drain_within_distance(pos.as_array(), i64::from(radius).pow(2))
                {
                    let gid = point.data;
                    if let Some(entity) = self.entity_storage.entities.get(&gid).cloned() {
                        self.authority.insert(gid, source);
                        auths.push(entity)
                    } else {
                        warn!("Expected to find entity data to give authority");
                    }
                }
                if !auths.is_empty() {
                    if auths.len() == 1 {
                        self.pending_messages
                            .push((source, ProxyToDes::GotAuthority(auths.pop().unwrap())));
                    } else {
                        self.pending_messages
                            .push((source, ProxyToDes::GotAuthoritys(auths)))
                    }
                }
            }
            DesToProxy::UpdatePosition(update) => self.handle_update(update, source),
            DesToProxy::UpdatePositions(updates) => {
                for update in updates {
                    self.handle_update(update, source)
                }
            }
            DesToProxy::TransferAuthorityTo(gid, peer_id) => {
                if self.authority.get(&gid) != Some(&source) {
                    return;
                }
                self.remove_gid_from_tree(gid);
                if let Some(entity) = self.entity_storage.entities.get(&gid).cloned() {
                    //info!("Transferring authority over entity from {source:?} to {peer_id:?}");
                    self.authority.insert(gid, peer_id.into());
                    self.pending_messages
                        .push((peer_id.into(), ProxyToDes::GotAuthority(entity)));
                } else {
                    warn!("Failed to find entity {gid:?} to transfer authority");
                }
            }
        }
    }

    pub(crate) fn noita_disconnected(&mut self, source: OmniPeerId) {
        // TODO also remove entities from affected clients faster.
        info!("Peer {source} disconnected, freeing entities that were under authority");
        let mut free_again = Vec::new();
        self.authority.retain(|gid, authority| {
            let remove = source == *authority;
            if remove {
                free_again.push(*gid);
            }
            !remove
        });
        for gid in free_again {
            self.add_gid_to_tree(gid);
        }
    }

    pub(crate) fn pending_messages(&mut self) -> Vec<(OmniPeerId, ProxyToDes)> {
        mem::take(&mut self.pending_messages)
    }

    pub(crate) fn stored_entity_count(&self) -> usize {
        self.entity_storage.entities.len()
    }

    pub(crate) fn authority_count(&self) -> usize {
        self.authority.len()
    }

    pub(crate) fn reset(&mut self) {
        self.entity_storage = Default::default();
        self.rtree = RTree::default();
        self.authority.clear();
        self.pending_messages.clear();
    }
}

impl Drop for DesManager {
    fn drop(&mut self) {
        if self.is_host {
            self.save_state.save(&self.entity_storage);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{WorldPos, des::EntitySpawnInfo};

    fn make_des() -> DesManager {
        DesManager {
            is_host: false,
            entity_storage: EntityStorage::default(),
            rtree: RTree::default(),
            authority: FxHashMap::default(),
            pending_messages: Vec::new(),
            save_state: SaveState::new("/tmp/ew_des_test_unused"),
        }
    }

    fn full_entity(gid: u64, x: i32, y: i32) -> FullEntityData {
        FullEntityData {
            gid: Gid(gid),
            pos: WorldPos { x, y },
            data: EntitySpawnInfo::Filename("data/entities/items/wand.xml".into()),
            wand: None,
            hp: 1.0,
            max_hp: None,
            drops_gold: false,
            is_charmed: false,
            counter: 0,
            phys: Vec::new(),
            synced_var: Vec::new(),
        }
    }

    #[test]
    fn delete_entity_removes_from_rtree() {
        let mut des = make_des();
        let peer_a = OmniPeerId(1);
        let peer_b = OmniPeerId(2);
        let gid = Gid(42);

        des.handle_noita_msg(
            peer_a,
            DesToProxy::UpdatePosition(UpdateOrUpload::Upload(full_entity(42, 100, 200))),
        );
        des.handle_noita_msg(peer_a, DesToProxy::ReleaseAuthority(gid));
        assert_eq!(des.rtree.size(), 1);

        des.handle_noita_msg(peer_a, DesToProxy::DeleteEntity(gid, None));
        assert_eq!(des.rtree.size(), 0);
        assert!(des.authority.is_empty());

        des.handle_noita_msg(
            peer_b,
            DesToProxy::RequestAuthority {
                pos: WorldPos { x: 100, y: 200 },
            },
        );
        assert!(des.pending_messages().is_empty());
        assert!(des.authority.is_empty());
    }

    #[test]
    fn reupload_removes_old_rtree_position() {
        let mut des = make_des();
        let peer_a = OmniPeerId(1);
        let peer_b = OmniPeerId(2);
        let gid = Gid(7);

        des.handle_noita_msg(
            peer_a,
            DesToProxy::UpdatePosition(UpdateOrUpload::Upload(full_entity(7, 0, 0))),
        );
        des.handle_noita_msg(peer_a, DesToProxy::ReleaseAuthority(gid));
        assert_eq!(des.rtree.size(), 1);

        // Re-uploaded at a new position while owned by peer_a: old (0, 0) entry must be gone.
        des.handle_noita_msg(
            peer_a,
            DesToProxy::UpdatePosition(UpdateOrUpload::Upload(full_entity(7, 2000, 2000))),
        );
        assert_eq!(des.rtree.size(), 0);

        des.handle_noita_msg(
            peer_b,
            DesToProxy::RequestAuthority {
                pos: WorldPos { x: 0, y: 0 },
            },
        );
        assert!(des.pending_messages().is_empty());
        assert_eq!(des.authority.get(&gid), Some(&peer_a));
    }

    #[test]
    fn stale_update_and_release_from_non_owner_are_ignored() {
        let mut des = make_des();
        let peer_a = OmniPeerId(1);
        let peer_b = OmniPeerId(2);
        let gid = Gid(99);

        des.handle_noita_msg(
            peer_a,
            DesToProxy::UpdatePosition(UpdateOrUpload::Upload(full_entity(99, 10, 10))),
        );
        des.handle_noita_msg(peer_a, DesToProxy::TransferAuthorityTo(gid, peer_b.into()));
        let _ = des.pending_messages();
        assert_eq!(des.authority.get(&gid), Some(&peer_b));

        // Late ReleaseAuthority from former owner peer_a must not drop peer_b's ownership.
        des.handle_noita_msg(peer_a, DesToProxy::ReleaseAuthority(gid));
        assert_eq!(des.authority.get(&gid), Some(&peer_b));
        assert_eq!(des.rtree.size(), 0);

        // Now peer_b releases it into the RTree; a late Update from peer_a must not remove it.
        des.handle_noita_msg(peer_b, DesToProxy::ReleaseAuthority(gid));
        assert_eq!(des.rtree.size(), 1);
        des.handle_noita_msg(
            peer_a,
            DesToProxy::UpdatePosition(UpdateOrUpload::Update(UpdatePosition {
                gid,
                pos: WorldPos { x: 999, y: 999 },
                counter: 0,
                is_charmed: false,
                hp: 1.0,
                max_hp: None,
                phys: Vec::new(),
                synced_var: Vec::new(),
            })),
        );
        assert_eq!(des.rtree.size(), 1);
        assert_eq!(des.entity_storage.entities[&gid].pos.x, 10);
    }
}
