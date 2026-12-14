//! The handheld screens that are lists: consoles, games, options, programs and so on.

use super::games_view::play_time;
use super::handheld::{self, Outcome, Screen, Side, Task};
use super::handheld_list::{line, list, Hit, ListState, Row};
use super::play_view::{DL_CORES, DL_ESDE};
use super::*;
use crate::bringback::{Change, Class};
use crate::fill::Order;
use crate::play::{EmuState, Portable};

const GB: u64 = 1 << 30;
/// Below a list: the Back button and the space bar.
const FOOT: f32 = 52.0;

/// A setting of the config, and what it is when it isn't set.
type Flag = (fn(&mut Config) -> &mut Option<bool>, bool);

/// The form of the Fill screen.
#[derive(Clone, Copy, Debug, PartialEq)]
enum FillRow {
    Budget,
    Favorites,
    Played,
    Order,
    PerConsole,
    Completed,
    Hidden,
    Largest,
    Keep,
}

/// What a row does.
#[derive(Clone)]
enum Act {
    Nothing,
    Open(Screen),
    // options
    Media,
    Gamelists,
    Prune,
    Global(String),
    Emulator(String),
    AddConsole(String),
    AddArt(String),
    Register(String),
    Flag(Flag),
    KeepBackups,
    OpensWhen,
    // choosing one
    ExportProfile(Option<String>),
    DeployProfile(Option<String>),
    Drive(String),
    Folders(String),
    Fill(FillRow),
    Collection(String),
    Program(String),
    Backup(PathBuf),
    Download(String),
    Portable(String),
    // more
    Other(Side),
    UpdateApp,
    OldCopies,
    StartEsDe,
    FullWindow,
}

/// A whole list of few rows.
#[derive(Default)]
struct Page {
    title: String,
    right: String,
    /// Below the title.
    text: Option<(String, Color32)>,
    tools: Vec<(String, bool)>,
    rows: Vec<(Row, Act)>,
}

impl Page {
    fn new(title: &str) -> Self {
        Page { title: title.into(), ..Default::default() }
    }
    fn tool(&mut self, label: impl Into<String>, on: bool) {
        self.tools.push((label.into(), on));
    }
    fn row(&mut self, row: Row, act: Act) {
        self.rows.push((row, act));
    }
    fn head(&mut self, text: &str) {
        self.row(Row::head(text), Act::Nothing);
    }
}

/// The value after or before `now`, around the ends.
fn turn<T: PartialEq + Copy>(all: &[T], now: T, by: i32) -> T {
    let at = all.iter().position(|x| *x == now).unwrap_or(0) as i32;
    all[(at + by).rem_euclid(all.len() as i32) as usize]
}

fn heading(ui: &mut egui::Ui, title: &str, right: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(20.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(right).size(14.0).color(ACCENT)).truncate());
        });
    });
}

impl App {
    /// The list screen that is open. `x`: the X button was pressed.
    pub(super) fn ui_handheld_list(&mut self, ui: &mut egui::Ui, x: bool) {
        let screen = self.handheld.flow.screen;
        let bottom = ui.max_rect().bottom() - FOOT;
        let mut st = self.handheld.lists.remove(&screen).unwrap_or_default();
        self.handheld_need();
        ui.push_id(screen as u8, |ui| match screen {
            Screen::Consoles => self.h_consoles(ui, &mut st, bottom, x),
            Screen::Games => self.h_games(ui, &mut st, bottom, x),
            Screen::Saves => self.h_saves(ui, &mut st, bottom, x),
            Screen::Details => self.h_details(ui, &mut st, bottom, x),
            Screen::Log => {
                heading(ui, "Log", "");
                let row = |i: usize| Row::new(self.log[i].replace('\n', " "));
                list(ui, &mut st, &[], self.log.len(), bottom - ui.cursor().top(), x, &row);
            }
            _ => self.h_page(ui, &mut st, bottom, x),
        });
        self.handheld.lists.insert(screen, st);

        ui.add_space((bottom + 6.0 - ui.cursor().top()).max(0.0));
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new(RichText::new("Back").size(16.0)).min_size(egui::vec2(90.0, 40.0))).clicked() {
                self.handheld_back();
            }
            if matches!(screen, Screen::Consoles | Screen::Games | Screen::Options | Screen::Details | Screen::Remove | Screen::Fill) {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    self.ui_handheld_space(ui);
                });
            } else if self.job.is_some() {
                ui.spinner();
                ui.add(egui::Label::new(RichText::new(&self.status).weak()).truncate());
            }
        });
    }

    // ---------- consoles and games ----------

    fn h_consoles(&mut self, ui: &mut egui::Ui, st: &mut ListState, bottom: f32, x: bool) {
        let Some(cat) = self.cat() else { return self.handheld.flow.home() };
        let source = self.mode == Mode::Export;
        let right = format!("{} of {}, {} in all", self.sel.systems.len(), cat.systems.len(), human_bytes(self.selected_bytes(&cat)));
        heading(ui, "Consoles", &right);
        if let Some(r) = self.cfg.rules.as_ref().filter(|_| source) {
            ui.add(egui::Label::new(RichText::new(format!("Chosen by rules: {}. Choosing by hand ends that.", r.describe())).color(ACCENT)).truncate());
        }
        let mut tools = vec![("All".to_string(), true), ("None".to_string(), true), ("Options…".to_string(), true)];
        if source {
            tools.push(("Fill…".to_string(), true));
        }
        let need = self.handheld.need.as_ref().map(|n| &n.systems);
        let row = |i: usize| {
            let s = &cat.systems[i];
            let on = self.sel.systems.contains(&s.name);
            let games = match (&s.games, self.picked_games(s)) {
                (_, Some((list, p))) => format!("{} of {} games", list.picked_count(p), list.games.len()),
                (Some(list), None) => format!("{} games", list.games.len()),
                // the list of its games isn't read yet
                (None, None) => self.sel.games.get(&s.name).map_or(format!("{} files", s.rom_files), |p| format!("{} games chosen", p.len())),
            };
            let (there, color) = match need.and_then(|n| n.get(&s.name)).filter(|_| on) {
                Some(0) => (if source { ", on the drive" } else { ", is here" }.to_string(), GOOD),
                Some(n) => (format!(", {} to copy", human_bytes(*n)), WARN),
                None => (String::new(), Color32::GRAY),
            };
            Row::tick(on, &s.fullname).note(format!("{games}, {}{there}", human_bytes(self.system_bytes(s))), color)
        };
        match list(ui, st, &tools, cat.systems.len(), bottom - ui.cursor().top(), x, &row) {
            Some(Hit::Tool(0)) => self.sel.systems = cat.systems.iter().map(|s| s.name.clone()).collect(),
            Some(Hit::Tool(1)) => self.sel.systems.clear(),
            Some(Hit::Tool(2)) => self.handheld_open(Screen::Options),
            Some(Hit::Tool(_)) => self.handheld_open(Screen::Fill),
            Some(Hit::Row(i)) => {
                let name = &cat.systems[i].name;
                let on = !self.sel.systems.contains(name);
                toggle(&mut self.sel.systems, name, on);
            }
            Some(Hit::Right(i) | Hit::More(i)) => {
                self.handheld.console = Some(cat.systems[i].name.clone());
                self.games_filter.clear();
                self.handheld_open(Screen::Games);
            }
            Some(Hit::Left(_)) | None => {}
        }
    }

    fn h_games(&mut self, ui: &mut egui::Ui, st: &mut ListState, bottom: f32, x: bool) {
        let (Some(cat), Some(name)) = (self.cat(), self.handheld.console.clone()) else { return self.handheld.flow.home() };
        let Some(s) = cat.systems.iter().find(|s| s.name == name) else { return self.handheld.flow.home() };
        let Some(games) = &s.games else {
            heading(ui, &s.fullname, "");
            ui.horizontal(|ui| {
                ui.spinner();
                line(ui, "Listing the games on the drive…", TEXT);
            });
            return;
        };
        self.list_games_rows(&name, &cat, games);
        let on = self.sel.systems.contains(&name);
        let picks = self.sel.games.get(&name).filter(|_| on);
        let n = if on { picks.map_or(games.games.len(), |p| games.picked_count(p)) } else { 0 };
        let bytes = if on { self.rom_bytes(s).0 } else { 0 };
        heading(ui, &s.fullname, &format!("{n} of {} games, {}", games.games.len(), human_bytes(bytes)));

        let v = &self.games_view;
        let mut tools = vec!["All".to_string(), "None".into(), v.show_text().into(), format!("Sort: {}", v.sort_text())];
        tools.push(if v.rating() == 0 { "Any rating".into() } else { format!("{}% or better", v.rating()) });
        tools.push(if v.players() == 0 { "Any players".into() } else { format!("{}+ players", v.players()) });
        // the ones below are only there when the games have them
        let genre = (!self.games_rows.genres.is_empty()).then_some(tools.len());
        if genre.is_some() {
            tools.push(format!("Genre: {}", shorten(v.genre_text(), 22)));
        }
        let collection = (!self.games_rows.collections.is_empty()).then_some(tools.len());
        if collection.is_some() {
            tools.push(format!("Collection: {}", shorten(v.collection_text(), 22)));
        }
        let tools: Vec<(String, bool)> = tools.into_iter().map(|t| (t, true)).collect();

        let rows = &self.games_rows.rows;
        let here = self.handheld.here.clone();
        let row = |i: usize| {
            let g = &games.games[rows[i]];
            let m = &g.meta;
            let there = here.as_ref().is_some_and(|h| h.has_game(&name, g));
            let mut about = Vec::new();
            about.extend(m.rating.map(|r| format!("{:.0}%", r * 100.0)));
            about.extend(Some(play_time(m.play_time)).filter(|t| !t.is_empty()).map(|t| format!("played {t}")));
            about.extend((!g.extras.is_empty()).then(|| format!("{} updates/DLC", g.extras.len())));
            about.push(human_bytes(g.bytes));
            about.extend(there.then(|| if self.mode == Mode::Export { "on the drive".to_string() } else { "is here".into() }));
            let title = format!("{}{}", if m.favorite { "★ " } else { "" }, g.title());
            Row::tick(on && picks.is_none_or(|p| p.contains(&g.key)), title)
                .color(if m.hidden { Color32::GRAY } else { TEXT })
                .note(about.join("   "), if there { GOOD } else { Color32::GRAY })
        };
        let n = rows.len();
        let hit = list(ui, st, &tools, n, bottom - ui.cursor().top(), x, &row);

        let picked = || -> BTreeSet<String> {
            let all = games.games.iter().map(|g| &g.key);
            all.filter(|k| on && picks.is_none_or(|p| p.contains(*k))).cloned().collect()
        };
        let shown = rows.iter().map(|&i| &games.games[i].key);
        let total = games.games.len();
        let mut new = None;
        match hit {
            // these are for the games that are listed
            Some(Hit::Tool(0)) => new = Some(picked().into_iter().chain(shown.cloned()).collect()),
            Some(Hit::Tool(1)) => {
                let mut p = picked();
                shown.for_each(|k| {
                    p.remove(k);
                });
                new = Some(p);
            }
            Some(Hit::Row(i)) => {
                let key = &games.games[rows[i]].key;
                let mut p = picked();
                let there = p.contains(key);
                toggle(&mut p, key, !there);
                new = Some(p);
            }
            Some(h @ (Hit::Left(i) | Hit::Right(i))) if self.games_view.by_name() => {
                let title = |r: usize| games.games[rows[r]].title().to_string();
                st.jump(handheld::next_letter(n, i, matches!(h, Hit::Right(_)), &title));
            }
            Some(Hit::More(_)) => st.focus_tools(),
            Some(Hit::Tool(2)) => self.games_view.next_show(),
            Some(Hit::Tool(3)) => self.games_view.next_sort(),
            Some(Hit::Tool(4)) => self.games_view.next_rating(),
            Some(Hit::Tool(5)) => self.games_view.next_players(),
            Some(Hit::Tool(t)) if genre == Some(t) => self.games_view.next_genre(&self.games_rows),
            Some(Hit::Tool(t)) if collection == Some(t) => self.games_view.next_collection(&self.games_rows),
            _ => {}
        }
        if let Some(p) = new {
            self.set_games(&name, p, total);
        }
    }

    // ---------- what would be copied ----------

    fn h_details(&mut self, ui: &mut egui::Ui, st: &mut ListState, bottom: f32, x: bool) {
        let (Some((_, plan)), Some((_, info))) = (self.plan.clone(), self.handheld.info.clone()) else { return self.handheld.flow.home() };
        let there = if self.mode == Mode::Export { "on the drive" } else { "here" };
        let path = |p: &PathBuf| Row::new(p.display().to_string());
        type Part<'a> = (String, usize, Box<dyn Fn(usize) -> Row + 'a>);
        let mut parts: Vec<Part> = vec![
            (
                format!("Saves {there} that can be replaced"),
                info.replaced.len(),
                Box::new(|i| {
                    let r = &info.replaced[i];
                    let (note, color) = if r.newer_here { (format!("newer {there}"), BAD) } else { (String::new(), TEXT) };
                    Row::new(format!("{}: {}", r.emu, r.name)).note(note, color)
                }),
            ),
            (format!("To delete {there}"), plan.prune.len(), Box::new(|i| path(&plan.prune[i]).color(BAD))),
            ("Games to copy".into(), info.games.len(), Box::new(|i| Row::new(&info.games[i]))),
            (format!("Newer {there}, so they stay"), plan.protected.len(), Box::new(|i| path(&plan.protected[i]))),
            (format!("Different {there}, so they stay"), plan.kept.len(), Box::new(|i| path(&plan.kept[i]))),
        ];
        parts.retain(|p| p.1 > 0);
        let right = format!("{} files, {}", plan.copy.len(), human_bytes(plan.copy_bytes));
        heading(ui, "Details", &right);
        let n = parts.iter().map(|p| p.1 + 1).sum();
        let row = |mut i: usize| {
            for (title, len, f) in &parts {
                match i {
                    0 => return Row::head(format!("{title} ({len})")),
                    i if i <= *len => return f(i - 1),
                    _ => i -= len + 1,
                }
            }
            Row::new("")
        };
        list(ui, st, &[], n, bottom - ui.cursor().top(), x, &row);
    }

    fn h_saves(&mut self, ui: &mut egui::Ui, st: &mut ListState, bottom: f32, x: bool) {
        let Some(found) = self.bb_found.clone() else { return self.handheld.flow.home() };
        // saves first: the rest is long
        let mut order: Vec<usize> = (0..found.items.len()).collect();
        order.sort_by_key(|&i| found.items[i].class);
        let bytes = self.bb_ticked.iter().filter_map(|&i| found.items.get(i)).map(|i| i.size).sum();
        heading(ui, "Files to bring over", &format!("{} of {}, {}", self.bb_ticked.len(), order.len(), human_bytes(bytes)));
        let tools = [("Only the saves".to_string(), true), ("None".to_string(), true)];
        let row = |r: usize| {
            let i = &found.items[order[r]];
            let (change, color) = match i.change {
                Change::New => ("new", GOOD),
                Change::Newer => ("newer", WARN),
            };
            let class = if i.class == Class::Save { "save" } else { i.class.label() };
            Row::tick(self.bb_ticked.contains(&order[r]), format!("{}: {}", emu_name(&i.emu), i.rel.display()))
                .note(format!("{}   {change}   {}", class.to_lowercase(), human_bytes(i.size)), color)
        };
        match list(ui, st, &tools, order.len(), bottom - ui.cursor().top(), x, &row) {
            Some(Hit::Tool(0)) => self.bb_ticked = order.iter().copied().filter(|&i| found.items[i].class == Class::Save).collect(),
            Some(Hit::Tool(_)) => self.bb_ticked.clear(),
            Some(Hit::More(_)) => st.focus_tools(),
            Some(Hit::Row(r)) => {
                let i = order[r];
                if !self.bb_ticked.remove(&i) {
                    self.bb_ticked.insert(i);
                }
            }
            _ => {}
        }
    }

    // ---------- the other lists ----------

    fn h_page(&mut self, ui: &mut egui::Ui, st: &mut ListState, bottom: f32, x: bool) {
        let screen = self.handheld.flow.screen;
        let mut page = match screen {
            Screen::Options => self.page_options(),
            Screen::Settings => self.page_settings(),
            Screen::Fill => self.page_fill(),
            Screen::Profile => self.page_profile(),
            Screen::Drive => self.page_drive(),
            Screen::Folders => self.page_folders(),
            Screen::Updates => self.page_updates(),
            Screen::Backups => self.page_backups(),
            Screen::Remove => self.page_remove(),
            Screen::Play => self.page_play(),
            _ => self.page_more(),
        };
        heading(ui, &page.title, &page.right);
        if let Some((text, color)) = page.text.take() {
            line(ui, text, color);
        }
        let hit = list(ui, st, &page.tools, page.rows.len(), bottom - ui.cursor().top(), x, &|i| page.rows[i].0.clone());
        let (act, by) = match hit {
            Some(Hit::Tool(t)) => return self.page_tool(screen, t),
            Some(Hit::Row(i)) => (&page.rows[i], 1),
            Some(Hit::More(_)) => return st.focus_tools(),
            // only values go both ways
            Some(Hit::Left(i)) if page.rows[i].0.change => (&page.rows[i], -1),
            Some(Hit::Right(i)) if page.rows[i].0.change => (&page.rows[i], 1),
            _ => return,
        };
        self.page_act(act.1.clone(), by);
    }

    /// Everything else the normal window has.
    fn page_more(&self) -> Page {
        let mut p = Page::new("More");
        let source = self.handheld.side == Side::Source;
        let ready = self.handheld_ready();
        let open = |title: &str, s| (Row::new(title), Act::Open(s));
        if ready && self.cat().is_some() {
            p.rows.push(open("Options and emulators", Screen::Options));
            if source {
                let (r, a) = open("Fill the drive", Screen::Fill);
                p.row(r.note("by favourites, rating and play time", Color32::GRAY), a);
            }
        }
        let (profiles, active) = if source {
            (self.cfg.profiles.len(), &self.cfg.active_profile)
        } else {
            (self.manifest.as_ref().map_or(0, |m| m.profiles.len()), &self.deploy_profile)
        };
        if ready && profiles > 0 {
            p.row(Row::new("Profile").note(active.as_deref().unwrap_or("none"), ACCENT), Act::Open(Screen::Profile));
        }
        if source && self.handheld_source().is_some() {
            p.row(Row::new("Drive").note(self.dest.trim(), ACCENT), Act::Open(Screen::Drive));
        }
        if !source && self.manifest.is_some() && !self.handheld_known().1 {
            p.row(Row::new("Where the games go").note(self.t_rom.trim(), ACCENT), Act::Open(Screen::Folders));
        }
        if source && self.manifest.is_some() && !self.handheld_known().1 {
            p.row(Row::new("Get games from the drive instead"), Act::Other(Side::Device));
        }
        if !source && self.handheld_source().is_some() {
            p.row(Row::new("Put games of this PC on a drive instead"), Act::Other(Side::Source));
        }
        p.rows.push(open("Update ES-DE and emulators", Screen::Updates));
        p.rows.push(open("Put back a backup", Screen::Backups));
        if self.manifest.is_some() {
            if self.play_on() {
                p.row(Row::new("Start ES-DE from the drive"), Act::StartEsDe);
            }
            let (r, a) = open("Direct play", Screen::Play);
            p.row(r.note(if self.play_on() { "on" } else { "off" }, ACCENT), a);
        }
        p.rows.push(open("Settings", Screen::Settings));
        if let Some(r) = &self.app_release {
            p.row(Row::new("Update EMU Assistant").note(format!("{} to {}", app_update::VERSION, r.version), ACCENT), Act::UpdateApp);
        }
        if !self.old_copies.is_empty() {
            p.row(Row::new("Update the EMU Assistant on this device").note(format!("to {}", app_update::VERSION), ACCENT), Act::OldCopies);
        }
        p.rows.push(open("Log", Screen::Log));
        p.row(Row::new("Full window").note("for mouse and keyboard", Color32::GRAY), Act::FullWindow);
        p.right = format!("EMU Assistant {}", app_update::VERSION);
        p
    }

    /// The side panel of Export and Deploy.
    fn page_options(&self) -> Page {
        let mut p = Page::new("Options and emulators");
        let Some(cat) = self.cat() else { return p };
        let export = self.mode == Mode::Export;
        let merging = export && self.export_merge.is_some();
        let size = |b: u64| human_bytes(b);
        p.row(Row::tick(self.sel.media, "Scraped media of the chosen consoles"), Act::Media);
        if merging {
            p.text = Some(("This drive was set up by another PC: only what it lacks is added.".into(), Color32::GRAY));
            let new: Vec<_> = self.consoles.iter().filter(|c| self.sel.systems.contains(&c.name)).collect();
            if !new.is_empty() {
                p.head("New consoles");
            }
            for c in new {
                if let Some(why) = c.refused.as_ref().filter(|_| !c.added) {
                    p.row(Row::new(&c.fullname).color(Color32::GRAY).note(format!("can't be added: {why}"), WARN), Act::Nothing);
                    continue;
                }
                let on = !self.sel.no_console.contains(&c.name);
                if !c.added {
                    let lacks = on && !c.ready && !c.emulators.iter().any(|id| self.sel.emulators.contains(id));
                    let note = if lacks { "its emulator isn't on the drive" } else { "" };
                    p.row(Row::tick(on, format!("Add {} to the drive's ES-DE", c.fullname)).note(note, WARN), Act::AddConsole(c.name.clone()));
                }
                if !c.art.is_empty() && (on || c.added) {
                    let row = Row::tick(!self.sel.no_art.contains(&c.name), format!("Theme art for {}", c.fullname));
                    p.row(row.note(size(c.art_bytes), Color32::GRAY), Act::AddArt(c.name.clone()));
                }
            }
            p.head("Emulators to add");
        } else {
            p.row(Row::tick(self.sel.gamelists, "Gamelists of the chosen consoles"), Act::Gamelists);
            let gone = if export { "Delete games on the drive that this PC no longer has" } else { "Delete games here that the drive no longer has" };
            p.row(Row::tick(self.prune, gone).note("asks before it deletes", Color32::GRAY), Act::Prune);
            p.head("ES-DE");
            for g in &cat.globals {
                p.row(Row::tick(self.sel.globals.contains(&g.id), &g.label).note(size(g.bytes), Color32::GRAY), Act::Global(g.id.clone()));
            }
            p.head("Emulators");
            let mut used: Vec<_> = self.relevant_emus(&cat).into_iter().collect();
            used.sort_by_key(|(id, (in_use, _))| (!*in_use, id.clone()));
            for (id, (in_use, systems)) in used {
                let name = emu_name(&id);
                match cat.emulators.get(&id) {
                    Some(e) if e.copyable => {
                        let row = Row::tick(self.sel.emulators.contains(&id), name).color(if in_use { TEXT } else { Color32::GRAY });
                        p.row(row.note(format!("{}   {}", shorten(&systems.join(", "), 40), size(emu_bytes(e, &self.sel))), Color32::GRAY), Act::Emulator(id));
                    }
                    Some(e) => p.row(Row::new(name).note(e.note.as_deref().unwrap_or("can't be copied"), if in_use { BAD } else { Color32::GRAY }), Act::Nothing),
                    None => p.row(Row::new(name).note("not on this drive", Color32::GRAY), Act::Nothing),
                }
            }
        }
        let others: Vec<String> = if merging {
            self.drive_emus.iter().filter(|(_, s)| s.missing() || s.register).map(|(id, _)| id.clone()).collect()
        } else {
            select::other_emus(&cat, &self.sel)
        };
        if !merging && !others.is_empty() {
            p.head("Not used by the chosen consoles");
        }
        for id in others {
            let Some(e) = cat.emulators.get(&id) else { continue };
            let st = self.drive_emus.get(&id).filter(|_| export);
            if !(merging && st.is_some_and(|s| !s.missing())) {
                p.row(Row::tick(self.sel.emulators.contains(&id), emu_name(&id)).note(size(emu_bytes(e, &self.sel)), Color32::GRAY), Act::Emulator(id.clone()));
            }
            if st.is_some_and(|s| s.register && !s.missing()) {
                p.row(Row::new(format!("Register {} with the drive's ES-DE", emu_name(&id))).note("it is there, but not known", WARN), Act::Register(id));
            }
        }
        p
    }

    fn page_settings(&mut self) -> Page {
        let mut p = Page::new("Settings");
        let flags: [(&str, Flag); 9] = [
            ("Keep newer files at the destination", (|c| &mut c.protect_newer, true)),
            ("Check every file after copying (slower)", (|c| &mut c.verify, false)),
            ("Leave out RetroArch's cheats", (|c| &mut c.exclude_cheats, true)),
            ("Leave out RetroArch's thumbnails", (|c| &mut c.exclude_thumbnails, true)),
            ("Export: put EMU Assistant on the drive", (|c| &mut c.copy_exe, true)),
            ("Deploy: point ES-DE at the new folders", (|c| &mut c.fix_settings, true)),
            ("Back up what an update replaces", (|c| &mut c.update_backup, true)),
            ("Update RetroArch's cores too", (|c| &mut c.update_cores, true)),
            ("Look for a new EMU Assistant at the start", (|c| &mut c.check_app_updates, true)),
        ];
        for (title, f) in flags {
            let on = f.0(&mut self.cfg).unwrap_or(f.1);
            p.row(Row::tick(on, title), Act::Flag(f));
        }
        p.row(Row::change("Backups to keep of each program", self.cfg.keep_backups().to_string()), Act::KeepBackups);
        let when = match self.cfg.handheld {
            HandheldStart::Automatic => "on a handheld",
            HandheldStart::Always => "always, from a drive",
            HandheldStart::Never => "never",
        };
        p.row(Row::change("This screen opens by itself", when), Act::OpensWhen);
        p.row(Row::new("Folders, update sources and the GitHub token").note("in the full window", Color32::GRAY), Act::FullWindow);
        p
    }

    fn page_fill(&mut self) -> Page {
        let mut p = Page::new("Fill the drive");
        let Some(mut w) = self.fill.take() else { return p };
        self.try_fill(&mut w);
        let r = &w.rules;
        let off = |v: Option<String>| v.unwrap_or_else(|| "no".into());
        let space = drives::space(&normalize(Path::new(self.dest.trim())));
        p.right = space.map(|(free, total)| format!("{} free of {}", human_bytes(free), human_bytes(total))).unwrap_or_default();
        p.row(Row::change("Space for everything", human_bytes(r.budget)), Act::Fill(FillRow::Budget));
        p.head("Always take");
        p.row(Row::tick(r.favorites, "Favourites"), Act::Fill(FillRow::Favorites));
        p.row(Row::change("Played lately", off(r.played_days.map(|d| format!("in the last {d} days")))), Act::Fill(FillRow::Played));
        for c in &w.collections {
            p.row(Row::tick(r.collections.contains(c), format!("Collection {c}")), Act::Collection(c.clone()));
        }
        p.head("Then");
        p.row(Row::change("Fill with", r.order.label()), Act::Fill(FillRow::Order));
        p.row(Row::change("At most per console", off(r.per_console.map(|n| format!("{n} games")))), Act::Fill(FillRow::PerConsole));
        p.row(Row::tick(r.skip_completed, "Leave out completed games"), Act::Fill(FillRow::Completed));
        p.row(Row::tick(r.skip_hidden, "Leave out hidden games"), Act::Fill(FillRow::Hidden));
        p.row(Row::change("Leave out larger games", off(r.max_bytes.map(|b| format!("over {}", human_bytes(b))))), Act::Fill(FillRow::Largest));
        p.row(Row::tick(w.keep, "Choose again at every scan and export"), Act::Fill(FillRow::Keep));
        let ok = w.result.as_ref().is_some_and(|(_, r)| r.picked > 0);
        p.tool("Choose these games", ok);
        if let (Some((_, res)), Some(cat)) = (&w.result, &self.export_cat) {
            p.text = Some((res.summary(), if res.short.is_some() { BAD } else { ACCENT }));
            p.head("What that gives");
            for s in &cat.systems {
                let (Some(picked), Some(list)) = (res.games.get(&s.name), &s.games) else { continue };
                let note = format!("{} of {} games, {}", picked.len(), list.games.len(), human_bytes(list.picked(picked).1));
                p.row(Row::new(&s.fullname).note(note, Color32::GRAY), Act::Nothing);
            }
        }
        self.fill = Some(w);
        p
    }

    fn page_profile(&self) -> Page {
        let mut p = Page::new("Profile");
        let source = self.handheld.side == Side::Source;
        p.text = Some((
            if source { "Its consoles, games and drive." } else { "What was put on the drive for each device. This replaces what you chose here." }.into(),
            Color32::GRAY,
        ));
        let (names, active): (Vec<&String>, _) = if source {
            (self.cfg.profiles.keys().collect(), &self.cfg.active_profile)
        } else {
            (self.manifest.iter().flat_map(|m| m.profiles.keys()).collect(), &self.deploy_profile)
        };
        let act = |n: Option<String>| if source { Act::ExportProfile(n) } else { Act::DeployProfile(n) };
        p.row(Row::tick(active.is_none(), if source { "No profile" } else { "Everything on the drive" }), act(None));
        for n in names {
            p.row(Row::tick(active.as_ref() == Some(n), n), act(Some(n.clone())));
        }
        p
    }

    fn page_drive(&self) -> Page {
        let mut p = Page::new("Which drive?");
        // not the drives this PC plays from
        let mut own: Vec<String> = std::env::var("SystemDrive").ok().map(|d| format!("{d}\\")).into_iter().collect();
        own.extend(volume_root(&self.es_root_path()));
        own.extend(self.export_cat.as_ref().and_then(|c| volume_root(&c.roots.rom_dir)));
        let mut drives: Vec<&DriveInfo> = self.drives.iter().filter(|d| !own.iter().any(|o| o.eq_ignore_ascii_case(&d.root))).collect();
        drives.sort_by_key(|d| !d.removable);
        let now = normalize(Path::new(self.dest.trim()));
        for d in drives {
            let root = Path::new(&d.root);
            let label = if d.label.is_empty() { d.root.clone() } else { format!("{} ({})", d.label, d.root.trim_end_matches('\\')) };
            let has = if manifest::exists(root) { "has games   " } else { "" };
            let note = format!("{has}{} free of {}", human_bytes(d.free), human_bytes(d.total));
            p.row(Row::tick(eq_ci(&now, root), label).note(note, Color32::GRAY), Act::Drive(d.root.clone()));
        }
        if p.rows.is_empty() {
            p.text = Some(("Plug in a drive, then press Look again.".into(), WARN));
        }
        p.tool("Look again", true);
        p
    }

    fn page_folders(&self) -> Page {
        let mut p = Page::new("Where do the games go?");
        let Some(cat) = &self.deploy_cat else { return p };
        p.text = Some(("Pick a drive of this device. Other folders can be typed in the full window.".into(), Color32::GRAY));
        let pkg = volume_root(&normalize(Path::new(self.pkg_root.trim())));
        for d in self.drives.iter().filter(|d| pkg.as_ref().is_none_or(|v| !v.eq_ignore_ascii_case(&d.root))) {
            let to = handheld::on_volume(&cat.roots, &d.root);
            let there = if scan::is_es_root(&to.es_root) { "updates the ES-DE there   " } else { "" };
            let now = eq_ci(&to.rom_dir, &self.target_roots().rom_dir);
            let row = Row::tick(now && self.handheld_ready(), format!("{}   games in {}", d.root.trim_end_matches('\\'), to.rom_dir.display()));
            p.row(row.note(format!("{there}{} free", human_bytes(d.free)), Color32::GRAY), Act::Folders(d.root.clone()));
        }
        p.tool("Full window", true);
        p
    }

    fn page_updates(&self) -> Page {
        let mut p = Page::new("Update ES-DE and emulators");
        let targets = self.update_targets();
        let idle = self.job.is_none();
        p.right = format!("{} ticked, {} to download", targets.len(), human_bytes(targets.iter().map(UpdateItem::download_size).sum()));
        if self.upd_items.is_empty() {
            p.text = Some((self.status.clone(), WARN));
            return p;
        }
        if !self.upd_checked {
            p.text = Some(("Check for updates first. Only the programs you tick are updated.".into(), Color32::GRAY));
        }
        p.tool("Check for updates", idle);
        p.tool(format!("Update ticked ({})", targets.len()), idle && !targets.is_empty());
        p.tool("Tick all with updates", self.upd_items.iter().any(|i| i.status == Status::Available || !i.cores.is_empty()));
        p.tool("Untick all", !self.cfg.update_selected.is_empty());
        for it in &self.upd_items {
            let name = update_label(it.id());
            let latest = it.latest.as_ref().map_or("", |r| r.version.as_str());
            let (mut note, color) = match &it.status {
                Status::NotChecked => (it.installed.clone(), Color32::GRAY),
                Status::UpToDate => (format!("{}, up to date", it.installed), GOOD),
                Status::Available => (format!("{} to {latest}, {}", it.installed, human_bytes(it.download_size())), WARN),
                Status::Unknown(s) => (s.clone(), ACCENT),
                Status::CantUpdate(s) => {
                    p.row(Row::new(name).color(Color32::GRAY).note(s, Color32::GRAY), Act::Nothing);
                    continue;
                }
                Status::Failed(e) => (e.clone(), BAD),
            };
            if !it.cores.is_empty() {
                note += &format!(", {} newer cores", it.cores.len());
            }
            p.row(Row::tick(self.cfg.update_selected.contains(it.id()), name).note(note, color), Act::Program(it.id().to_string()));
        }
        p
    }

    fn page_backups(&self) -> Page {
        let mut p = Page::new("Put back a backup");
        let n = self.restore_picks.values().filter(|r| !r.files.is_empty()).count();
        p.tool(format!("Put back ({n})"), n > 0 && self.job.is_none());
        p.text = Some(if self.backups.is_empty() {
            ("No backups yet. Each update, and each time saves are brought home, makes one.".into(), Color32::GRAY)
        } else {
            ("Puts the old files back and deletes the ones that were added. Close the programs first.".into(), Color32::GRAY)
        });
        for (path, m) in &self.backups {
            let what = match m.kind {
                BackupKind::Saves => "saves".to_string(),
                BackupKind::Update => format!("{} to {}", m.old_version, m.new_version),
            };
            let on = self.restore_picks.get(path).is_some_and(|r| !r.files.is_empty());
            let note = format!("{}   {} files", update::version::date_text(m.created_unix), m.replaced.len() + m.added.len());
            p.row(Row::tick(on, format!("{}: {what}", update_label(&m.id))).note(note, Color32::GRAY), Act::Backup(path.clone()));
        }
        p
    }

    fn page_remove(&self) -> Page {
        let mut p = Page::new("Remove from the drive?");
        let Some(r) = &self.removal else { return p };
        p.right = format!("{} games, {}", r.games.len(), human_bytes(r.bytes));
        p.text = Some(match r.kept {
            0 => ("These games stay on this PC.".into(), TEXT),
            n => (format!("These games stay on this PC. {n} files are different from the ones here and stay on the drive."), WARN),
        });
        p.tool("Keep them", true);
        p.tool("Delete from the drive", !r.files.is_empty());
        for g in &r.games {
            p.row(Row::new(&g.title).note(format!("{}   {}", g.console, human_bytes(g.bytes)), Color32::GRAY), Act::Nothing);
        }
        p
    }

    /// The Direct play window.
    fn page_play(&self) -> Page {
        let mut p = Page::new("Direct play");
        let (on, idle) = (self.play_on(), self.job.is_none());
        p.right = if on { "on" } else { "off" }.into();
        p.text = Some(("ES-DE and the emulators run straight from the drive, on any Windows PC.".into(), Color32::GRAY));
        let report = self.play_report.as_ref();
        let can = idle && report.is_some_and(|r| r.blocker.is_none());
        p.tool(if on { "Apply again" } else { "Turn on" }, can);
        p.tool("Start ES-DE", idle && on);
        p.tool(format!("Download ticked ({})", self.play_download.len()), idle && report.is_some() && !self.play_download.is_empty());
        p.tool("Turn off…", idle && on);
        let Some(r) = report else { return p };
        if let Some(b) = &r.blocker {
            p.row(Row::new(b).color(BAD), Act::Nothing);
            if !r.es_root.join("ES-DE.exe").is_file() && update::source_for(update::ESDE_ID, &self.cfg.update_sources).is_some() {
                p.row(Row::tick(self.play_download.contains(DL_ESDE), "Download ES-DE onto the drive"), Act::Download(DL_ESDE.into()));
            }
            return p;
        }
        for l in &r.general {
            p.row(Row::new(&l.text).color(play_view::level_color(l.level)), Act::Nothing);
        }
        p.head("Emulators");
        for e in &r.emulators {
            let name = emu_name(&e.id);
            let (state, color) = match &e.state {
                EmuState::Ready { .. } => ("ready".to_string(), GOOD),
                EmuState::NeedsRule { .. } => ("will be registered with ES-DE".to_string(), ACCENT),
                EmuState::Missing { .. } => (play::state_text(&e.state), WARN),
                EmuState::External { .. } => (play::state_text(&e.state), TEXT),
            };
            match (&e.state, &e.portable) {
                (EmuState::Missing { source: true, .. }, _) if e.install.is_some() => {
                    p.row(Row::tick(self.play_download.contains(&e.id), format!("Download {name}")).note(state, color), Act::Download(e.id.clone()));
                }
                (_, Portable::No { .. }) => {
                    let row = Row::tick(self.play_portable.contains(&e.id), format!("{name}: keep settings and saves on the drive"));
                    p.row(row.note(format!("{state}, starts empty there"), color), Act::Portable(e.id.clone()));
                }
                _ => p.row(Row::new(name).note(state, color), Act::Nothing),
            }
        }
        if !r.missing_cores.is_empty() {
            let row = Row::tick(self.play_download.contains(DL_CORES), format!("Download missing RetroArch cores ({})", r.missing_cores.len()));
            p.row(row, Act::Download(DL_CORES.into()));
        }
        if !r.configs.is_empty() {
            p.head("Settings that still point at the source PC");
            for l in &r.configs {
                p.row(Row::new(&l.text).color(play_view::level_color(l.level)), Act::Nothing);
            }
        }
        p
    }

    // ---------- what they do ----------

    fn page_tool(&mut self, screen: Screen, t: usize) {
        match (screen, t) {
            (Screen::Fill, _) => {
                if let Some(w) = self.fill.take() {
                    self.choose_by_fill(w);
                }
                self.handheld_back();
            }
            (Screen::Drive, _) => self.drives = drives::list(),
            (Screen::Folders, _) => self.leave_handheld(),
            (Screen::Updates, 0) => self.handheld.flow.ask(Task::CheckUpdates),
            (Screen::Updates, 1) => self.handheld_ask(Task::Update),
            (Screen::Updates, t) => {
                if t == 2 {
                    let new = self.upd_items.iter().filter(|i| i.status == Status::Available || !i.cores.is_empty());
                    self.cfg.update_selected.extend(new.map(|i| i.id().to_string()));
                } else {
                    self.cfg.update_selected.clear();
                }
                config::save(&self.cfg);
            }
            (Screen::Backups, _) => self.handheld_ask(Task::Restore),
            (Screen::Remove, 0) => self.handheld_back(),
            (Screen::Remove, _) => self.handheld_ask(Task::Remove),
            (Screen::Play, 0) => self.handheld_ask(Task::PlayOn),
            (Screen::Play, 1) => self.handheld_es_de(),
            (Screen::Play, 2) => self.handheld_ask(Task::PlayDownload),
            (Screen::Play, _) => self.handheld_open(Screen::PlayOff),
            _ => {}
        }
    }

    fn page_act(&mut self, act: Act, by: i32) {
        match act {
            Act::Nothing => {}
            Act::Open(s) => self.handheld_open(s),
            Act::Media => self.sel.media = !self.sel.media,
            Act::Gamelists => self.sel.gamelists = !self.sel.gamelists,
            Act::Prune => self.prune = !self.prune,
            Act::Global(id) => {
                let on = !self.sel.globals.contains(&id);
                toggle(&mut self.sel.globals, &id, on);
            }
            Act::Emulator(id) => {
                let on = !self.sel.emulators.contains(&id);
                self.emu_override.insert(id, on);
            }
            Act::AddConsole(n) => {
                let off = !self.sel.no_console.contains(&n);
                toggle(&mut self.sel.no_console, &n, off);
            }
            Act::AddArt(n) => {
                let off = !self.sel.no_art.contains(&n);
                toggle(&mut self.sel.no_art, &n, off);
            }
            Act::Register(id) => self.register_on_drive(&id),
            Act::Flag((f, default)) => {
                let v = f(&mut self.cfg);
                *v = Some(!v.unwrap_or(default));
                config::save(&self.cfg);
            }
            Act::KeepBackups => {
                self.cfg.keep_backups = Some(turn(&[1, 2, 3, 5, 10, 20], self.cfg.keep_backups(), by));
                config::save(&self.cfg);
            }
            Act::OpensWhen => {
                self.cfg.handheld = turn(&[HandheldStart::Automatic, HandheldStart::Always, HandheldStart::Never], self.cfg.handheld, by);
                config::save(&self.cfg);
            }
            Act::ExportProfile(n) => {
                let dest = self.dest.clone();
                self.profile_action(ProfileAction::Switch(n));
                if self.dest != dest {
                    self.handheld_dest();
                }
                self.handheld.flow.home();
            }
            Act::DeployProfile(n) => {
                self.pick_deploy_profile(n);
                self.handheld.flow.home();
            }
            Act::Drive(root) => {
                if !eq_ci(&normalize(Path::new(self.dest.trim())), Path::new(&root)) {
                    self.dest = root;
                    self.handheld_dest();
                }
                self.handheld_keep_choice();
                self.handheld.flow.home();
            }
            Act::Folders(root) => {
                if let Some(cat) = &self.deploy_cat {
                    let to = handheld::on_volume(&cat.roots, &root);
                    self.t_es = to.es_root.display().to_string();
                    self.t_rom = to.rom_dir.display().to_string();
                    self.t_media = to.media_dir.display().to_string();
                }
                self.handheld.folders_chosen = true;
                self.handheld_changed_place();
                self.handheld.flow.home();
            }
            Act::Fill(row) => self.fill_row(row, by),
            Act::Collection(c) => {
                if let Some(w) = &mut self.fill {
                    let on = !w.rules.collections.contains(&c);
                    toggle(&mut w.rules.collections, &c, on);
                }
            }
            Act::Program(id) => {
                let on = !self.cfg.update_selected.contains(&id);
                self.set_update_selected(&id, on);
            }
            Act::Backup(path) => {
                let Some((_, m)) = self.backups.iter().find(|(p, _)| *p == path) else { return };
                let all = m.replaced.iter().map(|f| f.path.clone()).chain(m.added.iter().cloned()).collect();
                if self.restore_picks.remove(&path).is_none() {
                    self.restore_picks.insert(path, RestorePick { files: all, expanded: false });
                }
            }
            Act::Download(id) => {
                let on = !self.play_download.contains(&id);
                toggle(&mut self.play_download, &id, on);
            }
            Act::Portable(id) => {
                let on = !self.play_portable.contains(&id);
                toggle(&mut self.play_portable, &id, on);
            }
            Act::Other(side) => {
                self.handheld_keep_choice();
                if self.job.is_none() {
                    self.handheld_side(side, false);
                }
            }
            Act::UpdateApp => {
                self.app_error = None;
                self.handheld_ask(Task::App);
            }
            Act::OldCopies => self.replace_old_copies(),
            Act::StartEsDe => self.handheld_es_de(),
            Act::FullWindow => self.leave_handheld(),
        }
    }

    fn handheld_es_de(&mut self) {
        if !self.start_es_de() {
            self.handheld.flow.finished(Task::PlayOn, Outcome::Bad(vec![self.status.clone()]));
        }
    }

    /// The games go to another drive: look at what is there.
    fn handheld_dest(&mut self) {
        self.refresh_export_merge();
        self.pkg_root = if manifest::exists(&normalize(Path::new(self.dest.trim()))) { self.dest.clone() } else { String::new() };
        self.handheld_load();
        // it can be another PC's drive, which takes saves nowhere
        self.bb_dir = Direction::ToMachine;
        self.handheld_changed_place();
    }

    fn handheld_changed_place(&mut self) {
        self.plan = None;
        self.bb_found = None;
        let h = &mut self.handheld;
        (h.here, h.need, h.look) = (None, None, true);
        h.flow.forget(&[Task::Plan, Task::Find]);
    }

    fn fill_row(&mut self, row: FillRow, by: i32) {
        let Some(w) = &mut self.fill else { return };
        let r = &mut w.rules;
        match row {
            FillRow::Budget => {
                // smaller steps for a small space
                let step = match r.budget / GB {
                    0..=49 => 1,
                    50..=199 => 5,
                    200..=999 => 10,
                    _ => 50,
                };
                let now = (r.budget / GB / step * step) as i64;
                r.budget = (now + i64::from(by) * step as i64).clamp(1, 100_000) as u64 * GB;
            }
            FillRow::Favorites => r.favorites = !r.favorites,
            FillRow::Played => r.played_days = turn(&[None, Some(30), Some(60), Some(90), Some(180), Some(365)], r.played_days, by),
            FillRow::Order => r.order = turn(&Order::ALL, r.order, by),
            FillRow::PerConsole => r.per_console = turn(&[None, Some(10), Some(25), Some(50), Some(100), Some(250)], r.per_console, by),
            FillRow::Completed => r.skip_completed = !r.skip_completed,
            FillRow::Hidden => r.skip_hidden = !r.skip_hidden,
            FillRow::Largest => {
                r.max_bytes = turn(&[None, Some(GB), Some(2 * GB), Some(5 * GB), Some(10 * GB), Some(25 * GB), Some(50 * GB)], r.max_bytes, by);
            }
            FillRow::Keep => w.keep = !w.keep,
        }
    }
}
