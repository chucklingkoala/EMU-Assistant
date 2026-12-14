//! The parts the handheld screens are built from: large buttons, a list that is walked
//! through with a gamepad or a thumb, and the bar that shows the space on a drive.

use super::handheld::{Cursor, Move};
use super::*;

/// Lines in a list: high enough for a thumb.
pub(super) const ROW: f32 = 34.0;

pub(super) fn line(ui: &mut egui::Ui, text: impl Into<String>, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).size(15.0).color(color)).wrap());
}

/// The large buttons of a screen; the first one that can be pressed gets the focus.
#[derive(Default)]
pub(super) struct Buttons {
    pub first: Option<egui::Id>,
    /// All that can be pressed, from top to bottom.
    all: Vec<(egui::Id, egui::Rect)>,
}

impl Buttons {
    pub fn big(&mut self, ui: &mut egui::Ui, enabled: bool, title: &str, sub: &str) -> bool {
        let mut job = egui::text::LayoutJob::default();
        let part = |size, color| egui::TextFormat { font_id: egui::FontId::proportional(size), color, ..Default::default() };
        job.append(title, 0.0, part(20.0, Color32::WHITE));
        if !sub.is_empty() {
            job.append(&format!("\n{sub}"), 0.0, part(14.0, ACCENT));
        }
        self.add(ui, enabled, egui::Button::new(job).min_size(egui::vec2(ui.available_width(), 62.0)))
    }

    pub fn small(&mut self, ui: &mut egui::Ui, enabled: bool, title: &str) -> bool {
        self.add(ui, enabled, egui::Button::new(RichText::new(title).size(16.0)).min_size(egui::vec2(120.0, 44.0)))
    }

    fn add(&mut self, ui: &mut egui::Ui, enabled: bool, b: egui::Button) -> bool {
        let r = ui.add_enabled(enabled, b);
        if enabled {
            self.first.get_or_insert(r.id);
            self.all.push((r.id, r.rect));
        }
        if r.gained_focus() {
            r.scroll_to_me(None);
        }
        r.clicked()
    }

    /// Moves the focus with the arrows. egui's own way stops at disabled buttons, and goes to
    /// any one of those side by side.
    pub fn walk(&self, ctx: &egui::Context) {
        let Some(id) = ctx.memory(|m| m.focused()) else { return };
        let Some(at) = self.all.iter().position(|b| b.0 == id) else { return };
        let rects: Vec<egui::Rect> = self.all.iter().map(|b| b.1).collect();
        let keys = [
            (egui::Key::ArrowUp, Move::Up),
            (egui::Key::ArrowDown, Move::Down),
            (egui::Key::ArrowLeft, Move::Left),
            (egui::Key::ArrowRight, Move::Right),
        ];
        let to = keys.into_iter().filter(|(k, _)| ctx.input(|i| i.key_pressed(*k))).fold(at, |at, (_, m)| beside(&rects, at, m));
        ctx.memory_mut(|m| {
            let mine = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
            m.set_focus_lock_filter(id, mine);
            if to != at {
                m.request_focus(self.all[to].0);
            }
        });
        if to != at {
            ctx.request_repaint();
        }
    }
}

/// The button next to `at`: in its row, or in the nearest row above or below it the one that
/// starts closest. The same one when there is none.
fn beside(all: &[egui::Rect], at: usize, m: Move) -> usize {
    let me = all[at];
    let row = |r: &egui::Rect| r.y_range().contains(me.center().y);
    let left = |r: &egui::Rect| (r.left() - me.left()).abs();
    let near = |f: &dyn Fn(&egui::Rect) -> Option<(f32, f32)>| {
        let found = all.iter().enumerate().filter_map(|(i, r)| Some((i, f(r)?)));
        found.min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)).map_or(at, |(i, _)| i)
    };
    match m {
        Move::Left => near(&|r| (row(r) && r.left() < me.left()).then(|| (left(r), 0.0))),
        Move::Right => near(&|r| (row(r) && r.left() > me.left()).then(|| (left(r), 0.0))),
        Move::Up => near(&|r| (!row(r) && r.top() < me.top()).then(|| (me.top() - r.top(), left(r)))),
        Move::Down => near(&|r| (!row(r) && r.top() > me.top()).then(|| (r.top() - me.top(), left(r)))),
        _ => at,
    }
}

/// One line of a list.
#[derive(Clone, Debug)]
pub(super) struct Row {
    pub tick: Option<bool>,
    pub title: String,
    pub note: String,
    pub color: Color32,
    pub note_color: Color32,
    /// A title above other rows.
    pub head: bool,
    /// Left and right change the note.
    pub change: bool,
}

impl Row {
    pub fn new(title: impl Into<String>) -> Self {
        Row { tick: None, title: title.into(), note: String::new(), color: TEXT, note_color: Color32::GRAY, head: false, change: false }
    }
    pub fn head(title: impl Into<String>) -> Self {
        Row { head: true, color: ACCENT, ..Row::new(title) }
    }
    pub fn tick(on: bool, title: impl Into<String>) -> Self {
        Row { tick: Some(on), ..Row::new(title) }
    }
    pub fn change(title: impl Into<String>, value: impl Into<String>) -> Self {
        Row { note: value.into(), note_color: ACCENT, change: true, ..Row::new(title) }
    }
    pub fn note(mut self, note: impl Into<String>, color: Color32) -> Self {
        (self.note, self.note_color) = (note.into(), color);
        self
    }
    pub fn color(mut self, color: Color32) -> Self {
        self.color = color;
        self
    }
}

/// What was pressed in a list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hit {
    Tool(usize),
    Row(usize),
    Left(usize),
    Right(usize),
    /// X
    More(usize),
}

pub(super) struct ListState {
    pub at: Cursor,
    top: f32,
    height: f32,
    /// Bring the cursor into view.
    show: bool,
}

impl Default for ListState {
    fn default() -> Self {
        ListState { at: Cursor::default(), top: 0.0, height: 0.0, show: true }
    }
}

impl ListState {
    pub fn jump(&mut self, row: usize) {
        self.at.row = row;
        self.show = true;
    }
    /// From any row to the buttons above the list; X leads back to the row.
    pub fn focus_tools(&mut self) {
        self.at.tool = Some(0);
    }
}

/// Draws the buttons `tools` and a list of `n` rows below them, `height` high together, and
/// moves the cursor. `x`: the X button was pressed.
pub(super) fn list(ui: &mut egui::Ui, st: &mut ListState, tools: &[(String, bool)], n: usize, height: f32, x: bool, row: &dyn Fn(usize) -> Row) -> Option<Hit> {
    let head = |r: usize| row(r).head;
    st.at.fix(n, tools.len(), &head);
    let mut hit = None;
    let page = (st.height / ROW) as usize;
    let keys = [
        (egui::Key::ArrowUp, Move::Up),
        (egui::Key::ArrowDown, Move::Down),
        (egui::Key::PageUp, Move::PageUp),
        (egui::Key::PageDown, Move::PageDown),
        (egui::Key::ArrowLeft, Move::Left),
        (egui::Key::ArrowRight, Move::Right),
    ];
    let pressed = |k| ui.input(|i| i.key_pressed(k));
    for (k, m) in keys {
        if pressed(k) {
            st.show = true;
            if !st.at.go(m, n, tools.len(), page.saturating_sub(1), &head) && n > 0 {
                hit = Some(if m == Move::Left { Hit::Left(st.at.row) } else { Hit::Right(st.at.row) });
            }
        }
    }
    if pressed(egui::Key::Enter) || pressed(egui::Key::Space) {
        hit = match st.at.tool {
            Some(t) => tools[t].1.then_some(Hit::Tool(t)),
            None => (n > 0).then_some(Hit::Row(st.at.row)),
        };
    }
    if x && n > 0 {
        if st.at.tool.take().is_none() {
            hit = Some(Hit::More(st.at.row));
        }
        st.show = true;
    }

    let bottom = ui.cursor().top() + height;
    if !tools.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            for (i, (label, on)) in tools.iter().enumerate() {
                let mut b = egui::Button::new(RichText::new(label).size(15.0)).min_size(egui::vec2(0.0, 32.0));
                if st.at.tool == Some(i) {
                    b = b.stroke(stroke(3.0, ACCENT)).fill(ACTIVE);
                }
                if ui.add_enabled(*on, b).clicked() {
                    hit = Some(Hit::Tool(i));
                }
            }
        });
    }
    let height = (bottom - ui.cursor().top()).max(ROW * 2.0);
    // rows follow each other without a gap, so the list knows their height
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(height);
    if std::mem::take(&mut st.show) {
        let (y, see) = (st.at.row as f32 * ROW, if st.height > 0.0 { st.height } else { height });
        // with a row to spare, so that a title above it shows too
        let top = st.top.min((y - ROW).max(0.0)).max(y + 2.0 * ROW - see);
        area = area.vertical_scroll_offset(top.clamp(0.0, (n as f32 * ROW - see).max(0.0)));
    }
    let out = area.show_rows(ui, ROW, n, |ui, range| {
        for r in range {
            let cursor = st.at.tool.is_none() && st.at.row == r;
            if draw_row(ui, &row(r), cursor, r) {
                st.at = Cursor { row: r, tool: None };
                hit = Some(Hit::Row(r));
            }
        }
    });
    (st.top, st.height) = (out.state.offset.y, out.inner_rect.height());
    hit
}

/// True when it was tapped.
fn draw_row(ui: &mut egui::Ui, row: &Row, cursor: bool, n: usize) -> bool {
    let sense = if row.head { egui::Sense::hover() } else { egui::Sense::click() };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), sense);
    let p = ui.painter_at(rect);
    if cursor {
        p.rect(rect.shrink(2.0), 5.0, ACTIVE, stroke(2.0, ACCENT));
    } else if n % 2 == 1 && !row.head {
        p.rect_filled(rect, 0.0, FAINT);
    }
    let mut x = rect.left() + 10.0;
    if let Some(on) = row.tick {
        let b = egui::Rect::from_center_size(egui::pos2(x + 9.0, rect.center().y), egui::vec2(18.0, 18.0));
        p.rect(b, 3.0, if on { PURPLE } else { DEEP }, stroke(1.0, if on { ACCENT } else { Color32::GRAY }));
        if on {
            let at = |x: f32, y: f32| egui::pos2(b.left() + x * b.width(), b.top() + y * b.height());
            p.add(egui::Shape::line(vec![at(0.22, 0.52), at(0.43, 0.73), at(0.8, 0.28)], stroke(2.5, Color32::WHITE)));
        }
        x += 28.0;
    }
    let text = |t: &str, size: f32, color: Color32, width: f32| {
        egui::WidgetText::from(RichText::new(t).size(size).color(color)).into_galley(ui, Some(egui::TextWrapMode::Truncate), width, egui::TextStyle::Body)
    };
    let right = rect.right() - 12.0;
    let note = if row.change { format!("‹  {}  ›", row.note) } else { row.note.clone() };
    let note = text(&note, 14.0, row.note_color, rect.width() * 0.55);
    let title = text(&row.title, if row.head { 15.0 } else { 16.0 }, row.color, (right - note.size().x - 12.0 - x).max(40.0));
    let y = |g: &egui::Galley| rect.center().y - g.size().y / 2.0;
    p.galley(egui::pos2(x, y(&title)), title, TEXT);
    p.galley(egui::pos2(right - note.size().x, y(&note)), note, TEXT);
    resp.clicked()
}

/// How full a drive is, what is added to it, and what is left then.
pub(super) fn space_bar(ui: &mut egui::Ui, r: &TankReading) {
    let after = r.used.saturating_add(r.sync);
    let over = after > r.total;
    let total = r.total.max(1) as f64;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 12.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, DEEP);
    let part = |from: f64, to: f64| {
        let x = |v: f64| rect.left() + rect.width() * (v / total).clamp(0.0, 1.0) as f32;
        egui::Rect::from_min_max(egui::pos2(x(from), rect.top()), egui::pos2(x(to), rect.bottom()))
    };
    p.rect_filled(part(0.0, r.used as f64), 4.0, Color32::from_rgb(0x6a, 0x70, 0x8c));
    if r.sync > 0 {
        let mut add = part(r.used as f64, after as f64);
        // a small addition still shows
        add.min.x = add.min.x.min(add.max.x - 3.0);
        p.rect_filled(add, 4.0, if over { BAD } else { ACCENT });
    }
    p.rect_stroke(rect, 4.0, stroke(1.0, ACTIVE));
    ui.horizontal(|ui| {
        let small = |t: String, c: Color32| egui::Label::new(RichText::new(t).size(13.0).color(c)).extend();
        ui.add(small(format!("{}   {} free of {}", r.title, human_bytes(r.total.saturating_sub(r.used)), human_bytes(r.total)), TEXT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let about = if r.estimate { "about " } else { "" };
            if over {
                ui.add(small(format!("{about}{} too much", human_bytes(after - r.total)), BAD));
            } else if r.sync > 0 {
                ui.add(small(format!("{about}{} to copy, {} free after", human_bytes(r.sync), human_bytes(r.total - after)), ACCENT));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_go_to_the_button_beside() {
        let r = |x: f32, y: f32, w: f32| egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, 40.0));
        // two wide ones with a gap where a disabled one is, and three side by side
        let all = [r(0.0, 0.0, 600.0), r(0.0, 100.0, 600.0), r(0.0, 150.0, 120.0), r(130.0, 150.0, 120.0), r(260.0, 150.0, 120.0)];
        let go = |at, m| beside(&all, at, m);
        assert_eq!(go(0, Move::Down), 1);
        assert_eq!(go(1, Move::Down), 2, "the first of the row");
        assert_eq!((go(2, Move::Right), go(3, Move::Right), go(4, Move::Right)), (3, 4, 4));
        assert_eq!((go(4, Move::Left), go(4, Move::Up), go(4, Move::Down)), (3, 1, 4));
        assert_eq!((go(0, Move::Up), go(1, Move::Left)), (0, 1));
    }
}
