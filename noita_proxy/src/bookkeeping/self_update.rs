use std::{
    cmp::Ordering,
    fs::{self, File},
    io, mem,
    path::{Path, PathBuf},
};

use eframe::egui::{Align, Button, Color32, Layout, Ui};
use poll_promise::Promise;
use reqwest::blocking::Client;
use tracing::info;

use crate::{
    lang::{tr, tr_a},
    releases::{Downloader, ReleasesError, Version, get_latest_release},
};

use super::self_restart::SelfRestarter;

struct VersionCheckResult {
    newest: Version,
    ord: Ordering,
}

#[derive(Default)]
enum State {
    #[default]
    Initial,
    Download(Promise<Result<Downloader, ReleasesError>>),
    ReleasesError(ReleasesError),
    ReleasesError2(String),
    Unpack(Promise<Result<(), ReleasesError>>),
}

pub struct SelfUpdateManager {
    latest_check: Promise<Option<VersionCheckResult>>,
    pub request_update: bool,
    state: State,
    startup_exe: Option<PathBuf>,
}

impl Default for SelfUpdateManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SelfUpdateManager {
    pub fn new() -> Self {
        cleanup_old_update_files();
        let startup_exe = std::env::current_exe().ok();
        let latest_check = Promise::spawn_thread("version check", || {
            let client = Client::new();
            get_latest_release(&client)
                .map(|release| release.tag_name)
                .ok()
                .and_then(Version::parse_from_tag)
                .map(|ver| VersionCheckResult {
                    ord: ver.cmp(&Version::current()),
                    newest: ver,
                })
        });
        Self {
            latest_check,
            request_update: false,
            state: State::Initial,
            startup_exe,
        }
    }

    pub fn display_version(&mut self, ui: &mut Ui) {
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.label(concat!("Noita Proxy v", env!("CARGO_PKG_VERSION"),));
            match self.latest_check.ready() {
                Some(&Some(VersionCheckResult {
                    newest: _,
                    ord: Ordering::Equal,
                })) => {
                    ui.label(tr("version_latest"));
                }
                Some(&Some(VersionCheckResult { newest, ord: _ })) => {
                    let button = Button::new(tr_a(
                        "version_new_available",
                        &[("new_version".to_string(), newest.to_string().into())],
                    ))
                    .small()
                    .fill(Color32::RED);
                    if ui.add(button).clicked() {
                        self.request_update = true;
                    }
                }
                Some(None) => {
                    ui.label(tr("version_check_failed"));
                }
                None => {
                    ui.label(tr("version_checking"));
                }
            }
        });
    }

    pub fn self_update(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        match &self.state {
            State::Initial => {
                if ui.button(tr("selfupdate_confirm")).clicked() {
                    let promise = Promise::spawn_thread("get_release", || {
                        proxy_downloader_for("newer.zip".into())
                    });
                    self.state = State::Download(promise)
                }
            }
            State::Download(promise) => match promise.ready() {
                Some(Ok(downloader)) => {
                    downloader.show_progress(ui);
                    match downloader.ready() {
                        Some(Ok(_)) => {
                            let path = downloader.path().to_path_buf();
                            let target_exe = self.startup_exe.clone();
                            let promise: Promise<Result<(), ReleasesError>> =
                                Promise::spawn_thread("unpack", move || {
                                    extract_and_remove_zip(path, target_exe)
                                });
                            self.state = State::Unpack(promise);
                        }
                        Some(Err(_)) => {
                            let State::Download(promise) = mem::take(&mut self.state) else {
                                unreachable!();
                            };
                            self.state =
                                State::ReleasesError(promise.block_and_take().err().unwrap())
                        }
                        None => {}
                    }
                }
                Some(Err(err)) => self.state = State::ReleasesError2(format!("{err:?}")),
                None => {
                    ui.label(tr("selfupdate_receiving_rel_info"));
                    ui.spinner();
                }
            },
            State::Unpack(promise) => match promise.ready() {
                Some(Ok(_)) => {
                    ui.label(tr("selfupdate_updated"));
                    let restarter = self
                        .startup_exe
                        .clone()
                        .map(SelfRestarter::with_exe)
                        .or_else(|| SelfRestarter::new().ok());
                    if let Some(mut r) = restarter {
                        let _ = r.restart();
                    }
                }
                Some(Err(err)) => {
                    ui.label(format!("Could not update proxy: {err}"));
                }
                None => {
                    ctx.request_repaint();
                    ui.label(tr("selfupdate_unpacking"));
                    ui.spinner();
                }
            },
            State::ReleasesError(err) => {
                ui.label(format!("Encountered an error: {err:?}"));
            }
            State::ReleasesError2(err) => {
                ui.label(format!("Encountered an error:\n{err}"));
            }
        }
    }
}

fn proxy_asset_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "noita_proxy-win.zip"
    } else if cfg!(target_os = "macos") {
        "noita_proxy-macos-arm64.zip"
    } else {
        "noita_proxy-linux.zip"
    }
}

fn proxy_bin_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "noita_proxy.exe"
    } else if cfg!(target_os = "macos") {
        "noita_proxy"
    } else {
        "noita_proxy.x86_64"
    }
}

fn steam_lib_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "steam_api64.dll"
    } else if cfg!(target_os = "macos") {
        "libsteam_api.dylib"
    } else {
        "libsteam_api.so"
    }
}

fn old_exe_path(exe_path: &Path) -> PathBuf {
    let mut os = exe_path.as_os_str().to_os_string();
    os.push(".old");
    PathBuf::from(os)
}

fn cleanup_old_update_files() {
    let Ok(exe_path) = std::env::current_exe() else {
        return;
    };
    let _ = fs::remove_file(old_exe_path(&exe_path));
    if let Some(exe_dir) = exe_path.parent() {
        let _ = fs::remove_file(exe_dir.join(format!("{}.tmp", steam_lib_name())));
        let _ = fs::remove_file(exe_dir.join("tmp.exec"));
        let _ = fs::remove_file(exe_dir.join("tmp.lib"));
    }
}

fn proxy_downloader_for(download_path: PathBuf) -> Result<Downloader, ReleasesError> {
    let client = Client::builder().timeout(None).build()?;
    get_latest_release(&client)
        .and_then(|release| release.get_release_assets(&client))
        .and_then(|asset_list| asset_list.find_by_name(proxy_asset_name()).cloned())
        .and_then(|asset| asset.download(&client, &download_path))
}

fn extract_and_remove_zip(
    zip_file: PathBuf,
    startup_exe: Option<PathBuf>,
) -> Result<(), ReleasesError> {
    let reader = File::open(&zip_file)?;
    let exe_path = match startup_exe {
        Some(path) => path,
        None => std::env::current_exe()?,
    };
    let exe_dir = exe_path
        .parent()
        .ok_or_else(|| eyre::eyre!("exe does not have a parent"))?;
    let extract_to = exe_dir.join("tmp.exec");
    let bin_name = proxy_bin_name();
    let mut zip = zip::ZipArchive::new(reader)?;
    info!("Extracting zip file");
    {
        let mut src = zip.by_name(bin_name)?;
        let mut dst = File::create(&extract_to)?;
        io::copy(&mut src, &mut dst)?;
    }
    if let Ok(meta) = fs::metadata(&exe_path) {
        let _ = fs::set_permissions(&extract_to, meta.permissions());
    }

    let lib_name = steam_lib_name();
    let extract_lib_to = exe_dir.join("tmp.lib");
    let target_lib = exe_dir.join(lib_name);
    let old_lib = exe_dir.join(format!("{lib_name}.tmp"));
    {
        let mut src = zip.by_name(lib_name)?;
        let mut dst = File::create(&extract_lib_to)?;
        io::copy(&mut src, &mut dst)?;
        let _ = fs::remove_file(&old_lib);
        if target_lib.exists() {
            fs::rename(&target_lib, &old_lib)?;
        }
        fs::rename(&extract_lib_to, &target_lib)?;
    }

    let old_exe = old_exe_path(&exe_path);
    let _ = fs::remove_file(&old_exe);
    if let Err(err) = fs::rename(&exe_path, &old_exe) {
        let _ = fs::remove_file(&extract_to);
        return Err(err.into());
    }
    if let Err(err) = fs::rename(&extract_to, &exe_path) {
        let _ = fs::rename(&old_exe, &exe_path);
        let _ = fs::remove_file(&extract_to);
        return Err(err.into());
    }
    if !cfg!(windows) {
        let _ = fs::remove_file(&old_exe);
        let _ = fs::remove_file(&old_lib);
    }

    info!("Zip file extracted");
    let _ = fs::remove_file(&zip_file);
    Ok(())
}
