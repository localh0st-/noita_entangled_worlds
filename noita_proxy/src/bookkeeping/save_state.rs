use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{self, AtomicBool},
    },
    time::UNIX_EPOCH,
};

use tracing::{error, info, warn};

use crate::net::RunInfo;

pub trait SaveStateEntry: bitcode::Encode + bitcode::DecodeOwned {
    const FILENAME: &'static str;
}

#[derive(Debug, Clone, Default)]
pub struct PlayerBackupMeta {
    pub seq: u32,
    pub proxy_seed: u64,
    pub world_num: u32,
}

struct SaveStateInner {
    game_started: AtomicBool,
}

/// Allows persisting extra run state (like chunks). Cleared between runs.
#[derive(Clone)]
pub struct SaveState {
    inner: Arc<SaveStateInner>,
    path: PathBuf,
}

impl SaveState {
    pub(crate) fn new(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref();
        let has_savestate = path.join(format!("{}.bit", RunInfo::FILENAME)).exists();
        info!("Has savestate: {has_savestate}");
        if !has_savestate {
            // Without a run info there is no run to continue, so anything else in here is either
            // stale or from an older format. bitcode is not self describing, so bumping the run
            // info filename is what keeps old saves from being decoded as the new shapes.
            fs::remove_dir_all(path).ok();
        }
        if let Err(err) = fs::create_dir_all(path) {
            error!("Error while creating directories: {err}");
        }
        let path = path.canonicalize().unwrap_or(path.to_path_buf());
        info!("Will save to: {}", path.display());
        Self {
            path,
            inner: Arc::new(SaveStateInner {
                game_started: false.into(),
            }),
        }
    }

    pub(crate) fn save<D: SaveStateEntry>(&self, data: &D) {
        if !self.inner.game_started.load(atomic::Ordering::SeqCst) {
            info!("Skipping save of {}, game not started yet", D::FILENAME);
            return;
        }

        let path = self.path_for_filename(D::FILENAME);
        let encoded = bitcode::encode(data);
        let compressed = lz4_flex::compress_prepend_size(&encoded);
        if let Err(err) = fs::write(&path, compressed) {
            error!("Error while saving to {:?}: {err}", D::FILENAME);
        }
        info!("Saved {}", path.display());
    }

    pub(crate) fn load<D: SaveStateEntry>(&self) -> Option<D> {
        let path = self.path_for_filename(D::FILENAME);
        let data = fs::read(&path)
            .inspect_err(|err| {
                if err.kind() == io::ErrorKind::NotFound {
                    info!("No save for {}, no need to load anything", D::FILENAME)
                } else {
                    warn!("Could not read {:?}: {err}", D::FILENAME)
                }
            })
            .ok()?;
        let data = lz4_flex::decompress_size_prepended(&data)
            .inspect_err(|err| warn!("Could not decompress {:?}: {err}", D::FILENAME))
            .ok()?;
        bitcode::decode(&data)
            .inspect_err(|err| error!("Could not decode {:?}: {err}", D::FILENAME))
            .ok()
    }

    pub(crate) fn mark_game_started(&self) {
        self.inner
            .game_started
            .store(true, atomic::Ordering::SeqCst);
    }

    pub(crate) fn reset(&self) {
        self.inner
            .game_started
            .store(false, atomic::Ordering::SeqCst);
        fs::remove_dir_all(&self.path).ok();
        fs::create_dir_all(&self.path).ok();
        self.clear_player_backup();
    }

    pub(crate) fn save_player_backup(&self, data: &[u8]) {
        let path = self.player_backup_path();
        let tmp = path.with_extension("tmp");
        if let Err(err) = fs::write(&tmp, data) {
            error!("Error writing player backup tmp: {err}");
            return;
        }
        if let Err(err) = fs::rename(&tmp, &path) {
            let _ = fs::write(&path, data);
            let _ = fs::remove_file(&tmp);
            warn!("Fallback write for player backup: {err}");
        }
    }

    pub(crate) fn load_player_backup(&self) -> Option<String> {
        fs::read_to_string(self.player_backup_path()).ok()
    }

    pub(crate) fn player_backup_mtime_secs(&self) -> Option<u64> {
        fs::metadata(self.player_backup_path())
            .ok()?
            .modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs())
    }

    pub(crate) fn save_player_backup_meta(&self, meta: &PlayerBackupMeta) {
        let data = format!("{} {} {}", meta.seq, meta.proxy_seed, meta.world_num);
        let _ = fs::write(self.player_backup_meta_path(), data);
    }

    pub(crate) fn load_player_backup_meta(&self) -> Option<PlayerBackupMeta> {
        let raw = fs::read_to_string(self.player_backup_meta_path()).ok()?;
        let mut parts = raw.split_whitespace();
        let seq = parts.next()?.parse().ok()?;
        let proxy_seed = parts.next()?.parse().ok()?;
        let world_num = parts.next()?.parse().ok()?;
        Some(PlayerBackupMeta {
            seq,
            proxy_seed,
            world_num,
        })
    }

    pub(crate) fn clear_player_backup(&self) {
        let _ = fs::remove_file(self.player_backup_path());
        let _ = fs::remove_file(self.player_backup_meta_path());
    }

    fn player_backup_path(&self) -> PathBuf {
        let base = self.path.parent().unwrap_or(&self.path);
        base.join("player_backup.dat")
    }

    fn player_backup_meta_path(&self) -> PathBuf {
        let base = self.path.parent().unwrap_or(&self.path);
        base.join("player_backup.meta")
    }

    fn path_for_filename(&self, filename: &str) -> PathBuf {
        self.path.join(format!("{filename}.bit"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_clears_game_started_until_restarted() {
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("ew_save_state_reset_test_{pid}"));
        let _ = fs::remove_dir_all(&dir);

        let state = SaveState::new(&dir);
        state.mark_game_started();
        state.save(&RunInfo { seed: 12345 });
        assert_eq!(state.load::<RunInfo>().map(|r| r.seed), Some(12345));

        state.reset();
        state.save(&RunInfo { seed: 67890 });
        assert!(state.load::<RunInfo>().is_none());

        state.mark_game_started();
        state.save(&RunInfo { seed: 67890 });
        assert_eq!(state.load::<RunInfo>().map(|r| r.seed), Some(67890));

        let _ = fs::remove_dir_all(&dir);
    }
}
