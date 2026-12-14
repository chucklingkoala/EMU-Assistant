//! The Fill window: choosing consoles and games by rules, and the window that removes
//! games from the drive that aren't selected any more.

use super::*;
use crate::fill::{FillResult, FillRules, Order};

const GB: u64 = 1 << 30;

/// The Fill window while it is open.
pub(super) struct FillWindow {
    pub rules: FillRules,
    /// Use the rules again at every scan and export.
    pub keep: bool,
    only_ticked: bool,
    ticked: BTreeSet<String>,
    /// Custom collections that exist.
    pub collections: BTreeSet<String>,
    /// What the rules gave, for these rules.
    pub result: Option<(FillRules, FillResult)>,
}

impl App {
    pub(super) fn open_fill(&mut self) {
        let Some(cat) = self.export_cat.clone() else { return };
        let rules = self.cfg.rules.clone();
        let keep = rules.is_some();
        let rules = rules.unwrap_or_else(|| FillRules::suggested(self.suggested_budget()));
        let collections =
            cat.systems.iter().flat_map(|s| &s.games).flat_map(|l| &l.games).flat_map(|g| g.meta.collections.iter().cloned()).collect();
        self.fill = Some(FillWindow {
            keep,
            only_ticked: rules.consoles.is_some(),
            ticked: rules.consoles.clone().unwrap_or_else(|| self.sel.systems.clone()),
            collections,
            rules,
            result: None,
        });
    }

    /// The free space at the destination plus what an earlier export has there, with 5% of
    /// the drive left over.
    fn suggested_budget(&self) -> u64 {
        let dest = normalize(Path::new(self.dest.trim()));
        let Some((free, total)) = drives::space(&dest) else { return 100 * GB };
        (free + self.held_bytes(&dest)).saturating_sub(total / 20).max(GB) / GB * GB
    }

    /// What this PC's earlier exports have on the drive.
    fn held_bytes(&self, dest: &Path) -> u64 {
        let Some(cat) = &self.export_cat else { return 0 };
        manifest::load(dest).ok().flatten().filter(|m| eq_ci(&m.catalog.roots.es_root, &cat.roots.es_root)).map_or(0, |m| {
            let all = Selection { emulators: m.catalog.emulators.keys().cloned().collect(), ..select::deploy_selection(&m.catalog, &self.cfg) };
            select::selected_bytes(&m.catalog, &all)
        })
    }

    /// Chooses the selection by `rules`.
    fn fill_by(&mut self, rules: &FillRules) -> FillResult {
        let Some(cat) = self.export_cat.clone() else { return FillResult::default() };
        let mut sel = self.sel.clone();
        let fixed = self.export_merge.is_some().then(|| select::added_emus(&cat, &self.emu_override, &self.drive_emus));
        let r = select::fill_selection(&cat, &mut sel, &self.emu_override, fixed.as_ref(), rules);
        self.sel = sel;
        r
    }

    /// Applies the rules that are kept with the selection, after a scan or a profile switch.
    pub(super) fn apply_rules(&mut self) {
        self.rules_sel = None;
        let Some(rules) = self.cfg.rules.clone() else { return };
        if self.export_merge_for != self.dest {
            self.refresh_export_merge();
        }
        let r = self.fill_by(&rules);
        self.log(format!("Choosing games: {}", rules.describe()));
        self.log(r.summary());
        self.status = r.summary();
        self.rules_sel = Some((self.sel.systems.clone(), self.sel.games.clone()));
    }

    /// Keeps `rules` with the selection on screen (and its profile), or forgets them.
    fn set_rules(&mut self, rules: Option<FillRules>) {
        self.rules_sel = rules.as_ref().map(|_| (self.sel.systems.clone(), self.sel.games.clone()));
        self.cfg.rules = rules;
        self.capture_selection();
        self.cfg.store_active();
        config::save(&self.cfg);
    }

    /// A console or game ticked by hand ends choosing by rules: the next scan would undo it.
    pub(super) fn check_rules(&mut self) {
        if self.mode != Mode::Export || self.export_cat.is_none() || self.cfg.rules.is_none() {
            return;
        }
        if self.rules_sel.as_ref().is_some_and(|(s, g)| *s != self.sel.systems || *g != self.sel.games) {
            self.set_rules(None);
            self.status = "You changed the selection by hand, so it is no longer chosen by rules.".into();
        }
    }

    /// Above the consoles: the rules the selection follows.
    pub(super) fn ui_rules(&mut self, ui: &mut egui::Ui) {
        let Some(rules) = self.cfg.rules.as_ref().filter(|_| self.mode == Mode::Export) else { return };
        let text = format!("Chosen by rules: {}", rules.describe());
        let (mut change, mut off) = (false, false);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(text).color(ACCENT))
                .on_hover_text("Worked out again at every scan and every --export. Ticking something by hand ends it.");
            change = ui.link("Change…").clicked();
            off = ui.link("Turn off").on_hover_text("The selection stays as it is now").clicked();
        });
        if change {
            self.open_fill();
        }
        if off {
            self.set_rules(None);
        }
    }

    pub(super) fn ui_fill(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.fill.take() else { return };
        let Some(cat) = self.export_cat.clone() else { return };
        let dest = normalize(Path::new(self.dest.trim()));
        self.try_fill(&mut w);
        let (mut open, mut apply, mut close) = (true, false, false);
        let before = w.rules.clone();
        egui::Window::new("Fill the drive")
            .id(egui::Id::new("fill_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(640.0)
            .show(ctx, |ui| {
                egui::Grid::new("fill").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| ui_rows(ui, &mut w, &cat, &dest));
                ui.separator();
                if let Some((_, res)) = &w.result {
                    ui_result(ui, res, &cat);
                }
                ui.separator();
                ui.checkbox(&mut w.keep, "Choose again at every scan and export")
                    .on_hover_text("A game you mark as favourite in ES-DE then comes along with the next export. Kept in the active profile.");
                ui.horizontal(|ui| {
                    let ok = w.result.as_ref().is_some_and(|(_, r)| r.picked > 0);
                    apply = ui.add_enabled(ok, egui::Button::new(RichText::new("Choose these games").strong())).clicked();
                    close = ui.button("Cancel").clicked();
                });
            });
        if w.rules != before {
            ctx.request_repaint();
        }
        if apply {
            self.choose_by_fill(w);
        } else if open && !close {
            self.fill = Some(w);
        }
    }

    /// Works out what the rules of the window give, when they changed. The selection stays.
    pub(super) fn try_fill(&mut self, w: &mut FillWindow) {
        if w.result.as_ref().is_none_or(|(r, _)| *r != w.rules) {
            let before = self.sel.clone();
            let r = self.fill_by(&w.rules);
            self.sel = before;
            w.result = Some((w.rules.clone(), r));
        }
    }

    /// Makes what the rules give the selection, and keeps the rules when asked to.
    pub(super) fn choose_by_fill(&mut self, w: FillWindow) {
        let r = self.fill_by(&w.rules);
        self.status = format!("Chosen: {}", r.summary());
        self.set_rules(w.keep.then_some(w.rules));
    }

    // ---------- games that are no longer selected ----------

    /// Below the Analyze totals: games on the drive that aren't selected any more.
    pub(super) fn ui_dropped(&mut self, ui: &mut egui::Ui, plan: &Plan) {
        if plan.dropped.is_empty() {
            return;
        }
        let bytes: u64 = plan.dropped.iter().map(|g| g.bytes).sum();
        let mut remove = false;
        ui.horizontal(|ui| {
            let text = format!("{} games on the drive are no longer selected ({})", plan.dropped.len(), human_bytes(bytes));
            ui.label(RichText::new(text).color(WARN)).on_hover_ui(|ui| {
                for g in plan.dropped.iter().take(40) {
                    ui.label(RichText::new(format!("{}: {}", g.console, g.title)).small());
                }
            });
            let button = ui.add_enabled(self.job.is_none(), egui::Button::new("Remove from drive…"));
            remove = button.on_hover_text("Shows the files first. They stay on this PC.").clicked();
        });
        if remove {
            self.start_find_removal(plan.dropped.clone());
        }
    }

    pub(super) fn start_find_removal(&mut self, games: Vec<crate::dropped::DroppedGame>) {
        let Some(cat) = self.export_cat.clone() else { return };
        let dest = normalize(Path::new(self.dest.trim()));
        let (tx, rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        thread::spawn(move || {
            let res = crate::dropped::removal(&cat, games, &dest, &c, &mut |s| {
                let _ = tx.send(Msg::Status(s));
            });
            let _ = tx.send(Msg::Done(res));
        });
        self.status = "Looking up the files…".into();
        self.job = Some(Job::Removal { rx, cancel, dest: self.dest.clone() });
    }

    pub(super) fn start_removal(&mut self, r: Arc<Removal>) {
        let dest = normalize(Path::new(self.dest.trim()));
        let (tx, rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        thread::spawn(move || {
            let _awake = crate::power::KeepAwake::start();
            let report = sync::execute(&r.plan(), false, &c, &tx);
            let systems = r.games.iter().map(|g| g.system.clone()).collect();
            let saved = manifest::load(&dest).and_then(|m| match m {
                Some(mut m) => {
                    crate::dropped::update_manifest(&mut m, &dest, &systems);
                    manifest::save(&dest, &m)
                }
                None => Ok(()),
            });
            if let Err(e) = saved {
                let _ = tx.send(Event::Log(format!("Could not update the drive's manifest: {e:#}")));
            }
            let _ = tx.send(Event::Done(report));
        });
        self.begin_copy_job(rx, cancel, After::Replan, "Removing games from the drive…");
    }

    pub(super) fn ui_confirm_removal(&mut self, ctx: &egui::Context) {
        let Some(r) = self.removal.clone() else { return };
        let (mut go, mut close) = (false, false);
        egui::Window::new("Remove games from the drive?")
            .collapsible(false)
            .resizable(true)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(format!(
                    "{} games, {} files with their media, {} on {}. They stay on this PC.",
                    r.games.len(),
                    r.files.len(),
                    human_bytes(r.bytes),
                    self.dest.trim()
                ));
                if r.kept > 0 {
                    ui.colored_label(WARN, format!("{} files are different from the ones on this PC and stay on the drive.", r.kept));
                }
                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    for g in &r.games {
                        ui.label(RichText::new(format!("{}: {}", g.console, g.title)).small());
                    }
                    ui.separator();
                    for f in r.files.iter().take(1000) {
                        ui.label(RichText::new(f.display().to_string()).small().weak());
                    }
                    if r.files.len() > 1000 {
                        ui.label(RichText::new(format!("and {} more files", r.files.len() - 1000)).small().weak());
                    }
                });
                ui.horizontal(|ui| {
                    let button = egui::Button::new(RichText::new("Delete from the drive").color(BAD));
                    go = ui.add_enabled(!r.files.is_empty(), button).clicked();
                    close = ui.button("Cancel").clicked();
                });
            });
        if go || close {
            self.removal = None;
        }
        if go {
            self.start_removal(r);
        }
    }
}

/// The rows of the Fill window's form.
fn ui_rows(ui: &mut egui::Ui, w: &mut FillWindow, cat: &Catalog, dest: &Path) {
    let r = &mut w.rules;
    ui.label("Space to use");
    ui.horizontal(|ui| {
        let mut gb = (r.budget / GB).max(1);
        if ui.add(egui::DragValue::new(&mut gb).range(1..=100_000).suffix(" GB")).changed() {
            r.budget = gb * GB;
        }
        if let Some((free, total)) = drives::space(dest) {
            ui.label(RichText::new(format!("{} free of {}", human_bytes(free), human_bytes(total))).weak()).on_hover_text(
                "The space counts everything that is selected: games, media, emulators and ES-DE, also what is on the drive already.",
            );
        }
    });
    ui.end_row();

    ui.label("Always take");
    ui.vertical(|ui| {
        ui.checkbox(&mut r.favorites, "Favourites");
        ui.horizontal(|ui| {
            let mut on = r.played_days.is_some();
            let mut days = r.played_days.unwrap_or(60);
            let ticked = ui.checkbox(&mut on, "Played in the last").changed();
            let typed = ui.add_enabled(on, egui::DragValue::new(&mut days).range(1..=3650).suffix(" days")).changed();
            if ticked || typed {
                r.played_days = on.then_some(days);
            }
        });
        if w.collections.is_empty() {
            ui.label(RichText::new("Your own ES-DE collections appear here too.").small().weak());
        }
        for c in &w.collections {
            let mut on = r.collections.contains(c);
            if ui.checkbox(&mut on, format!("Collection {c}")).changed() {
                toggle(&mut r.collections, c, on);
            }
        }
    });
    ui.end_row();

    ui.label("Then fill with");
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("fill_order").width(210.0).selected_text(r.order.label()).show_ui(ui, |ui| {
            for o in Order::ALL {
                ui.selectable_value(&mut r.order, o, o.label());
            }
        });
        let mut on = r.per_console.is_some();
        let mut n = r.per_console.unwrap_or(50);
        let ticked = ui.checkbox(&mut on, "at most").changed();
        let typed = ui.add_enabled(on, egui::DragValue::new(&mut n).range(1..=10_000).suffix(" per console")).changed();
        if ticked || typed {
            r.per_console = on.then_some(n);
        }
    });
    ui.end_row();

    ui.label("Leave out").on_hover_text("Favourites and games in a collection you ticked come along anyway.");
    ui.horizontal(|ui| {
        ui.checkbox(&mut r.skip_completed, "Completed");
        ui.checkbox(&mut r.skip_hidden, "Hidden");
        let mut on = r.max_bytes.is_some();
        let mut gb = r.max_bytes.unwrap_or(10 * GB) / GB;
        let ticked = ui.checkbox(&mut on, "Larger than").changed();
        let typed = ui.add_enabled(on, egui::DragValue::new(&mut gb).range(1..=1000).suffix(" GB")).changed();
        if ticked || typed {
            r.max_bytes = on.then_some(gb * GB);
        }
    });
    ui.end_row();

    ui.label("Consoles");
    ui.horizontal(|ui| {
        ui.radio_value(&mut w.only_ticked, false, "All");
        let names: Vec<&str> = cat.systems.iter().filter(|s| w.ticked.contains(&s.name)).map(|s| s.fullname.as_str()).collect();
        ui.add_enabled_ui(!names.is_empty(), |ui| {
            ui.radio_value(&mut w.only_ticked, true, format!("Only the {} ticked now", names.len())).on_hover_text(names.join("\n"));
        });
    });
    r.consoles = w.only_ticked.then(|| w.ticked.clone());
    ui.end_row();
}

/// What the rules give: the totals, and the games per console.
fn ui_result(ui: &mut egui::Ui, res: &FillResult, cat: &Catalog) {
    let color = if res.short.is_some() { BAD } else { ACCENT };
    ui.add(egui::Label::new(RichText::new(res.summary()).strong().color(color)).wrap());
    egui::ScrollArea::vertical().max_height(140.0).min_scrolled_height(140.0).auto_shrink([false, false]).show(ui, |ui| {
        for s in &cat.systems {
            let (Some(picked), Some(list)) = (res.games.get(&s.name), &s.games) else { continue };
            let text = format!("{}: {} of {} games, {}", s.fullname, picked.len(), list.games.len(), human_bytes(list.picked(picked).1));
            ui.label(text).on_hover_ui(|ui| {
                for g in list.games.iter().filter(|g| picked.contains(&g.key)).take(40) {
                    ui.label(RichText::new(g.title()).small());
                }
                if picked.len() > 40 {
                    ui.label(RichText::new(format!("and {} more", picked.len() - 40)).small().weak());
                }
            });
        }
    });
}
