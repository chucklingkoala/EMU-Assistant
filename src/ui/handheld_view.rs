//! The handheld screen: everything the normal window does, for a gamepad or a thumb. This
//! file holds what runs behind it; the screens with large buttons are in `handheld_main`,
//! the lists in `handheld_screens`. It uses the jobs of the normal window.

use super::handheld::{self, Flow, GetInfo, Outcome, Screen, Side, Task};
use super::handheld_list::{space_bar, Buttons, ListState};
use super::*;
use crate::gamepad::{Pads, Press};
use crate::here::Here;

/// Reading the gamepad this often feels immediate.
const POLL: Duration = Duration::from_millis(33);
/// In the normal window only Y counts, and a tap lasts longer than this.
const POLL_WINDOW: Duration = Duration::from_millis(50);

/// Asked for with `--handheld [folder]`.
#[derive(Default)]
pub struct Asked {
    pub on: bool,
    pub folder: Option<PathBuf>,
}

/// What the selection still needs at the destination.
pub(super) struct Need {
    fp: String,
    pub systems: BTreeMap<String, u64>,
    total: u64,
}

#[derive(Default)]
pub(super) struct Handheld {
    pub on: bool,
    /// The normal window was opened from here: a button leads back, also without a gamepad.
    pub came: bool,
    /// Y was pressed during a scan: open when it is done.
    wanted: bool,
    /// The tab to go back to, with what was ticked in it.
    from: Option<(Mode, Selection, BTreeMap<String, bool>)>,
    pub pads: Pads,
    pub flow: Flow,
    pub side: Side,
    /// The folders for a first deploy were chosen here.
    pub folders_chosen: bool,
    pub lists: BTreeMap<Screen, ListState>,
    /// The console whose games are shown.
    pub console: Option<String>,
    /// Gamepad buttons that aren't keys.
    pressed: Vec<Press>,
    /// What this plan would copy.
    pub info: Option<(Arc<Plan>, GetInfo)>,
    /// What the destination has, and whether to look at it again.
    pub here: Option<Arc<Here>>,
    here_rx: Option<Receiver<Here>>,
    pub look: bool,
    pub need: Option<Need>,
    /// Saves ticked when they were sent.
    sending: usize,
    /// The window has to change to or from full screen; the zoom of the normal window.
    switch: bool,
    zoom: Option<f32>,
    /// What had the focus set for: the first button is focused when this changes.
    focused_for: Option<(Screen, bool)>,
    /// The button that got the focus that way.
    focused: Option<egui::Id>,
}

impl App {
    // ---------- opening and closing ----------

    /// Opens the handheld screen. It works on the package that is loaded, or looks for one.
    pub(super) fn enter_handheld(&mut self) {
        self.handheld.on = true;
        self.handheld.came = false;
        self.handheld.wanted = false;
        self.handheld.switch = true;
        // windows that belong to the tab that is left
        self.settings_open = false;
        self.confirm_prune = false;
        self.games_open = None;
        self.fill = None;
        self.removal = None;
        self.prune = false;
        self.handheld.from = Some((self.mode, self.sel.clone(), self.emu_override.clone()));
        self.handheld_check(false);
    }

    pub(super) fn leave_handheld(&mut self) {
        self.handheld_keep_choice();
        self.handheld.on = false;
        self.handheld.came = true;
        self.handheld.switch = true;
        self.games_filter.clear();
        self.fill = None;
        self.removal = None;
        let Some((mode, sel, emus)) = self.handheld.from.take() else { return };
        if mode == self.mode {
            // what was chosen here goes on there
            return;
        }
        // a check that still runs is of no use there
        self.handheld_stop_check();
        self.mode = mode;
        (self.sel, self.emu_override) = (sel, emus);
        self.plan = None;
        self.report = None;
        self.progress = None;
    }

    /// This machine's own ES-DE, to fill a drive from.
    pub(super) fn handheld_source(&self) -> Option<PathBuf> {
        let on_drive = |p: &Path| self.drive_es.as_ref().is_some_and(|d| eq_ci(d, p));
        [Some(self.es_root_path()), self.cfg.es_root.clone()].into_iter().flatten().find(|p| scan::is_es_root(p) && !on_drive(p))
    }

    /// Whether the package was deployed here before, and whether it comes from here.
    pub(super) fn handheld_known(&self) -> (bool, bool) {
        self.manifest.as_ref().map_or((false, false), |m| handheld::known_here(m, &self.cfg))
    }

    /// The drive the games go to was filled from here before, so it can have saves for here.
    pub(super) fn handheld_home_drive(&self) -> bool {
        let same = |a: &str, b: &str| eq_ci(&normalize(Path::new(a.trim())), &normalize(Path::new(b.trim())));
        self.handheld_known().1 && same(&self.pkg_root, &self.dest)
    }

    /// Looks at the drive and this machine from the start. `again`: also at what is known.
    pub(super) fn handheld_check(&mut self, again: bool) {
        self.drives = drives::list();
        let has = |s: &str| !s.trim().is_empty() && manifest::exists(&normalize(Path::new(s.trim())));
        let mut places = [self.pkg_root.clone(), self.dest.clone()];
        if self.mode == Mode::Export {
            places.reverse();
        }
        // the drive can have been pulled out, or come back
        let pkg = places.into_iter().find(|p| has(p));
        let pkg = pkg.or_else(|| handheld::find_package(&self.cfg).map(|p| p.display().to_string())).unwrap_or_default();
        let load = again || self.deploy_cat.is_none() || pkg != self.pkg_root;
        if load {
            self.pkg_root = pkg;
            self.handheld_load();
        }
        let (known, source) = self.handheld_known();
        let own = self.handheld_source().is_some();
        let side = if source || (!known && own && (self.mode == Mode::Export || self.manifest.is_none())) { Side::Source } else { Side::Device };
        if again && self.mode == Mode::Export {
            self.handheld_keep_choice();
            self.export_cat = None;
        }
        self.handheld_side(side, load);
    }

    /// Reads the package again, without touching what is ticked for an export.
    pub(super) fn handheld_load(&mut self) {
        self.deploy_cat = None;
        self.manifest = None;
        if !self.pkg_root.is_empty() {
            self.in_mode(Mode::BringBack, Self::load_package);
        }
    }

    /// Starts over with the games going this way.
    pub(super) fn handheld_side(&mut self, side: Side, loaded: bool) {
        let before = self.mode;
        self.handheld.side = side;
        self.mode = match side {
            Side::Device => {
                self.bb_dir = Direction::ToDrive;
                Mode::Deploy
            }
            Side::Source => {
                self.bb_dir = Direction::ToMachine;
                if let Some(es) = self.handheld_source() {
                    self.es_root = es.display().to_string();
                }
                // the drive this was started from, unless one was chosen for the export
                if self.handheld_known().1 && (before != Mode::Export || self.dest.trim().is_empty()) {
                    self.dest = self.pkg_root.clone();
                }
                if self.export_cat.as_ref().is_some_and(|c| !eq_ci(&c.roots.es_root, &self.es_root_path())) {
                    self.export_cat = None;
                }
                Mode::Export
            }
        };
        if before != self.mode || (loaded && side == Side::Device) {
            self.plan = None;
            self.apply_defaults();
            self.find_old_copies();
        }
        self.bb_found = None;
        self.report = None;
        let h = &mut self.handheld;
        h.flow = Flow::default();
        h.lists.clear();
        (h.console, h.info, h.need, h.here, h.here_rx, h.look) = (None, None, None, None, None, true);
        self.sel.emulators = self.effective_emus();
        self.cur_fp = self.fingerprint();
    }

    /// Everything that is needed to copy games is known.
    pub(super) fn handheld_ready(&self) -> bool {
        match self.handheld.side {
            Side::Device => match self.handheld_known() {
                (_, true) => false,
                (known, _) => self.manifest.is_some() && (known || self.handheld.folders_chosen),
            },
            Side::Source => {
                let dest = normalize(Path::new(self.dest.trim()));
                self.handheld_source().is_some() && dest.is_absolute() && dest.is_dir()
            }
        }
    }

    /// Remembers what is ticked, for the next time.
    pub(super) fn handheld_keep_choice(&mut self) {
        match self.mode {
            Mode::Deploy => self.remember_choice(),
            Mode::Export if self.export_cat.is_some() => {
                self.capture_selection();
                config::save(&self.cfg);
            }
            _ => {}
        }
    }

    // ---------- input ----------

    /// Gamepad buttons since the last frame, as keys where egui knows what to do with them.
    pub(super) fn gamepad_input(&mut self, raw: &mut egui::RawInput) {
        let h = &mut self.handheld;
        if !raw.focused {
            h.pads.pause();
            return;
        }
        for p in h.pads.poll() {
            let key = match p {
                Press::Up => egui::Key::ArrowUp,
                Press::Down => egui::Key::ArrowDown,
                Press::Left => egui::Key::ArrowLeft,
                Press::Right => egui::Key::ArrowRight,
                Press::PageUp => egui::Key::PageUp,
                Press::PageDown => egui::Key::PageDown,
                Press::Accept => egui::Key::Enter,
                Press::Back | Press::Details | Press::Full => {
                    h.pressed.push(p);
                    continue;
                }
            };
            // the normal window is used with mouse and keyboard
            if h.on {
                for pressed in [true, false] {
                    raw.events.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() });
                }
            }
        }
    }

    /// Every frame, before drawing: the window's size, and Y in the normal window.
    pub(super) fn handheld_frame(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.focused);
        if focused {
            // without a pad just often enough to notice one
            ctx.request_repaint_after(match (self.handheld.pads.connected(), self.handheld.on) {
                (true, true) => POLL,
                (true, false) => POLL_WINDOW,
                (false, _) => Duration::from_secs(2),
            });
        }
        if std::mem::take(&mut self.handheld.switch) {
            let on = self.handheld.on;
            let min = if on { egui::vec2(480.0, 300.0) } else { egui::Vec2::from(crate::MIN_WINDOW) };
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(min));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
            if on {
                self.handheld.zoom.get_or_insert(ctx.zoom_factor());
            } else if let Some(z) = self.handheld.zoom.take() {
                ctx.set_zoom_factor(z);
            }
        }
        if !self.handheld.on {
            let pressed = std::mem::take(&mut self.handheld.pressed);
            if pressed.contains(&Press::Full) {
                // a scan ends by itself; other tasks are left alone
                self.handheld.wanted = !self.handheld.wanted && matches!(self.job, None | Some(Job::Scan { .. } | Job::Games { .. }));
            }
            if self.handheld.wanted && self.job.is_none() {
                self.enter_handheld();
            }
            return;
        }
        let size = ctx.screen_rect().size() * ctx.zoom_factor();
        let zoom = handheld::zoom_for(size.x, size.y);
        if (zoom - ctx.zoom_factor()).abs() > 0.02 {
            ctx.set_zoom_factor(zoom);
        }
    }

    // ---------- jobs ----------

    /// The check that still has to be done for the first screen.
    fn handheld_wants(&self) -> Option<Task> {
        let f = &self.handheld.flow;
        if !matches!(f.screen, Screen::Home | Screen::Done) || self.quit_when_idle || !self.handheld_ready() {
            return None;
        }
        let source = self.handheld.side == Side::Source;
        if source && self.export_cat.is_none() {
            return f.untried(Task::Scan, "").then_some(Task::Scan);
        }
        if !self.plan_is_fresh() && f.untried(Task::Plan, &self.cur_fp) {
            return Some(Task::Plan);
        }
        let saves = !source || self.handheld_home_drive();
        (saves && self.bb_found.is_none() && f.untried(Task::Find, "")).then_some(Task::Find)
    }

    /// A check runs or has its turn next.
    pub(super) fn handheld_busy(&self) -> bool {
        self.job.is_some() || self.handheld.flow.waiting() || self.handheld_wants().is_some()
    }

    /// Takes the result of the job that ended, and starts the next one.
    pub(super) fn drive_handheld(&mut self) {
        self.handheld_look();
        if self.job.is_some() {
            return;
        }
        if let Some(t) = self.handheld.flow.running() {
            self.handheld_ended(t);
        }
        self.handheld_info();
        let Some(t) = self.handheld.flow.asked().or_else(|| self.handheld_wants()) else {
            // the games of the console that is open
            if let (Screen::Games, Mode::Deploy, Some(name)) = (self.handheld.flow.screen, self.mode, self.handheld.console.clone()) {
                self.start_list_games(&[name], None);
            }
            return;
        };
        match t {
            Task::Scan => self.start_scan(),
            Task::Plan => self.start_plan(),
            Task::Find => self.start_find(),
            Task::CheckUpdates => self.start_check(),
            Task::FindRemoval => {
                if let Some((_, p)) = &self.plan {
                    self.start_find_removal(p.dropped.clone());
                }
            }
            Task::CheckPlay => self.start_play_check(),
            Task::Copy => self.start_copy(),
            Task::Send => {
                self.handheld.sending = self.bb_ticked.len();
                self.start_bring_back();
            }
            Task::Update => self.start_update(),
            Task::Restore => self.start_restore(),
            Task::Remove => {
                if let Some(r) = self.removal.take() {
                    self.start_removal(r);
                }
            }
            Task::PlayOn => self.start_play_enable(),
            Task::PlayOff => self.start_play_disable(),
            Task::PlayDownload => self.start_play_download(),
            Task::App => self.start_app_update(),
        }
        let what = if t == Task::Plan { self.cur_fp.clone() } else { String::new() };
        self.handheld.flow.started(t, what);
        match &self.job {
            // the picked games have to be listed first
            Some(Job::Games { .. }) => self.handheld.flow.again(),
            Some(_) => {}
            None if t.looks() => self.handheld.flow.checked(t, Some(self.status.clone())),
            None => self.handheld.flow.finished(t, Outcome::Bad(vec![self.status.clone()])),
        }
    }

    fn handheld_ended(&mut self, t: Task) {
        let found = match t {
            Task::Scan => Some(self.export_cat.is_some()),
            Task::Plan => Some(self.plan.is_some()),
            Task::Find => Some(self.bb_found.is_some()),
            Task::CheckUpdates => Some(self.upd_checked),
            Task::CheckPlay => Some(self.play_report.is_some()),
            Task::FindRemoval => Some(self.removal.is_some()),
            _ => None,
        };
        if let Some(ok) = found {
            self.handheld.flow.checked(t, (!ok).then(|| self.status.clone()));
            if t == Task::FindRemoval && ok {
                if self.handheld.flow.screen == Screen::Get {
                    self.handheld_open(Screen::Remove);
                } else {
                    self.removal = None;
                }
            }
            return;
        }
        let outcome = match (&self.report, &self.app_error) {
            (Some(r), _) if r.cancelled => Outcome::Cancelled,
            (_, Some(e)) if t == Task::App => Outcome::Bad(vec![e.clone()]),
            (Some(r), _) if !r.failed.is_empty() => Outcome::Bad(r.failed.iter().take(50).cloned().collect()),
            (Some(r), _) => Outcome::Good(self.handheld_result(t, r)),
            (None, _) => Outcome::Bad(vec![self.status.clone()]),
        };
        let h = &mut self.handheld;
        match t {
            Task::Copy | Task::Remove => {
                h.flow.forget(&[Task::Find]);
                h.look = true;
                self.bb_found = None;
            }
            Task::Send => {
                h.flow.forget(&[Task::Plan]);
                self.plan = None;
            }
            _ => {
                h.flow.forget(&[Task::Scan, Task::Plan, Task::Find]);
                h.look = true;
                self.plan = None;
                self.bb_found = None;
            }
        }
        if t == Task::Copy && h.side == Side::Source {
            // a first export makes it a drive to bring saves home from
            self.pkg_root = self.dest.clone();
            self.handheld_load();
        }
        self.handheld.flow.finished(t, outcome);
    }

    /// What a job did, when it went well.
    fn handheld_result(&self, t: Task, r: &Report) -> String {
        let files = |n: u64| if n == 1 { "1 file".to_string() } else { format!("{n} files") };
        let source = self.handheld.side == Side::Source;
        match t {
            Task::Remove => format!("{} removed from the drive. They are still on this PC.", files(r.pruned)),
            Task::PlayOn | Task::PlayDownload => "Direct play is on: ES-DE can be started from the drive.".into(),
            Task::PlayOff => "Direct play is off.".into(),
            Task::App => "EMU Assistant starts again.".into(),
            Task::Update | Task::Restore => self.upd_result.as_ref().map(|(s, _)| s.clone()).unwrap_or_default(),
            _ => {
                let mut s = format!("{} copied, {}.", files(r.copied), human_bytes(r.copied_bytes));
                if r.pruned > 0 {
                    s += &format!(" {} deleted.", files(r.pruned));
                }
                if t == Task::Send {
                    s += if source { " What they replaced is in a backup." } else { " Bring them home on your main PC: Bring back." };
                    let left = (self.handheld.sending as u64).saturating_sub(r.copied);
                    if left > 0 {
                        s += &format!(" {left} stayed behind: their emulator is still running.");
                    }
                }
                s
            }
        }
    }

    /// Works out what the plan means, once for each plan.
    fn handheld_info(&mut self) {
        let Some((_, plan)) = self.plan.clone() else {
            self.handheld.info = None;
            return;
        };
        if self.handheld.info.as_ref().is_some_and(|(p, _)| Arc::ptr_eq(p, &plan)) {
            return;
        }
        let (Some(cat), Ok(m)) = (self.cat(), self.mapper()) else { return };
        let roms: Vec<_> = cat.systems.iter().map(|s| (s.fullname.clone(), m.dst(&s.rom_dir))).collect();
        let emus: Vec<_> = cat.emulators.values().filter_map(|e| Some((emu_name(&e.id), m.dst(e.dir.as_ref()?)))).collect();
        let info = GetInfo::of(&plan, &roms, &emus);
        self.handheld.info = Some((plan, info));
    }

    /// Looks at what the destination has, on a worker thread.
    fn handheld_look(&mut self) {
        if let Some(rx) = &self.handheld.here_rx {
            match rx.try_recv() {
                Ok(h) => {
                    self.handheld.here = Some(Arc::new(h));
                    self.handheld.need = None;
                    self.handheld.here_rx = None;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.handheld.here_rx = None,
            }
        }
        if !self.handheld.look || !self.handheld_ready() {
            return;
        }
        let (Some(cat), Ok(m)) = (self.cat(), self.mapper()) else { return };
        let (tx, rx) = unbounded();
        thread::spawn(move || {
            let _ = tx.send(Here::look(&cat, &|p| m.dst(p)));
        });
        self.handheld.here_rx = Some(rx);
        self.handheld.look = false;
    }

    /// Works out what the selection needs, once for each selection.
    pub(super) fn handheld_need(&mut self) {
        if self.handheld.need.as_ref().is_some_and(|n| n.fp == self.cur_fp) {
            return;
        }
        let (Some(cat), Some(here)) = (self.cat(), self.handheld.here.clone()) else {
            self.handheld.need = None;
            return;
        };
        let on = cat.systems.iter().filter(|s| self.sel.systems.contains(&s.name));
        let systems: BTreeMap<String, u64> = on.map(|s| (s.name.clone(), here.missing_system(s, &self.sel))).collect();
        // on another PC's drive nothing of ES-DE is added
        let mut rest = self.sel.clone();
        if self.mode == Mode::Export && self.export_merge.is_some() {
            rest.globals.clear();
        }
        let total = systems.values().sum::<u64>() + here.missing_rest(&cat, &rest);
        self.handheld.need = Some(Need { fp: self.cur_fp.clone(), systems, total });
    }

    /// The space at the destination: exact when the selection was analyzed, else about.
    fn handheld_space(&mut self) -> Vec<TankReading> {
        if !self.handheld_ready() {
            return Vec::new();
        }
        if self.plan_is_fresh() {
            return self.tank_readings();
        }
        self.handheld_need();
        let to = if self.mode == Mode::Export { &self.dest } else { &self.t_rom };
        let Some(vol) = volume_root(&normalize(Path::new(to.trim()))) else { return Vec::new() };
        let Some((free, total)) = drives::space(Path::new(&vol)) else { return Vec::new() };
        let label = self.drives.iter().find(|d| d.root.eq_ignore_ascii_case(&vol)).map_or("", |d| &d.label);
        let sync = self.handheld.need.as_ref().map_or(0, |n| n.total);
        vec![TankReading { title: format!("{vol}  {label}").trim_end().to_string(), total, used: total.saturating_sub(free), sync, estimate: true }]
    }

    pub(super) fn ui_handheld_space(&mut self, ui: &mut egui::Ui) {
        for r in self.handheld_space() {
            space_bar(ui, &r);
        }
    }

    // ---------- what the buttons do ----------

    /// Opens a screen. One that changes what is copied ends the check that runs: it starts
    /// again after that.
    pub(super) fn handheld_open(&mut self, s: Screen) {
        if matches!(
            s,
            Screen::Consoles | Screen::Games | Screen::Options | Screen::Fill | Screen::Profile | Screen::Drive | Screen::Folders | Screen::Updates | Screen::Backups | Screen::Play
        ) {
            self.handheld_stop_check();
        }
        self.handheld.lists.remove(&s);
        self.handheld.flow.open(s);
        match s {
            Screen::Updates => {
                // the programs of this machine, not of the drive
                let es = match self.handheld.side {
                    Side::Device => self.t_es.clone(),
                    Side::Source => self.es_root.clone(),
                };
                let before = std::mem::replace(&mut self.es_root, es);
                if self.upd_root.as_ref().is_none_or(|r| !eq_ci(r, &self.es_root_path())) {
                    self.load_programs();
                }
                self.es_root = before;
            }
            Screen::Backups => {
                let es = if self.handheld.side == Side::Device { self.target_roots().es_root } else { self.es_root_path() };
                self.backups = update::list_backups(&self.cfg.backup_dir(&es));
                self.restore_picks.clear();
            }
            Screen::Fill => self.open_fill(),
            Screen::Play => self.handheld.flow.ask(Task::CheckPlay),
            Screen::Log => self.handheld.lists.entry(s).or_default().jump(self.log.len().saturating_sub(1)),
            _ => {}
        }
    }

    fn handheld_stop_check(&mut self) {
        if self.handheld.flow.running().is_none_or(Task::looks) {
            self.handheld.flow.interrupt();
            if let Some(j) = &self.job {
                j.cancel();
            }
        }
    }

    /// Starts something the user asked for; a check that runs makes way.
    pub(super) fn handheld_ask(&mut self, t: Task) {
        self.handheld_stop_check();
        self.handheld.flow.ask(t);
    }

    /// Starts copying; with `keep`, the saves at the destination stay.
    pub(super) fn confirm_get(&mut self, keep: bool) {
        if let (true, Some((fp, plan)), Some((_, info))) = (keep, &self.plan, &self.handheld.info) {
            self.plan = Some((fp.clone(), Arc::new(handheld::without(plan, &info.replaced))));
        }
        self.handheld_ask(Task::Copy);
    }

    pub(super) fn handheld_back(&mut self) {
        match self.handheld.flow.screen {
            Screen::Consoles | Screen::Games | Screen::Options | Screen::Settings => self.handheld_keep_choice(),
            Screen::Fill => self.fill = None,
            Screen::Remove => self.removal = None,
            _ => {}
        }
        if self.handheld.flow.back() {
            if let Some(j) = &self.job {
                j.cancel();
            }
        }
        // a copy needs a plan for what is ticked now
        self.sel.emulators = self.effective_emus();
        self.cur_fp = self.fingerprint();
        if self.handheld.flow.screen == Screen::Get && !self.plan_is_fresh() {
            self.handheld.flow.home();
        }
    }

    /// Closes the program; a check that runs is stopped first.
    pub(super) fn handheld_quit(&mut self) {
        self.handheld_keep_choice();
        self.handheld_stop_check();
        self.quit_when_idle = true;
    }

    // ---------- drawing ----------

    pub(super) fn ui_handheld(&mut self, ctx: &egui::Context) {
        let mut x = ctx.input(|i| i.key_pressed(egui::Key::X));
        for p in std::mem::take(&mut self.handheld.pressed) {
            match p {
                Press::Back => self.handheld_back(),
                Press::Details => x = true,
                Press::Full if self.handheld.flow.screen != Screen::Working => return self.leave_handheld(),
                _ => {}
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.handheld_back();
        }
        let screen = self.handheld.flow.screen;
        let other = match screen {
            Screen::Get if self.handheld.info.is_some() => Some(Screen::Details),
            Screen::Send if self.bb_found.is_some() => Some(Screen::Saves),
            _ => None,
        };
        if let (true, Some(s)) = (x, other) {
            self.handheld_open(s);
            x = false;
        }

        egui::TopBottomPanel::top("h_top").show(ctx, |ui| self.ui_handheld_top(ui));
        egui::TopBottomPanel::bottom("h_bottom").show(ctx, |ui| self.ui_handheld_hints(ui));
        let mut b = Buttons::default();
        let is_list = self.handheld.flow.screen.is_list();
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            // the focused button has to stand out from a distance
            ui.visuals_mut().widgets.active.bg_stroke = stroke(3.0, ACCENT);
            ui.visuals_mut().widgets.active.weak_bg_fill = ACTIVE;
            ui.spacing_mut().item_spacing = egui::vec2(12.0, 8.0);
            let width = if is_list { 860.0 } else { 640.0 };
            let margin = ((ui.available_width() - width) / 2.0).max(2.0);
            egui::Frame::none().inner_margin(egui::Margin::symmetric(margin, if is_list { 0.0 } else { 6.0 })).show(ui, |ui| {
                if is_list {
                    self.ui_handheld_list(ui, x);
                } else {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.ui_handheld_main(ui, &mut b));
                }
            });
        });
        let now = (self.handheld.flow.screen, self.handheld.flow.ask_stop);
        if is_list {
            // a list moves its own cursor
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            self.handheld.focused_for = None;
        } else if let Some(first) = b.first {
            b.walk(ctx);
            let changed = self.handheld.focused_for != Some(now);
            let at = ctx.memory(|m| m.focused());
            // also when a check is done and a button above it can be used now
            if changed || at.is_none() || (at == self.handheld.focused && at != Some(first)) {
                ctx.memory_mut(|m| m.request_focus(first));
                self.handheld.focused = Some(first);
                self.handheld.focused_for = Some(now);
                ctx.request_repaint();
            } else if at != self.handheld.focused {
                self.handheld.focused = None;
            }
        }
        if now.0 != screen || self.handheld.flow.waiting() || self.handheld.here_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }
}
