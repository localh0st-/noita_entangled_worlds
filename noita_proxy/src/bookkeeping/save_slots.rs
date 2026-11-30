use std::{
    fs, io,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use serde::{Deserialize, Serialize};
use tracing::{error, info, warn};

use crate::{bookkeeping::save_state::SaveStateEntry, net::RunInfo};

/// Entries directly inside Noita's `save00/` directory that must NEVER be wiped or swapped.
/// `persistent/` stores permanent meta-progress (unlocks, spells, flags, cosmetics).
/// `stats/` stores lifetime run history and Progress screen stats.
/// `mod_config.xml` stores enabled mods (including `quant.ew`).
const PRESERVED_SAVE00_ENTRIES: &[&str] = &[
    "persistent",
    "stats",
    "mod_config.xml",
    "steam_autocloud.vdf",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SaveSlotMeta {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SaveSlotManifest {
    active_slot_id: String,
    next_slot_num: u64,
    slots: Vec<SaveSlotMeta>,
}

/// Persisted on disk while a multiplayer slot is mounted in Noita's `save00/`.
/// Presence of this marker guarantees we NEVER overwrite `singleplayer_backup/`
/// after a crash or unclean exit.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActiveSessionMarker {
    pub slot_id: String,
    pub sp_backed_up: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotSummary {
    pub seed: Option<u64>,
    pub has_proxy_save: bool,
    pub has_noita_save: bool,
    pub last_played_secs: Option<u64>,
    pub orb_count: Option<u32>,
}

pub fn format_relative_age(unix_secs: u64, now_secs: u64) -> String {
    let diff = now_secs.saturating_sub(unix_secs);
    if diff < 60 {
        "just now".to_string()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86400)
    }
}

fn parse_world_state_orbs(world_state_path: &Path) -> Option<u32> {
    let content = fs::read_to_string(world_state_path).ok()?;
    let start = content.find("<orbs_found_thisrun")?;
    let rest = &content[start..];
    let tag_end = rest.find('>')?;
    if rest[..tag_end].ends_with('/') {
        return Some(0);
    }
    let body = &rest[tag_end + 1..];
    let close = body.find("</orbs_found_thisrun>")?;
    let section = &body[..close];
    Some(section.matches("<primitive").count() as u32)
}

fn latest_mtime_secs(paths: &[PathBuf]) -> Option<u64> {
    paths
        .iter()
        .filter_map(|p| fs::metadata(p).ok()?.modified().ok())
        .filter_map(|t| t.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs()))
        .max()
}

pub struct SaveSlotManager {
    root_dir: PathBuf,
    manifest: SaveSlotManifest,
    active_session: Option<ActiveSessionMarker>,
}

impl SaveSlotManager {
    /// Initializes the save slot manager under `root_dir` (e.g. `<data_dir>/save_slots`).
    /// On first run, if `legacy_save_state_dir` contains an existing `run_info_v2.bit`,
    /// its files are non-destructively copied into the default slot so existing runs are preserved.
    pub fn new(root_dir: impl AsRef<Path>, legacy_save_state_dir: Option<&Path>) -> Self {
        let root_dir = root_dir.as_ref().to_path_buf();
        if let Err(err) = fs::create_dir_all(root_dir.join("slots")) {
            error!(
                "Failed to create save slots directory {}: {err}",
                root_dir.display()
            );
        }

        let manifest_path = root_dir.join("manifest.ron");
        let manifest = if manifest_path.exists() {
            match fs::read_to_string(&manifest_path)
                .ok()
                .and_then(|s| ron::from_str::<SaveSlotManifest>(&s).ok())
            {
                Some(mut m) => {
                    if m.slots.is_empty() {
                        m.slots.push(SaveSlotMeta {
                            id: "slot_1".to_string(),
                            name: "Default".to_string(),
                        });
                        m.active_slot_id = "slot_1".to_string();
                        m.next_slot_num = m.next_slot_num.max(2);
                    } else if !m.slots.iter().any(|s| s.id == m.active_slot_id) {
                        m.active_slot_id = m.slots[0].id.clone();
                    }
                    m
                }
                None => {
                    warn!("Failed to parse save slots manifest, recreating default");
                    Self::default_manifest()
                }
            }
        } else {
            let m = Self::default_manifest();
            if let Some(legacy_dir) = legacy_save_state_dir {
                Self::migrate_legacy_save_state(
                    legacy_dir,
                    &root_dir.join("slots").join("slot_1").join("proxy"),
                );
            }
            m
        };

        let active_session = Self::load_active_session_from(&root_dir);

        let manager = Self {
            root_dir,
            manifest,
            active_session,
        };
        manager.save_manifest();
        manager
    }

    fn default_manifest() -> SaveSlotManifest {
        SaveSlotManifest {
            active_slot_id: "slot_1".to_string(),
            next_slot_num: 2,
            slots: vec![SaveSlotMeta {
                id: "slot_1".to_string(),
                name: "Default".to_string(),
            }],
        }
    }

    fn migrate_legacy_save_state(legacy_dir: &Path, target_proxy_dir: &Path) {
        let run_info = legacy_dir.join(format!("{}.bit", RunInfo::FILENAME));
        if !run_info.exists() {
            return;
        }
        info!(
            "Migrating legacy save_state from {} to {}",
            legacy_dir.display(),
            target_proxy_dir.display()
        );
        if let Err(err) = copy_dir_recursive(legacy_dir, target_proxy_dir) {
            warn!("Failed to migrate legacy save_state: {err}");
        }
    }

    fn manifest_path(&self) -> PathBuf {
        self.root_dir.join("manifest.ron")
    }

    fn active_session_path(root_dir: &Path) -> PathBuf {
        root_dir.join("active_session.ron")
    }

    fn singleplayer_backup_dir(&self) -> PathBuf {
        self.root_dir.join("singleplayer_backup")
    }

    fn slot_dir(&self, slot_id: &str) -> PathBuf {
        self.root_dir.join("slots").join(slot_id)
    }

    pub fn slot_proxy_dir(&self, slot_id: &str) -> PathBuf {
        self.slot_dir(slot_id).join("proxy")
    }

    pub fn slot_noita_save_dir(&self, slot_id: &str) -> PathBuf {
        self.slot_dir(slot_id).join("noita_save00")
    }

    pub fn active_slot_id(&self) -> &str {
        &self.manifest.active_slot_id
    }

    pub fn active_slot(&self) -> &SaveSlotMeta {
        self.manifest
            .slots
            .iter()
            .find(|s| s.id == self.manifest.active_slot_id)
            .unwrap_or(&self.manifest.slots[0])
    }

    pub fn active_proxy_dir(&self) -> PathBuf {
        self.slot_proxy_dir(self.active_slot_id())
    }

    pub fn slots(&self) -> &[SaveSlotMeta] {
        &self.manifest.slots
    }

    pub fn slot_name(&self, slot_id: &str) -> Option<&str> {
        self.manifest
            .slots
            .iter()
            .find(|s| s.id == slot_id)
            .map(|s| s.name.as_str())
    }

    pub fn active_session(&self) -> Option<&ActiveSessionMarker> {
        self.active_session.as_ref()
    }

    pub fn is_singleplayer_vaulted(&self) -> bool {
        self.active_session.is_some()
    }

    fn save_manifest(&self) {
        let config = ron::ser::PrettyConfig::default();
        match ron::ser::to_string_pretty(&self.manifest, config) {
            Ok(serialized) => {
                if let Err(err) = fs::write(self.manifest_path(), serialized) {
                    error!("Failed to write save slots manifest: {err}");
                }
            }
            Err(err) => error!("Failed to serialize save slots manifest: {err}"),
        }
    }

    fn load_active_session_from(root_dir: &Path) -> Option<ActiveSessionMarker> {
        let path = Self::active_session_path(root_dir);
        let content = fs::read_to_string(path).ok()?;
        ron::from_str::<ActiveSessionMarker>(&content).ok()
    }

    fn write_active_session(&mut self, marker: ActiveSessionMarker) -> io::Result<()> {
        let serialized = ron::ser::to_string_pretty(&marker, ron::ser::PrettyConfig::default())
            .map_err(io::Error::other)?;
        fs::write(Self::active_session_path(&self.root_dir), serialized)?;
        self.active_session = Some(marker);
        Ok(())
    }

    fn clear_active_session(&mut self) -> io::Result<()> {
        let path = Self::active_session_path(&self.root_dir);
        if path.exists() {
            fs::remove_file(path)?;
        }
        self.active_session = None;
        Ok(())
    }

    pub fn select_slot(&mut self, slot_id: &str) -> bool {
        if self.manifest.slots.iter().any(|s| s.id == slot_id) {
            self.manifest.active_slot_id = slot_id.to_string();
            self.save_manifest();
            true
        } else {
            false
        }
    }

    pub fn create_slot(&mut self, name: impl Into<String>) -> SaveSlotMeta {
        let num = self.manifest.next_slot_num;
        self.manifest.next_slot_num += 1;
        let id = format!("slot_{num}");
        let raw_name = name.into();
        let trimmed = raw_name.trim();
        let final_name = if trimmed.is_empty() {
            format!("Slot {num}")
        } else {
            trimmed.to_string()
        };
        let meta = SaveSlotMeta {
            id: id.clone(),
            name: final_name,
        };
        self.manifest.slots.push(meta.clone());
        self.manifest.active_slot_id = id;
        self.save_manifest();
        meta
    }

    pub fn rename_slot(&mut self, slot_id: &str, new_name: &str) -> bool {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return false;
        }
        if let Some(slot) = self.manifest.slots.iter_mut().find(|s| s.id == slot_id) {
            slot.name = trimmed.to_string();
            self.save_manifest();
            true
        } else {
            false
        }
    }

    /// Resets both proxy save_state and stored Noita `save00` run snapshot for a slot.
    /// Refuses to reset a slot that is currently mounted in Noita's `save00/`.
    pub fn reset_slot(&mut self, slot_id: &str) -> io::Result<()> {
        if self
            .active_session
            .as_ref()
            .is_some_and(|m| m.slot_id == slot_id)
        {
            return Err(io::Error::other(
                "Restore the single-player save before resetting this mounted slot",
            ));
        }
        let proxy_dir = self.slot_proxy_dir(slot_id);
        if proxy_dir.exists() {
            fs::remove_dir_all(&proxy_dir)?;
        }
        let noita_dir = self.slot_noita_save_dir(slot_id);
        if noita_dir.exists() {
            fs::remove_dir_all(&noita_dir)?;
        }
        let backup_file = self.slot_dir(slot_id).join("player_backup.dat");
        if backup_file.exists() {
            let _ = fs::remove_file(&backup_file);
        }
        Ok(())
    }

    /// Clears the active slot's stored Noita `save00` run snapshot (e.g. when a run ends).
    ///
    /// When `clear_mounted_save00` is `true` and this slot is currently mounted in Noita's
    /// `save00/` (so the single-player save is safely vaulted), also clears non-preserved run
    /// files from live `save00/` so Noita does not keep an ended run on its main menu or
    /// re-snapshot it back into the slot on exit.
    pub fn clear_noita_run(
        &self,
        noita_save_root: Option<&Path>,
        clear_mounted_save00: bool,
    ) -> io::Result<()> {
        let slot_id = self.active_slot_id();
        let noita_dir = self.slot_noita_save_dir(slot_id);
        if noita_dir.exists() {
            fs::remove_dir_all(&noita_dir)?;
        }
        if clear_mounted_save00
            && let Some(noita_save_root) = noita_save_root
            && self
                .active_session
                .as_ref()
                .is_some_and(|m| m.slot_id == slot_id)
        {
            let save00 = noita_save_root.join("save00");
            if save00.exists() {
                clear_save00_run_files(&save00)?;
            }
        }
        Ok(())
    }

    /// Deletes a slot. Refuses to delete the last remaining slot or a slot that is currently
    /// mounted in Noita's `save00/`.
    pub fn delete_slot(&mut self, slot_id: &str) -> Result<(), &'static str> {
        if self.manifest.slots.len() <= 1 {
            return Err("Cannot delete the last remaining save slot");
        }
        if self
            .active_session
            .as_ref()
            .is_some_and(|m| m.slot_id == slot_id)
        {
            return Err("Restore the single-player save before deleting this mounted slot");
        }
        let Some(pos) = self.manifest.slots.iter().position(|s| s.id == slot_id) else {
            return Err("Slot not found");
        };
        self.manifest.slots.remove(pos);
        if self.manifest.active_slot_id == slot_id {
            self.manifest.active_slot_id = self.manifest.slots[0].id.clone();
        }
        let dir = self.slot_dir(slot_id);
        if dir.exists()
            && let Err(err) = fs::remove_dir_all(&dir)
        {
            warn!("Failed to remove deleted slot dir {}: {err}", dir.display());
        }
        self.save_manifest();
        Ok(())
    }

    pub fn slot_summary(&self, slot_id: &str, noita_save_root: Option<&Path>) -> SlotSummary {
        let proxy_dir = self.slot_proxy_dir(slot_id);
        let run_info_path = proxy_dir.join(format!("{}.bit", RunInfo::FILENAME));
        let seed = fs::read(&run_info_path)
            .ok()
            .and_then(|bytes| lz4_flex::decompress_size_prepended(&bytes).ok())
            .and_then(|raw| bitcode::decode::<RunInfo>(&raw).ok())
            .map(|info| info.seed);
        let has_proxy_save = run_info_path.exists();

        let is_mounted = self
            .active_session
            .as_ref()
            .is_some_and(|m| m.slot_id == slot_id);
        let noita_dir = match (is_mounted, noita_save_root) {
            (true, Some(root)) => root.join("save00"),
            _ => self.slot_noita_save_dir(slot_id),
        };
        let has_noita_save = dir_has_noita_run(&noita_dir);
        let world_state_path = noita_dir.join("world_state.xml");
        let orb_count = parse_world_state_orbs(&world_state_path);
        let last_played_secs = latest_mtime_secs(&[
            run_info_path,
            world_state_path,
            noita_dir.join("player.xml"),
        ]);

        SlotSummary {
            seed,
            has_proxy_save,
            has_noita_save,
            last_played_secs,
            orb_count,
        }
    }

    /// Prepares Noita's `save00/` directory for launching multiplayer with the active slot:
    /// 1. If no session is currently vaulted, copies non-preserved run files from `save00/`
    ///    into `singleplayer_backup/` and writes `active_session.ron`.
    /// 2. If a different slot was still mounted (e.g., after a crash), snapshots `save00/`
    ///    back into that previous slot first without touching `singleplayer_backup/`.
    /// 3. Clears run files from `save00/` (preserving `PRESERVED_SAVE00_ENTRIES`: `persistent/`,
    ///    `stats/`, `mod_config.xml`, and `steam_autocloud.vdf`) and restores the active slot's
    ///    `noita_save00/` snapshot if one exists.
    pub fn activate_slot_for_launch(&mut self, noita_save_root: &Path) -> io::Result<()> {
        let save00 = noita_save_root.join("save00");
        if !save00.exists() {
            fs::create_dir_all(&save00)?;
        }

        let target_slot_id = self.manifest.active_slot_id.clone();

        if let Some(existing) = self.active_session.clone() {
            // Single-player backup is already safely vaulted; NEVER overwrite it.
            if existing.slot_id == target_slot_id {
                // Same slot is already mounted in save00 (e.g. Noita restarted mid-lobby).
                // Snapshot it safely and keep it mounted without wiping live progress.
                let slot_noita_dir = self.slot_noita_save_dir(&target_slot_id);
                snapshot_save00_run_files(&save00, &slot_noita_dir)?;
                info!(
                    "Slot '{}' is already mounted in save00; keeping existing single-player backup",
                    target_slot_id
                );
                return Ok(());
            }

            // Different slot was mounted (e.g. crash recovery followed by switching slots).
            // Save the old slot's run files back before switching.
            if self.manifest.slots.iter().any(|s| s.id == existing.slot_id) {
                let old_slot_dir = self.slot_noita_save_dir(&existing.slot_id);
                snapshot_save00_run_files(&save00, &old_slot_dir)?;
            }
            self.write_active_session(ActiveSessionMarker {
                slot_id: target_slot_id.clone(),
                sp_backed_up: existing.sp_backed_up,
            })?;
        } else {
            // Vault single-player save00 run files BEFORE modifying save00.
            let sp_backup = self.singleplayer_backup_dir();
            snapshot_save00_run_files(&save00, &sp_backup)?;
            self.write_active_session(ActiveSessionMarker {
                slot_id: target_slot_id.clone(),
                sp_backed_up: true,
            })?;
            info!(
                "Backed up single-player save00 run files to {}",
                sp_backup.display()
            );
        }

        // Now clear run files from save00 and mount the target slot's saved Noita run (if any).
        clear_save00_run_files(&save00)?;
        let slot_noita_dir = self.slot_noita_save_dir(&target_slot_id);
        if slot_noita_dir.exists() {
            copy_run_entries(&slot_noita_dir, &save00)?;
            info!(
                "Mounted save slot '{}' into {}",
                target_slot_id,
                save00.display()
            );
        } else {
            info!(
                "Mounted fresh save slot '{}' into {}",
                target_slot_id,
                save00.display()
            );
        }
        Ok(())
    }

    /// Saves the active multiplayer slot's `save00/` run files back into the slot directory
    /// and restores the vaulted single-player run back into `save00/`.
    /// Preserves `PRESERVED_SAVE00_ENTRIES` (`persistent/`, `stats/`, `mod_config.xml`, and
    /// `steam_autocloud.vdf`) untouched.
    pub fn deactivate_and_restore_singleplayer(
        &mut self,
        noita_save_root: &Path,
    ) -> io::Result<bool> {
        let Some(marker) = self.active_session.clone() else {
            return Ok(false);
        };

        let save00 = noita_save_root.join("save00");
        if save00.exists() && self.manifest.slots.iter().any(|s| s.id == marker.slot_id) {
            let slot_noita_dir = self.slot_noita_save_dir(&marker.slot_id);
            snapshot_save00_run_files(&save00, &slot_noita_dir)?;
            info!(
                "Saved multiplayer slot '{}' run files to {}",
                marker.slot_id,
                slot_noita_dir.display()
            );
        }

        if save00.exists() {
            clear_save00_run_files(&save00)?;
        } else {
            fs::create_dir_all(&save00)?;
        }

        let sp_backup = self.singleplayer_backup_dir();
        if marker.sp_backed_up && sp_backup.exists() {
            copy_run_entries(&sp_backup, &save00)?;
            info!("Restored single-player save00 run files");
        }

        // Only clear the marker and backup AFTER restore succeeded.
        self.clear_active_session()?;
        if sp_backup.exists() {
            let _ = fs::remove_dir_all(&sp_backup);
        }
        Ok(true)
    }
}

fn is_preserved_entry(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .is_some_and(|s| PRESERVED_SAVE00_ENTRIES.contains(&s))
}

/// Returns `true` if `dir` contains active Noita run files (not just stray metadata like `stats/`).
fn dir_has_noita_run(dir: &Path) -> bool {
    dir.join("player.xml").exists() || dir.join("world_state.xml").exists()
}

/// Atomically stages a snapshot of `save00/` run files (excluding `PRESERVED_SAVE00_ENTRIES`:
/// `persistent/`, `stats/`, `mod_config.xml`, and `steam_autocloud.vdf`) into `dest_dir`.
fn snapshot_save00_run_files(save00: &Path, dest_dir: &Path) -> io::Result<()> {
    let parent = dest_dir
        .parent()
        .ok_or_else(|| io::Error::other("dest_dir has no parent"))?;
    fs::create_dir_all(parent)?;

    let tmp_name = format!(
        "{}.tmp",
        dest_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("snapshot")
    );
    let tmp_dir = parent.join(tmp_name);
    if tmp_dir.exists() {
        fs::remove_dir_all(&tmp_dir)?;
    }
    fs::create_dir_all(&tmp_dir)?;

    if save00.exists() {
        copy_run_entries(save00, &tmp_dir)?;
    }

    if dest_dir.exists() {
        fs::remove_dir_all(dest_dir)?;
    }
    fs::rename(&tmp_dir, dest_dir)?;
    Ok(())
}

/// Removes all run files/directories directly inside `save00/` while leaving
/// `PRESERVED_SAVE00_ENTRIES` (`persistent/`, `stats/`, `mod_config.xml`, and
/// `steam_autocloud.vdf`) completely untouched.
fn clear_save00_run_files(save00: &Path) -> io::Result<()> {
    for entry in fs::read_dir(save00)? {
        let entry = entry?;
        if is_preserved_entry(&entry.file_name()) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            fs::remove_dir_all(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// Copies all non-preserved top-level entries from `src_dir` into `dst_dir`.
fn copy_run_entries(src_dir: &Path, dst_dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dst_dir)?;
    for entry in fs::read_dir(src_dir)? {
        let entry = entry?;
        let name = entry.file_name();
        if is_preserved_entry(&name) {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst_dir.join(name);
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_test_dir(name: &str) -> PathBuf {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ew_save_slots_test_{}_{}_{}",
            std::process::id(),
            id,
            name
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_file(path: &Path, content: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    #[test]
    fn migrates_legacy_save_state_into_default_slot() {
        let root = temp_test_dir("migrate");
        let legacy = root.join("save_state");
        let slots_root = root.join("save_slots");

        let encoded = bitcode::encode(&RunInfo { seed: 424242 });
        let compressed = lz4_flex::compress_prepend_size(&encoded);
        fs::create_dir_all(&legacy).unwrap();
        fs::write(
            legacy.join(format!("{}.bit", RunInfo::FILENAME)),
            compressed,
        )
        .unwrap();
        write_file(&legacy.join("flags.bit"), "dummy");

        let mgr = SaveSlotManager::new(&slots_root, Some(&legacy));
        assert_eq!(mgr.active_slot_id(), "slot_1");
        assert_eq!(mgr.active_slot().name, "Default");

        let summary = mgr.slot_summary("slot_1", None);
        assert!(summary.has_proxy_save);
        assert_eq!(summary.seed, Some(424242));
        assert!(mgr.slot_proxy_dir("slot_1").join("flags.bit").exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn protects_singleplayer_and_preserves_persistent_and_mod_config() {
        let root = temp_test_dir("sp_protect");
        let noita_save = root.join("noita_save");
        let save00 = noita_save.join("save00");
        let slots_root = root.join("save_slots");

        // Set up an existing Single-Player run + persistent unlocks + mod_config.xml
        write_file(&save00.join("player.xml"), "<SinglePlayer/>");
        write_file(&save00.join("world/chunk_0.bin"), "sp_world");
        write_file(
            &save00.join("persistent/flags/secret_hat"),
            "unlocked_before",
        );
        write_file(&save00.join("mod_config.xml"), "<Mods quant.ew='1'/>");

        let mut mgr = SaveSlotManager::new(&slots_root, None);
        mgr.rename_slot("slot_1", "Group A");
        let slot_b = mgr.create_slot("Group B");
        mgr.select_slot("slot_1");

        // Launch Group A -> SP should be backed up, save00 cleared of SP run files
        mgr.activate_slot_for_launch(&noita_save).unwrap();
        assert!(mgr.is_singleplayer_vaulted());
        assert!(!save00.join("player.xml").exists());
        assert!(!save00.join("world/chunk_0.bin").exists());
        assert_eq!(
            fs::read_to_string(save00.join("persistent/flags/secret_hat")).unwrap(),
            "unlocked_before"
        );
        assert_eq!(
            fs::read_to_string(save00.join("mod_config.xml")).unwrap(),
            "<Mods quant.ew='1'/>"
        );

        // Simulate playing Group A and unlocking a new persistent flag during MP!
        write_file(&save00.join("player.xml"), "<GroupAPlayer/>");
        write_file(
            &save00.join("persistent/flags/mp_unlock"),
            "unlocked_during_mp",
        );

        // Exit Noita -> Group A saved, SP restored, MP persistent unlock KEPT!
        assert!(
            mgr.deactivate_and_restore_singleplayer(&noita_save)
                .unwrap()
        );
        assert!(!mgr.is_singleplayer_vaulted());
        assert_eq!(
            fs::read_to_string(save00.join("player.xml")).unwrap(),
            "<SinglePlayer/>"
        );
        assert_eq!(
            fs::read_to_string(save00.join("world/chunk_0.bin")).unwrap(),
            "sp_world"
        );
        assert_eq!(
            fs::read_to_string(save00.join("persistent/flags/mp_unlock")).unwrap(),
            "unlocked_during_mp"
        );
        assert!(mgr.slot_summary("slot_1", None).has_noita_save);
        assert!(!mgr.slot_summary(&slot_b.id, None).has_noita_save);

        // Now switch to Group B -> fresh save00
        mgr.select_slot(&slot_b.id);
        mgr.activate_slot_for_launch(&noita_save).unwrap();
        assert!(!save00.join("player.xml").exists());
        write_file(&save00.join("player.xml"), "<GroupBPlayer/>");
        mgr.deactivate_and_restore_singleplayer(&noita_save)
            .unwrap();
        assert_eq!(
            fs::read_to_string(save00.join("player.xml")).unwrap(),
            "<SinglePlayer/>"
        );

        // Switch back to Group A -> Group A's player.xml is restored!
        mgr.select_slot("slot_1");
        mgr.activate_slot_for_launch(&noita_save).unwrap();
        assert_eq!(
            fs::read_to_string(save00.join("player.xml")).unwrap(),
            "<GroupAPlayer/>"
        );
        mgr.deactivate_and_restore_singleplayer(&noita_save)
            .unwrap();
        assert_eq!(
            fs::read_to_string(save00.join("player.xml")).unwrap(),
            "<SinglePlayer/>"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn crash_recovery_never_overwrites_singleplayer_backup() {
        let root = temp_test_dir("crash_recovery");
        let noita_save = root.join("noita_save");
        let save00 = noita_save.join("save00");
        let slots_root = root.join("save_slots");

        write_file(&save00.join("player.xml"), "<SacredSinglePlayer/>");

        let mut mgr = SaveSlotManager::new(&slots_root, None);
        let slot_b = mgr.create_slot("Group B");
        mgr.select_slot("slot_1");

        // Launch slot_1, write MP files, then simulate a hard crash (drop mgr without restore)
        mgr.activate_slot_for_launch(&noita_save).unwrap();
        write_file(&save00.join("player.xml"), "<CrashedSlot1/>");
        drop(mgr);

        // Relaunch proxy after crash -> sees active_session.ron!
        let mut mgr2 = SaveSlotManager::new(&slots_root, None);
        assert!(mgr2.is_singleplayer_vaulted());
        assert_eq!(mgr2.active_session().unwrap().slot_id, "slot_1");

        // User switches to Group B and launches WITHOUT restoring SP first:
        // Slot 1's crashed save must be preserved, AND singleplayer_backup must NOT be clobbered!
        mgr2.select_slot(&slot_b.id);
        mgr2.activate_slot_for_launch(&noita_save).unwrap();
        assert!(!save00.join("player.xml").exists());
        write_file(&save00.join("player.xml"), "<GroupBPlayer/>");

        // Now restore SP -> SacredSinglePlayer must come back!
        mgr2.deactivate_and_restore_singleplayer(&noita_save)
            .unwrap();
        assert_eq!(
            fs::read_to_string(save00.join("player.xml")).unwrap(),
            "<SacredSinglePlayer/>"
        );
        // And Slot 1's crashed save was saved into slot_1/noita_save00!
        assert_eq!(
            fs::read_to_string(mgr2.slot_noita_save_dir("slot_1").join("player.xml")).unwrap(),
            "<CrashedSlot1/>"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn delete_and_reset_slot_guards() {
        let root = temp_test_dir("delete_reset");
        let noita_save = root.join("noita_save");
        let slots_root = root.join("save_slots");

        let mut mgr = SaveSlotManager::new(&slots_root, None);
        // Cannot delete last remaining slot
        assert!(mgr.delete_slot("slot_1").is_err());

        let slot2 = mgr.create_slot("Second");
        mgr.activate_slot_for_launch(&noita_save).unwrap();
        // Cannot delete or reset mounted slot while active_session points to it
        assert!(mgr.delete_slot(&slot2.id).is_err());
        assert!(mgr.reset_slot(&slot2.id).is_err());

        mgr.deactivate_and_restore_singleplayer(&noita_save)
            .unwrap();
        assert!(mgr.reset_slot(&slot2.id).is_ok());
        assert!(mgr.delete_slot(&slot2.id).is_ok());
        assert_eq!(mgr.slots().len(), 1);
        assert_eq!(mgr.active_slot_id(), "slot_1");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn preserves_stats_and_ignores_non_run_files_in_summary() {
        let root = temp_test_dir("stats_summary");
        let noita_save = root.join("noita_save");
        let save00 = noita_save.join("save00");
        let slots_root = root.join("save_slots");

        write_file(&save00.join("player.xml"), "<SinglePlayer/>");
        write_file(&save00.join("stats/stats.xml"), "<Stats sp='1'/>");

        let mut mgr = SaveSlotManager::new(&slots_root, None);
        mgr.activate_slot_for_launch(&noita_save).unwrap();
        assert_eq!(
            fs::read_to_string(save00.join("stats/stats.xml")).unwrap(),
            "<Stats sp='1'/>"
        );

        // Simulate MP writing new stats while no active run files exist at game over
        write_file(&save00.join("stats/session_mp.xml"), "<Session mp='1'/>");
        assert!(
            mgr.deactivate_and_restore_singleplayer(&noita_save)
                .unwrap()
        );
        assert_eq!(
            fs::read_to_string(save00.join("stats/stats.xml")).unwrap(),
            "<Stats sp='1'/>"
        );
        assert_eq!(
            fs::read_to_string(save00.join("stats/session_mp.xml")).unwrap(),
            "<Session mp='1'/>"
        );
        assert!(!mgr.slot_summary("slot_1", None).has_noita_save);

        // Stray non-run files (e.g. legacy stats/) do not mark a slot as having a saved run
        write_file(
            &mgr.slot_noita_save_dir("slot_1").join("stats/old.xml"),
            "<Old/>",
        );
        assert!(!mgr.slot_summary("slot_1", None).has_noita_save);

        write_file(
            &mgr.slot_noita_save_dir("slot_1").join("world_state.xml"),
            "<WorldState/>",
        );
        assert!(mgr.slot_summary("slot_1", None).has_noita_save);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn clear_noita_run_respects_mount_and_preserves_sp() {
        let root = temp_test_dir("clear_noita_run");
        let noita_save = root.join("noita_save");
        let save00 = noita_save.join("save00");
        let slots_root = root.join("save_slots");

        write_file(&save00.join("player.xml"), "<SinglePlayer/>");
        write_file(&save00.join("persistent/flags/ok"), "1");
        write_file(&save00.join("stats/stats.xml"), "<Stats/>");
        write_file(&save00.join("mod_config.xml"), "<Mods/>");

        let mut mgr = SaveSlotManager::new(&slots_root, None);

        // 1. Not mounted: clears stored slot snapshot without touching SP save00.
        write_file(
            &mgr.slot_noita_save_dir("slot_1").join("player.xml"),
            "<OldMpRun/>",
        );
        mgr.clear_noita_run(Some(&noita_save), true).unwrap();
        assert!(!mgr.slot_summary("slot_1", None).has_noita_save);
        assert_eq!(
            fs::read_to_string(save00.join("player.xml")).unwrap(),
            "<SinglePlayer/>"
        );

        // 2. Mounted + clear_mounted_save00 == false (in-game): clears snapshot only.
        mgr.activate_slot_for_launch(&noita_save).unwrap();
        write_file(&save00.join("player.xml"), "<LiveMpRun/>");
        write_file(
            &mgr.slot_noita_save_dir("slot_1").join("player.xml"),
            "<StaleSnapshot/>",
        );
        mgr.clear_noita_run(Some(&noita_save), false).unwrap();
        assert!(!mgr.slot_summary("slot_1", None).has_noita_save);
        assert_eq!(
            fs::read_to_string(save00.join("player.xml")).unwrap(),
            "<LiveMpRun/>"
        );

        // 3. Mounted + clear_mounted_save00 == true (on menu): clears live save00 run files
        //    while keeping preserved entries intact, and SP restores cleanly afterward.
        write_file(
            &mgr.slot_noita_save_dir("slot_1").join("player.xml"),
            "<StaleSnapshot2/>",
        );
        mgr.clear_noita_run(Some(&noita_save), true).unwrap();
        assert!(!mgr.slot_summary("slot_1", None).has_noita_save);
        assert!(!save00.join("player.xml").exists());
        assert_eq!(
            fs::read_to_string(save00.join("persistent/flags/ok")).unwrap(),
            "1"
        );
        assert_eq!(
            fs::read_to_string(save00.join("stats/stats.xml")).unwrap(),
            "<Stats/>"
        );
        assert_eq!(
            fs::read_to_string(save00.join("mod_config.xml")).unwrap(),
            "<Mods/>"
        );

        assert!(
            mgr.deactivate_and_restore_singleplayer(&noita_save)
                .unwrap()
        );
        assert_eq!(
            fs::read_to_string(save00.join("player.xml")).unwrap(),
            "<SinglePlayer/>"
        );
        assert!(!mgr.slot_summary("slot_1", None).has_noita_save);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn slot_summary_parses_orbs_and_relative_age() {
        let root = temp_test_dir("slot_summary_rich");
        let slots_root = root.join("save_slots");
        let mgr = SaveSlotManager::new(&slots_root, None);
        let ws = mgr.slot_noita_save_dir("slot_1").join("world_state.xml");
        write_file(
            &ws,
            r#"<Entity><WorldStateComponent><orbs_found_thisrun><primitive>0</primitive><primitive>3</primitive></orbs_found_thisrun></WorldStateComponent></Entity>"#,
        );
        let summary = mgr.slot_summary("slot_1", None);
        assert!(summary.has_noita_save);
        assert_eq!(summary.orb_count, Some(2));
        assert!(summary.last_played_secs.is_some());
        assert_eq!(format_relative_age(1000, 1020), "just now");
        assert_eq!(format_relative_age(1000, 1300), "5m ago");
        assert_eq!(format_relative_age(1000, 8200), "2h ago");
        assert_eq!(format_relative_age(1000, 173800), "2d ago");
        let _ = fs::remove_dir_all(&root);
    }
}
