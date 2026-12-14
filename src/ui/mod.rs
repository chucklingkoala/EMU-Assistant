//! egui front-end: Export (ES-DE -> drive), Deploy (drive -> this machine) and
//! Update (newer ES-DE / emulator builds), plus the Settings and Restore windows.

mod bringback_view;
mod fill_view;
mod games_view;
mod handheld;
mod handheld_list;
mod handheld_main;
mod handheld_screens;
mod handheld_view;
mod play_view;
mod self_update;
mod settings;
mod shell;
mod sync_view;
mod theme;
mod update_view;
mod widgets;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::{unbounded, Receiver, TryRecvError};
use eframe::egui::{self, Color32, RichText};

use crate::config::{self, Config, HandheldStart};
use crate::deploy;
use crate::drives::{self, DriveInfo};
use crate::extras::{self, DriveEmu};
use crate::fsutil::human_bytes;
use crate::games::{self, GameList};
use crate::gauge::{self, TankReading, TankTextures, ACCENT};
use crate::manifest::{self, Manifest};
use crate::paths::{eq_ci, mirror, normalize, volume_root};
use crate::plan::{self, Mapper, Plan, PlanOptions, Selection};
use crate::play;
use crate::scan::{self, Catalog, Roots};
use crate::sync::{self, Event, Progress, Report};
use crate::update::app::{self as app_update, AppRelease, OldCopy};
use crate::update::archive::{BackupKind, BackupMeta};
use crate::update::sources::{self, Kind};
use crate::update::{self, Status, UpdateItem};
use crate::APP_NAME;
use crate::bringback::{self, Direction};
use crate::consoles::{self, NewConsole};
use crate::dropped::Removal;
use crate::paths::key;

pub use handheld_view::Asked;
use theme::*;
use widgets::*;

use crate::select::{self, emu_bytes, fat32_problems, fmt_secs, report_summary};

const MAX_LOG: usize = 5000;

fn space_problems(plan: &Plan) -> Vec<String> {
    select::space_problems(plan, |vol| drives::free_space(Path::new(vol)))
}

#[derive(PartialEq, Clone, Copy, serde::Serialize)]
enum Mode {
    Export,
    Deploy,
    Update,
    BringBack,
}

#[derive(PartialEq, Clone, Copy)]
enum SettingsTab {
    General,
    Export,
    Deploy,
    Updates,
    Sources,
    About,
}

/// Messages from scan / analyze worker threads.
enum Msg<T> {
    Status(String),
    Done(anyhow::Result<T>),
}

/// Buttons of the Export profile row.
enum ProfileAction {
    Switch(Option<String>),
    StartNew,
    StartRename,
    Delete,
    Commit,
    Cancel,
}

/// What a finished copy-style job was, to decide what happens next.
#[derive(Clone, Copy)]
enum After {
    /// Export / deploy: analyze again.
    Replan,
    Updated,
    Restored,
    /// EMU Assistant itself was replaced: restart it.
    AppUpdated,
    /// Bring back: look for changes again.
    BroughtBack,
    /// Direct play was turned on, off, or got downloads: reload the manifest, check again.
    PlayChanged,
}

enum Job {
    Scan { rx: Receiver<Msg<Catalog>>, cancel: Arc<AtomicBool> },
    Plan { rx: Receiver<Msg<Plan>>, cancel: Arc<AtomicBool>, fp: String },
    Check { rx: Receiver<Msg<Vec<UpdateItem>>>, cancel: Arc<AtomicBool> },
    Copy { rx: Receiver<Event>, cancel: Arc<AtomicBool>, after: After },
    /// Deploy: listing the games of some systems on the drive; then opens the picker for `open`.
    Games { rx: Receiver<Msg<Vec<(String, GameList)>>>, cancel: Arc<AtomicBool>, open: Option<String> },
    /// Bring back: comparing the emulator folders.
    Find { rx: Receiver<Msg<bringback::Found>>, cancel: Arc<AtomicBool> },
    /// Export: looking up the files of games to remove from the drive `dest`.
    Removal { rx: Receiver<Msg<Removal>>, cancel: Arc<AtomicBool>, dest: String },
    /// Direct play: checking the drive.
    PlayCheck { rx: Receiver<Msg<play::Report>>, cancel: Arc<AtomicBool> },
}

impl Job {
    fn cancel(&self) {
        match self {
            Job::Scan { cancel, .. }
            | Job::Plan { cancel, .. }
            | Job::Check { cancel, .. }
            | Job::Copy { cancel, .. }
            | Job::Games { cancel, .. }
            | Job::Find { cancel, .. }
            | Job::Removal { cancel, .. }
            | Job::PlayCheck { cancel, .. } => cancel.store(true, Ordering::Relaxed),
        }
    }
}

/// The ticked consoles and the picked games.
type Chosen = (BTreeSet<String>, BTreeMap<String, BTreeSet<String>>);

/// Files ticked in one backup of the Restore window.
struct RestorePick {
    files: BTreeSet<String>,
    expanded: bool,
}

pub struct App {
    cfg: Config,
    mode: Mode,
    // export
    es_root: String,
    dest: String,
    export_cat: Option<Arc<Catalog>>,
    // deploy
    pkg_root: String,
    manifest: Option<Manifest>,
    deploy_cat: Option<Arc<Catalog>>,
    t_es: String,
    t_rom: String,
    t_media: String,
    // selection & options
    sel: Selection,
    emu_override: BTreeMap<String, bool>,
    filter: String,
    prune: bool,
    /// System whose game picker is open, and the picker's filter text.
    games_open: Option<String>,
    games_filter: String,
    games_view: games_view::View,
    games_rows: games_view::Rows,
    /// Export: the Fill window, and the consoles and games the kept rules chose.
    fill: Option<fill_view::FillWindow>,
    rules_sel: Option<Chosen>,
    /// Export: games to remove from the drive, waiting for a yes.
    removal: Option<Arc<Removal>>,
    /// Deploy: the profile on the drive whose selection is ticked (None: everything).
    deploy_profile: Option<String>,
    /// Export: a profile name being typed: (the profile being renamed, or None for a new one; text).
    profile_edit: Option<(Option<String>, String)>,
    // bring back
    bb_dir: Direction,
    bb_found: Option<Arc<bringback::Found>>,
    /// Indices into `bb_found.items`.
    bb_ticked: BTreeSet<usize>,
    /// Groups opened or closed by the user, away from their default ("emu" or "emu/Class").
    bb_toggled: BTreeSet<String>,
    // direct play
    play_open: bool,
    play_report: Option<Arc<play::Report>>,
    /// Emulators ticked for portable mode.
    play_portable: BTreeSet<String>,
    /// Emulators (and "ES-DE", "cores") ticked for download.
    play_download: BTreeSet<String>,
    play_confirm_off: bool,
    play_remove_added: bool,
    /// Export: the destination is a direct-play drive another machine set up (its roots
    /// and machine name), and the destination text that was checked.
    export_merge: Option<(Roots, String)>,
    export_merge_for: String,
    /// Run from a drive: the ES-DE folder on it, which Update programs starts with.
    drive_es: Option<PathBuf>,
    /// Export: what the destination drive has of this machine's `Emulators` folder.
    /// Empty without a destination.
    drive_emus: BTreeMap<String, DriveEmu>,
    /// Export to another PC's drive: this PC's consoles that its ES-DE lacks.
    consoles: Vec<NewConsole>,
    /// Export: other machines that added ROMs to the destination drive.
    export_contributors: Vec<String>,
    // update
    upd_items: Vec<UpdateItem>,
    upd_root: Option<PathBuf>,
    upd_checked: bool,
    /// Outcome of the last update / restore: (text, succeeded).
    upd_result: Option<(String, bool)>,
    // windows
    settings_open: bool,
    settings_tab: SettingsTab,
    /// Program outlined in Update sources, and whether to scroll to it.
    settings_focus: Option<(String, bool)>,
    restore_open: bool,
    backups: Vec<(PathBuf, BackupMeta)>,
    restore_picks: BTreeMap<PathBuf, RestorePick>,
    // EMU Assistant's own updates
    app_rx: Option<Receiver<anyhow::Result<Option<AppRelease>>>>,
    /// A newer release, once a check found one.
    app_release: Option<AppRelease>,
    /// Result of the last check for Settings: (text, is an error).
    app_check_note: Option<(String, bool)>,
    app_window: bool,
    app_error: Option<String>,
    restart: bool,
    /// Older copies installed on this machine, offered for replacement by the drive's exe.
    old_copies: Vec<(OldCopy, bool)>,
    old_copies_dismissed: bool,
    handheld: handheld_view::Handheld,
    // state
    drives: Vec<DriveInfo>,
    job: Option<Job>,
    status: String,
    cur_fp: String,
    plan: Option<(String, Arc<Plan>)>,
    progress: Option<Progress>,
    copy_started: Option<Instant>,
    report: Option<Report>,
    log: Vec<String>,
    confirm_prune: bool,
    confirm_close: bool,
    /// Quit as soon as the cancelled job has stopped.
    quit_when_idle: bool,
    /// A job just finished: flash the taskbar button if the window isn't in front.
    attention: bool,
    tank: TankTextures,
    icon: egui::TextureHandle,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, asked: Asked) -> Self {
        apply_theme(&cc.egui_ctx);
        let cfg = config::load();
        let mut app = App {
            mode: Mode::Export,
            es_root: String::new(),
            dest: cfg.dest.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
            export_cat: None,
            pkg_root: String::new(),
            manifest: None,
            deploy_cat: None,
            t_es: String::new(),
            t_rom: String::new(),
            t_media: String::new(),
            sel: Selection::default(),
            emu_override: BTreeMap::new(),
            filter: String::new(),
            prune: false,
            games_open: None,
            games_filter: String::new(),
            games_view: Default::default(),
            games_rows: Default::default(),
            fill: None,
            rules_sel: None,
            removal: None,
            deploy_profile: None,
            profile_edit: None,
            bb_dir: Direction::ToDrive,
            bb_found: None,
            bb_ticked: BTreeSet::new(),
            bb_toggled: BTreeSet::new(),
            play_open: false,
            play_report: None,
            play_portable: BTreeSet::new(),
            play_download: BTreeSet::new(),
            play_confirm_off: false,
            play_remove_added: false,
            export_merge: None,
            export_merge_for: String::new(),
            drive_es: None,
            drive_emus: BTreeMap::new(),
            consoles: Vec::new(),
            export_contributors: Vec::new(),
            upd_items: Vec::new(),
            upd_root: None,
            upd_checked: false,
            upd_result: None,
            settings_open: false,
            settings_tab: SettingsTab::General,
            settings_focus: None,
            restore_open: false,
            backups: Vec::new(),
            restore_picks: BTreeMap::new(),
            app_rx: None,
            app_release: None,
            app_check_note: None,
            app_window: false,
            app_error: None,
            restart: false,
            old_copies: Vec::new(),
            old_copies_dismissed: false,
            handheld: Default::default(),
            drives: drives::list(),
            job: None,
            status: String::new(),
            cur_fp: String::new(),
            plan: None,
            progress: None,
            copy_started: None,
            report: None,
            log: Vec::new(),
            confirm_prune: false,
            confirm_close: false,
            quit_when_idle: false,
            attention: false,
            tank: TankTextures::load(&cc.egui_ctx),
            icon: gauge::load_png(&cc.egui_ctx, "app_icon", crate::ICON_PNG, Some(64)),
            cfg,
        };
        thread::spawn(app_update::cleanup);
        let exe = std::env::current_exe().ok();
        let exe_dir = exe.as_ref().and_then(|p| p.parent().map(Path::to_path_buf));
        let on_drive = exe_dir.as_ref().is_some_and(|d| manifest::exists(d));
        // remember where this machine keeps EMU Assistant, so a newer one on a drive can update it
        if let (false, false, Some(exe)) = (cfg!(debug_assertions), on_drive, &exe) {
            if app.cfg.home_exe.as_ref() != Some(exe) {
                app.cfg.home_exe = Some(exe.clone());
                config::save(&app.cfg);
            }
        }
        if !cfg!(debug_assertions) && app.cfg.check_app_updates() {
            app.start_app_check();
        }
        let mut start = crate::device::Start { asked: asked.on, on_drive, ..Default::default() };
        if asked.on && (asked.folder.is_some() || !on_drive) {
            // --handheld from a shortcut: the drive in the command, or the one that is plugged in
            app.mode = Mode::Deploy;
            let dir = asked.folder.or_else(|| handheld::find_package(&app.cfg));
            app.pkg_root = dir.map(|d| normalize(&d).display().to_string()).unwrap_or_default();
            if !app.pkg_root.is_empty() {
                app.load_package();
            }
        } else if let Some(dir) = exe_dir.filter(|_| on_drive) {
            // started from a drive that holds an export: deploy
            app.mode = Mode::Deploy;
            app.pkg_root = dir.display().to_string();
            app.load_package();
            app.drive_es = app.deploy_cat.as_ref().map(|c| mirror(&dir, &c.roots.es_root)).filter(|p| scan::is_es_root(p));
        } else if let Some(root) = scan::detect_es_root_near_exe().or_else(|| app.cfg.es_root.clone()) {
            app.es_root = root.display().to_string();
            app.start_scan();
        } else {
            app.status = "Pick your ES-DE folder to begin.".into();
        }
        if let Some(m) = &app.manifest {
            (start.known, start.source) = handheld::known_here(m, &app.cfg);
        }
        // only looked up when it can matter
        start.handheld = start.known && crate::device::is_handheld(|| {
            app.handheld.pads.poll();
            app.handheld.pads.connected()
        });
        if start.opens(app.cfg.handheld) {
            app.enter_handheld();
        }
        app
    }

    fn log(&mut self, s: impl Into<String>) {
        self.log.push(s.into());
        if self.log.len() > MAX_LOG {
            self.log.drain(..self.log.len() - MAX_LOG);
        }
    }

    fn cat(&self) -> Option<Arc<Catalog>> {
        match self.mode {
            Mode::Export => self.export_cat.clone(),
            Mode::Deploy => self.deploy_cat.clone(),
            Mode::Update | Mode::BringBack => None,
        }
    }

    fn target_roots(&self) -> Roots {
        Roots {
            es_root: normalize(Path::new(self.t_es.trim())),
            rom_dir: normalize(Path::new(self.t_rom.trim())),
            media_dir: normalize(Path::new(self.t_media.trim())),
        }
    }

    fn fingerprint(&self) -> String {
        serde_json::to_string(&(
            self.mode,
            self.es_root.trim(),
            self.dest.trim(),
            self.pkg_root.trim(),
            self.t_es.trim(),
            self.t_rom.trim(),
            self.t_media.trim(),
            &self.sel,
            self.cfg.protect_newer(),
            self.prune,
        ))
        .unwrap_or_default()
    }

    fn plan_is_fresh(&self) -> bool {
        self.plan.as_ref().is_some_and(|(fp, _)| *fp == self.cur_fp)
    }

    // ---------- selection ----------

    fn apply_defaults(&mut self) {
        self.plan = None;
        self.report = None;
        self.progress = None;
        self.games_open = None;
        self.fill = None;
        self.removal = None;
        let Some(cat) = self.cat() else { return };
        match self.mode {
            Mode::Update | Mode::BringBack => {}
            Mode::Export => {
                self.sel = select::export_selection(&cat, &self.cfg);
                self.emu_override = self.cfg.emu_override.clone();
                self.apply_rules();
            }
            Mode::Deploy => {
                let profile = self.deploy_profile.as_ref().and_then(|n| self.manifest.as_ref()?.profiles.get(n)).cloned();
                match profile {
                    Some(p) => (self.sel, self.emu_override) = select::deploy_profile_selection(&cat, &self.cfg, &p),
                    None => {
                        self.sel = select::deploy_selection(&cat, &self.cfg);
                        self.emu_override.clear();
                    }
                }
                // what was chosen here before
                if let Some(c) = self.cfg.device_choice.get(&key(&cat.roots.es_root)).filter(|c| c.profile == self.deploy_profile) {
                    c.apply(&cat, &mut self.sel, &mut self.emu_override);
                }
                // picked games need the drive's game lists
                if self.job.is_none() {
                    let picked: Vec<String> = self.sel.games.keys().cloned().collect();
                    self.start_list_games(&picked, None);
                }
            }
        }
    }

    /// Deploy: remembers what is ticked here, as changes to what the package offers.
    fn remember_choice(&mut self) {
        let (Mode::Deploy, Some(cat)) = (self.mode, self.deploy_cat.clone()) else { return };
        let profile = self.deploy_profile.as_ref().and_then(|n| self.manifest.as_ref()?.profiles.get(n));
        let (sel, emus) = match profile {
            Some(p) => select::deploy_profile_selection(&cat, &self.cfg, p),
            None => (select::deploy_selection(&cat, &self.cfg), BTreeMap::new()),
        };
        let mut c = select::Choice::between(&cat, (&sel, &emus), (&self.sel, &self.emu_override));
        c.profile = self.deploy_profile.clone();
        let id = key(&cat.roots.es_root);
        if c.is_empty() {
            self.cfg.device_choice.remove(&id);
        } else {
            self.cfg.device_choice.insert(id, c);
        }
        config::save(&self.cfg);
    }

    /// Deploy: ticks what the package offers for `profile`, without earlier changes.
    fn pick_deploy_profile(&mut self, profile: Option<String>) {
        self.deploy_profile = profile;
        if let Some(cat) = &self.deploy_cat {
            self.cfg.device_choice.remove(&key(&cat.roots.es_root));
        }
        self.apply_defaults();
    }

    /// Export: copies what is on screen into the config's working selection. Only after a
    /// scan, when the selection is the real one.
    fn capture_selection(&mut self) {
        if self.mode != Mode::Export || self.export_cat.is_none() {
            return;
        }
        let dest = normalize(Path::new(self.dest.trim()));
        self.cfg.dest = (!dest.as_os_str().is_empty()).then_some(dest);
        self.cfg.systems = self.sel.systems.clone();
        self.cfg.globals = Some(self.sel.globals.clone());
        self.cfg.media = Some(self.sel.media);
        self.cfg.gamelists = Some(self.sel.gamelists);
        self.cfg.emu_override = self.emu_override.clone();
        self.cfg.games = self.sel.games.clone();
        self.cfg.no_console = self.sel.no_console.clone();
        self.cfg.no_art = self.sel.no_art.clone();
    }

    fn profile_action(&mut self, a: ProfileAction) {
        match a {
            ProfileAction::Switch(name) => {
                self.capture_selection();
                self.cfg.switch_profile(name.as_deref());
                if let Some(d) = &self.cfg.dest {
                    self.dest = d.display().to_string();
                }
                config::save(&self.cfg);
                self.apply_defaults();
            }
            ProfileAction::StartNew => self.profile_edit = Some((None, String::new())),
            ProfileAction::StartRename => self.profile_edit = self.cfg.active_profile.clone().map(|n| (Some(n.clone()), n)),
            ProfileAction::Delete => {
                if let Some(n) = self.cfg.active_profile.take() {
                    self.cfg.profiles.remove(&n);
                    config::save(&self.cfg);
                }
            }
            ProfileAction::Cancel => self.profile_edit = None,
            ProfileAction::Commit => {
                let Some((old, text)) = self.profile_edit.take() else { return };
                let name = text.trim().to_string();
                match old {
                    None => {
                        self.capture_selection();
                        self.cfg.store_active();
                        self.cfg.profiles.insert(name.clone(), self.cfg.snapshot());
                        self.cfg.active_profile = Some(name);
                    }
                    Some(old) => {
                        if let Some(p) = self.cfg.profiles.remove(&old) {
                            self.cfg.profiles.insert(name.clone(), p);
                        }
                        if self.cfg.active_profile.as_deref() == Some(old.as_str()) {
                            self.cfg.active_profile = Some(name);
                        }
                    }
                }
                config::save(&self.cfg);
            }
        }
    }

    /// Emulators referenced by the selected systems: id -> (used by default/override, system names).
    fn relevant_emus(&self, cat: &Catalog) -> BTreeMap<String, (bool, Vec<String>)> {
        select::relevant_emus(cat, &self.sel)
    }

    fn effective_emus(&self) -> BTreeSet<String> {
        let Some(cat) = self.cat() else { return BTreeSet::new() };
        if self.mode == Mode::Export && self.export_merge.is_some() {
            return select::added_emus(&cat, &self.emu_override, &self.drive_emus);
        }
        select::effective_emus(&cat, &self.sel, &self.emu_override)
    }

    fn picked_games<'a>(&'a self, s: &'a scan::SysEntry) -> Option<(&'a GameList, &'a BTreeSet<String>)> {
        select::picked_games(s, &self.sel)
    }

    fn rom_bytes(&self, s: &scan::SysEntry) -> (u64, f64) {
        select::rom_bytes(s, &self.sel)
    }

    fn system_bytes(&self, s: &scan::SysEntry) -> u64 {
        select::system_bytes(s, &self.sel)
    }

    /// Opens the game picker, listing the games on the drive first in Deploy mode.
    fn open_games(&mut self, name: &str) {
        if self.mode == Mode::Deploy && self.start_list_games(&[name.to_string()], Some(name.to_string())) {
            return;
        }
        self.games_filter.clear();
        self.games_open = Some(name.to_string());
    }

    /// Deploy: lists the games on the drive of those `names` that aren't listed yet, on a
    /// worker thread. Returns false when there is nothing to list.
    fn start_list_games(&mut self, names: &[String], open: Option<String>) -> bool {
        let Some(cat) = &self.deploy_cat else { return false };
        let pkg = normalize(Path::new(self.pkg_root.trim()));
        let todo: Vec<(String, PathBuf, Option<PathBuf>)> = cat
            .systems
            .iter()
            .filter(|s| s.games.is_none() && names.contains(&s.name))
            .map(|s| (s.name.clone(), mirror(&pkg, &s.rom_dir), s.gamelist_dir.as_ref().map(|d| mirror(&pkg, d))))
            .collect();
        if todo.is_empty() {
            return false;
        }
        let (tx, rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        thread::spawn(move || {
            let mut out = Vec::new();
            for (name, dir, gamelist) in todo {
                if c.load(Ordering::Relaxed) {
                    let _ = tx.send(Msg::Done(Err(anyhow::anyhow!("cancelled"))));
                    return;
                }
                let _ = tx.send(Msg::Status(format!("Listing the {name} games on the drive…")));
                let mut list = games::list(&dir);
                if let Some(g) = gamelist {
                    crate::esde::gamelist::read(&g.join("gamelist.xml")).describe(&mut list);
                }
                out.push((name, list));
            }
            let _ = tx.send(Msg::Done(Ok(out)));
        });
        self.status = "Listing games on the drive…".into();
        self.job = Some(Job::Games { rx, cancel, open });
        true
    }

    /// Applies the picker's ticks: every game means no filter (new games are copied too),
    /// none unticks the system.
    fn set_games(&mut self, system: &str, picked: BTreeSet<String>, total: usize) {
        select::set_games(&mut self.sel, system, picked, total);
        if self.mode == Mode::Export {
            self.cfg.games = self.sel.games.clone();
            config::save(&self.cfg);
        }
    }

    fn selected_bytes(&self, cat: &Catalog) -> u64 {
        select::selected_bytes(cat, &self.sel)
    }

    // ---------- jobs ----------

    fn start_scan(&mut self) {
        let root = normalize(Path::new(self.es_root.trim()));
        if root.as_os_str().is_empty() {
            return;
        }
        let (tx, rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        thread::spawn(move || {
            let res = scan::scan(&root, &c, &mut |s| {
                let _ = tx.send(Msg::Status(s));
            });
            let _ = tx.send(Msg::Done(res));
        });
        self.export_cat = None;
        self.plan = None;
        self.report = None;
        self.status = "Scanning…".into();
        self.job = Some(Job::Scan { rx, cancel });
    }

    fn load_package(&mut self) {
        let root = normalize(Path::new(self.pkg_root.trim()));
        self.manifest = None;
        self.deploy_cat = None;
        match manifest::load(&root) {
            Ok(Some(m)) => {
                // where this package went on this machine last time, else the same folders
                let r = self.cfg.deploy_targets.get(&key(&m.catalog.roots.es_root)).cloned().unwrap_or_else(|| m.catalog.roots.clone());
                self.t_es = r.es_root.display().to_string();
                self.t_rom = r.rom_dir.display().to_string();
                self.t_media = r.media_dir.display().to_string();
                self.status = format!("Loaded package with {} systems", m.catalog.systems.len());
                if !m.complete {
                    self.log("Warning: the last export to this drive did not finish cleanly. Missing files are reported during Analyze.");
                }
                self.deploy_cat = Some(Arc::new(m.catalog.clone()));
                // this machine's profile, when the drive has it
                self.deploy_profile = self.cfg.device_profile.clone().filter(|p| m.profiles.contains_key(p));
                // on the machine that exported it, saves come from the drive; elsewhere they go to it
                let here = std::env::var("COMPUTERNAME").unwrap_or_default();
                self.bb_dir = if !here.is_empty() && m.source_machine.eq_ignore_ascii_case(&here) { Direction::ToMachine } else { Direction::ToDrive };
                self.bb_found = None;
                self.bb_ticked.clear();
                self.play_report = None;
                self.play_download.clear();
                self.manifest = Some(m);
                self.apply_defaults();
                self.find_old_copies();
            }
            Ok(None) => self.status = format!("No EMU Assistant package found in {}", root.display()),
            Err(e) => self.status = format!("Could not read package: {e:#}"),
        }
    }

    fn mapper(&self) -> Result<Mapper, String> {
        let abs = |s: &str, what: &str| {
            let p = normalize(Path::new(s.trim()));
            if p.is_absolute() {
                Ok(p)
            } else {
                Err(format!("{what} must be a full path"))
            }
        };
        match self.mode {
            Mode::Update => Err("not used in Update mode".into()),
            Mode::Export => {
                let dest = abs(&self.dest, "Destination")?;
                if !dest.is_dir() {
                    return Err(format!("Destination {} does not exist", dest.display()));
                }
                // a direct-play drive another machine set up only takes this machine's ROMs
                match (&self.export_merge, &self.export_cat) {
                    (Some((owner, _)), Some(cat)) => Ok(Mapper::merge(&dest, &cat.roots, owner)),
                    _ => Ok(Mapper::Export { dest_root: dest }),
                }
            }
            Mode::Deploy | Mode::BringBack => {
                let cat = self.deploy_cat.as_ref().ok_or_else(|| "Load a package first".to_string())?;
                let pkg = abs(&self.pkg_root, "Package folder")?;
                abs(&self.t_es, "Target ES-DE folder")?;
                abs(&self.t_rom, "Target ROM folder")?;
                abs(&self.t_media, "Target media folder")?;
                let m = Mapper::deploy(&pkg, &cat.roots, &self.target_roots());
                // direct play's changes stay on the drive
                Ok(match &self.manifest {
                    Some(man) if man.play.is_some() => m.with_overlay(play::overlay(&pkg, man)),
                    _ => m,
                })
            }
        }
    }

    /// Export: whether the destination is a direct-play drive another machine set up, and
    /// which emulators it has.
    pub(super) fn refresh_export_merge(&mut self) {
        let dest = normalize(Path::new(self.dest.trim()));
        self.export_merge_for = self.dest.clone();
        let m = if dest.is_absolute() && dest.is_dir() { manifest::load(&dest).ok().flatten() } else { None };
        self.export_contributors = m.as_ref().map(|m| m.contributors.keys().cloned().collect()).unwrap_or_default();
        self.export_merge = match (&self.export_cat, &m) {
            (Some(cat), Some(m)) => play::merge_owner(m, &cat.roots.es_root),
            _ => None,
        };
        (self.drive_emus, self.consoles) = match &self.export_cat {
            Some(cat) if dest.is_absolute() && dest.is_dir() => {
                let es = mirror(&dest, self.export_merge.as_ref().map_or(&cat.roots.es_root, |(r, _)| &r.es_root));
                let emus = extras::drive_state(cat, &es, &m.as_ref().map(|m| m.adding.clone()).unwrap_or_default());
                // the drive's own PC sends its custom systems and themes as they are
                let new = m.filter(|_| self.export_merge.is_some()).map(|m| consoles::new_consoles(cat, &es, &m, &emus)).unwrap_or_default();
                (emus, new)
            }
            _ => Default::default(),
        };
    }

    /// Export: makes the ES-DE on the destination drive know an emulator that is there.
    fn register_on_drive(&mut self, id: &str) {
        let (Some(cat), dest) = (self.export_cat.clone(), normalize(Path::new(self.dest.trim()))) else { return };
        let res = manifest::load(&dest).and_then(|m| {
            let mut m = m.ok_or_else(|| anyhow::anyhow!("there is no EMU Assistant export on the drive"))?;
            let lines = extras::register(&dest, &mut m, &cat, &[id.to_string()].into());
            manifest::save(&dest, &m)?;
            Ok(lines)
        });
        match res {
            Ok(lines) => {
                for l in lines {
                    self.log(l);
                }
                self.refresh_export_merge();
                let done = self.drive_emus.get(id).is_some_and(|e| !e.register);
                self.status = if done { format!("{} is registered with the drive's ES-DE", emu_name(id)) } else { format!("{}: see the log", emu_name(id)) };
            }
            Err(e) => self.status = format!("Could not register {}: {e:#}", emu_name(id)),
        }
    }

    fn start_plan(&mut self) {
        let Some(cat) = self.cat() else { return };
        if self.mode == Mode::Export {
            self.refresh_export_merge();
            // what the drive has decides which emulators go along
            self.sel.emulators = self.effective_emus();
            self.cur_fp = self.fingerprint();
        }
        let merge = self.mode == Mode::Export && self.export_merge.is_some();
        let mapper = match self.mapper() {
            Ok(m) => m,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        // a picked game list that isn't read yet would copy every game of the system
        let unlisted: Vec<String> = cat
            .systems
            .iter()
            .filter(|s| s.games.is_none() && self.sel.systems.contains(&s.name) && self.sel.games.contains_key(&s.name))
            .map(|s| s.name.clone())
            .collect();
        if !unlisted.is_empty() {
            if self.job.is_none() {
                self.start_list_games(&unlisted, None);
            }
            self.status = "Reading the picked games on the drive first; press Analyze again when that is done.".into();
            return;
        }
        let groups = if merge {
            let (mut g, warnings) = plan::merge_groups(&cat, &self.sel);
            g.extend(consoles::art_groups(&cat, &self.consoles, &self.sel));
            for w in warnings.into_iter().chain(consoles::warnings(&self.consoles, &self.sel)) {
                self.log(format!("Warning: {w}"));
            }
            g
        } else {
            plan::groups_for(&cat, &self.sel)
        };
        if groups.is_empty() {
            self.status = "Nothing selected".into();
            return;
        }
        let opts = PlanOptions { protect_newer: self.cfg.protect_newer(), prune: self.prune && !merge, add_only: merge };
        let (tx, rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        // an ordinary export also looks for games on the drive that aren't picked any more
        let dropped = (self.mode == Mode::Export && !merge)
            .then(|| (self.sel.clone(), self.cfg.active_profile.clone(), normalize(Path::new(self.dest.trim()))));
        thread::spawn(move || {
            let mut res = plan::build(&groups, &mapper, &opts, &c, &mut |s| {
                let _ = tx.send(Msg::Status(s));
            });
            if let (Ok(p), Some((sel, profile, dest))) = (&mut res, dropped) {
                if let Ok(Some(m)) = manifest::load(&dest) {
                    p.dropped = crate::dropped::find(&cat, &sel, profile.as_deref(), &dest, &m);
                }
            }
            let _ = tx.send(Msg::Done(res));
        });
        self.plan = None;
        self.report = None;
        self.progress = None;
        self.status = "Analyzing…".into();
        self.job = Some(Job::Plan { rx, cancel, fp: self.cur_fp.clone() });
    }

    fn remember_export(&mut self, dest: &Path) {
        self.capture_selection();
        self.cfg.es_root = Some(normalize(Path::new(self.es_root.trim())));
        self.cfg.dest = Some(dest.to_path_buf());
        self.cfg.store_active();
        config::save(&self.cfg);
    }

    fn start_copy(&mut self) {
        let Some((_, plan)) = self.plan.clone() else { return };
        let (tx, rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        let verify = self.cfg.verify();
        match self.mode {
            Mode::Update | Mode::BringBack => return,
            Mode::Export => {
                let (Some(cat), Ok(mapper)) = (self.export_cat.clone(), self.mapper()) else {
                    return;
                };
                let merge = matches!(mapper, Mapper::Merge { .. });
                let dest_root = normalize(Path::new(self.dest.trim()));
                let sel = self.sel.clone();
                let copy_exe = self.cfg.copy_exe();
                let profile = self.cfg.active_profile.clone();
                self.remember_export(&dest_root);
                thread::spawn(move || {
                    let _awake = crate::power::KeepAwake::start();
                    let job = crate::export::Job {
                        cat: &cat,
                        sel: &sel,
                        plan: &plan,
                        dest_root: &dest_root,
                        profile: profile.as_deref(),
                        verify,
                        copy_exe,
                        merge,
                    };
                    let report = crate::export::run(&job, &c, &tx);
                    let _ = tx.send(Event::Done(report));
                });
            }
            Mode::Deploy => {
                let target = self.target_roots();
                let fix_settings = self.cfg.fix_settings();
                if self.manifest.as_ref().is_some_and(|m| !m.profiles.is_empty()) {
                    self.cfg.device_profile = self.deploy_profile.clone();
                }
                self.remember_choice();
                self.remember_targets();
                thread::spawn(move || {
                    let _awake = crate::power::KeepAwake::start();
                    let report = sync::execute(&plan, verify, &c, &tx);
                    if !report.cancelled && fix_settings {
                        match deploy::fix_settings(&target) {
                            Ok(msgs) => msgs.into_iter().for_each(|m| {
                                let _ = tx.send(Event::Log(m));
                            }),
                            Err(e) => {
                                let _ = tx.send(Event::Log(format!("Could not update es_settings.xml: {e:#}")));
                            }
                        }
                    }
                    let _ = tx.send(Event::Done(report));
                });
            }
        }
        self.begin_copy_job(rx, cancel, After::Replan, "Copying…");
    }

    /// Remembers this machine's target folders for the loaded package (saves the config).
    fn remember_targets(&mut self) {
        if let Some(cat) = &self.deploy_cat {
            self.cfg.deploy_targets.insert(key(&cat.roots.es_root), self.target_roots());
        }
        config::save(&self.cfg);
    }

    // ---------- bring back ----------

    /// Runs `f` as if this tab was open: the handheld screen does more than one thing.
    fn in_mode(&mut self, mode: Mode, f: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.mode, mode);
        f(self);
        self.mode = before;
    }

    fn start_find(&mut self) {
        self.in_mode(Mode::BringBack, Self::find_saves);
    }

    fn find_saves(&mut self) {
        let Some(cat) = self.deploy_cat.clone() else { return };
        let mapper = match self.mapper() {
            Ok(m) => m,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let dir = self.bb_dir;
        let (tx, rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        thread::spawn(move || {
            let res = bringback::find(&cat, &mapper, dir, &c, &mut |s| {
                let _ = tx.send(Msg::Status(s));
            });
            // direct play's own files on the drive are not saves to carry
            let res = res.map(|mut f| {
                if let Some(o) = mapper.overlay() {
                    f.items.retain(|i| {
                        let drive_side = if dir == Direction::ToDrive { &i.dst } else { &i.src };
                        !o.hides(drive_side) && !o.swap.contains_key(&crate::paths::key(drive_side))
                    });
                }
                f
            });
            let _ = tx.send(Msg::Done(res));
        });
        self.bb_found = None;
        self.bb_ticked.clear();
        self.report = None;
        self.progress = None;
        self.status = "Looking for changes…".into();
        self.job = Some(Job::Find { rx, cancel });
    }

    fn start_bring_back(&mut self) {
        self.in_mode(Mode::BringBack, Self::copy_saves);
    }

    fn copy_saves(&mut self) {
        let (Some(found), Some(cat), Ok(mapper)) = (self.bb_found.clone(), self.deploy_cat.clone(), self.mapper()) else { return };
        // emulators running here could be writing the files right now
        let running: BTreeSet<String> = self
            .bb_ticked
            .iter()
            .filter_map(|&i| found.items.get(i))
            .map(|i| i.emu.clone())
            .filter(|id| cat.emulators.get(id).and_then(|e| e.exe.as_ref()).is_some_and(|exe| update::in_use(&mapper.dst(exe))))
            .collect();
        for id in &running {
            self.log(format!("{id} is running; close it and bring its files back again"));
        }
        let ticked: Vec<usize> = self.bb_ticked.iter().copied().filter(|&i| found.items.get(i).is_some_and(|it| !running.contains(&it.emu))).collect();
        if ticked.is_empty() {
            self.status = if running.is_empty() { "Nothing ticked".into() } else { "Close the running emulators first".into() };
            return;
        }
        let items: Vec<&bringback::Item> = ticked.iter().map(|&i| &found.items[i]).collect();
        let plan = bringback::to_plan(&items);
        let mut problems = space_problems(&plan);
        problems.extend(fat32_problems(&plan, &self.drives));
        if let Some(p) = problems.first() {
            self.status = p.clone();
            return;
        }
        self.remember_targets();
        let (dir, verify) = (self.bb_dir, self.cfg.verify());
        let (backup_dir, keep) = (self.backup_dir(), self.cfg.keep_backups());
        let (tx, rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        thread::spawn(move || {
            let _awake = crate::power::KeepAwake::start();
            let items: Vec<&bringback::Item> = ticked.iter().map(|&i| &found.items[i]).collect();
            // the drive is only a stop on the way; files replaced at home are backed up
            if dir == Direction::ToMachine {
                match bringback::backup(&items, &cat, &mapper, &backup_dir, keep, &c) {
                    Ok(zips) => zips.iter().for_each(|z| {
                        let _ = tx.send(Event::Log(format!("Backup of the replaced files: {}", z.display())));
                    }),
                    Err(e) => {
                        let why = format!("Could not write the backup, nothing was changed: {e:#}");
                        let _ = tx.send(Event::Log(why.clone()));
                        let _ = tx.send(Event::Done(Report { failed: vec![why], ..Default::default() }));
                        return;
                    }
                }
            }
            let report = sync::execute(&plan, verify, &c, &tx);
            let _ = tx.send(Event::Done(report));
        });
        self.begin_copy_job(rx, cancel, After::BroughtBack, "Bringing back…");
    }

    fn begin_copy_job(&mut self, rx: Receiver<Event>, cancel: Arc<AtomicBool>, after: After, status: &str) {
        self.progress = None;
        self.report = None;
        self.upd_result = None;
        self.copy_started = Some(Instant::now());
        self.status = status.into();
        self.job = Some(Job::Copy { rx, cancel, after });
    }

    // ---------- update mode ----------

    fn es_root_path(&self) -> PathBuf {
        normalize(Path::new(self.es_root.trim()))
    }

    /// Lists the installed programs (local, no network).
    fn load_programs(&mut self) {
        let root = self.es_root_path();
        self.upd_checked = false;
        match update::installed_programs(&root) {
            Ok(p) => {
                self.upd_items = update::local_items(p, &self.cfg.update_sources);
                self.upd_root = Some(root);
                self.status = format!("{} installed programs found. Press Check for updates.", self.upd_items.len());
            }
            Err(e) => {
                self.upd_items.clear();
                self.upd_root = None;
                self.status = format!("{e:#}");
            }
        }
    }

    fn start_check(&mut self) {
        let Some(root) = self.upd_root.clone() else { return };
        let mut items = self.upd_items.clone();
        let opts = self.cfg.update_opts(&root);
        let (tx, rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        thread::spawn(move || {
            let res = update::check(&mut items, &opts, &c, &mut |s| {
                let _ = tx.send(Msg::Status(s));
            })
            .map(|()| items);
            let _ = tx.send(Msg::Done(res));
        });
        self.status = "Checking for updates…".into();
        self.upd_result = None;
        self.job = Some(Job::Check { rx, cancel });
    }

    fn update_targets(&self) -> Vec<UpdateItem> {
        self.upd_items.iter().filter(|i| self.cfg.update_selected.contains(i.id()) && i.has_work()).cloned().collect()
    }

    fn start_update(&mut self) {
        let Some(root) = self.upd_root.clone() else { return };
        let items = self.update_targets();
        if items.is_empty() {
            return;
        }
        let opts = self.cfg.update_opts(&root);
        let (tx, rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        thread::spawn(move || {
            let _awake = crate::power::KeepAwake::start();
            let report = update::install(&items, &opts, &c, &tx);
            let _ = tx.send(Event::Done(report));
        });
        self.begin_copy_job(rx, cancel, After::Updated, "Updating…");
    }

    fn backup_dir(&self) -> PathBuf {
        let es = if self.mode == Mode::BringBack { self.target_roots().es_root } else { self.es_root_path() };
        self.cfg.backup_dir(&es)
    }

    fn open_restore(&mut self) {
        self.backups = update::list_backups(&self.backup_dir());
        self.restore_picks.retain(|p, _| self.backups.iter().any(|(b, _)| b == p));
        self.restore_open = true;
    }

    fn start_restore(&mut self) {
        // newest first, so restoring several backups of one program ends at the oldest state
        let jobs: Vec<(PathBuf, Option<BTreeSet<String>>)> = self
            .backups
            .iter()
            .filter_map(|(path, meta)| {
                let pick = self.restore_picks.get(path).filter(|p| !p.files.is_empty())?;
                let whole = pick.files.len() == meta.replaced.len() + meta.added.len();
                Some((path.clone(), (!whole).then(|| pick.files.clone())))
            })
            .collect();
        if jobs.is_empty() {
            return;
        }
        let (tx, rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        thread::spawn(move || {
            let _awake = crate::power::KeepAwake::start();
            let report = update::restore_backups(&jobs, &c, &tx);
            let _ = tx.send(Event::Done(report));
        });
        self.restore_picks.clear();
        self.begin_copy_job(rx, cancel, After::Restored, "Restoring…");
    }

    fn set_update_selected(&mut self, id: &str, on: bool) {
        toggle(&mut self.cfg.update_selected, id, on);
        config::save(&self.cfg);
    }

    // ---------- EMU Assistant's own updates ----------

    fn start_app_check(&mut self) {
        let (tx, rx) = unbounded();
        let token = self.cfg.github_token();
        thread::spawn(move || {
            let http = update::http::Http::with_cache(token, update::http::cache_path());
            let res = app_update::check(&http);
            http.save_cache();
            let _ = tx.send(res);
        });
        self.app_check_note = Some(("Checking…".into(), false));
        self.app_rx = Some(rx);
    }

    fn poll_app_check(&mut self) {
        let Some(rx) = &self.app_rx else { return };
        let res = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("the check stopped unexpectedly")),
        };
        self.app_rx = None;
        self.app_check_note = Some(match res {
            Ok(Some(r)) => {
                let note = format!("EMU Assistant {} is available", r.version);
                self.log(note.clone());
                self.app_release = Some(r);
                (note, false)
            }
            Ok(None) => (format!("You have the latest version ({})", app_update::VERSION), false),
            Err(e) => {
                self.log(format!("Could not check for EMU Assistant updates: {e:#}"));
                (format!("Could not check: {e:#}"), true)
            }
        });
    }

    fn start_app_update(&mut self) {
        let Some(rel) = self.app_release.clone() else { return };
        let token = self.cfg.github_token();
        let (tx, rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        thread::spawn(move || {
            let report = app_update::install(&update::http::Http::new(token), &rel, &c, &tx);
            let _ = tx.send(Event::Done(report));
        });
        self.app_error = None;
        self.begin_copy_job(rx, cancel, After::AppUpdated, "Updating EMU Assistant…");
    }

    /// Deploy mode: older copies of EMU Assistant on this machine that the drive's exe can replace.
    fn find_old_copies(&mut self) {
        if self.mode != Mode::Deploy || self.old_copies_dismissed {
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        let es = normalize(Path::new(self.t_es.trim()));
        let found = app_update::older_copies(&app_update::candidates(self.cfg.home_exe.as_deref(), &es), &exe, app_update::VERSION);
        self.old_copies = found.into_iter().map(|c| (c, true)).collect();
    }

    fn replace_old_copies(&mut self) {
        let Ok(exe) = std::env::current_exe() else { return };
        let picked: Vec<PathBuf> = self.old_copies.iter().filter(|(_, on)| *on).map(|(c, _)| c.path.clone()).collect();
        let mut failed = 0;
        for p in picked {
            match app_update::replace(&p, &exe) {
                Ok(()) => self.log(format!("Updated {} to EMU Assistant {}", p.display(), app_update::VERSION)),
                Err(e) => {
                    failed += 1;
                    self.log(format!("Could not update {}: {e:#}", p.display()));
                }
            }
        }
        self.status = if failed == 0 {
            format!("EMU Assistant on this machine updated to {}", app_update::VERSION)
        } else {
            "Could not update EMU Assistant on this machine, see the log".into()
        };
        self.old_copies.clear();
        self.old_copies_dismissed = true;
    }

    fn poll_job(&mut self) {
        let Some(job) = self.job.take() else { return };
        let next = match job {
            Job::Scan { rx, cancel } => match drain(&rx, &mut self.status) {
                None => Some(Job::Scan { rx, cancel }),
                Some(Ok(cat)) => {
                    self.status = format!("Found {} systems with games", cat.systems.len());
                    for w in &cat.warnings {
                        self.log(format!("Warning: {w}"));
                    }
                    self.cfg.es_root = Some(cat.roots.es_root.clone());
                    config::save(&self.cfg);
                    self.export_cat = Some(Arc::new(cat));
                    self.refresh_export_merge();
                    self.apply_defaults();
                    None
                }
                Some(Err(e)) => {
                    self.status = format!("Scan failed: {e:#}");
                    None
                }
            },
            Job::Plan { rx, cancel, fp } => match drain(&rx, &mut self.status) {
                None => Some(Job::Plan { rx, cancel, fp }),
                Some(Ok(plan)) => {
                    self.drives = drives::list();
                    self.status = format!(
                        "Ready: {} files ({}) to copy, {} already up to date",
                        plan.copy.len(),
                        human_bytes(plan.copy_bytes),
                        plan.skipped
                    );
                    for w in &plan.warnings {
                        self.log(format!("Warning: {w}"));
                    }
                    self.plan = Some((fp, Arc::new(plan)));
                    None
                }
                Some(Err(e)) => {
                    self.status = format!("Analyze failed: {e:#}");
                    None
                }
            },
            Job::Games { rx, cancel, open } => match drain(&rx, &mut self.status) {
                None => Some(Job::Games { rx, cancel, open }),
                Some(Ok(lists)) => {
                    if let Some(cat) = self.deploy_cat.as_mut() {
                        let cat = Arc::make_mut(cat);
                        for (name, list) in lists {
                            if let Some(s) = cat.systems.iter_mut().find(|s| s.name == name) {
                                s.games = Some(list);
                            }
                        }
                    }
                    self.status = "Games listed".into();
                    if let Some(name) = open {
                        self.games_filter.clear();
                        self.games_open = Some(name);
                    }
                    None
                }
                Some(Err(e)) => {
                    self.status = format!("Could not list the games: {e:#}");
                    None
                }
            },
            Job::Removal { rx, cancel, dest } => match drain(&rx, &mut self.status) {
                None => Some(Job::Removal { rx, cancel, dest }),
                Some(Ok(r)) => {
                    self.status = format!("{} files of {} games can be removed", r.files.len(), r.games.len());
                    // asked for another drive: forget it
                    self.removal = (dest == self.dest && self.mode == Mode::Export).then(|| Arc::new(r));
                    None
                }
                Some(Err(e)) => {
                    self.status = format!("Could not look up the files: {e:#}");
                    None
                }
            },
            Job::Find { rx, cancel } => match drain(&rx, &mut self.status) {
                None => Some(Job::Find { rx, cancel }),
                Some(Ok(found)) => {
                    for w in &found.warnings {
                        self.log(format!("Warning: {w}"));
                    }
                    let saves = found.items.iter().filter(|i| i.class == bringback::Class::Save).count();
                    self.status = match found.items.len() {
                        0 => "Nothing new or newer in the emulator folders".into(),
                        n => format!("{n} new or newer files, {saves} of them saves (ticked)"),
                    };
                    self.bb_ticked = found.items.iter().enumerate().filter(|(_, i)| i.class == bringback::Class::Save).map(|(n, _)| n).collect();
                    self.bb_found = Some(Arc::new(found));
                    None
                }
                Some(Err(e)) => {
                    self.status = format!("Could not compare: {e:#}");
                    None
                }
            },
            Job::PlayCheck { rx, cancel } => match drain(&rx, &mut self.status) {
                None => Some(Job::PlayCheck { rx, cancel }),
                Some(Ok(r)) => {
                    self.status = match (&r.blocker, r.enabled) {
                        (Some(_), _) => "Direct play can't be enabled on this drive; see the window".into(),
                        (None, true) => "Drive checked".into(),
                        (None, false) => "Drive checked; see the Direct play window".into(),
                    };
                    self.play_portable = self.manifest.as_ref().and_then(|m| m.play.as_ref()).map(|p| p.make_portable.clone()).unwrap_or_default();
                    // only what is still missing
                    let gone = |e: &play::EmuLine| matches!(e.state, play::EmuState::Missing { .. });
                    self.play_download.retain(|id| if id == play_view::DL_CORES { !r.missing_cores.is_empty() } else { r.emulators.iter().any(|e| &e.id == id && gone(e)) });
                    self.play_report = Some(Arc::new(r));
                    None
                }
                Some(Err(e)) => {
                    self.status = format!("Could not check the drive: {e:#}");
                    None
                }
            },
            Job::Check { rx, cancel } => match drain(&rx, &mut self.status) {
                None => Some(Job::Check { rx, cancel }),
                Some(Ok(items)) => {
                    let avail = items.iter().filter(|i| i.status == Status::Available).count();
                    let cores: usize = items.iter().map(|i| i.cores.len()).sum();
                    for i in &items {
                        if let Status::Failed(e) = &i.status {
                            self.log(format!("{}: {e}", i.id()));
                        }
                        if let Some(n) = &i.cores_note {
                            self.log(format!("{}: {n}", i.id()));
                        }
                    }
                    self.status = match (avail, cores) {
                        (0, 0) => "Checked: no updates found".into(),
                        (a, 0) => format!("Checked: {a} updates available"),
                        (a, c) => format!("Checked: {a} updates available, {c} RetroArch cores have newer builds"),
                    };
                    self.upd_items = items;
                    self.upd_checked = true;
                    None
                }
                Some(Err(e)) => {
                    self.status = format!("Check failed: {e:#}");
                    None
                }
            },
            Job::Copy { rx, cancel, after } => {
                let mut done = None;
                loop {
                    match rx.try_recv() {
                        Ok(Event::Progress(p)) => self.progress = Some(p),
                        Ok(Event::Log(s)) => self.log(s),
                        Ok(Event::Done(r)) => {
                            done = Some(r);
                            break;
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            done = Some(Report { failed: vec!["copy thread stopped unexpectedly".into()], ..Default::default() });
                            break;
                        }
                    }
                }
                match done {
                    None => Some(Job::Copy { rx, cancel, after }),
                    Some(r) => {
                        self.finish_copy(r, after);
                        None
                    }
                }
            }
        };
        // a finished job may have started the next one (the re-analyze after a copy): keep it
        if next.is_some() {
            self.job = next;
        }
    }

    fn finish_copy(&mut self, r: Report, after: After) {
        match after {
            After::AppUpdated => {
                self.progress = None;
                if r.cancelled {
                    self.status = "Cancelled".into();
                } else if let Some(e) = r.failed.first() {
                    self.log(format!("EMU Assistant update failed: {e}"));
                    self.status = "EMU Assistant update failed".into();
                    self.app_error = Some(e.clone());
                } else {
                    self.restart = true;
                }
            }
            After::Replan => {
                for f in r.failed.iter().take(200) {
                    self.log(format!("Error: {f}"));
                }
                self.log(report_summary(&r));
                self.plan = None;
                // a deploy may have put an ES-DE folder (with an older EMU Assistant) in place
                if !r.cancelled {
                    self.find_old_copies();
                }
                // re-check right away so the gauge and columns show the real state of the destination
                if !self.quit_when_idle {
                    self.start_plan();
                }
            }
            After::BroughtBack => {
                for f in r.failed.iter().take(200) {
                    self.log(format!("Error: {f}"));
                }
                self.log(report_summary(&r));
                if !self.quit_when_idle {
                    self.start_find();
                }
            }
            After::PlayChanged => {
                for f in r.failed.iter().take(200) {
                    self.log(format!("Error: {f}"));
                }
                self.progress = None;
                let pkg = normalize(Path::new(self.pkg_root.trim()));
                if let Ok(Some(m)) = manifest::load(&pkg) {
                    self.manifest = Some(m);
                }
                // Deploy reads the drive differently now
                self.plan = None;
                self.bb_found = None;
                self.bb_ticked.clear();
                if !self.quit_when_idle {
                    self.start_play_check();
                }
            }
            After::Updated | After::Restored => {
                let s = update_summary(&r, after);
                self.log(s.clone());
                let ok = r.failed.is_empty() && !r.cancelled;
                self.status = match (after, ok) {
                    (After::Restored, true) => "Restore finished".into(),
                    (_, true) => "Update finished".into(),
                    (_, false) if r.cancelled => "Cancelled".into(),
                    _ => "Finished with errors, see the log".into(),
                };
                self.upd_result = Some((s, ok));
                // the bar's total is an estimate (core sizes are rounded); don't leave it half full
                self.progress = None;
                // installed versions changed: re-read them locally, no new download check
                update::refresh(&mut self.upd_items);
                // emulator folder sizes changed; Export rescans when opened
                self.export_cat = None;
                if self.restore_open {
                    self.open_restore();
                }
            }
        }
        if !matches!(after, After::AppUpdated) {
            self.attention = true;
        }
        self.report = Some(r);
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.gamepad_input(raw);
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_job();
        self.poll_app_check();
        if ctx.input(|i| i.viewport().close_requested()) && self.job.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_close = true;
        }
        if self.quit_when_idle && self.job.is_none() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if std::mem::take(&mut self.attention) && !ctx.input(|i| i.focused) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
        }
        if std::mem::take(&mut self.restart) {
            match std::env::current_exe().map_err(anyhow::Error::from).and_then(|exe| app_update::restart(&exe)) {
                Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Err(e) => self.app_error = Some(format!("Updated, but could not restart: {e:#}. Start EMU Assistant again.")),
            }
        }
        if self.app_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        self.check_rules();
        self.sel.emulators = self.effective_emus();
        // these two live in the settings now
        self.sel.exclude_cheats = self.cfg.exclude_cheats.unwrap_or(true);
        self.sel.exclude_thumbnails = self.cfg.exclude_thumbnails.unwrap_or(true);
        self.cur_fp = self.fingerprint();
        let busy = self.job.is_some();
        if busy {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        self.handheld_frame(ctx);
        if self.handheld.on {
            self.drive_handheld();
            self.ui_handheld(ctx);
            if self.confirm_close {
                self.ui_confirm_close(ctx);
            }
            return;
        }

        egui::TopBottomPanel::top("top").show(ctx, |ui| self.ui_top(ui, busy));
        egui::TopBottomPanel::bottom("bottom").show(ctx, |ui| self.ui_bottom(ui));
        egui::SidePanel::right("side").resizable(true).default_width(340.0).show(ctx, |ui| match self.mode {
            Mode::Update => self.ui_update_side(ui),
            Mode::BringBack => self.ui_bringback_side(ui, busy),
            _ => self.ui_side(ui, busy),
        });
        egui::CentralPanel::default().show(ctx, |ui| match self.mode {
            Mode::Update => self.ui_update_table(ui, busy),
            Mode::BringBack => self.ui_bringback_list(ui, busy),
            _ => self.ui_systems(ui, busy),
        });
        if self.confirm_prune {
            self.ui_confirm_prune(ctx);
        }
        if self.settings_open {
            self.ui_settings(ctx);
        }
        if self.restore_open {
            self.ui_restore(ctx);
        }
        if self.games_open.is_some() {
            self.ui_games(ctx);
        }
        if self.fill.is_some() {
            self.ui_fill(ctx);
        }
        if self.removal.is_some() {
            self.ui_confirm_removal(ctx);
        }
        if self.play_open {
            self.ui_play(ctx);
        }
        if self.app_window {
            self.ui_app_update(ctx);
        }
        if !self.old_copies.is_empty() {
            self.ui_old_copies(ctx);
        }
        if self.confirm_close {
            self.ui_confirm_close(ctx);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(j) = &self.job {
            j.cancel();
        }
    }
}

/// Collects messages from a scan/analyze worker. `None` while it is still running.
fn drain<T>(rx: &Receiver<Msg<T>>, status: &mut String) -> Option<anyhow::Result<T>> {
    loop {
        match rx.try_recv() {
            Ok(Msg::Status(s)) => *status = s,
            Ok(Msg::Done(r)) => return Some(r),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => return Some(Err(anyhow::anyhow!("worker stopped unexpectedly"))),
        }
    }
}

fn update_summary(r: &Report, after: After) -> String {
    let mut s = match after {
        After::Restored => format!("Restore: put back {} files, removed {} added files", r.copied, r.pruned),
        _ => format!(
            "Update: installed {} files, downloaded {} in {}",
            r.copied,
            human_bytes(r.copied_bytes),
            fmt_secs(r.elapsed.as_secs_f64())
        ),
    };
    if r.cancelled {
        s += " (cancelled)";
    }
    if !r.failed.is_empty() {
        s += &format!(", {} failed (see log)", r.failed.len());
    }
    s
}
