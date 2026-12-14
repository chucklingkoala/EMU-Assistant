//! The handheld screens with large buttons: the first one, copying, saves, and how a job
//! goes and ended.

use super::handheld::{Outcome, Screen, Side, Task};
use super::handheld_list::{line, Buttons};
use super::*;

fn files(n: usize) -> String {
    if n == 1 { "1 file".into() } else { format!("{n} files") }
}

impl App {
    pub(super) fn ui_handheld_main(&mut self, ui: &mut egui::Ui, b: &mut Buttons) {
        match self.handheld.flow.screen {
            Screen::Get => self.ui_handheld_get(ui, b),
            Screen::Send => self.ui_handheld_send(ui, b),
            Screen::Working => self.ui_handheld_working(ui, b),
            Screen::Done => self.ui_handheld_done(ui, b),
            Screen::PlayOff => self.ui_handheld_play_off(ui, b),
            _ => self.ui_handheld_home(ui, b),
        }
    }

    fn handheld_exports(&self) -> bool {
        self.handheld.side == Side::Source
    }

    pub(super) fn ui_handheld_top(&self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add(egui::Image::new(egui::load::SizedTexture::new(self.icon.id(), egui::vec2(30.0, 30.0))));
            ui.label(RichText::new(APP_NAME).size(19.0).strong().color(Color32::WHITE));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(p) = crate::device::low_battery() {
                    ui.label(RichText::new(format!("Battery {p}%: plug in the charger")).color(WARN));
                }
                let source = self.handheld_exports();
                if let Some(p) = if source { &self.cfg.active_profile } else { &self.deploy_profile } {
                    ui.label(RichText::new(format!("Profile: {p}")).weak());
                }
                let drive = if source { self.dest.trim() } else { self.pkg_root.trim() };
                if !drive.is_empty() && (source || self.deploy_cat.is_some()) {
                    let vol = volume_root(Path::new(drive)).unwrap_or_default();
                    let label = self.drives.iter().find(|d| d.root.eq_ignore_ascii_case(&vol)).map_or("", |d| &d.label);
                    let name = if label.is_empty() { shorten(drive, 30) } else { format!("{label} ({})", vol.trim_end_matches('\\')) };
                    ui.label(RichText::new(format!("{}: {name}", if source { "To drive" } else { "From drive" })).weak());
                }
            });
        });
        ui.add_space(4.0);
    }

    pub(super) fn ui_handheld_hints(&self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let hint = |ui: &mut egui::Ui, button: &str, what: &str, color| {
                ui.label(RichText::new(button).strong().color(color));
                ui.label(what);
                ui.add_space(10.0);
            };
            let screen = self.handheld.flow.screen;
            hint(ui, "A", "Select", GOOD);
            hint(ui, "B", "Back", BAD);
            match screen {
                Screen::Get => hint(ui, "X", "Details", BLUE),
                Screen::Send => hint(ui, "X", "Choose files", BLUE),
                Screen::Consoles => hint(ui, "X", "Games", BLUE),
                Screen::Games => hint(ui, "X", "Filters", BLUE),
                Screen::Saves | Screen::Fill | Screen::Drive | Screen::Updates | Screen::Backups | Screen::Remove | Screen::Play => hint(ui, "X", "To the buttons", BLUE),
                _ => {}
            }
            if screen != Screen::Working {
                hint(ui, "Y", "Full window", WARN);
            }
            if screen.is_list() {
                hint(ui, "LB RB", "Page", TEXT);
            }
            match screen {
                Screen::Games if self.games_view.by_name() => hint(ui, "Left / right", "Letter", TEXT),
                Screen::Settings | Screen::Fill => hint(ui, "Left / right", "Change", TEXT),
                _ => {}
            }
        });
        ui.add_space(4.0);
    }

    /// When there is nothing to copy yet: what to do first.
    fn ui_handheld_setup(&mut self, ui: &mut egui::Ui, b: &mut Buttons) {
        let idle = self.job.is_none();
        let own = self.handheld_source().is_some();
        if self.handheld_exports() {
            if !own {
                line(ui, "Pick this PC's ES-DE folder once in the full window.", TEXT);
            } else if b.big(ui, idle, "Choose the drive", "Where your games go") {
                self.handheld_open(Screen::Drive);
            }
            return;
        }
        if self.manifest.is_none() {
            line(ui, "Plug in the drive with your games.", TEXT);
            if b.big(ui, idle, "Look again", "") {
                self.handheld_check(true);
            }
        } else if b.big(ui, idle, "Set up this device", "This drive is new here: choose where its games go") {
            self.handheld_open(Screen::Folders);
        }
        if own && b.big(ui, idle, "Put games on a drive", "Copy from this PC instead") {
            self.handheld_side(Side::Source, false);
        }
    }

    fn ui_handheld_home(&mut self, ui: &mut egui::Ui, b: &mut Buttons) {
        if !self.handheld_ready() {
            self.ui_handheld_setup(ui, b);
        } else {
            let source = self.handheld_exports();
            let busy = self.handheld_busy();
            self.ui_handheld_space(ui);
            let wait = || (false, if busy { "Checking…".to_string() } else { "Not checked".to_string() });

            let problems = &self.handheld.flow.problems;
            let (can, sub) = match (&self.handheld.info, problems.get(&Task::Scan).or(problems.get(&Task::Plan))) {
                (Some((_, i)), _) if self.plan_is_fresh() => {
                    let s = i.summary();
                    let dropped = self.plan.as_ref().map_or(0, |(_, p)| p.dropped.len());
                    let nothing = match (source, dropped) {
                        (true, 0) => "The drive is up to date".to_string(),
                        (true, 1) => "Up to date, with 1 game you don't choose any more".into(),
                        (true, n) => format!("Up to date, with {n} games you don't choose any more"),
                        _ => "Everything you chose is here".into(),
                    };
                    (self.handheld_has_work(), if s.is_empty() { nothing } else { s })
                }
                (_, Some(p)) if !busy => (false, p.clone()),
                _ => wait(),
            };
            if b.big(ui, can, if source { "Copy games to the drive" } else { "Get games" }, &sub) {
                self.handheld_open(Screen::Get);
            }

            let cat = self.cat();
            let sub = cat.as_ref().map_or("Looking for your games…".into(), |c| {
                format!("{} of {} consoles, {}", self.sel.systems.len(), c.systems.len(), human_bytes(self.selected_bytes(c)))
            });
            if b.big(ui, cat.is_some(), "Choose consoles and games", &sub) {
                self.handheld_open(Screen::Consoles);
            }

            if !source || self.handheld_home_drive() {
                let (can, sub) = match (&self.bb_found, self.handheld.flow.problems.get(&Task::Find)) {
                    (Some(f), _) => match self.bb_ticked.len() {
                        0 => (!f.items.is_empty(), "No new saves".into()),
                        1 => (true, "1 new or newer save".into()),
                        n => (true, format!("{n} new or newer saves")),
                    },
                    (None, Some(p)) if !busy => (false, p.clone()),
                    _ => wait(),
                };
                if b.big(ui, can, if source { "Bring saves home" } else { "Send my saves" }, &sub) {
                    self.handheld_open(Screen::Send);
                }
            }
        }
        ui.horizontal(|ui| {
            if b.small(ui, true, "More…") {
                self.handheld_open(Screen::More);
            }
            let busy = self.handheld_busy();
            if b.small(ui, !busy, "Check again") {
                self.handheld_check(true);
            }
            if b.small(ui, true, "Quit") {
                self.handheld_quit();
            }
            if busy {
                ui.spinner();
                ui.add(egui::Label::new(RichText::new(&self.status).weak()).truncate());
            }
        });
    }

    /// The consoles that are added to another PC's drive.
    fn handheld_new_consoles(&self) -> Vec<&str> {
        let export = self.mode == Mode::Export;
        self.consoles.iter().filter(|c| export && c.adds_entry(&self.sel)).map(|c| c.fullname.as_str()).collect()
    }

    /// The plan would change something, or there are games to remove.
    fn handheld_has_work(&self) -> bool {
        let plan = self.plan.as_ref().is_some_and(|(_, p)| !p.copy.is_empty() || !p.prune.is_empty() || !p.dropped.is_empty());
        plan || !self.handheld_new_consoles().is_empty()
    }

    fn ui_handheld_get(&mut self, ui: &mut egui::Ui, b: &mut Buttons) {
        let (Some((_, plan)), Some((_, info))) = (self.plan.clone(), self.handheld.info.clone()) else {
            return self.handheld.flow.home();
        };
        let source = self.handheld_exports();
        let there = if source { "on the drive" } else { "here" };
        ui.label(RichText::new(if source { "Copy games to the drive" } else { "Get games" }).size(22.0).strong());
        self.ui_handheld_space(ui);
        let s = info.summary();
        line(ui, if s.is_empty() { "No new files".into() } else { s }, TEXT);
        if !plan.protected.is_empty() {
            let text = match plan.protected.len() {
                1 => format!("1 file {there} is newer and stays."),
                n => format!("{n} files {there} are newer and stay."),
            };
            line(ui, text, Color32::GRAY);
        }
        let new = self.handheld_new_consoles().join(", ");
        if !new.is_empty() {
            line(ui, format!("Added to the drive's ES-DE: {new}"), ACCENT);
        }
        let lacks = |c: &&NewConsole| c.adds_entry(&self.sel) && !c.ready && !c.emulators.iter().any(|id| self.sel.emulators.contains(id));
        let lacks: Vec<_> = self.consoles.iter().filter(|c| source && lacks(c)).map(|c| c.fullname.as_str()).collect();
        if !lacks.is_empty() {
            line(ui, format!("No emulator on the drive yet for {}. Tick it under More, Options and emulators.", lacks.join(", ")), WARN);
        }
        let mut problems = space_problems(&plan);
        problems.extend(fat32_problems(&plan, &self.drives));
        for p in &problems {
            line(ui, p, BAD);
        }
        let pruned = plan.prune.len();
        if pruned > 0 {
            let from = if source { "on this PC" } else { "on the drive" };
            line(ui, format!("To delete {there}: {} no longer {from}. Details lists them.", files(pruned)), BAD);
            if source && !self.export_contributors.is_empty() {
                line(ui, format!("Among them are ROMs that {} added to this drive.", self.export_contributors.join(", ")), WARN);
            }
        }
        let fits = problems.is_empty() && (!plan.copy.is_empty() || pruned > 0 || !new.is_empty());
        let n = info.replaced.len();
        if n == 0 {
            let title = match (pruned > 0, source) {
                (true, _) => "Copy and delete",
                (_, true) => "Copy to the drive",
                _ => "Copy to this device",
            };
            // deleting is never the button that is ready under the thumb
            if pruned > 0 && b.big(ui, true, "Not now", "") {
                self.handheld_back();
            }
            if b.big(ui, fits, title, "") {
                self.confirm_get(false);
            }
        } else {
            let newer = info.replaced.iter().filter(|r| r.newer_here).count();
            let saves = if n == 1 { "1 save".to_string() } else { format!("{n} saves") };
            line(
                ui,
                match newer {
                    0 if n == 1 => format!("1 save {there} will be replaced by a newer one."),
                    0 => format!("{saves} {there} will be replaced by newer ones."),
                    k => format!("{saves} {there} will be replaced, {k} of them newer than what replaces them."),
                },
                if newer > 0 { BAD } else { WARN },
            );
            let also = if pruned > 0 { ", and the files above are deleted" } else { "" };
            // the choice that loses nothing new comes first
            for keep in if newer > 0 { [true, false] } else { [false, true] } {
                let only_these = plan.copy.len() == n && pruned == 0;
                let (title, sub) = if keep {
                    (format!("Keep the saves {there}"), format!("Everything else is copied{also}"))
                } else {
                    ("Copy everything".to_string(), format!("Replaces {saves}{also}"))
                };
                if b.big(ui, fits && !(keep && only_these), &title, &sub) {
                    self.confirm_get(keep);
                }
            }
        }
        if !plan.dropped.is_empty() {
            let bytes: u64 = plan.dropped.iter().map(|g| g.bytes).sum();
            let sub = match self.handheld.flow.problems.get(&Task::FindRemoval) {
                Some(p) => p.clone(),
                None if self.handheld.flow.running() == Some(Task::FindRemoval) => "Looking up the files…".into(),
                None => format!("{} games you don't choose any more, {}", plan.dropped.len(), human_bytes(bytes)),
            };
            if b.big(ui, self.job.is_none() && !self.handheld.flow.waiting(), "Make room on the drive", &sub) {
                self.handheld.flow.ask(Task::FindRemoval);
            }
        }
        ui.horizontal(|ui| {
            if b.small(ui, true, "Back") {
                self.handheld_back();
            }
            if b.small(ui, true, "Details") {
                self.handheld_open(Screen::Details);
            }
            if b.small(ui, true, "Choose games") {
                self.handheld_open(Screen::Consoles);
            }
        });
    }

    fn ui_handheld_send(&mut self, ui: &mut egui::Ui, b: &mut Buttons) {
        let Some(found) = self.bb_found.clone() else { return self.handheld.flow.home() };
        let items: Vec<_> = self.bb_ticked.iter().filter_map(|&i| found.items.get(i)).collect();
        let source = self.handheld_exports();
        ui.label(RichText::new(if source { "Bring saves home" } else { "Send my saves" }).size(22.0).strong());
        let bytes: u64 = items.iter().map(|i| i.size).sum();
        line(ui, format!("{} to copy, {}", files(items.len()), human_bytes(bytes)), TEXT);
        let about = if source {
            "They go from the drive into the emulator folders on this PC. Every file this replaces is saved in a backup first."
        } else {
            "They go to the emulator folders on the drive. Bring them home on your main PC: Bring back."
        };
        line(ui, about, Color32::GRAY);
        if b.big(ui, !items.is_empty(), if source { "Copy to this PC" } else { "Copy to the drive" }, "") {
            self.handheld_ask(Task::Send);
        }
        ui.horizontal(|ui| {
            if b.small(ui, true, "Back") {
                self.handheld_back();
            }
            if b.small(ui, true, "Choose files") {
                self.handheld_open(Screen::Saves);
            }
        });
    }

    fn ui_handheld_working(&mut self, ui: &mut egui::Ui, b: &mut Buttons) {
        let task = self.handheld.flow.running();
        // after the copy the app looks at the drive again, as part of the same task
        let copying = matches!(self.job, Some(Job::Copy { .. }));
        let title = match task {
            None => "Getting ready…",
            _ if !copying => "Checking the result…",
            Some(Task::Update) => "Updating…",
            Some(Task::App) => "Updating EMU Assistant…",
            Some(Task::Restore) => "Restoring…",
            Some(Task::Remove) => "Removing…",
            Some(Task::PlayOn | Task::PlayOff | Task::PlayDownload) => "Working on the drive…",
            _ => "Copying…",
        };
        ui.label(RichText::new(title).size(24.0).strong());
        if let (true, Some(p)) = (copying, &self.progress) {
            let (frac, text) = self.progress_text(p, true, if task == Some(Task::Update) { "program" } else { "file" });
            ui.add(egui::ProgressBar::new(frac).desired_height(30.0).text(text));
            ui.add(egui::Label::new(RichText::new(&p.current).weak()).truncate());
        } else {
            ui.add(egui::Label::new(RichText::new(&self.status).weak()).truncate());
        }
        if !copying {
            return;
        }
        if task == Some(Task::Copy) {
            self.ui_handheld_space(ui);
        }
        if !matches!(task, Some(Task::Update | Task::App | Task::Restore)) {
            line(ui, "Leave the drive plugged in.", TEXT);
        }
        if self.handheld.flow.ask_stop {
            line(ui, "Stop? What is done already stays, and the next time goes on from there.", WARN);
            if b.big(ui, true, "Go on", "") {
                self.handheld.flow.ask_stop = false;
            }
            if b.big(ui, true, "Stop", "") {
                self.handheld.flow.ask_stop = false;
                if let Some(j) = &self.job {
                    j.cancel();
                }
            }
        } else if b.small(ui, true, "Stop…") {
            self.handheld.flow.ask_stop = true;
        }
    }

    fn ui_handheld_done(&mut self, ui: &mut egui::Ui, b: &mut Buttons) {
        let Some((task, outcome)) = self.handheld.flow.outcome.clone() else { return self.handheld.flow.home() };
        let title = match (&outcome, task, self.handheld_exports()) {
            (Outcome::Good(_), Task::Copy, true) => "Your games are on the drive",
            (Outcome::Good(_), Task::Copy, false) => "Your games are ready",
            (Outcome::Good(_), Task::Send, true) => "Your saves are home",
            (Outcome::Good(_), Task::Send, false) => "Your saves are on the drive",
            (Outcome::Good(_), ..) => "Done",
            (Outcome::Cancelled, ..) => "Stopped",
            (Outcome::Bad(_), ..) => "That didn't go well",
        };
        ui.label(RichText::new(title).size(24.0).strong().color(match outcome {
            Outcome::Good(_) => GOOD,
            Outcome::Cancelled => WARN,
            Outcome::Bad(_) => BAD,
        }));
        match &outcome {
            Outcome::Good(s) => line(ui, s, TEXT),
            Outcome::Cancelled => line(ui, "What was done already stays. Start it again to go on.", TEXT),
            Outcome::Bad(why) => {
                for w in why.iter().take(4) {
                    line(ui, w, TEXT);
                }
                if why.len() > 4 {
                    line(ui, format!("and {} more. The whole log is under More.", why.len() - 4), Color32::GRAY);
                }
            }
        }
        self.ui_handheld_space(ui);
        if b.big(ui, true, "OK", "") {
            self.handheld_back();
        }
    }

    fn ui_handheld_play_off(&mut self, ui: &mut egui::Ui, b: &mut Buttons) {
        ui.label(RichText::new("Turn off direct play?").size(22.0).strong());
        line(ui, "The files it changed get their originals back, and the ones it created are deleted.", TEXT);
        line(ui, "Settings changed in ES-DE or RetroArch while playing from the drive are lost. Saves stay.", WARN);
        if b.big(ui, true, "Keep it on", "") {
            self.handheld_back();
        }
        let added = self.manifest.as_ref().and_then(|m| m.play.as_ref()).is_some_and(|p| !p.added.is_empty());
        let mut off = None;
        if b.big(ui, true, "Turn off", if added { "The emulators downloaded for it stay" } else { "" }) {
            off = Some(false);
        }
        if added && b.big(ui, true, "Turn off and remove its downloads", "") {
            off = Some(true);
        }
        if let Some(remove) = off {
            self.play_remove_added = remove;
            self.handheld_ask(Task::PlayOff);
        }
    }
}
