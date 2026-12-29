//! Sequence charts: participants side by side, their lifelines, and the messages, notes and frames between them from
//! top to bottom.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::model::{At, Chart, Dir, End, Item, Layout, Line, Side, Warning};
use crate::{LINE_HEIGHT, Measure, Style, broken, esc, open_g, spans, text_size};

/// A laid-out sequence chart (all places in the drawing's coordinates).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeqLayout {
    /// The participants, left to right.
    pub participants: Vec<SeqParticipant>,
    /// Where the lifelines start and end.
    pub life_top: f64,
    /// Where the lifelines end, and the participants' boxes are drawn again (but for those destroyed).
    pub life_bottom: f64,
    /// The messages, top to bottom.
    pub messages: Vec<SeqMessage>,
    /// The notes.
    pub notes: Vec<SeqNote>,
    /// The frames, outer frames first.
    pub frames: Vec<SeqFrame>,
    /// The bars of active participants.
    pub bars: Vec<SeqBar>,
    /// The boxes around groups of participants, behind everything.
    pub boxes: Vec<SeqBox>,
}

/// A box around participants (`box`): behind their columns, from the top to the bottom.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeqBox {
    /// The label at its top (empty: none).
    pub label: String,
    /// Its background (empty: the theme's).
    pub color: String,
    /// The left side.
    pub x0: f64,
    /// The right side.
    pub x1: f64,
    /// The top.
    pub y0: f64,
    /// The bottom.
    pub y1: f64,
    /// The participants in it.
    pub ids: Vec<String>,
    /// Where it was written.
    pub source: At,
}

/// A laid-out participant: its box at the top.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeqParticipant {
    /// The id.
    pub id: String,
    /// The text drawn.
    pub label: String,
    /// Whether it is drawn as a person.
    pub actor: bool,
    /// The center of its lifeline.
    pub x: f64,
    /// The top of its box.
    pub y: f64,
    /// The size of its box.
    pub w: f64,
    /// The height of its box.
    pub h: f64,
    /// Whether a message creates it: its box is drawn where that message is, not at the top.
    pub created: bool,
    /// Where its lifeline ends with a cross, when a message destroys it.
    pub destroyed: Option<f64>,
    /// Where it was written.
    pub source: At,
}

/// A laid-out message.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeqMessage {
    /// Who sends it.
    pub from: String,
    /// Who gets it.
    pub to: String,
    /// The text, with its number when the chart numbers its messages.
    pub text: String,
    /// Where the line starts.
    pub x1: f64,
    /// Where the line ends.
    pub x2: f64,
    /// The height of the line.
    pub y: f64,
    /// The line.
    pub line: Line,
    /// The mark at its end.
    pub end: End,
    /// A message to the sender itself: a loop to the right, down to `y + LOOP`.
    pub to_self: bool,
    /// Where it was written.
    pub source: At,
}

/// A laid-out note.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeqNote {
    /// The text.
    pub text: String,
    /// The top left corner.
    pub x: f64,
    /// The top.
    pub y: f64,
    /// The size.
    pub w: f64,
    /// The height.
    pub h: f64,
    /// Where it was written.
    pub source: At,
}

/// A laid-out frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeqFrame {
    /// The kind in its corner.
    pub kind: String,
    /// The label of its first part.
    pub label: String,
    /// The left side.
    pub x0: f64,
    /// The right side.
    pub x1: f64,
    /// The top.
    pub y0: f64,
    /// The bottom.
    pub y1: f64,
    /// The lines between its parts: their height and label.
    pub parts: Vec<(f64, String)>,
    /// Its background (empty: none, or the theme's for a `rect`). A `rect` frame is only a background.
    pub color: String,
    /// Where it was written.
    pub source: At,
}

/// A bar of an active participant.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeqBar {
    /// The participant.
    pub id: String,
    /// The center.
    pub x: f64,
    /// The top.
    pub y0: f64,
    /// The bottom.
    pub y1: f64,
}

/// The height a message to itself goes down.
pub const LOOP: f64 = 24.0;
/// The width of an activation bar.
const BAR: f64 = 10.0;

/// Lays out a sequence chart.
pub(crate) fn layout(chart: &Chart, style: &Style, measure: Measure<'_>) -> Layout {
    let fs = style.font_size;
    let pad = style.padding;
    // The participants, as declared and then as first named.
    let mut order: Vec<String> = Vec::new();
    let mut info: BTreeMap<String, (String, bool, At)> = BTreeMap::new();
    type Info = BTreeMap<String, (String, bool, At)>;
    fn add(id: &str, at: &At, order: &mut Vec<String>, info: &mut Info) {
        if !info.contains_key(id) {
            order.push(id.to_string());
            info.insert(id.to_string(), (id.to_string(), false, at.clone()));
        }
    }
    fn names(items: &[Item], order: &mut Vec<String>, info: &mut Info) {
        for item in items {
            match item {
                Item::Participant(p) => {
                    if !order.contains(&p.id) {
                        order.push(p.id.clone());
                    }
                    let label = if p.label.is_empty() {
                        p.id.clone()
                    } else {
                        p.label.clone()
                    };
                    info.insert(p.id.clone(), (label, p.actor, p.at.clone()));
                }
                Item::Message(m) => {
                    add(&m.from, &m.at, order, info);
                    add(&m.to, &m.at, order, info);
                }
                Item::Note(n) => n.ids.iter().for_each(|id| add(id, &n.at, order, info)),
                Item::Activate(id) | Item::Deactivate(id) => add(id, &At::default(), order, info),
                Item::Fragment(_, inner) | Item::Chain(inner) | Item::Group(_, inner) => {
                    names(inner, order, info);
                }
                _ => {}
            }
        }
    }
    // Declarations first, wherever they are written: walk them, then the rest.
    fn declared(items: &[Item], out: &mut Vec<Item>) {
        for item in items {
            match item {
                Item::Participant(_) => out.push(item.clone()),
                Item::Fragment(_, inner) | Item::Chain(inner) | Item::Group(_, inner) => {
                    declared(inner, out)
                }
                _ => {}
            }
        }
    }
    let mut decls = Vec::new();
    declared(&chart.items, &mut decls);
    names(&decls, &mut order, &mut info);
    names(&chart.items, &mut order, &mut info);
    let index: BTreeMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();

    let title_h = if chart.title.is_empty() {
        0.0
    } else {
        text_size(measure, &format!("**{}**", chart.title), fs * 1.25, None).1 + fs
    };
    // The boxes around participants (`box`): their frames and members.
    fn boxes_of(items: &[Item], out: &mut Vec<(crate::model::Fragment, Vec<String>)>) {
        fn members(items: &[Item], ids: &mut Vec<String>) {
            for item in items {
                match item {
                    Item::Participant(p) if !ids.contains(&p.id) => ids.push(p.id.clone()),
                    Item::Fragment(_, inner) | Item::Chain(inner) | Item::Group(_, inner) => {
                        members(inner, ids)
                    }
                    _ => {}
                }
            }
        }
        for item in items {
            match item {
                Item::Fragment(f, inner) if f.kind == "box" => {
                    let mut ids = Vec::new();
                    members(inner, &mut ids);
                    out.push((f.clone(), ids));
                }
                Item::Fragment(_, inner) | Item::Chain(inner) | Item::Group(_, inner) => {
                    boxes_of(inner, out)
                }
                _ => {}
            }
        }
    }
    let mut boxes = Vec::new();
    boxes_of(&chart.items, &mut boxes);
    let in_box = |id: &str| {
        boxes
            .iter()
            .position(|(_, ids)| ids.iter().any(|i| i == id))
    };
    let box_top = if boxes.iter().any(|(f, _)| !f.label.is_empty()) {
        fs * 0.9 * LINE_HEIGHT + 10.0
    } else if boxes.is_empty() {
        0.0
    } else {
        8.0
    };
    let mut warnings = Vec::new();
    // Boxes.
    let mut parts: Vec<SeqParticipant> = order
        .iter()
        .map(|id| {
            let (label, actor, at) = info[id].clone();
            let (tw, th) = text_size(measure, &label, fs, Some(style.wrap_width));
            let (w, h) = if actor {
                (tw.max(30.0) + pad, th + 44.0)
            } else {
                (tw + 2.0 * pad, th + 2.0 * pad)
            };
            SeqParticipant {
                id: id.clone(),
                label,
                actor,
                x: 0.0,
                y: style.margin + title_h + box_top,
                w,
                h,
                source: at,
                ..SeqParticipant::default()
            }
        })
        .collect();
    let n = parts.len();
    // The space each pair of neighbours needs: their halves and the gap, and more for the text between them.
    let mut need: Vec<f64> = (1..n)
        .map(|i| {
            // Room for the sides of the boxes between two participants not in the same box.
            let (a, b) = (in_box(&parts[i - 1].id), in_box(&parts[i].id));
            let sides = if a == b {
                0.0
            } else {
                10.0 * (a.is_some() as u8 + b.is_some() as u8) as f64
            };
            parts[i - 1].w / 2.0 + parts[i].w / 2.0 + style.node_sep + sides
        })
        .collect();
    // Space wanted between participants i < j (over several gaps): (i, j, width).
    let mut spans_need: Vec<(usize, usize, f64)> = Vec::new();
    let msg_size = |t: &str| text_size(measure, t, fs * 0.9, None);
    let mut number = 0;
    #[expect(clippy::too_many_arguments)]
    fn walk_needs(
        items: &[Item],
        index: &BTreeMap<&str, usize>,
        msg_size: &dyn Fn(&str) -> (f64, f64),
        note_size: &dyn Fn(&str) -> (f64, f64),
        numbered: bool,
        number: &mut usize,
        out: &mut Vec<(usize, usize, f64)>,
        left: &mut f64,
    ) {
        for item in items {
            match item {
                Item::Message(m) => {
                    *number += 1;
                    let text = numbered_text(&m.text, numbered, *number);
                    let (a, b) = (index[m.from.as_str()], index[m.to.as_str()]);
                    let w = msg_size(&text).0;
                    if a == b {
                        out.push((a, a + 1, w + 2.0 * LOOP + 16.0));
                    } else {
                        out.push((a.min(b), a.max(b), w + 32.0));
                    }
                }
                Item::Note(nt) => {
                    let w = note_size(&nt.text).0;
                    let ids: Vec<usize> = nt.ids.iter().map(|id| index[id.as_str()]).collect();
                    let (lo, hi) = (
                        *ids.iter().min().unwrap_or(&0),
                        *ids.iter().max().unwrap_or(&0),
                    );
                    match nt.side {
                        Side::Right => out.push((lo, lo + 1, w + 24.0)),
                        Side::Left if lo == 0 => *left = left.max(w + 16.0),
                        Side::Left => out.push((lo - 1, lo, w + 24.0)),
                        Side::Over if lo != hi => out.push((lo, hi, w - 40.0)),
                        Side::Over => {}
                    }
                }
                Item::Fragment(_, inner) | Item::Chain(inner) | Item::Group(_, inner) => {
                    walk_needs(
                        inner, index, msg_size, note_size, numbered, number, out, left,
                    );
                }
                _ => {}
            }
        }
    }
    let note_size = |t: &str| {
        let (w, h) = text_size(measure, t, fs * 0.9, Some(style.wrap_width));
        (w + 2.0 * pad * 0.8, h + 2.0 * pad * 0.6)
    };
    let mut left_room: f64 = 0.0;
    walk_needs(
        &chart.items,
        &index,
        &msg_size,
        &note_size,
        chart.autonumber,
        &mut number,
        &mut spans_need,
        &mut left_room,
    );
    // Centers, left to right, each gap as wide as needed; then the needs over several gaps widen the last gap.
    let mut x = vec![0.0; n];
    for _ in 0..2 {
        if n > 0 {
            x[0] = style.margin + left_room + parts[0].w / 2.0;
        }
        for i in 1..n {
            x[i] = x[i - 1] + need[i - 1];
        }
        let mut changed = false;
        for &(a, b, w) in &spans_need {
            if b >= n || a >= b {
                continue;
            }
            if x[b] - x[a] < w {
                need[b - 1] += w - (x[b] - x[a]);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // A message to itself from the last participant, and notes right of it, stick out to the right.
    for (p, xi) in parts.iter_mut().zip(&x) {
        p.x = *xi;
    }
    let top_h = parts.iter().map(|p| p.h).fold(0.0, f64::max);
    let life_top = style.margin + title_h + box_top + top_h;

    // Down the items.
    let mut out = SeqLayout {
        life_top,
        ..SeqLayout::default()
    };
    struct Walk<'a> {
        style: &'a Style,
        measure: Measure<'a>,
        index: &'a BTreeMap<&'a str, usize>,
        x: &'a [f64],
        numbered: bool,
        number: usize,
        active: BTreeMap<String, Vec<f64>>,
        right: f64,
        /// The sizes of the participants' boxes.
        sizes: Vec<(f64, f64)>,
        /// The participants to be created, and to be destroyed, by the next message to (or from) them.
        to_create: BTreeSet<String>,
        to_destroy: BTreeSet<String>,
        /// Where the created participants' boxes start, and where the destroyed ones' lifelines end.
        made: BTreeMap<String, f64>,
        gone: BTreeMap<String, f64>,
    }
    impl Walk<'_> {
        /// Where a line at participant `i` starts or ends: the side of its bar facing `toward`.
        fn edge_x(&self, id: &str, toward: f64) -> f64 {
            let i = self.index[id];
            let depth = self.active.get(id).map_or(0, Vec::len) as f64;
            if depth == 0.0 {
                return self.x[i];
            }
            let half = BAR / 2.0 + (depth - 1.0) * BAR / 2.0;
            if toward >= self.x[i] {
                self.x[i] + half
            } else {
                self.x[i] - BAR / 2.0
            }
        }

        fn activate(&mut self, id: &str, y: f64) {
            self.active.entry(id.to_string()).or_default().push(y);
        }

        fn deactivate(&mut self, id: &str, y: f64, bars: &mut Vec<SeqBar>) {
            let i = self.index[id];
            if let Some(stack) = self.active.get_mut(id)
                && let Some(y0) = stack.pop()
            {
                let depth = stack.len() as f64;
                bars.push(SeqBar {
                    id: id.to_string(),
                    x: self.x[i] + depth * BAR / 2.0,
                    y0,
                    y1: y,
                });
            }
        }

        fn walk(
            &mut self,
            items: &[Item],
            y: &mut f64,
            out: &mut SeqLayout,
            depth: usize,
        ) -> (f64, f64) {
            let fs = self.style.font_size;
            // The left and right of what is drawn here (for the frames around it).
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for item in items {
                match item {
                    Item::Message(m) => {
                        self.number += 1;
                        let text = numbered_text(&m.text, self.numbered, self.number);
                        let (tw, th) = if text.is_empty() {
                            (0.0, 0.0)
                        } else {
                            text_size(self.measure, &text, fs * 0.9, None)
                        };
                        *y += th + 6.0;
                        let (a, b) = (self.index[m.from.as_str()], self.index[m.to.as_str()]);
                        let to_self = a == b;
                        // A message that creates its receiver ends at the side of the receiver's box.
                        let creates = !to_self && self.to_create.remove(&m.to);
                        if creates {
                            *y += self.sizes[b].1 / 2.0;
                            self.made.insert(m.to.clone(), *y - self.sizes[b].1 / 2.0);
                        }
                        let x1 =
                            self.edge_x(&m.from, if to_self { f64::INFINITY } else { self.x[b] });
                        let mut x2 = self.edge_x(&m.to, self.x[a]);
                        if to_self {
                            x2 = x1;
                        } else if creates {
                            let half = self.sizes[b].0 / 2.0;
                            x2 = if self.x[a] < self.x[b] {
                                self.x[b] - half
                            } else {
                                self.x[b] + half
                            };
                        }
                        out.messages.push(SeqMessage {
                            from: m.from.clone(),
                            to: m.to.clone(),
                            text,
                            x1,
                            x2,
                            y: *y,
                            line: m.line,
                            end: m.end,
                            to_self,
                            source: m.at.clone(),
                        });
                        lo = lo.min(self.x[a].min(self.x[b]));
                        if creates {
                            let half = self.sizes[b].0 / 2.0;
                            lo = lo.min(self.x[b] - half);
                            hi = hi.max(self.x[b] + half);
                        }
                        let reach = if to_self {
                            (LOOP * 2.0).max(tw + 12.0)
                        } else {
                            0.0
                        };
                        hi = hi.max(self.x[a].max(self.x[b]) + reach);
                        self.right = self.right.max(self.x[a] + reach);
                        if to_self {
                            *y += LOOP;
                        }
                        if m.activate {
                            self.activate(&m.to, *y);
                        }
                        if m.deactivate {
                            self.deactivate(&m.from, *y, &mut out.bars);
                        }
                        if creates {
                            *y += self.sizes[b].1 / 2.0;
                        }
                        // A message that destroys its sender or receiver ends that lifeline just below it.
                        let mut destroys = false;
                        for id in [&m.to, &m.from] {
                            if self.to_destroy.remove(id.as_str()) {
                                while self.active.get(id.as_str()).is_some_and(|v| !v.is_empty()) {
                                    self.deactivate(id, *y + 6.0, &mut out.bars);
                                }
                                self.gone.insert(id.clone(), *y + 10.0);
                                destroys = true;
                            }
                        }
                        *y += if destroys { 22.0 } else { 10.0 };
                    }
                    Item::Create(id) => {
                        self.to_create.insert(id.clone());
                    }
                    Item::Destroy(id) => {
                        self.to_destroy.insert(id.clone());
                    }
                    Item::Note(nt) => {
                        *y += 4.0;
                        let (tw, th) = text_size(
                            self.measure,
                            &nt.text,
                            fs * 0.9,
                            Some(self.style.wrap_width),
                        );
                        let (w, h) = (
                            tw + 2.0 * self.style.padding * 0.8,
                            th + 2.0 * self.style.padding * 0.6,
                        );
                        let xs: Vec<f64> = nt
                            .ids
                            .iter()
                            .map(|id| self.x[self.index[id.as_str()]])
                            .collect();
                        let (a, b) = (
                            xs.iter().copied().fold(f64::INFINITY, f64::min),
                            xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                        );
                        let (nx, nw) = match nt.side {
                            Side::Right => (a + 12.0, w),
                            Side::Left => (a - 12.0 - w, w),
                            Side::Over => {
                                let nw = w.max(b - a + 40.0);
                                ((a + b) / 2.0 - nw / 2.0, nw)
                            }
                        };
                        out.notes.push(SeqNote {
                            text: nt.text.clone(),
                            x: nx,
                            y: *y,
                            w: nw,
                            h,
                            source: nt.at.clone(),
                        });
                        lo = lo.min(nx);
                        hi = hi.max(nx + nw);
                        self.right = self.right.max(nx + nw);
                        *y += h + 8.0;
                    }
                    Item::Activate(id) => self.activate(id, *y),
                    Item::Deactivate(id) => self.deactivate(id, *y, &mut out.bars),
                    Item::Fragment(f, inner) if f.kind == "box" => {
                        let (a, b) = self.walk(inner, y, out, depth);
                        lo = lo.min(a);
                        hi = hi.max(b);
                    }
                    Item::Fragment(f, inner) if f.kind == "rect" => {
                        // Only a background behind its items.
                        *y += 4.0;
                        let y0 = *y;
                        let k = out.frames.len();
                        out.frames.push(SeqFrame {
                            kind: f.kind.clone(),
                            color: f.color.clone(),
                            source: f.at.clone(),
                            ..SeqFrame::default()
                        });
                        *y += 4.0;
                        let (mut a, mut b) = self.walk(inner, y, out, depth + 1);
                        if !a.is_finite() {
                            a = self.x.first().copied().unwrap_or(0.0);
                            b = self.x.last().copied().unwrap_or(0.0);
                        }
                        let margin = 12.0 + 6.0 * depth as f64;
                        *y += 4.0;
                        let fr = &mut out.frames[k];
                        (fr.x0, fr.x1, fr.y0, fr.y1) = (a - margin - 6.0, b + margin, y0, *y);
                        lo = lo.min(fr.x0);
                        hi = hi.max(fr.x1);
                        self.right = self.right.max(hi);
                        *y += 4.0;
                    }
                    Item::Fragment(f, inner) => {
                        *y += 6.0;
                        let y0 = *y;
                        let k = out.frames.len();
                        out.frames.push(SeqFrame {
                            kind: f.kind.clone(),
                            label: f.label.clone(),
                            color: f.color.clone(),
                            source: f.at.clone(),
                            ..SeqFrame::default()
                        });
                        let head_h = fs * 0.9 * LINE_HEIGHT + 8.0;
                        *y += head_h;
                        // The parts: what comes before each `Otherwise`.
                        let mut parts: Vec<(f64, String)> = Vec::new();
                        let mut start = 0;
                        let mut chunks: Vec<&[Item]> = Vec::new();
                        let mut labels: Vec<String> = Vec::new();
                        for (i, it) in inner.iter().enumerate() {
                            if let Item::Otherwise(label) = it {
                                chunks.push(&inner[start..i]);
                                labels.push(label.clone());
                                start = i + 1;
                            }
                        }
                        chunks.push(&inner[start..]);
                        let (mut flo, mut fhi) = (f64::INFINITY, f64::NEG_INFINITY);
                        for (ci, chunk) in chunks.iter().enumerate() {
                            if ci > 0 {
                                *y += 6.0;
                                parts.push((*y, labels[ci - 1].clone()));
                                *y += fs * 0.9 * LINE_HEIGHT + 6.0;
                            }
                            let (a, b) = self.walk(chunk, y, out, depth + 1);
                            flo = flo.min(a);
                            fhi = fhi.max(b);
                        }
                        if !flo.is_finite() {
                            flo = self.x.first().copied().unwrap_or(0.0);
                            fhi = self.x.last().copied().unwrap_or(0.0);
                        }
                        let margin = 16.0 + 6.0 * depth as f64;
                        // The label in the corner needs room too.
                        let corner = text_size(
                            self.measure,
                            &format!("**{}** [{}]", f.kind, f.label),
                            fs * 0.9,
                            None,
                        )
                        .0 + 24.0;
                        let (x0, x1) = (
                            flo - margin - 10.0,
                            (fhi + margin).max(flo - margin - 10.0 + corner),
                        );
                        *y += 8.0;
                        let fr = &mut out.frames[k];
                        fr.x0 = x0;
                        fr.x1 = x1;
                        fr.y0 = y0;
                        fr.y1 = *y;
                        fr.parts = parts;
                        lo = lo.min(x0);
                        hi = hi.max(x1);
                        self.right = self.right.max(x1);
                        *y += 6.0;
                    }
                    Item::Chain(inner) | Item::Group(_, inner) => {
                        let (a, b) = self.walk(inner, y, out, depth);
                        lo = lo.min(a);
                        hi = hi.max(b);
                    }
                    _ => {}
                }
            }
            (lo, hi)
        }
    }
    let mut w = Walk {
        style,
        measure,
        index: &index,
        x: &x,
        numbered: chart.autonumber,
        number: 0,
        active: BTreeMap::new(),
        right: 0.0,
        sizes: parts.iter().map(|p| (p.w, p.h)).collect(),
        to_create: BTreeSet::new(),
        to_destroy: BTreeSet::new(),
        made: BTreeMap::new(),
        gone: BTreeMap::new(),
    };
    let mut y = life_top + 12.0;
    w.walk(&chart.items, &mut y, &mut out, 0);
    let bottom = y + 8.0;
    // Bars still open end at the bottom.
    let open: Vec<String> = w
        .active
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, _)| k.clone())
        .collect();
    for id in open {
        while w.active.get(&id).is_some_and(|v| !v.is_empty()) {
            w.deactivate(&id, bottom, &mut out.bars);
        }
    }
    // A participant destroyed with no message after: its lifeline ends at the bottom with the cross.
    for id in std::mem::take(&mut w.to_destroy) {
        w.gone.insert(id, bottom);
    }
    for p in &mut parts {
        if let Some(y) = w.made.get(&p.id) {
            p.y = *y;
            p.created = true;
        }
        p.destroyed = w.gone.get(&p.id).copied();
    }
    let right = w.right;
    out.life_bottom = bottom;
    // The boxes: around their members' columns, from the top to the bottom.
    for (f, ids) in &boxes {
        let members: Vec<&SeqParticipant> = parts.iter().filter(|p| ids.contains(&p.id)).collect();
        if members.is_empty() {
            continue;
        }
        let x0 = members
            .iter()
            .map(|p| p.x - p.w / 2.0)
            .fold(f64::INFINITY, f64::min)
            - 10.0;
        let x1 = members
            .iter()
            .map(|p| p.x + p.w / 2.0)
            .fold(f64::NEG_INFINITY, f64::max)
            + 10.0;
        let lw = if f.label.is_empty() {
            0.0
        } else {
            text_size(measure, &f.label, fs * 0.9, None).0 + 12.0
        };
        let mid = (x0 + x1) / 2.0;
        out.boxes.push(SeqBox {
            label: f.label.clone(),
            color: f.color.clone(),
            x0: x0.min(mid - lw / 2.0),
            x1: x1.max(mid + lw / 2.0),
            y0: style.margin + title_h,
            y1: bottom + top_h + 8.0,
            ids: ids.clone(),
            source: f.at.clone(),
        });
    }
    // Colors that cannot be used are left out (and reported).
    for (kind, color) in out
        .frames
        .iter_mut()
        .map(|f| (f.kind.clone(), &mut f.color))
        .chain(
            out.boxes
                .iter_mut()
                .map(|b| ("box".to_string(), &mut b.color)),
        )
    {
        if !color.is_empty() && !crate::theme::good_color(color) {
            warnings.push(Warning::BadColor(kind, std::mem::take(color)));
        }
    }
    // Everything left of the margin moves right (frames and notes left of the first participant).
    let min_x = out
        .frames
        .iter()
        .map(|f| f.x0)
        .chain(out.notes.iter().map(|n| n.x))
        .chain(out.boxes.iter().map(|b| b.x0))
        .chain(parts.iter().map(|p| p.x - p.w / 2.0))
        .fold(f64::INFINITY, f64::min);
    let shift = if min_x.is_finite() {
        style.margin - min_x
    } else {
        0.0
    };
    for p in &mut parts {
        p.x += shift;
    }
    for m in &mut out.messages {
        m.x1 += shift;
        m.x2 += shift;
    }
    for nt in &mut out.notes {
        nt.x += shift;
    }
    for f in &mut out.frames {
        f.x0 += shift;
        f.x1 += shift;
    }
    for b in &mut out.bars {
        b.x += shift;
    }
    for b in &mut out.boxes {
        b.x0 += shift;
        b.x1 += shift;
    }
    let max_x = parts
        .iter()
        .map(|p| p.x + p.w / 2.0)
        .chain(out.messages.iter().map(|m| {
            if m.to_self {
                m.x1 + LOOP * 2.0
            } else {
                m.x1.max(m.x2)
            }
        }))
        .chain(out.boxes.iter().map(|b| b.x1))
        .chain(std::iter::once(right + shift))
        .fold(0.0, f64::max);
    let title_w = if chart.title.is_empty() {
        0.0
    } else {
        text_size(measure, &format!("**{}**", chart.title), fs * 1.25, None).0 + 2.0 * style.margin
    };
    out.participants = parts;
    Layout {
        dir: Dir::TB,
        width: (max_x + style.margin).max(title_w),
        height: bottom + top_h + 8.0 + style.margin,
        title: chart.title.clone(),
        desc: chart.desc.clone(),
        style: *style,
        theme: chart.theme,
        palette: Vec::new(),
        classes: Vec::new(),
        nodes: Vec::new(),
        edges: Vec::new(),
        groups: Vec::new(),
        warnings,
        seq: Some(out),
    }
}

/// The text of the `number`th message: with its number in front when the messages are numbered.
fn numbered_text(text: &str, numbered: bool, number: usize) -> String {
    if !numbered {
        text.to_string()
    } else if text.is_empty() {
        number.to_string()
    } else {
        format!("{number}. {text}")
    }
}

/// The marker id of the mark at the end of a message.
fn marker(m: End) -> Option<&'static str> {
    match m {
        End::Arrow | End::Auto => Some("arrow"),
        End::Open => Some("open"),
        End::Cross => Some("cross"),
        End::Hollow => Some("hollow"),
        _ => None,
    }
}

/// The SVG of a sequence chart's parts (inside the drawing, after its style).
pub(crate) fn draw(
    s: &mut String,
    l: &Layout,
    q: &SeqLayout,
    mark: &str,
    color: &dyn Fn(&str) -> String,
    measure: Measure<'_>,
) {
    let style = &l.style;
    let fs = style.font_size;
    let small = fs * 0.9;
    let lh = small * LINE_HEIGHT;
    let fill = |c: &str| {
        if c.is_empty() {
            String::new()
        } else {
            format!(r#" style="fill: {}""#, color(c))
        }
    };
    // The boxes around participants behind everything.
    for b in &q.boxes {
        let _ = writeln!(s, "{}", open_g("box", "group", "box", &[], &b.source));
        let _ = writeln!(
            s,
            r#"<rect class="seq-box" x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="4.0"{}/>"#,
            b.x0,
            b.y0,
            b.x1 - b.x0,
            b.y1 - b.y0,
            fill(&b.color)
        );
        if !b.label.is_empty() {
            let _ = writeln!(
                s,
                r#"<text class="group-label" x="{:.1}" y="{:.1}" font-size="{small:.1}" text-anchor="middle" dominant-baseline="hanging">{}</text>"#,
                (b.x0 + b.x1) / 2.0,
                b.y0 + 4.0,
                spans(&broken(&b.label).concat(), small, mark)
            );
        }
        s.push_str("</g>\n");
    }
    // The backgrounds (`rect`) next, then the other frames.
    for f in q.frames.iter().filter(|f| f.kind == "rect") {
        let _ = writeln!(
            s,
            "{}",
            open_g("frame rect", "group", "rect", &[], &f.source)
        );
        let _ = writeln!(
            s,
            r#"<rect class="seq-rect" x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}"{}/>"#,
            f.x0,
            f.y0,
            f.x1 - f.x0,
            f.y1 - f.y0,
            fill(&f.color)
        );
        s.push_str("</g>\n");
    }
    for f in q.frames.iter().filter(|f| f.kind != "rect") {
        let _ = writeln!(s, "{}", open_g("frame", "group", &f.kind, &[], &f.source));
        let _ = writeln!(
            s,
            r#"<rect class="seq-frame" x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}"{}/>"#,
            f.x0,
            f.y0,
            f.x1 - f.x0,
            f.y1 - f.y0,
            fill(&f.color)
        );
        let kind_w = text_size(measure, &format!("**{}**", f.kind), small, None).0 + 12.0;
        let tab_h = lh + 4.0;
        let _ = writeln!(
            s,
            r#"<path class="seq-tab" d="M{x0:.1},{y0:.1} L{:.1},{y0:.1} L{:.1},{:.1} L{:.1},{:.1} L{x0:.1},{:.1} Z"/>"#,
            f.x0 + kind_w + 6.0,
            f.x0 + kind_w + 6.0,
            f.y0 + tab_h - 6.0,
            f.x0 + kind_w,
            f.y0 + tab_h,
            f.y0 + tab_h,
            x0 = f.x0,
            y0 = f.y0
        );
        let _ = writeln!(
            s,
            r#"<text class="seq-frame-kind" x="{:.1}" y="{:.1}" font-size="{small:.1}" dominant-baseline="hanging">{}</text>"#,
            f.x0 + 6.0,
            f.y0 + 3.0,
            esc(&f.kind)
        );
        if !f.label.is_empty() {
            let _ = writeln!(
                s,
                r#"<text class="diagram-text" x="{:.1}" y="{:.1}" font-size="{small:.1}" dominant-baseline="hanging">[{}]</text>"#,
                f.x0 + kind_w + 14.0,
                f.y0 + 3.0,
                spans(&broken(&f.label).concat(), small, mark)
            );
        }
        for (y, label) in &f.parts {
            let _ = writeln!(
                s,
                r#"<path class="seq-part" d="M{:.1},{y:.1} L{:.1},{y:.1}"/>"#,
                f.x0, f.x1
            );
            if !label.is_empty() {
                let _ = writeln!(
                    s,
                    r#"<text class="diagram-text" x="{:.1}" y="{:.1}" font-size="{small:.1}" dominant-baseline="hanging">[{}]</text>"#,
                    f.x0 + 10.0,
                    y + 3.0,
                    spans(&broken(label).concat(), small, mark)
                );
            }
        }
        s.push_str("</g>\n");
    }
    // Lifelines and the participants' boxes.
    for p in &q.participants {
        let end = p.destroyed.unwrap_or(q.life_bottom);
        let _ = writeln!(
            s,
            r#"<path class="seq-life" d="M{:.1},{:.1} L{:.1},{:.1}"/>"#,
            p.x,
            p.y + p.h,
            p.x,
            end
        );
        if p.destroyed.is_some() {
            let r = 7.0;
            let _ = writeln!(
                s,
                r#"<path class="seq-cross" d="M{:.1},{:.1} L{:.1},{:.1} M{:.1},{:.1} L{:.1},{:.1}"/>"#,
                p.x - r,
                end - r,
                p.x + r,
                end + r,
                p.x + r,
                end - r,
                p.x - r,
                end + r
            );
        }
    }
    for b in &q.bars {
        let _ = writeln!(
            s,
            r#"<rect class="seq-bar" x="{:.1}" y="{:.1}" width="{BAR:.1}" height="{:.1}"/>"#,
            b.x - BAR / 2.0,
            b.y0,
            (b.y1 - b.y0).max(4.0)
        );
    }
    // The boxes at the top (or where a message creates them), and again at the bottom.
    let feet: Vec<(&SeqParticipant, f64, bool)> = q
        .participants
        .iter()
        .map(|p| (p, p.y, false))
        .chain(
            q.participants
                .iter()
                .filter(|p| p.destroyed.is_none())
                .map(|p| (p, q.life_bottom, true)),
        )
        .collect();
    for (p, y, foot) in feet {
        let class = if foot {
            "node participant foot"
        } else {
            "node participant"
        };
        let _ = writeln!(s, "{}", open_g(class, "node", &p.id, &[], &p.source));
        let lines = broken(&p.label);
        if p.actor {
            // A person: a head, a body, arms and legs, and the name below.
            let (cx, top) = (p.x, y);
            let _ = writeln!(
                s,
                r#"<g class="actor"><circle cx="{cx:.1}" cy="{:.1}" r="6"/><path d="M{cx:.1},{:.1} L{cx:.1},{:.1} M{:.1},{:.1} L{:.1},{:.1} M{cx:.1},{:.1} L{:.1},{:.1} M{cx:.1},{:.1} L{:.1},{:.1}"/></g>"#,
                top + 7.0,
                top + 13.0,
                top + 26.0,
                cx - 10.0,
                top + 17.0,
                cx + 10.0,
                top + 17.0,
                top + 26.0,
                cx - 8.0,
                top + 36.0,
                top + 26.0,
                cx + 8.0,
                top + 36.0
            );
            for (i, t) in lines.iter().enumerate() {
                let _ = writeln!(
                    s,
                    r#"<text class="diagram-text" x="{cx:.1}" y="{:.1}" text-anchor="middle" dominant-baseline="hanging">{}</text>"#,
                    top + 40.0 + fs * LINE_HEIGHT * i as f64,
                    spans(t, fs, mark)
                );
            }
        } else {
            let _ = writeln!(
                s,
                r#"<rect class="node-shape" x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="3.0"/>"#,
                p.x - p.w / 2.0,
                y,
                p.w,
                p.h
            );
            let line_h = fs * LINE_HEIGHT;
            let top = y + p.h / 2.0 - line_h * (lines.len() as f64 - 1.0) / 2.0;
            for (i, t) in lines.iter().enumerate() {
                let _ = writeln!(
                    s,
                    r#"<text class="diagram-text" x="{:.1}" y="{:.1}" text-anchor="middle" dominant-baseline="central">{}</text>"#,
                    p.x,
                    top + line_h * i as f64,
                    spans(t, fs, mark)
                );
            }
        }
        s.push_str("</g>\n");
    }
    // Messages.
    for m in &q.messages {
        let ends = [("data-from", m.from.as_str()), ("data-to", m.to.as_str())];
        let _ = writeln!(
            s,
            "{}",
            open_g("edge message", "edge", "", &ends, &m.source)
        );
        let dash = if m.line == Line::Dashed {
            r#" stroke-dasharray="6 4""#
        } else {
            ""
        };
        let thick = if m.line == Line::Thick { " thick" } else { "" };
        let head = marker(m.end)
            .map(|id| format!(r#" marker-end="url(#{id})""#))
            .unwrap_or_default();
        let d = if m.to_self {
            format!(
                "M{:.1},{:.1} L{:.1},{:.1} L{:.1},{:.1} L{:.1},{:.1}",
                m.x1,
                m.y,
                m.x1 + LOOP * 1.5,
                m.y,
                m.x1 + LOOP * 1.5,
                m.y + LOOP,
                m.x1 + 1.0,
                m.y + LOOP
            )
        } else {
            format!("M{:.1},{:.1} L{:.1},{:.1}", m.x1, m.y, m.x2, m.y)
        };
        let _ = writeln!(s, r#"<path class="edge-path{thick}" d="{d}"{dash}{head}/>"#);
        if !m.text.is_empty() {
            let cx = if m.to_self {
                m.x1 + LOOP * 0.75 + 4.0
            } else {
                (m.x1 + m.x2) / 2.0
            };
            let anchor = if m.to_self { "start" } else { "middle" };
            let x = if m.to_self { m.x1 + 6.0 } else { cx };
            let _ = writeln!(
                s,
                r#"<text class="diagram-text" x="{x:.1}" y="{:.1}" font-size="{small:.1}" text-anchor="{anchor}">{}</text>"#,
                m.y - 5.0,
                spans(&broken(&m.text).concat(), small, mark)
            );
        }
        s.push_str("</g>\n");
    }
    // Notes.
    for n in &q.notes {
        let _ = writeln!(s, "{}", open_g("note", "note", "", &[], &n.source));
        let fold = 8.0;
        let _ = writeln!(
            s,
            r#"<path class="note-shape" d="M{x:.1},{y:.1} L{:.1},{y:.1} L{:.1},{:.1} L{:.1},{:.1} L{x:.1},{:.1} Z"/>"#,
            n.x + n.w - fold,
            n.x + n.w,
            n.y + fold,
            n.x + n.w,
            n.y + n.h,
            n.y + n.h,
            x = n.x,
            y = n.y
        );
        let lines = broken(&n.text);
        let top = n.y + n.h / 2.0 - lh * (lines.len() as f64 - 1.0) / 2.0;
        for (i, t) in lines.iter().enumerate() {
            let _ = writeln!(
                s,
                r#"<text class="diagram-text" x="{:.1}" y="{:.1}" font-size="{small:.1}" text-anchor="middle" dominant-baseline="central">{}</text>"#,
                n.x + n.w / 2.0,
                top + lh * i as f64,
                spans(t, small, mark)
            );
        }
        s.push_str("</g>\n");
    }
}
