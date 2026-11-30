use super::{crypto_job, *};
use egui::{
    text::{LayoutJob, TextFormat},
    FontId, Rect,
};
use self_devkits::business::text_diff::{self, DiffResult};
use std::{
    ops::Range,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const ROW_HEIGHT: f32 = 21.;
const DEBOUNCE: Duration = Duration::from_millis(500);
const NOTE: &str = "\\ No newline at end of file";
const COMPARE_EXAMPLE: &str = "Project: DevKits\nStatus: ready\nOwner: Linh\n\nFeature: JSON Editor\nFeature: Text Diff\nNew line: Tiếng Việt\nEnd\nExtra note";
const ORIGINAL_EXAMPLE: &str = "Project: DevKits\nStatus: draft\nOwner: Linh\nRemove this old line\n\nFeature: JSON Editor\nFeature: Text tools\nEnd\n";

struct LineStyle {
    row: usize,
    changed: bool,
    changes: Vec<Range<usize>>,
    missing_newline: bool,
}
#[derive(Default)]
struct PanePlan {
    lines: Vec<LineStyle>,
    rows: usize,
}
struct LayoutCache {
    key: (u64, u64, bool, bool),
    job: LayoutJob,
    base: Arc<egui::Galley>,
    galley: Arc<egui::Galley>,
}
#[derive(Default)]
pub(in crate::ui) struct TextDiff {
    compare: String,
    original: String,
    result: Option<DiffResult>,
    plans: [PanePlan; 2],
    layouts: [Option<LayoutCache>; 2],
    job: crypto_job::Job<DiffResult>,
    job_revision: Option<u64>,
    cancel: Option<Arc<AtomicBool>>,
    pending: Option<Instant>,
    message: String,
    horizontal: [f32; 2],
    widths: [f32; 2],
    line_counts: [usize; 2],
    lone_cr: [bool; 2],
    revision: u64,
}
impl Drop for TextDiff {
    fn drop(&mut self) {
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

#[derive(Clone, Copy)]
struct DiffColors {
    added: Color32,
    added_bg: Color32,
    added_mark: Color32,
    deleted: Color32,
    deleted_bg: Color32,
    deleted_mark: Color32,
}
fn diff_colors(dark: bool) -> DiffColors {
    if dark {
        DiffColors {
            added: Color32::from_rgb(119, 224, 147),
            added_bg: Color32::from_rgb(26, 60, 38),
            added_mark: Color32::from_rgb(42, 103, 60),
            deleted: Color32::from_rgb(255, 135, 135),
            deleted_bg: Color32::from_rgb(70, 32, 36),
            deleted_mark: Color32::from_rgb(126, 47, 53),
        }
    } else {
        DiffColors {
            added: Color32::from_rgb(18, 115, 50),
            added_bg: Color32::from_rgb(232, 248, 235),
            added_mark: Color32::from_rgb(170, 229, 184),
            deleted: Color32::from_rgb(180, 34, 34),
            deleted_bg: Color32::from_rgb(255, 235, 235),
            deleted_mark: Color32::from_rgb(255, 170, 170),
        }
    }
}

impl TextDiff {
    fn refresh_metadata(&mut self) {
        for (side, text) in [&self.compare, &self.original].into_iter().enumerate() {
            self.line_counts[side] = text.bytes().filter(|&ch| ch == b'\n').count() + 1;
            self.lone_cr[side] = text.ends_with('\r')
                || text
                    .as_bytes()
                    .windows(2)
                    .any(|pair| pair[0] == b'\r' && pair[1] != b'\n');
        }
    }
    fn invalidate_at(&mut self, now: Instant) {
        self.revision = self.revision.wrapping_add(1);
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        self.result = None;
        self.plans = Default::default();
        self.message.clear();
        self.pending = Some(now + DEBOUNCE);
        self.refresh_metadata();
    }
    fn invalidate(&mut self) {
        self.invalidate_at(Instant::now());
    }

    fn replace(&mut self, side: usize, value: String) {
        if value.len() > text_diff::MAX_TEXT {
            self.message = "Each text must be at most 2 MiB. The current text was kept.".into();
            return;
        }
        if side == 0 {
            self.compare = value;
        } else {
            self.original = value;
        }
        self.invalidate();
    }
    fn example(&mut self) {
        self.compare = COMPARE_EXAMPLE.into();
        self.original = ORIGINAL_EXAMPLE.into();
        self.invalidate();
    }
    fn clear(&mut self) {
        self.compare.clear();
        self.original.clear();
        self.invalidate();
        self.pending = None;
        self.horizontal = [0.; 2];
        self.accept(Ok(DiffResult::default()));
    }
    fn start_at(&mut self, now: Instant) {
        if self.job.busy() {
            self.pending = (self.job_revision != Some(self.revision)).then_some(now);
            return;
        }
        self.pending = None;
        if self.compare.len() > text_diff::MAX_TEXT || self.original.len() > text_diff::MAX_TEXT {
            self.message = "Each text must be at most 2 MiB.".into();
            return;
        }
        self.message.clear();
        let (compare, original) = (self.compare.clone(), self.original.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        self.job_revision = Some(self.revision);
        self.job
            .start(move || text_diff::compare_cancellable(&compare, &original, &cancel));
    }
    fn start(&mut self) {
        self.start_at(Instant::now());
    }

    fn accept(&mut self, result: Result<DiffResult, String>) {
        self.plans = Default::default();
        match result {
            Ok(result) => {
                let mut slot = 0;
                for row in &result.rows {
                    let mut note = false;
                    for (side, line) in [row.compare.as_ref(), row.original.as_ref()]
                        .into_iter()
                        .enumerate()
                    {
                        if let Some(line) = line {
                            self.plans[side].lines.push(LineStyle {
                                row: slot,
                                changed: row.changed,
                                changes: line.changes.clone(),
                                missing_newline: !line.has_newline,
                            });
                            note |= !line.has_newline;
                        }
                    }
                    slot += 1 + usize::from(note);
                }
                for plan in &mut self.plans {
                    plan.rows = slot;
                }
                self.result = Some(result);
                self.message.clear();
                self.refresh_metadata();
            }
            Err(error) => {
                self.result = None;
                self.message = error;
            }
        }
        self.layouts = Default::default();
    }
    fn poll_at(&mut self, ctx: &egui::Context, now: Instant) {
        if let Some(result) = self.job.poll(ctx) {
            let revision = self.job_revision.take();
            let cancelled = self
                .cancel
                .take()
                .is_some_and(|flag| flag.load(Ordering::Relaxed));
            if revision == Some(self.revision) && !cancelled {
                self.accept(result);
            }
        }
        if let Some(due) = self.pending {
            if due <= now {
                if !self.job.busy() {
                    self.start_at(now);
                }
            } else {
                ctx.request_repaint_after(due.saturating_duration_since(now));
            }
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        self.poll_at(ctx, Instant::now());
    }

    pub(in crate::ui) fn toolbar(&mut self, ui: &mut egui::Ui) {
        self.poll(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            if ui.button("Compare").clicked() {
                self.start();
            }
            if ui.button("Example").clicked() {
                self.example();
                self.start();
            }
            if ui.button("Clear").clicked() {
                self.clear();
            }
            ui.separator();
            ui.label("Auto compare · 500 ms");
            if self.job.busy() {
                ui.spinner();
                ui.label("Comparing…");
            } else if self.pending.is_some() {
                ui.label("Waiting for typing…");
            }
        });
    }
    fn pane_header(&mut self, ui: &mut egui::Ui, side: usize) {
        ui.strong(if side == 0 {
            "Compare — Left"
        } else {
            "Original — Right"
        });
        ui.horizontal(|ui| {
            if ui.button("Open…").clicked() {
                if let Some(path) = desktop::open_source("txt") {
                    match business::documents::read_source(&path) {
                        Ok(text) => self.replace(side, text),
                        Err(error) => self.message = error,
                    }
                }
            }
            if ui.button("Paste").clicked() {
                match desktop::clipboard_text() {
                    Ok(text) => self.replace(side, text),
                    Err(error) => self.message = format!("Cannot read clipboard: {error}"),
                }
            }
            if ui.button("Copy").clicked() {
                ui.ctx().copy_text(if side == 0 {
                    self.compare.clone()
                } else {
                    self.original.clone()
                });
            }
            if self.lone_cr[side] {
                ui.label("Contains \\r")
                    .on_hover_text("A carriage return without a following newline is significant.");
            }
        });
    }
    pub(in crate::ui) fn ui(&mut self, ui: &mut egui::Ui) {
        self.poll(ui.ctx());
        let colors = diff_colors(ui.visuals().dark_mode);
        ui.horizontal_wrapped(|ui| {
            if let Some(result) = &self.result {
                ui.colored_label(colors.added, format!("+ {} added", result.added));
                ui.colored_label(colors.deleted, format!("− {} removed", result.deleted));
                ui.label(if result.added == 0 && result.deleted == 0 {
                    "No differences".into()
                } else {
                    format!("{} unchanged", result.unchanged)
                });
            } else {
                ui.colored_label(colors.added, "+ Added on left");
                ui.colored_label(colors.deleted, "− Removed on right");
                ui.label("Edit either side to compare automatically.");
            }
        });
        if !self.message.is_empty() {
            design::notice(ui, design::colors(ui).danger, &self.message);
        }
        ui.columns(2, |columns| {
            for (side, column) in columns.iter_mut().enumerate() {
                column.push_id(("text-diff-header", side), |ui| self.pane_header(ui, side));
            }
        });
        ui.add_space(4.);
        self.editors_ui(ui);
    }

    fn editors_ui(&mut self, ui: &mut egui::Ui) {
        let bar_height = ui.spacing().scroll.allocated_width().max(16.) + 4.;
        let height = (ui.available_height() - bar_height - 4.).max(60.);
        let canvas = Rect::from_min_size(
            ui.next_widget_position(),
            egui::vec2(ui.available_width(), height),
        );
        let pane_width = (canvas.width() - ui.spacing().item_spacing.x) / 2.;
        let digits = self
            .line_counts
            .into_iter()
            .max()
            .unwrap_or(1)
            .max(1)
            .to_string()
            .len()
            .max(3);
        let gutter =
            ui.fonts(|fonts| fonts.glyph_width(&FontId::monospace(14.), ' ')) * (digits + 3) as f32;
        ui.input_mut(|input| {
            if let Some(pointer) = input
                .pointer
                .hover_pos()
                .filter(|pos| canvas.contains(*pos))
            {
                let side = usize::from(pointer.x >= canvas.center().x);
                let max = (self.widths[side] - pane_width).max(0.);
                self.horizontal[side] =
                    (self.horizontal[side] - input.smooth_scroll_delta.x).clamp(0., max);
                input.smooth_scroll_delta.x = 0.;
            }
        });
        let mut changed = false;
        let viewport = ui
            .scope(|ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                ui.style_mut().always_scroll_the_only_direction = false;
                egui::ScrollArea::vertical()
                    .id_salt("text-diff-rows")
                    .auto_shrink([false, false])
                    .max_height(height)
                    .show(ui, |ui| {
                        ui.columns(2, |columns| {
                            for (side, column) in columns.iter_mut().enumerate() {
                                changed |= self.editor_pane(column, side, gutter, height);
                            }
                        });
                    })
            })
            .inner;
        if changed {
            self.invalidate();
            ui.ctx().request_repaint_after(DEBOUNCE);
        }
        ui.add_space(4.);
        ui.allocate_ui_with_layout(
            egui::vec2(viewport.inner_rect.width(), bar_height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.columns(2, |columns| {
                    for (side, column) in columns.iter_mut().enumerate() {
                        let output = egui::ScrollArea::horizontal()
                            .id_salt(("text-diff-horizontal", side))
                            .horizontal_scroll_offset(self.horizontal[side])
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                            )
                            .auto_shrink([false, false])
                            .max_height(bar_height)
                            .show(column, |ui| {
                                ui.allocate_space(egui::vec2(self.widths[side], 1.));
                            });
                        if self.horizontal[side] != output.state.offset.x {
                            self.horizontal[side] = output.state.offset.x;
                            column.ctx().request_repaint();
                        }
                    }
                });
            },
        );
    }

    fn editor_pane(&mut self, ui: &mut egui::Ui, side: usize, gutter: f32, height: f32) -> bool {
        let start = ui.next_widget_position();
        let width = ui.available_width();
        let code_width = (width - gutter).max(20.);
        let pane_clip = ui.clip_rect().intersect(Rect::from_x_y_ranges(
            start.x..=start.x + width,
            f32::NEG_INFINITY..=f32::INFINITY,
        ));
        let code_clip = pane_clip.intersect(Rect::from_x_y_ranges(
            start.x + gutter..=start.x + width,
            f32::NEG_INFINITY..=f32::INFINITY,
        ));
        let decoration = ui.painter().add(egui::Shape::Noop);
        let text = if side == 0 {
            &mut self.compare
        } else {
            &mut self.original
        };
        let expected = egui::util::hash(text.as_str());
        let plan = self.result.as_ref().map(|_| &self.plans[side]);
        let revision = self.revision;
        let cache = &mut self.layouts[side];
        let mut layouter = |ui: &egui::Ui, text: &str, _: f32| {
            editor_galley(
                ui,
                text,
                plan.filter(|_| egui::util::hash(text) == expected),
                cache,
                revision,
                side,
            )
        };
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    start + egui::vec2(gutter - self.horizontal[side], 0.),
                    egui::vec2(code_width, height),
                ))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(code_clip);
        let output = egui::TextEdit::multiline(text)
            .id(editor_id(side))
            .code_editor()
            .frame(false)
            .margin(egui::Margin::ZERO)
            .desired_width(code_width)
            .min_size(egui::vec2(code_width, height))
            .hint_text(if side == 0 {
                "Compared text"
            } else {
                "Original text"
            })
            .layouter(&mut layouter)
            .show(&mut child);
        let size = egui::vec2(width, output.response.rect.height());
        ui.allocate_space(size);
        self.widths[side] = output.galley.size().x + gutter + 16.;
        let active_plan =
            plan.filter(|_| egui::util::hash(output.galley.job.text.as_str()) == expected);
        paint_editor(
            ui,
            &output,
            Rect::from_min_size(start, size),
            pane_clip,
            active_plan,
            side,
            decoration,
        );
        if output.response.has_focus() && ui.input(|i| !i.events.is_empty()) {
            if let Some(cursor) = &output.cursor_range {
                let rect = output
                    .galley
                    .pos_from_cursor(&cursor.primary)
                    .translate(output.galley_pos.to_vec2());
                let shift = if rect.left() < code_clip.left() {
                    rect.left() - code_clip.left()
                } else {
                    (rect.right() - code_clip.right() + 8.).max(0.)
                };
                if shift != 0. {
                    self.horizontal[side] = (self.horizontal[side] + shift)
                        .clamp(0., (self.widths[side] - width).max(0.));
                    ui.ctx().request_repaint();
                }
            }
        }
        output.response.changed()
    }

    #[cfg(debug_assertions)]
    pub(in crate::ui) fn preview(&mut self, edit: bool) {
        self.example();
        if std::env::var_os("DEVKITS_TEXT_DIFF_LONG").is_some() {
            let line = format!("Long line: {}\n", "Tiếng Việt · text diff · ".repeat(15));
            self.compare.insert_str(0, &line);
            self.original.insert_str(0, &line);
            self.invalidate();
        }
        if !edit {
            self.pending = None;
            self.accept(text_diff::compare(&self.compare, &self.original));
        }
    }
}

fn editor_id(side: usize) -> egui::Id {
    egui::Id::new(("text-diff-source", side))
}

fn editor_job(ui: &egui::Ui, source: &str, plan: Option<&PanePlan>, side: usize) -> LayoutJob {
    let palette = design::colors(ui);
    let diff = diff_colors(ui.visuals().dark_mode);
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let base = TextFormat {
        font_id: FontId::monospace(14.),
        line_height: Some(ROW_HEIGHT),
        color: palette.text,
        ..Default::default()
    };
    if let Some(plan) = plan.filter(|_| !source.is_empty()) {
        for (index, line) in source.split_inclusive('\n').enumerate() {
            let style = &plan.lines[index];
            let format = TextFormat {
                color: if style.changed {
                    if side == 0 {
                        diff.added
                    } else {
                        diff.deleted
                    }
                } else {
                    palette.text
                },
                ..base.clone()
            };
            let mark = TextFormat {
                background: if side == 0 {
                    diff.added_mark
                } else {
                    diff.deleted_mark
                },
                ..format.clone()
            };
            let mut from = 0;
            for range in &style.changes {
                job.append(&line[from..range.start], 0., format.clone());
                job.append(&line[range.clone()], 0., mark.clone());
                from = range.end;
            }
            job.append(&line[from..], 0., format);
        }
    } else {
        job.append(source, 0., base);
    }
    job
}

// Add visual space for missing lines without inserting characters into either source.
// Cursor, selection, paste and undo still use the real text's character indices.
fn align_galley(base: &Arc<egui::Galley>, plan: &PanePlan) -> Arc<egui::Galley> {
    let mut galley = (**base).clone();
    let mut bounds = Rect::NOTHING;
    for (index, row) in galley.rows.iter_mut().enumerate() {
        let slot = plan.lines.get(index).map_or(
            if base.job.text.is_empty() {
                0
            } else {
                plan.rows
            },
            |style| style.row,
        );
        let delta = egui::vec2(0., slot as f32 * ROW_HEIGHT - row.rect.top());
        row.rect = row.rect.translate(delta);
        row.visuals.mesh.translate(delta);
        row.visuals.mesh_bounds = row.visuals.mesh_bounds.translate(delta);
        for glyph in &mut row.glyphs {
            glyph.pos += delta;
        }
        bounds = bounds.union(row.visuals.mesh_bounds);
    }
    galley.mesh_bounds = bounds;
    galley.rect.max.y = galley
        .rows
        .last()
        .map_or(ROW_HEIGHT, |row| row.rect.bottom())
        .max((plan.rows + 1) as f32 * ROW_HEIGHT);
    Arc::new(galley)
}

fn editor_galley(
    ui: &egui::Ui,
    text: &str,
    plan: Option<&PanePlan>,
    cache: &mut Option<LayoutCache>,
    revision: u64,
    side: usize,
) -> Arc<egui::Galley> {
    let key = (
        egui::util::hash(text),
        revision,
        ui.visuals().dark_mode,
        plan.is_some(),
    );
    if cache.as_ref().is_none_or(|cache| cache.key != key) {
        let job = editor_job(ui, text, plan, side);
        let base = ui.fonts(|fonts| fonts.layout_job(job.clone()));
        let galley = plan.map_or_else(|| base.clone(), |plan| align_galley(&base, plan));
        *cache = Some(LayoutCache {
            key,
            job,
            base,
            galley,
        });
    }
    let cache = cache.as_mut().unwrap();
    // Fonts returns a new base when its atlas or scale changes; never retain stale UVs.
    let base = ui.fonts(|fonts| fonts.layout_job(cache.job.clone()));
    if !Arc::ptr_eq(&base, &cache.base) {
        cache.galley = plan.map_or_else(|| base.clone(), |plan| align_galley(&base, plan));
        cache.base = base;
    }
    cache.galley.clone()
}

fn paint_editor(
    ui: &egui::Ui,
    output: &egui::text_edit::TextEditOutput,
    rect: Rect,
    clip: Rect,
    plan: Option<&PanePlan>,
    side: usize,
    decoration: egui::layers::ShapeIdx,
) {
    let palette = design::colors(ui);
    let diff = diff_colors(ui.visuals().dark_mode);
    let painter = ui.painter().with_clip_rect(clip);
    let mut backgrounds = vec![egui::Shape::rect_filled(
        rect,
        0.,
        if plan.is_some() {
            palette.surface_raised
        } else {
            palette.surface
        },
    )];
    let rows = &output.galley.rows;
    let top = rows
        .partition_point(|row| output.galley_pos.y + row.rect.bottom() + ROW_HEIGHT < clip.top());
    let end = rows.partition_point(|row| output.galley_pos.y + row.rect.top() < clip.bottom());
    for (index, row) in rows.iter().enumerate().take(end).skip(top) {
        let style = plan.and_then(|plan| plan.lines.get(index));
        let y = output.galley_pos.y + row.rect.top();
        let row_rect = Rect::from_min_size(
            egui::pos2(rect.left(), y),
            egui::vec2(rect.width(), ROW_HEIGHT),
        );
        let changed = style.is_some_and(|style| style.changed);
        let (color, background) = if changed {
            if side == 0 {
                (diff.added, diff.added_bg)
            } else {
                (diff.deleted, diff.deleted_bg)
            }
        } else {
            (palette.text, palette.surface)
        };
        backgrounds.push(egui::Shape::rect_filled(row_rect, 0., background));
        let code_left = output.text_clip_rect.left().max(rect.left());
        painter.text(
            egui::pos2(code_left - 24., y + 1.),
            egui::Align2::RIGHT_TOP,
            (index + 1).to_string(),
            FontId::monospace(14.),
            palette.muted,
        );
        if changed {
            painter.text(
                egui::pos2(code_left - 18., y + 1.),
                egui::Align2::LEFT_TOP,
                if side == 0 { "+" } else { "−" },
                FontId::monospace(14.),
                color,
            );
        }
        if style.is_some_and(|style| style.missing_newline) {
            let note_y = y + ROW_HEIGHT;
            let note_rect = Rect::from_min_size(
                egui::pos2(rect.left(), note_y),
                egui::vec2(rect.width(), ROW_HEIGHT),
            );
            backgrounds.push(egui::Shape::rect_filled(note_rect, 0., background));
            painter
                .with_clip_rect(output.text_clip_rect.intersect(clip))
                .text(
                    egui::pos2(output.galley_pos.x, note_y + 3.),
                    egui::Align2::LEFT_TOP,
                    NOTE,
                    FontId::monospace(12.),
                    color,
                );
        }
    }
    ui.painter().set(decoration, egui::Shape::Vec(backgrounds));
    painter.rect_stroke(
        rect,
        0.,
        egui::Stroke::new(1_f32, palette.border),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        ctx: &egui::Context,
        app: &mut DevKits,
        events: Vec<egui::Event>,
        width: f32,
    ) -> egui::FullOutput {
        let time = ctx.input(|input| input.time) + 0.1;
        ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 580.),
                )),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| app.show_shell(ctx),
        )
    }
    fn app_with_diff(left: &str, right: &str) -> DevKits {
        let mut app = DevKits {
            tool: Tool::TextDiff,
            ..Default::default()
        };
        app.text_diff.compare = left.into();
        app.text_diff.original = right.into();
        app.text_diff.accept(text_diff::compare(left, right));
        app
    }
    fn sources(
        output: &egui::FullOutput,
        source: &str,
    ) -> Vec<(egui::Pos2, Arc<egui::Galley>, Rect)> {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == source => {
                    Some((text.pos, text.galley.clone(), shape.clip_rect))
                }
                _ => None,
            })
            .collect()
    }
    fn labels(output: &egui::FullOutput, label: &str) -> Vec<egui::Pos2> {
        sources(output, label)
            .into_iter()
            .map(|(position, galley, _)| position + galley.size() / 2.)
            .collect()
    }
    fn click(ctx: &egui::Context, app: &mut DevKits, point: egui::Pos2) -> egui::FullOutput {
        let _ = frame(
            ctx,
            app,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ],
            850.,
        );
        frame(
            ctx,
            app,
            vec![egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
            850.,
        )
    }
    fn cursor_at(ctx: &egui::Context, side: usize, index: usize) {
        let id = editor_id(side);
        ctx.memory_mut(|memory| memory.request_focus(id));
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(index),
            )));
        state.store(ctx, id);
    }
    fn finish(diff: &mut TextDiff, ctx: &egui::Context, now: Instant) {
        for _ in 0..3000 {
            diff.poll_at(ctx, now);
            if !diff.job.busy() && diff.pending.is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("Comparison did not finish");
    }
    fn has_background(shape: &egui::Shape, color: Color32, position: egui::Pos2) -> bool {
        match shape {
            egui::Shape::Rect(rect) => rect.fill == color && rect.rect.contains(position),
            egui::Shape::Vec(shapes) => shapes
                .iter()
                .any(|shape| has_background(shape, color, position)),
            _ => false,
        }
    }

    #[test]
    fn auto_comparison_waits_500ms_after_the_latest_edit_on_either_side() {
        let ctx = egui::Context::default();
        let mut diff = TextDiff::default();
        let now = Instant::now();
        diff.compare = "first".into();
        diff.invalidate_at(now);
        diff.poll_at(&ctx, now + Duration::from_millis(499));
        assert!(!diff.job.busy() && diff.result.is_none());
        diff.original = "latest".into();
        diff.invalidate_at(now + Duration::from_millis(250));
        diff.poll_at(&ctx, now + Duration::from_millis(500));
        assert!(!diff.job.busy());
        diff.poll_at(&ctx, now + Duration::from_millis(749));
        assert!(!diff.job.busy());
        diff.poll_at(&ctx, now + Duration::from_millis(750));
        assert!(diff.job.busy() && diff.pending.is_none());
        finish(&mut diff, &ctx, now + Duration::from_millis(750));
        assert_eq!(
            diff.result.as_ref().unwrap(),
            &text_diff::compare("first", "latest").unwrap()
        );
    }

    #[test]
    fn edits_remain_enabled_while_busy_and_obsolete_results_never_replace_newer_sources() {
        let ctx = egui::Context::default();
        let mut app = app_with_diff("left", "right");
        let _ = frame(&ctx, &mut app, vec![], 850.);
        let (sender, receiver) = std::sync::mpsc::channel();
        let stale = text_diff::compare("obsolete", "old").unwrap();
        app.text_diff.job_revision = Some(app.text_diff.revision);
        let cancel = Arc::new(AtomicBool::new(false));
        app.text_diff.cancel = Some(cancel.clone());
        app.text_diff.job.start(move || {
            receiver.recv().map_err(|e| e.to_string())?;
            Ok(stale)
        });
        cursor_at(&ctx, 0, 4);
        let _ = frame(
            &ctx,
            &mut app,
            vec![egui::Event::Text(" edited".into())],
            850.,
        );
        assert_eq!(app.text_diff.compare, "left edited");
        assert!(cancel.load(Ordering::Relaxed));
        cursor_at(&ctx, 1, 5);
        let _ = frame(
            &ctx,
            &mut app,
            vec![egui::Event::Text(" edited".into())],
            850.,
        );
        assert_eq!(app.text_diff.original, "right edited");
        app.text_diff.replace(0, "latest\r\n".into());
        app.text_diff.replace(1, "latest\r\n".into());
        let due = app.text_diff.pending.unwrap();
        sender.send(()).unwrap();
        for _ in 0..3000 {
            app.text_diff.poll_at(&ctx, due);
            if let Some(result) = &app.text_diff.result {
                assert_eq!((result.added, result.deleted, result.unchanged), (0, 0, 1));
            }
            if !app.text_diff.job.busy() && app.text_diff.pending.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(app.text_diff.result.is_some());
        assert_eq!(app.text_diff.compare, "latest\r\n");
        assert_eq!(app.text_diff.original, "latest\r\n");
    }

    #[test]
    fn clear_cancels_inflight_work_and_keeps_the_two_inputs_empty() {
        let ctx = egui::Context::default();
        let mut diff = TextDiff::default();
        diff.example();
        let (sender, receiver) = std::sync::mpsc::channel();
        diff.job_revision = Some(diff.revision);
        let stale = text_diff::compare(&diff.compare, &diff.original).unwrap();
        diff.job.start(move || {
            receiver.recv().map_err(|e| e.to_string())?;
            Ok(stale)
        });
        diff.clear();
        sender.send(()).unwrap();
        finish(&mut diff, &ctx, Instant::now());
        assert!(diff.compare.is_empty() && diff.original.is_empty());
        assert!(diff.result.as_ref().unwrap().rows.is_empty());
    }

    #[test]
    fn oversized_imports_keep_the_existing_sources_and_comparison() {
        let mut diff = TextDiff::default();
        diff.example();
        diff.accept(text_diff::compare(&diff.compare, &diff.original));
        let originals = (diff.compare.clone(), diff.original.clone());
        diff.replace(0, "x".repeat(text_diff::MAX_TEXT + 1));
        assert_eq!(
            (&diff.compare, &diff.original),
            (&originals.0, &originals.1)
        );
        assert!(diff.result.is_some() && diff.message.contains("2 MiB"));
    }

    #[test]
    fn line_and_character_colors_render_in_both_themes_and_pane_sizes() {
        let left = "port = 3001\nshared\n";
        let right = "port = 3000\nshared\n";
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            for width in [850., 1000.] {
                let ctx = egui::Context::default();
                ctx.set_theme(theme);
                let mut app = app_with_diff(left, right);
                let output = frame(&ctx, &mut app, vec![], width);
                let colors = diff_colors(theme == egui::Theme::Dark);
                let mut positions = Vec::new();
                for (source, mark, color, background, strong) in [
                    (left, "1", colors.added, colors.added_bg, colors.added_mark),
                    (
                        right,
                        "0",
                        colors.deleted,
                        colors.deleted_bg,
                        colors.deleted_mark,
                    ),
                ] {
                    let (position, galley, _) = sources(&output, source).remove(0);
                    let marked: Vec<_> = galley
                        .job
                        .sections
                        .iter()
                        .filter(|section| section.format.background == strong)
                        .map(|section| &galley.job.text[section.byte_range.clone()])
                        .collect();
                    assert_eq!(marked, vec![mark]);
                    assert_eq!(galley.job.sections[0].format.color, color);
                    assert!(output.shapes.iter().any(|shape| has_background(
                        &shape.shape,
                        background,
                        position
                    )));
                    positions.push(position);
                }
                assert!(positions[0].x < positions[1].x);
                assert_eq!(positions[0].y, positions[1].y);
                assert_eq!(labels(&output, "+").len(), 1);
                assert_eq!(labels(&output, "−").len(), 1);
            }
        }
    }

    #[test]
    fn aligned_gaps_preserve_real_cursor_indices_unicode_edits_and_undo() {
        let ctx = egui::Context::default();
        let left = "new\nshared\nleft\r\n";
        let right = "shared\nright\r\n";
        let mut app = app_with_diff(left, right);
        let output = frame(&ctx, &mut app, vec![], 850.);
        let (_, left_galley, _) = sources(&output, left).remove(0);
        let (_, right_galley, _) = sources(&output, right).remove(0);
        assert_eq!(
            left_galley.rows[1].rect.top(),
            right_galley.rows[0].rect.top()
        );
        assert_eq!(left_galley.job.text, left);
        assert_eq!(right_galley.job.text, right);
        cursor_at(&ctx, 1, 0);
        let _ = frame(&ctx, &mut app, vec![egui::Event::Text("ệ🙂".into())], 850.);
        assert_eq!(app.text_diff.original, format!("ệ🙂{right}"));
        assert_eq!(app.text_diff.compare, left);
        let state = egui::TextEdit::load_state(&ctx, editor_id(1)).unwrap();
        assert_eq!(state.cursor.char_range().unwrap().primary.index, 2);
        let _ = frame(
            &ctx,
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
            850.,
        );
        assert_eq!(app.text_diff.original, right);
        assert_eq!(app.text_diff.compare, left);
    }

    #[test]
    fn copy_retains_crlf_and_both_panes_stay_editable_after_comparing_and_navigation() {
        let ctx = egui::Context::default();
        let mut app = app_with_diff("left\r\n", "right\r\n");
        let output = frame(&ctx, &mut app, vec![], 850.);
        let copies = labels(&output, "Copy");
        assert_eq!(copies.len(), 2);
        let output = click(&ctx, &mut app, copies[0]);
        assert!(output.platform_output.commands.iter().any(
            |command| matches!(command, egui::OutputCommand::CopyText(text) if text == "left\r\n")
        ));
        app.tool = Tool::Json;
        let _ = frame(&ctx, &mut app, vec![], 850.);
        app.tool = Tool::TextDiff;
        let _ = frame(&ctx, &mut app, vec![], 850.);
        cursor_at(&ctx, 0, 0);
        let _ = frame(&ctx, &mut app, vec![egui::Event::Text("new ".into())], 850.);
        cursor_at(&ctx, 1, 0);
        let _ = frame(&ctx, &mut app, vec![egui::Event::Text("old ".into())], 850.);
        assert_eq!(app.text_diff.compare, "new left\r\n");
        assert_eq!(app.text_diff.original, "old right\r\n");
    }

    #[test]
    fn final_newline_and_lone_carriage_return_remain_explicit() {
        let ctx = egui::Context::default();
        let mut app = app_with_diff("a\rb", "ab\n");
        let output = frame(&ctx, &mut app, vec![], 850.);
        assert_eq!(labels(&output, NOTE).len(), 1);
        assert_eq!(labels(&output, "Contains \\r").len(), 1);
        assert_eq!(sources(&output, "a\rb")[0].1.job.text, "a\rb");
    }

    #[test]
    fn vertical_scroll_is_shared_and_horizontal_scroll_is_independent() {
        let ctx = egui::Context::default();
        let text = (0..1000)
            .map(|n| format!("row {n}: {}\n", "long ".repeat(40)))
            .collect::<String>();
        let mut app = app_with_diff(&text, &text);
        let output = frame(&ctx, &mut app, vec![], 850.);
        let before = sources(&output, &text);
        assert_eq!(before.len(), 2);
        assert!(before[0].2.right() < before[1].2.left());
        let hover = before[0].0 + egui::vec2(8., 8.);
        let _ = frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::PointerMoved(hover),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(-150., 0.),
                    modifiers: Default::default(),
                },
            ],
            850.,
        );
        let output = frame(&ctx, &mut app, vec![], 850.);
        let horizontal = sources(&output, &text);
        assert!(app.text_diff.horizontal[0] > 0. && app.text_diff.horizontal[1] == 0.);
        assert!(horizontal[0].0.x < before[0].0.x);
        assert_eq!(horizontal[1].0.x, before[1].0.x);
        let _ = frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::PointerMoved(hover),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0., -300.),
                    modifiers: Default::default(),
                },
            ],
            850.,
        );
        let output = frame(&ctx, &mut app, vec![], 850.);
        let vertical = sources(&output, &text);
        assert_eq!(vertical[0].0.y, vertical[1].0.y);
        assert!(vertical[0].0.y < before[0].0.y);
        for (position, galley, clip) in vertical {
            let visible: Vec<_> = galley
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| {
                    position.y + row.rect.bottom() >= clip.top()
                        && position.y + row.rect.top() < clip.bottom()
                })
                .collect();
            assert!(visible[0].0 > 0 && visible.len() < 40);
        }
    }
}
