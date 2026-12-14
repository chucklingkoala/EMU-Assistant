//! The game picker window.

use super::*;
use crate::games::Game;
use crate::update::version::date_text;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Sort {
    #[default]
    Name,
    Size,
    Rating,
    Played,
    Time,
    Favorite,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Show {
    #[default]
    All,
    Favorites,
    Played,
    NeverPlayed,
    Completed,
}

impl Show {
    const ALL: [(Show, &'static str); 5] =
        [(Show::All, "All games"), (Show::Favorites, "Favourites"), (Show::Played, "Played before"), (Show::NeverPlayed, "Never played"), (Show::Completed, "Completed")];
}

const PLAYERS: [u16; 4] = [0, 2, 3, 4];
const RATINGS: [u8; 5] = [0, 60, 70, 80, 90];

/// The one after `now`; nothing after the last.
fn next_of(all: &BTreeSet<String>, now: &str) -> String {
    all.iter().find(|x| x.as_str() > now).cloned().unwrap_or_default()
}

/// How the picker lists the games.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct View {
    sort: Sort,
    /// Z to A, or the lowest first for numbers.
    reversed: bool,
    show: Show,
    /// Empty: any.
    genre: String,
    collection: String,
    /// At least so many players.
    players: u16,
    /// At least this rating, in percent.
    rating: u8,
}

fn after<T: PartialEq + Copy>(all: &[T], now: T) -> T {
    all[(all.iter().position(|x| *x == now).unwrap_or(0) + 1) % all.len()]
}

impl View {
    const SORTS: [(Sort, &'static str); 6] = [
        (Sort::Name, "Name"),
        (Sort::Rating, "Rating"),
        (Sort::Time, "Play time"),
        (Sort::Played, "Last played"),
        (Sort::Size, "Size"),
        (Sort::Favorite, "Favourites"),
    ];

    // The choices of the handheld screen, which go round with one button.

    pub fn show_text(&self) -> &'static str {
        Show::ALL.iter().find(|(s, _)| *s == self.show).map_or("", |(_, l)| l)
    }
    pub fn next_show(&mut self) {
        self.show = after(&Show::ALL.map(|(s, _)| s), self.show);
    }
    pub fn sort_text(&self) -> &'static str {
        Self::SORTS.iter().find(|(s, _)| *s == self.sort).map_or("", |(_, l)| l)
    }
    pub fn by_name(&self) -> bool {
        self.sort == Sort::Name
    }
    pub fn next_sort(&mut self) {
        (self.sort, self.reversed) = (after(&Self::SORTS.map(|(s, _)| s), self.sort), false);
    }
    pub fn genre_text(&self) -> &str {
        if self.genre.is_empty() { "any" } else { &self.genre }
    }
    pub fn collection_text(&self) -> &str {
        if self.collection.is_empty() { "any" } else { &self.collection }
    }
    pub fn next_genre(&mut self, rows: &Rows) {
        self.genre = next_of(&rows.genres, &self.genre);
    }
    pub fn next_collection(&mut self, rows: &Rows) {
        self.collection = next_of(&rows.collections, &self.collection);
    }
    pub fn players(&self) -> u16 {
        self.players
    }
    pub fn next_players(&mut self) {
        self.players = after(&PLAYERS, self.players);
    }
    pub fn rating(&self) -> u8 {
        self.rating
    }
    pub fn next_rating(&mut self) {
        self.rating = after(&RATINGS, self.rating);
    }

    /// The places in `games` of the ones to show, sorted.
    fn rows(&self, games: &[Game], text: &str) -> Vec<usize> {
        let text = text.to_lowercase();
        let has = |g: &Game| {
            text.is_empty() || g.title().to_lowercase().contains(&text) || g.key.to_lowercase().contains(&text) || g.extras.iter().any(|e| e.to_lowercase().contains(&text))
        };
        let shown = |g: &Game| {
            let m = &g.meta;
            (match self.show {
                Show::All => true,
                Show::Favorites => m.favorite,
                Show::Played => m.played(),
                Show::NeverPlayed => !m.played(),
                Show::Completed => m.completed,
            }) && (self.genre.is_empty() || m.genre == self.genre)
                && (self.collection.is_empty() || m.collections.contains(&self.collection))
                && m.players >= self.players
                && m.rating.unwrap_or(0.0) * 100.0 + 0.5 >= f32::from(self.rating)
        };
        let mut out: Vec<(usize, String)> = games.iter().enumerate().filter(|(_, g)| shown(g) && has(g)).map(|(i, g)| (i, g.title().to_lowercase())).collect();
        let num = |i: usize| -> i64 {
            let (g, m) = (&games[i], &games[i].meta);
            match self.sort {
                Sort::Name => 0,
                Sort::Size => g.bytes as i64,
                Sort::Rating => m.rating.map_or(-1, |r| (r * 1000.0) as i64),
                Sort::Played => m.last_played.unwrap_or(i64::MIN),
                Sort::Time => m.play_time as i64,
                Sort::Favorite => i64::from(m.favorite),
            }
        };
        // numbers start with the highest; equal ones by name
        out.sort_by(|a, b| {
            let by_num = num(b.0).cmp(&num(a.0));
            let by_name = a.1.cmp(&b.1);
            match (self.sort, self.reversed) {
                (Sort::Name, true) => by_name.reverse(),
                (_, true) => by_num.reverse().then(by_name),
                _ => by_num.then(by_name),
            }
        });
        out.into_iter().map(|(i, _)| i).collect()
    }
}

/// The rows of the picker, kept until something they depend on changes.
#[derive(Default)]
pub(super) struct Rows {
    key: Option<(String, View, String)>,
    /// Held, so that no later catalog gets its address.
    cat: std::sync::Weak<Catalog>,
    pub rows: Vec<usize>,
    pub genres: BTreeSet<String>,
    pub collections: BTreeSet<String>,
    /// Column widths that fit every game of the console. Only the rows in view are drawn, so
    /// columns that follow those would change while scrolling.
    widths: [f32; COLUMNS],
}

const COLUMNS: usize = 8;

/// The text in the columns of `g`, after the checkbox.
fn cells(g: &Game) -> [String; COLUMNS - 1] {
    let m = &g.meta;
    [
        if m.favorite { "★".into() } else { String::new() },
        shorten(g.title(), 64),
        human_bytes(g.bytes),
        m.rating.map(|r| format!("{:.0}%", r * 100.0)).unwrap_or_default(),
        m.last_played.map(date_text).unwrap_or_default(),
        play_time(m.play_time),
        if g.extras.is_empty() { String::new() } else { format!("+ {} updates/DLC", g.extras.len()) },
    ]
}

/// The width each column needs for its header (with the arrow) and for every game.
fn widths(ui: &egui::Ui, games: &[Game]) -> [f32; COLUMNS] {
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::TextStyle::Small.resolve(ui.style());
    let mut out = [0.0f32; COLUMNS];
    ui.fonts(|f| {
        let mut known: std::collections::HashMap<(bool, char), f32> = Default::default();
        let mut fit = |col: usize, text: &str| {
            let is_small = col == COLUMNS - 1;
            let font = if is_small { &small } else { &body };
            let w: f32 = text.chars().map(|c| *known.entry((is_small, c)).or_insert_with(|| f.glyph_width(font, c))).sum();
            out[col] = out[col].max(w.ceil() + 2.0);
        };
        for (i, (_, label)) in HEADERS.iter().enumerate() {
            fit(i + 1, &format!("{label} ⏷"));
        }
        for g in games {
            for (i, text) in cells(g).iter().enumerate() {
                fit(i + 1, text);
            }
        }
    });
    out
}

const HEADERS: [(Sort, &str); 6] = [
    (Sort::Favorite, "★"),
    (Sort::Name, "Name"),
    (Sort::Size, "Size"),
    (Sort::Rating, "Rating"),
    (Sort::Played, "Last played"),
    (Sort::Time, "Play time"),
];

pub(super) fn play_time(secs: u64) -> String {
    match secs {
        0 => String::new(),
        s if s < 3600 => format!("{} min", (s / 60).max(1)),
        s => format!("{:.1} h", s as f64 / 3600.0),
    }
}

/// The tooltip of a game's name.
fn about_game(ui: &mut egui::Ui, g: &Game) {
    let m = &g.meta;
    for p in &g.paths {
        ui.label(p.display().to_string());
    }
    let mut about: Vec<String> = m.year.iter().map(u16::to_string).collect();
    about.extend(Some(m.genre.clone()).filter(|g| !g.is_empty()));
    about.extend((m.players > 1).then(|| format!("up to {} players", m.players)));
    about.extend(m.completed.then(|| "completed".into()));
    about.extend(m.hidden.then(|| "hidden in ES-DE".into()));
    if !about.is_empty() {
        ui.label(RichText::new(about.join(", ")).weak());
    }
}

fn header(ui: &mut egui::Ui, view: &mut View, sort: Sort, label: &str) {
    let on = view.sort == sort;
    let arrow = match (on, view.reversed != (sort == Sort::Name)) {
        (false, _) => "",
        (true, true) => " ⏶",
        (true, false) => " ⏷",
    };
    if ui.add(egui::Label::new(RichText::new(format!("{label}{arrow}")).strong()).sense(egui::Sense::click())).on_hover_text("Sort").clicked() {
        (view.sort, view.reversed) = (sort, on && !view.reversed);
    }
}

impl App {
    /// Brings `games_rows` up to date with the list and the view.
    pub(super) fn list_games_rows(&mut self, name: &str, cat: &Arc<Catalog>, list: &GameList) {
        let key = (name.to_string(), self.games_view.clone(), self.games_filter.clone());
        let same_cat = std::ptr::eq(self.games_rows.cat.as_ptr(), Arc::as_ptr(cat));
        if !same_cat || self.games_rows.key.as_ref() != Some(&key) {
            let new_list = !same_cat || self.games_rows.key.as_ref().is_none_or(|k| k.0 != key.0);
            if new_list {
                self.games_rows.widths = Default::default();
                self.games_rows.genres = list.games.iter().map(|g| g.meta.genre.clone()).filter(|g| !g.is_empty()).collect();
                self.games_rows.collections = list.games.iter().flat_map(|g| g.meta.collections.iter().cloned()).collect();
                // a genre of another console would leave the list empty
                if !self.games_rows.genres.contains(&self.games_view.genre) {
                    self.games_view.genre.clear();
                }
                if !self.games_rows.collections.contains(&self.games_view.collection) {
                    self.games_view.collection.clear();
                }
            }
            self.games_rows.rows = self.games_view.rows(&list.games, &self.games_filter);
            self.games_rows.key = Some((key.0, self.games_view.clone(), key.2));
            self.games_rows.cat = Arc::downgrade(cat);
        }
    }

    pub(super) fn ui_games(&mut self, ctx: &egui::Context) {
        let Some(name) = self.games_open.clone() else { return };
        let Some(cat) = self.cat() else {
            self.games_open = None;
            return;
        };
        let Some((s, list)) = cat.systems.iter().find(|s| s.name == name).and_then(|s| Some((s, s.games.as_ref()?))) else {
            self.games_open = None;
            return;
        };
        let busy = self.job.is_some();
        let all: BTreeSet<String> = list.games.iter().map(|g| g.key.clone()).collect();
        let mut picked = match (self.sel.systems.contains(&name), self.sel.games.get(&name)) {
            (false, _) => BTreeSet::new(),
            (true, Some(p)) => p.intersection(&all).cloned().collect(),
            (true, None) => all.clone(),
        };
        let before = picked.clone();
        self.list_games_rows(&name, &cat, list);
        let Rows { rows, genres, collections, widths: col_widths, .. } = &mut self.games_rows;
        let (rows, genres, collections) = (&*rows, &*genres, &*collections);
        let view = &mut self.games_view;
        let visible: Vec<&Game> = rows.iter().map(|&i| &list.games[i]).collect();
        let mut open = true;
        let mut done = false;
        egui::Window::new(format!("Games: {}", s.fullname))
            .id(egui::Id::new("games_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(900.0)
            .default_height(520.0)
            .show(ctx, |ui| {
                let (_, bytes) = list.picked(&picked);
                ui.label(format!(
                    "{} of {} games picked, {} with their updates/DLC and the shared files",
                    picked.len(),
                    list.games.len(),
                    human_bytes(bytes)
                ));
                ui.horizontal_wrapped(|ui| {
                    let combo = |id: &str, text: String| egui::ComboBox::from_id_salt(id.to_string()).width(120.0).selected_text(text);
                    let label = Show::ALL.iter().find(|(s, _)| *s == view.show).map_or("", |(_, l)| l);
                    combo("g_show", label.into()).show_ui(ui, |ui| {
                        for (s, l) in Show::ALL {
                            ui.selectable_value(&mut view.show, s, l);
                        }
                    });
                    if !genres.is_empty() {
                        combo("g_genre", if view.genre.is_empty() { "Any genre".into() } else { shorten(&view.genre, 22) }).show_ui(ui, |ui| {
                            ui.selectable_value(&mut view.genre, String::new(), "Any genre");
                            for g in genres {
                                ui.selectable_value(&mut view.genre, g.clone(), g);
                            }
                        });
                    }
                    if !collections.is_empty() {
                        combo("g_coll", if view.collection.is_empty() { "Any collection".into() } else { view.collection.clone() }).show_ui(ui, |ui| {
                            ui.selectable_value(&mut view.collection, String::new(), "Any collection");
                            for c in collections {
                                ui.selectable_value(&mut view.collection, c.clone(), c);
                            }
                        });
                    }
                    let players = |n: u16| if n == 0 { "Any players".to_string() } else { format!("{n}+ players") };
                    combo("g_players", players(view.players)).show_ui(ui, |ui| {
                        for n in PLAYERS {
                            ui.selectable_value(&mut view.players, n, players(n));
                        }
                    });
                    let rating = |n: u8| if n == 0 { "Any rating".to_string() } else { format!("{n}% or better") };
                    combo("g_rating", rating(view.rating)).show_ui(ui, |ui| {
                        for n in RATINGS {
                            ui.selectable_value(&mut view.rating, n, rating(n));
                        }
                    });
                });
                ui.add_enabled_ui(!busy, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Filter");
                        ui.add(egui::TextEdit::singleline(&mut self.games_filter).desired_width(220.0));
                        if ui.button("Select all").on_hover_text("Ticks the games listed below. With every game ticked, games added later are copied too").clicked() {
                            picked.extend(visible.iter().map(|g| g.key.clone()));
                        }
                        if ui.button("Select none").clicked() {
                            for g in &visible {
                                picked.remove(&g.key);
                            }
                        }
                        if visible.len() < list.games.len() {
                            ui.label(RichText::new(format!("{} shown", visible.len())).weak());
                        }
                    });
                });
                ui.separator();
                // Done goes in a bottom panel first, so the list gets exactly the space that is
                // left and can't push the button out of the window (the theme's button padding
                // made a hand-computed footer height come out a few pixels short)
                egui::TopBottomPanel::bottom("games_footer")
                    .frame(egui::Frame::none().inner_margin(egui::Margin { top: 6.0, ..Default::default() }))
                    .show_inside(ui, |ui| {
                        if ui.button("Done").clicked() {
                            done = true;
                        }
                    });
                if col_widths[1] == 0.0 {
                    *col_widths = widths(ui, &list.games);
                }
                let row_h = ui.spacing().interact_size.y;
                let gap = ui.spacing().item_spacing.y;
                // the header is the first row, so its columns line up with the list's
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show_rows(ui, row_h, visible.len() + 1, |ui, range| {
                        egui::Grid::new("games")
                            .striped(true)
                            .num_columns(COLUMNS)
                            .spacing([14.0, gap])
                            .min_row_height(row_h)
                            .start_row(range.start)
                            .show(ui, |ui| {
                                let first = range.start;
                                for row in range {
                                    // the first row drawn sets the widths of the columns
                                    let cell = |ui: &mut egui::Ui, col: usize, add: &mut dyn FnMut(&mut egui::Ui)| {
                                        if row == first {
                                            ui.horizontal(|ui| {
                                                ui.set_min_width(col_widths[col]);
                                                add(ui);
                                            });
                                        } else {
                                            add(ui);
                                        }
                                    };
                                    let Some(g) = row.checked_sub(1).and_then(|r| visible.get(r)) else {
                                        ui.label("");
                                        for (i, (sort, label)) in HEADERS.into_iter().enumerate() {
                                            cell(ui, i + 1, &mut |ui| header(ui, view, sort, label));
                                        }
                                        cell(ui, COLUMNS - 1, &mut |ui| {
                                            ui.label("");
                                        });
                                        ui.end_row();
                                        continue;
                                    };
                                    let m = &g.meta;
                                    let mut on = picked.contains(&g.key);
                                    if ui.add_enabled(!busy, egui::Checkbox::without_text(&mut on)).changed() {
                                        toggle(&mut picked, &g.key, on);
                                    }
                                    for (i, text) in cells(g).into_iter().enumerate() {
                                        let mut text = RichText::new(text);
                                        match i {
                                            0 => text = text.color(WARN),
                                            1 if m.hidden => text = text.weak(),
                                            6 => text = text.small().color(ACCENT),
                                            _ => {}
                                        }
                                        cell(ui, i + 1, &mut |ui| {
                                            let r = ui.label(text.clone());
                                            match i {
                                                1 => drop(r.on_hover_ui(|ui| about_game(ui, g))),
                                                6 if !g.extras.is_empty() => drop(r.on_hover_text(g.extras.join("\n"))),
                                                _ => {}
                                            }
                                        });
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            });
        if picked != before {
            self.set_games(&name, picked, all.len());
        }
        if !open || done {
            self.games_open = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::esde::gamelist::Meta;

    #[test]
    fn filters_and_sorts() {
        let g = |key: &str, bytes, meta: Meta| Game { key: key.into(), bytes, meta, ..Default::default() };
        let games = [
            g("z.zip", 5, Meta { name: Some("Alpha".into()), rating: Some(0.8), players: 2, genre: "Puzzle".into(), ..Default::default() }),
            g("b.zip", 9, Meta { name: Some("Beta".into()), rating: Some(0.9), favorite: true, play_time: 60, ..Default::default() }),
            g("plain.zip", 7, Meta::default()),
        ];
        let rows = |v: View, t: &str| v.rows(&games, t);
        assert_eq!(rows(View::default(), ""), [0, 1, 2], "by title, or file name without one");
        assert_eq!(rows(View { reversed: true, ..Default::default() }, ""), [2, 1, 0]);
        assert_eq!(rows(View { sort: Sort::Size, ..Default::default() }, ""), [1, 2, 0]);
        assert_eq!(rows(View { sort: Sort::Rating, ..Default::default() }, ""), [1, 0, 2], "unrated last");
        assert_eq!(rows(View::default(), "z.ZIP"), [0], "the file name counts too");
        assert_eq!(rows(View { show: Show::NeverPlayed, ..Default::default() }, ""), [0, 2]);
        assert_eq!(rows(View { rating: 80, ..Default::default() }, ""), [0, 1], "80% is 80% or better");
        assert_eq!(rows(View { players: 2, genre: "Puzzle".into(), ..Default::default() }, ""), [0]);
        assert_eq!((play_time(0), play_time(589), play_time(5400)), (String::new(), "9 min".into(), "1.5 h".into()));
    }
}
