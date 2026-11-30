use super::{crypto_job::Job, *};
use egui_extras::{Column, TableBuilder};
use self_devkits::business::env_diff::{self, EnvRow, Property, Source};
use std::path::{Path, PathBuf};

struct EnvInput {
    path: PathBuf,
    properties: Vec<Property>,
}

struct LoadedEnv {
    input: EnvInput,
    rows: Vec<EnvRow>,
}

/// Show only the path suffix needed to distinguish the two selected files.
fn file_labels(paths: [Option<&Path>; 2]) -> [Option<String>; 2] {
    let components = paths.map(|path| path.map(|path| path.components().collect::<Vec<_>>()));
    let depth = match (&components[0], &components[1]) {
        (Some(first), Some(second)) => {
            first
                .iter()
                .rev()
                .zip(second.iter().rev())
                .take_while(|(first, second)| first == second)
                .count()
                + 1
        }
        _ => 1,
    };
    components.map(|parts| {
        parts.map(|parts| {
            let start = parts.len().saturating_sub(depth);
            parts
                .into_iter()
                .skip(start)
                .collect::<PathBuf>()
                .to_string_lossy()
                .into_owned()
        })
    })
}

struct WrappedRows {
    widths: [f32; 3],
    font: egui::FontId,
    pixels_per_point: f32,
    heights: Vec<f32>,
}

impl WrappedRows {
    fn height(&self, ctx: &egui::Context, row: &EnvRow) -> f32 {
        ctx.fonts(|fonts| {
            [
                row.source_value(Source::File1),
                row.source_value(Source::File2),
                &row.value,
            ]
            .into_iter()
            .zip(self.widths)
            .map(|(value, width)| {
                fonts
                    .layout(value.into(), self.font.clone(), Color32::WHITE, width)
                    .size()
                    .y
                    + 8.
            })
            .fold(30., f32::max)
        })
    }
}

#[derive(Default)]
pub(in crate::ui) struct EnvDiff {
    files: [Option<EnvInput>; 2],
    rows: Vec<EnvRow>,
    message: String,
    error: bool,
    browse_job: Job<Option<LoadedEnv>>,
    browse_source: Option<Source>,
    discard_browse: bool,
    wrapped_rows: Option<WrappedRows>,
    table_width: f32,
}

impl EnvDiff {
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn preview_files(&mut self, file1: &Path, file2: &Path) {
        self.import(Source::File1, file1);
        self.import(Source::File2, file2);
    }

    fn import(&mut self, source: Source, path: &Path) {
        if source == Source::File2 && self.files[0].is_none() {
            self.message = "Browse file 1 first, then file 2.".into();
            self.error = true;
            return;
        }
        let first = self.files[0]
            .as_ref()
            .map(|file| file.properties.as_slice())
            .unwrap_or_default();
        let result = Self::load(source, path, first);
        self.accept_import(source, result);
    }

    fn load(source: Source, path: &Path, first: &[Property]) -> Result<LoadedEnv, String> {
        let properties =
            business::documents::read_source(path).and_then(|text| env_diff::parse(&text))?;
        let rows = if source == Source::File2 {
            env_diff::reconcile(first, &properties)
        } else {
            Vec::new()
        };
        Ok(LoadedEnv {
            input: EnvInput {
                path: path.into(),
                properties,
            },
            rows,
        })
    }

    fn accept_import(&mut self, source: Source, result: Result<LoadedEnv, String>) {
        match result {
            Ok(loaded) => {
                self.wrapped_rows = None;
                self.files[source.index()] = Some(loaded.input);
                self.rows = loaded.rows;
                if source == Source::File1 {
                    self.files[1] = None;
                }
                self.message.clear();
                self.error = false;
            }
            Err(error) => {
                self.message = format!("Cannot import file {}: {error}", source.index() + 1);
                self.error = true;
            }
        }
    }

    fn start_browse(
        &mut self,
        source: Source,
        picker: impl FnOnce() -> Option<PathBuf> + Send + 'static,
    ) {
        if self.browse_job.busy() {
            return;
        }
        if source == Source::File2 && self.files[0].is_none() {
            self.message = "Browse file 1 first, then file 2.".into();
            self.error = true;
            return;
        }
        let first = if source == Source::File2 {
            self.files[0]
                .as_ref()
                .map(|file| file.properties.clone())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        self.browse_source = Some(source);
        self.discard_browse = false;
        self.message.clear();
        self.error = false;
        self.browse_job.start(move || {
            picker()
                .map(|path| Self::load(source, &path, &first))
                .transpose()
        });
    }

    fn poll_browse(&mut self, ctx: &egui::Context) {
        if let Some(result) = self.browse_job.poll(ctx) {
            let source = self.browse_source.take();
            if std::mem::take(&mut self.discard_browse) {
                return;
            }
            if let Some(source) = source {
                match result {
                    Ok(Some(loaded)) => self.accept_import(source, Ok(loaded)),
                    Ok(None) => {} // Canceling the picker keeps the current comparison.
                    Err(error) => self.accept_import(source, Err(error)),
                }
            }
        }
    }

    fn clear(&mut self) {
        self.wrapped_rows = None;
        self.files = Default::default();
        self.rows.clear();
        self.message.clear();
        self.error = false;
        // Keep tracking the worker so a slow picker cannot open duplicate dialogs.
        self.discard_browse = true;
    }

    fn drop_source(&self, file_count: usize) -> Source {
        if file_count == 1 && self.files[0].is_some() && self.files[1].is_none() {
            Source::File2
        } else {
            Source::File1
        }
    }

    fn handle_file_drop(&mut self, ctx: &egui::Context) {
        let files = ctx.input_mut(|input| std::mem::take(&mut input.raw.dropped_files));
        if files.is_empty() {
            return;
        }
        if files.len() > 2 {
            self.message =
                "Drop at most two files at a time. The current comparison was kept.".into();
            self.error = true;
            return;
        }
        let mut source = self.drop_source(files.len());
        for file in files {
            let Some(path) = file.path else {
                self.message = "Cannot import dropped file: no local file path.".into();
                self.error = true;
                return;
            };
            self.import(source, &path);
            if self.error {
                return;
            }
            // A dropped file replaces any selection still pending in the native picker.
            self.discard_browse = true;
            source = Source::File2;
        }
    }

    pub(in crate::ui) fn toolbar(&mut self, ui: &mut egui::Ui) {
        self.poll_browse(ui.ctx());
        self.handle_file_drop(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            ui.strong("Env Diff");
            for source in [Source::File1, Source::File2] {
                let number = source.index() + 1;
                if ui
                    .add_enabled(
                        !self.browse_job.busy() && (source == Source::File1 || self.files[0].is_some()),
                        egui::Button::new(format!("Browse file {number}")),
                    )
                    .on_hover_text("Select a UTF-8 .env or properties file. Hidden files can be shown in the file picker.")
                    .clicked()
                {
                    self.start_browse(source, move || desktop::open_env(number));
                    ui.ctx().request_repaint();
                }
            }
            if ui
                .add_enabled(self.files[1].is_some(), egui::Button::new("Copy env"))
                .clicked()
            {
                ui.ctx().copy_text(env_diff::serialize(&self.rows));
                self.message = "Env copied to clipboard.".into();
                self.error = false;
            }
            if ui
                .add_enabled(self.files[0].is_some() || self.browse_job.busy(), egui::Button::new("Clear"))
                .clicked()
            {
                self.clear();
            }
        });
    }

    pub(in crate::ui) fn ui(&mut self, ui: &mut egui::Ui) {
        if let Some(source) = self.browse_source {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(if self.discard_browse {
                    "Waiting for the previous file chooser / import to finish…".into()
                } else {
                    format!("Selecting / loading file {}…", source.index() + 1)
                });
            });
        }
        let hovered = ui.input(|input| input.raw.hovered_files.len());
        if hovered > 0 {
            let hint = if hovered > 2 {
                "Drop at most two files at a time."
            } else if hovered == 2 {
                "Release to load File 1, then File 2."
            } else if self.drop_source(hovered) == Source::File2 {
                "Release to load File 2."
            } else {
                "Release to load File 1."
            };
            design::notice(ui, design::colors(ui).info, hint);
        }
        let names = file_labels(
            self.files
                .each_ref()
                .map(|file| file.as_ref().map(|file| file.path.as_path())),
        );
        for (index, file) in self.files.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.strong(format!("File {}:", index + 1));
                if let Some(file) = file {
                    ui.add(egui::Label::new(names[index].as_deref().unwrap_or_default()).wrap())
                        .on_hover_text(file.path.display().to_string());
                } else {
                    ui.weak("No file selected");
                }
            });
        }
        ui.add_space(8.);
        design::notice(
            ui,
            if self.error {
                design::colors(ui).danger
            } else {
                design::colors(ui).success
            },
            &self.message,
        );
        if self.files[1].is_none() {
            ui.label(if self.files[0].is_none() {
                "Drop files here or browse file 1, then file 2 to compare key=value properties."
            } else {
                "File 1 is ready. Drop or browse file 2 to compare."
            });
            return;
        }
        ui.label("Choose a source value or edit Result. File 1 is selected by default.");
        ui.weak("Copy env skips empty / null results. Values wrap to fit each column.");
        if self.rows.is_empty() {
            ui.weak("No properties found in either file.");
        }
        ui.add_space(8.);
        let mut changed = false;
        let available_width = ui.available_width();
        let key_width = (available_width * 0.22).max(100.);
        let resize_columns = self.table_width != available_width;
        self.table_width = available_width;
        let ctx = ui.ctx().clone();
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let radio_padding = ui.spacing().icon_width + ui.spacing().icon_spacing;
        ui.scope(|ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            let table = TableBuilder::new(ui)
                .id_salt("env-diff-table")
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(key_width).at_least(100.).clip(true))
                .columns(Column::remainder().at_least(100.).clip(true), 3)
                .min_scrolled_height(0.)
                .auto_shrink([false, false]);
            if resize_columns {
                // Keep every value column visible when the window or sidebar changes width.
                table.reset();
            }
            table
                .header(26., |mut header| {
                    for title in ["Key", "File 1", "File 2", "Result"] {
                        header.col(|ui| {
                            ui.strong(title);
                        });
                    }
                })
                .body(|body| {
                    let widths = [
                        (body.widths()[1] - radio_padding).max(1.),
                        (body.widths()[2] - radio_padding).max(1.),
                        (body.widths()[3] - 8.).max(24.),
                    ];
                    let layout = self.wrapped_rows.get_or_insert_with(|| WrappedRows {
                        widths,
                        font: font.clone(),
                        pixels_per_point: ctx.pixels_per_point(),
                        heights: Vec::new(),
                    });
                    if layout.widths != widths
                        || layout.font != font
                        || layout.pixels_per_point != ctx.pixels_per_point()
                    {
                        layout.widths = widths;
                        layout.font = font.clone();
                        layout.pixels_per_point = ctx.pixels_per_point();
                        layout.heights.clear();
                    }
                    if layout.heights.len() != self.rows.len() {
                        layout.heights = self
                            .rows
                            .iter()
                            .map(|row| layout.height(&ctx, row))
                            .collect();
                    }
                    let mut changed_rows = Vec::new();
                    body.heterogeneous_rows(layout.heights.iter().copied(), |mut table_row| {
                        let index = table_row.index();
                        let row = &mut self.rows[index];
                        let mut row_changed = false;
                        table_row.col(|ui| {
                            ui.add(
                                egui::Label::new(egui::RichText::new(&row.key).monospace())
                                    .truncate(),
                            )
                            .on_hover_text(&row.key);
                        });
                        for source in [Source::File1, Source::File2] {
                            table_row.col(|ui| {
                                // Clipped table cells default to truncation; source values must wrap.
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                let value = row.source_value(source);
                                let hint = if row.values[source.index()].is_none() {
                                    "Key is absent; selecting this cell sets an empty value."
                                } else if value.is_empty() {
                                    "Empty value"
                                } else {
                                    value
                                };
                                if ui
                                    .radio(
                                        row.selected == source,
                                        egui::RichText::new(value).font(font.clone()),
                                    )
                                    .on_hover_text(hint)
                                    .clicked()
                                {
                                    row.select(source);
                                    row_changed = true;
                                }
                            });
                        }
                        table_row.col(|ui| {
                            if ui
                                .add(
                                    egui::TextEdit::multiline(&mut row.value)
                                        .id(egui::Id::new(("env-diff-result", &row.key)))
                                        .font(font.clone())
                                        .desired_rows(1)
                                        .return_key(None)
                                        .margin(egui::Margin::symmetric(4, 2))
                                        .desired_width(f32::INFINITY),
                                )
                                .changed()
                            {
                                // Wrapping is visual: every env value remains one logical line.
                                row.value.retain(|ch| !matches!(ch, '\n' | '\r' | '\0'));
                                row_changed = true;
                            }
                        });
                        if row_changed {
                            changed_rows.push(index);
                        }
                    });
                    for index in changed_rows {
                        layout.heights[index] = layout.height(&ctx, &self.rows[index]);
                        changed = true;
                    }
                });
        });
        if changed {
            ctx.request_repaint();
            self.message.clear();
            self.error = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };

    #[test]
    fn file_names_include_only_enough_parent_directories_to_disambiguate() {
        for (first, second, expected_first, expected_second) in [
            ("ABC/first.env", "XYZ/second.env", "first.env", "second.env"),
            ("ABC/.env", "XYZ/.env", "ABC/.env", "XYZ/.env"),
            (
                "ABC/local/.env",
                "XYZ/local/.env",
                "ABC/local/.env",
                "XYZ/local/.env",
            ),
            (
                "shared/ABC/config/local/.env",
                "shared/XYZ/config/local/.env",
                "ABC/config/local/.env",
                "XYZ/config/local/.env",
            ),
            (".env", "ABC/.env", ".env", "ABC/.env"),
            (
                "ABC/local/.env",
                "ABC/local/.env",
                "ABC/local/.env",
                "ABC/local/.env",
            ),
        ] {
            let names = file_labels([Some(Path::new(first)), Some(Path::new(second))]);
            assert_eq!(
                names.map(|name| name.map(PathBuf::from)),
                [
                    Some(PathBuf::from(expected_first)),
                    Some(PathBuf::from(expected_second))
                ]
            );
        }
        assert_eq!(
            file_labels([Some(Path::new("ABC/local/.env")), None]),
            [Some(".env".into()), None]
        );
        assert_eq!(
            file_labels([None, Some(Path::new("XYZ/local/.env"))]),
            [None, Some(".env".into())]
        );
        assert_eq!(file_labels([None, None]), [None, None]);
    }

    #[cfg(windows)]
    #[test]
    fn matching_windows_paths_include_the_drive_when_needed() {
        let names = file_labels([
            Some(Path::new(r"C:\local\.env")),
            Some(Path::new(r"D:\local\.env")),
        ]);
        assert_eq!(
            names,
            [Some(r"C:\local\.env".into()), Some(r"D:\local\.env".into())]
        );
    }

    fn finish_browse(diff: &mut EnvDiff, ctx: &egui::Context) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while diff.browse_job.busy() && Instant::now() < deadline {
            diff.poll_browse(ctx);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!diff.browse_job.busy(), "Background browse did not finish");
    }

    fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let directory = tempfile::tempdir().unwrap();
        let first = directory.path().join(".env.local");
        let second = directory.path().join("production.properties");
        self_devkits::adapter::files::write(
            &first,
            "HOST=localhost\nLEFT=left\nTOKEN=a=b==\nEMPTY=",
        )
        .unwrap();
        self_devkits::adapter::files::write(&second, "HOST=production\nTOKEN=second\nRIGHT=right")
            .unwrap();
        (directory, first, second)
    }

    #[test]
    fn sequential_imports_are_transactional_and_reimport_resets_the_comparison() {
        let (_directory, first, second) = fixture();
        let mut diff = EnvDiff::default();
        diff.import(Source::File2, &second);
        assert!(diff.error && diff.files[1].is_none());
        diff.import(Source::File1, &first);
        assert!(!diff.error && diff.files[0].is_some() && diff.files[1].is_none());
        diff.import(Source::File2, &second);
        assert_eq!(diff.rows.len(), 5);
        diff.rows[0].value = "edited".into();
        let previous = diff.rows.clone();
        let invalid = first.with_file_name("invalid.env");
        for bytes in [
            b"=invalid".as_slice(),
            &[0xff],
            &vec![b'x'; business::documents::MAX_INPUT + 1],
        ] {
            self_devkits::adapter::files::write(&invalid, bytes).unwrap();
            for source in [Source::File1, Source::File2] {
                diff.import(source, &invalid);
                assert!(diff.error);
                assert_eq!(diff.rows, previous);
                assert_eq!(diff.files[0].as_ref().unwrap().path, first);
                assert_eq!(diff.files[1].as_ref().unwrap().path, second);
            }
        }
        diff.import(Source::File2, &first.with_file_name("missing.env"));
        assert!(diff.error);
        assert_eq!(diff.rows, previous);
        diff.import(Source::File1, &second);
        assert!(!diff.error && diff.rows.is_empty() && diff.files[1].is_none());
        diff.import(Source::File2, &first);
        assert_eq!(diff.rows[0].value, "production");
    }

    fn frame(ctx: &egui::Context, app: &mut DevKits, events: Vec<egui::Event>) -> egui::FullOutput {
        raw_frame(
            ctx,
            app,
            egui::RawInput {
                events,
                ..Default::default()
            },
        )
    }

    fn raw_frame(
        ctx: &egui::Context,
        app: &mut DevKits,
        input: egui::RawInput,
    ) -> egui::FullOutput {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(850., 580.),
                )),
                ..input
            },
            |ctx| app.show_shell(ctx),
        )
    }

    fn drop_files(ctx: &egui::Context, app: &mut DevKits, paths: &[&Path]) -> egui::FullOutput {
        raw_frame(
            ctx,
            app,
            egui::RawInput {
                dropped_files: paths
                    .iter()
                    .map(|path| egui::DroppedFile {
                        path: Some(path.to_path_buf()),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
        )
    }

    #[test]
    fn slow_browse_keeps_ui_responsive_and_cancel_preserves_edits() {
        let (_directory, first, second) = fixture();
        let ctx = egui::Context::default();
        let mut app = DevKits {
            tool: Tool::EnvDiff,
            ..Default::default()
        };
        app.env_diff.import(Source::File1, &first);
        app.env_diff.import(Source::File2, &second);
        app.env_diff.rows[0].value = "edited".into();
        let previous = app.env_diff.rows.clone();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        app.env_diff.start_browse(Source::File1, move || {
            entered_tx.send(std::thread::current().id()).unwrap();
            release_rx.recv().unwrap();
            None
        });
        assert_ne!(
            entered_rx.recv_timeout(Duration::from_secs(1)).unwrap(),
            std::thread::current().id()
        );
        assert!(app.env_diff.browse_job.busy());
        // A duplicate click must not open another native picker.
        app.env_diff
            .start_browse(Source::File2, || panic!("Duplicate picker"));
        let output = frame(&ctx, &mut app, vec![]);
        label(&output, "Selecting / loading file 1…");
        let copied = click(&ctx, &mut app, label(&output, "Copy env"));
        assert!(copied
            .platform_output
            .commands
            .iter()
            .any(|command| matches!(command,
                egui::OutputCommand::CopyText(text) if text == "HOST=edited\nLEFT=left\nTOKEN=a=b=="
            )));
        assert!(app.env_diff.browse_job.busy());
        release_tx.send(()).unwrap();
        finish_browse(&mut app.env_diff, &ctx);
        assert_eq!(app.env_diff.rows, previous);
        assert_eq!(app.env_diff.files[0].as_ref().unwrap().path, first);
        assert_eq!(app.env_diff.files[1].as_ref().unwrap().path, second);
    }

    #[test]
    fn browse_imports_and_compares_in_background_and_keeps_results_on_error() {
        let (_directory, first, second) = fixture();
        let ctx = egui::Context::default();
        let mut diff = EnvDiff::default();
        let path = first.clone();
        diff.start_browse(Source::File1, move || Some(path));
        finish_browse(&mut diff, &ctx);
        assert_eq!(diff.files[0].as_ref().unwrap().path, first);
        assert!(diff.files[1].is_none());
        let path = second.clone();
        diff.start_browse(Source::File2, move || Some(path));
        finish_browse(&mut diff, &ctx);
        assert_eq!(diff.files[1].as_ref().unwrap().path, second);
        assert_eq!(diff.rows.len(), 5);
        assert_eq!(diff.rows[0].value, "localhost");
        let previous = diff.rows.clone();
        let missing = first.with_file_name("missing.env");
        diff.start_browse(Source::File2, move || Some(missing));
        finish_browse(&mut diff, &ctx);
        assert!(diff.error);
        assert_eq!(diff.rows, previous);
        assert_eq!(diff.files[1].as_ref().unwrap().path, second);
    }

    #[test]
    fn late_browse_result_cannot_restore_cleared_or_dropped_data() {
        let (_directory, first, second) = fixture();
        for clear in [true, false] {
            let ctx = egui::Context::default();
            let mut app = DevKits {
                tool: Tool::EnvDiff,
                ..Default::default()
            };
            app.env_diff.import(Source::File1, &first);
            app.env_diff.import(Source::File2, &second);
            let (entered_tx, entered_rx) = mpsc::channel();
            let (release_tx, release_rx) = mpsc::channel();
            let stale = second.clone();
            app.env_diff.start_browse(Source::File1, move || {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                Some(stale)
            });
            entered_rx.recv_timeout(Duration::from_secs(1)).unwrap();
            if clear {
                let output = frame(&ctx, &mut app, vec![]);
                let _ = click(&ctx, &mut app, label(&output, "Clear"));
            } else {
                let _ = drop_files(&ctx, &mut app, &[&first, &second]);
                app.env_diff.rows[0].value = "keep dropped data".into();
            }
            let previous = app.env_diff.rows.clone();
            release_tx.send(()).unwrap();
            finish_browse(&mut app.env_diff, &ctx);
            assert_eq!(app.env_diff.rows, previous);
            if clear {
                assert!(app.env_diff.files.iter().all(Option::is_none));
            } else {
                assert_eq!(app.env_diff.files[0].as_ref().unwrap().path, first);
                assert_eq!(app.env_diff.files[1].as_ref().unwrap().path, second);
            }
        }
    }

    #[test]
    fn drops_fill_file1_then_file2_once_and_copy_the_comparison() {
        let (_directory, first, second) = fixture();
        let ctx = egui::Context::default();
        let mut app = DevKits {
            tool: Tool::EnvDiff,
            ..Default::default()
        };
        let _ = drop_files(&ctx, &mut app, &[&first]);
        assert_eq!(app.env_diff.files[0].as_ref().unwrap().path, first);
        assert!(app.env_diff.files[1].is_none() && app.env_diff.rows.is_empty());
        let _ = frame(&ctx, &mut app, vec![]);
        assert!(app.env_diff.files[1].is_none());
        let output = drop_files(&ctx, &mut app, &[&second]);
        assert_eq!(app.env_diff.files[1].as_ref().unwrap().path, second);
        assert_eq!(app.env_diff.rows.len(), 5);
        let copied = click(&ctx, &mut app, label(&output, "Copy env"));
        assert!(copied.platform_output.commands.iter().any(|command| matches!(command,
            egui::OutputCommand::CopyText(text) if text == "HOST=localhost\nLEFT=left\nTOKEN=a=b=="
        )));
        app.env_diff.rows[0].value = "edited".into();
        let _ = frame(&ctx, &mut app, vec![]);
        assert_eq!(app.env_diff.rows[0].value, "edited");
    }

    #[test]
    fn two_file_drops_keep_event_order_and_new_drops_restart_from_file1() {
        let (_directory, first, second) = fixture();
        let ctx = egui::Context::default();
        let mut app = DevKits {
            tool: Tool::EnvDiff,
            ..Default::default()
        };
        let _ = drop_files(&ctx, &mut app, &[&second, &first]);
        assert_eq!(app.env_diff.files[0].as_ref().unwrap().path, second);
        assert_eq!(app.env_diff.files[1].as_ref().unwrap().path, first);
        assert_eq!(app.env_diff.rows[0].value, "production");
        let _ = drop_files(&ctx, &mut app, &[&first]);
        assert_eq!(app.env_diff.files[0].as_ref().unwrap().path, first);
        assert!(app.env_diff.files[1].is_none() && app.env_diff.rows.is_empty());
        // A pair dropped over a partially loaded comparison starts a fresh pair.
        let _ = drop_files(&ctx, &mut app, &[&second, &first]);
        assert_eq!(app.env_diff.files[0].as_ref().unwrap().path, second);
        assert_eq!(app.env_diff.files[1].as_ref().unwrap().path, first);
        assert_eq!(app.env_diff.rows[0].value, "production");
    }

    #[test]
    fn invalid_drops_do_not_advance_slots_or_discard_the_current_comparison() {
        let (_directory, first, second) = fixture();
        let invalid = first.with_file_name("invalid.env");
        self_devkits::adapter::files::write(&invalid, "=invalid").unwrap();
        let ctx = egui::Context::default();
        let mut app = DevKits {
            tool: Tool::EnvDiff,
            ..Default::default()
        };
        let _ = drop_files(&ctx, &mut app, &[&invalid, &second]);
        assert!(app.env_diff.error && app.env_diff.files.iter().all(Option::is_none));
        let _ = drop_files(&ctx, &mut app, &[&first]);
        let _ = drop_files(&ctx, &mut app, &[&invalid]);
        assert!(app.env_diff.error && app.env_diff.files[1].is_none());
        assert_eq!(app.env_diff.files[0].as_ref().unwrap().path, first);
        let _ = drop_files(&ctx, &mut app, &[&second]);
        assert!(!app.env_diff.error);
        app.env_diff.rows[0].value = "edited".into();
        let previous = app.env_diff.rows.clone();
        for paths in [
            vec![invalid.as_path(), first.as_path()],
            vec![first.as_path(), second.as_path(), first.as_path()],
        ] {
            let _ = drop_files(&ctx, &mut app, &paths);
            assert!(app.env_diff.error);
            assert_eq!(app.env_diff.rows, previous);
            assert_eq!(app.env_diff.files[0].as_ref().unwrap().path, first);
            assert_eq!(app.env_diff.files[1].as_ref().unwrap().path, second);
        }
        let _ = raw_frame(
            &ctx,
            &mut app,
            egui::RawInput {
                dropped_files: vec![egui::DroppedFile::default()],
                ..Default::default()
            },
        );
        assert!(app.env_diff.error);
        assert_eq!(app.env_diff.rows, previous);
    }

    #[test]
    fn hovering_shows_the_next_slot_and_drops_only_apply_on_env_diff() {
        let (_directory, first, second) = fixture();
        let ctx = egui::Context::default();
        let mut app = DevKits {
            tool: Tool::EnvDiff,
            ..Default::default()
        };
        let hover = egui::RawInput {
            hovered_files: vec![egui::HoveredFile {
                path: Some(first.clone()),
                ..Default::default()
            }],
            ..Default::default()
        };
        let output = raw_frame(&ctx, &mut app, hover.clone());
        label(&output, "Release to load File 1.");
        assert!(app.env_diff.files.iter().all(Option::is_none));
        app.env_diff.import(Source::File1, &first);
        let output = raw_frame(&ctx, &mut app, hover);
        label(&output, "Release to load File 2.");
        app.tool = Tool::Json;
        let _ = drop_files(&ctx, &mut app, &[&second]);
        app.tool = Tool::EnvDiff;
        app.screen = Screen::Settings;
        let _ = drop_files(&ctx, &mut app, &[&second]);
        app.screen = Screen::Home;
        let _ = frame(&ctx, &mut app, vec![]);
        assert_eq!(app.env_diff.files[0].as_ref().unwrap().path, first);
        assert!(app.env_diff.files[1].is_none());
    }

    fn label(output: &egui::FullOutput, text: &str) -> egui::Pos2 {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(label) if label.galley.job.text == text => {
                    Some(label.pos + label.galley.size() / 2.)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing label {text:?}"))
    }

    #[test]
    fn file_headers_render_distinct_path_suffixes_for_matching_names() {
        let (_directory, first, second) = fixture();
        let ctx = egui::Context::default();
        let mut app = DevKits {
            tool: Tool::EnvDiff,
            ..Default::default()
        };
        app.env_diff.import(Source::File1, &first);
        app.env_diff.import(Source::File2, &second);
        app.env_diff.files[0].as_mut().unwrap().path = PathBuf::from("shared/ABC/local/.env");
        app.env_diff.files[1].as_mut().unwrap().path = PathBuf::from("shared/XYZ/local/.env");
        let output = frame(&ctx, &mut app, vec![]);
        for name in ["ABC/local/.env", "XYZ/local/.env"] {
            let name = Path::new(name)
                .components()
                .collect::<PathBuf>()
                .to_string_lossy()
                .into_owned();
            label(&output, &name);
        }
    }

    fn click(ctx: &egui::Context, app: &mut DevKits, position: egui::Pos2) -> egui::FullOutput {
        let _ = frame(
            ctx,
            app,
            vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ],
        );
        frame(
            ctx,
            app,
            vec![egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        )
    }

    #[test]
    fn copy_env_omits_empty_and_null_edits_but_keeps_zero_and_false() {
        let (_directory, first, second) = fixture();
        let ctx = egui::Context::default();
        let mut app = DevKits {
            tool: Tool::EnvDiff,
            ..Default::default()
        };
        app.env_diff.import(Source::File1, &first);
        app.env_diff.import(Source::File2, &second);
        app.env_diff.rows[0].value = " NULL ".into();
        app.env_diff.rows[1].value = "0".into();
        app.env_diff.rows[2].value = "false".into();
        let output = frame(&ctx, &mut app, vec![]);
        let copied = click(&ctx, &mut app, label(&output, "Copy env"));
        assert!(copied
            .platform_output
            .commands
            .iter()
            .any(|command| matches!(command,
                egui::OutputCommand::CopyText(text) if text == "LEFT=0\nTOKEN=false"
            )));
        for row in &mut app.env_diff.rows {
            row.value.clear();
        }
        let output = frame(&ctx, &mut app, vec![]);
        let copied = click(&ctx, &mut app, label(&output, "Copy env"));
        assert!(copied
            .platform_output
            .commands
            .iter()
            .any(|command| matches!(command,
                egui::OutputCommand::CopyText(text) if text.is_empty()
            )));
    }

    #[test]
    fn values_wrap_without_clipping_or_changing_data_after_resize_and_editing() {
        let (_directory, first, second) = fixture();
        let left = "File one has a long value with Tiếng Việt and several words that must wrap within its column.";
        let right = "https://example.com/api/configuration/abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ?token=abc==";
        let custom = "Custom result with spaces and Unicode Tiếng Việt that must remain exactly unchanged in the clipboard.";
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            bootstrap::configure_typography(&ctx);
            ctx.set_theme(theme);
            let mut app = DevKits {
                tool: Tool::EnvDiff,
                ..Default::default()
            };
            app.env_diff.import(Source::File1, &first);
            app.env_diff.import(Source::File2, &second);
            app.env_diff.rows[0].values = [Some(left.into()), Some(right.into())];
            app.env_diff.rows[0].value = custom.into();
            let render = |app: &mut DevKits, width| {
                ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 580.),
                        )),
                        ..Default::default()
                    },
                    |ctx| app.show_shell(ctx),
                )
            };
            let text_bounds = |output: &egui::FullOutput, value: &str| {
                output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.job.text == value => {
                            assert!(text.galley.rows.len() > 1, "Value did not wrap: {value}");
                            let bounds = egui::Rect::from_min_size(text.pos, text.galley.size());
                            assert!(
                                shape.clip_rect.expand(2.).contains_rect(bounds),
                                "Clipped wrapped value: {value}: {bounds:?} vs {:?}",
                                shape.clip_rect
                            );
                            Some(bounds)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("Missing wrapped value: {value}"))
            };
            let mut heights = Vec::new();
            for width in [850., 1100.] {
                let output = render(&mut app, width);
                let bottom = [left, right, custom]
                    .into_iter()
                    .map(|value| text_bounds(&output, value).bottom())
                    .fold(0., f32::max);
                assert!(
                    label(&output, "LEFT").y > bottom,
                    "Wrapped values overlapped the next row"
                );
                heights.push(app.env_diff.wrapped_rows.as_ref().unwrap().heights[0]);
            }
            assert!(
                heights[0] > heights[1],
                "Row height did not follow the resized column widths"
            );
            let _ = render(&mut app, 850.);
            let before = app.env_diff.wrapped_rows.as_ref().unwrap().heights[0];
            let id = egui::Id::new(("env-diff-result", "HOST"));
            ctx.memory_mut(|memory| memory.request_focus(id));
            let mut state = egui::TextEdit::load_state(&ctx, id).unwrap();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(custom.chars().count()),
                )));
            state.store(&ctx, id);
            let suffix = " More words added while editing to extend the Result onto additional visual lines.";
            let _ = frame(&ctx, &mut app, vec![egui::Event::Text(suffix.into())]);
            let output = frame(&ctx, &mut app, vec![]);
            let edited = format!("{custom}{suffix}");
            text_bounds(&output, &edited);
            assert_eq!(app.env_diff.rows[0].value, edited);
            assert!(app.env_diff.wrapped_rows.as_ref().unwrap().heights[0] > before);
            let _ = frame(
                &ctx,
                &mut app,
                vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
            );
            assert_eq!(app.env_diff.rows[0].value, edited);
            let copied = click(&ctx, &mut app, label(&output, "Copy env"));
            let expected = format!("HOST={edited}\nLEFT=left\nTOKEN=a=b==");
            assert!(copied
                .platform_output
                .commands
                .iter()
                .any(|command| matches!(command,
                    egui::OutputCommand::CopyText(text) if text == &expected
                )));
        }
    }

    #[test]
    fn screen_selects_edits_copies_and_retains_results_across_navigation() {
        let (_directory, first, second) = fixture();
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            bootstrap::configure_typography(&ctx);
            ctx.set_theme(theme);
            let mut app = DevKits {
                tool: Tool::EnvDiff,
                ..Default::default()
            };
            app.env_diff.import(Source::File1, &first);
            app.env_diff.import(Source::File2, &second);
            let output = frame(&ctx, &mut app, vec![]);
            for title in ["Key", "File 1", "File 2", "Result"] {
                label(&output, title);
            }
            let output = click(&ctx, &mut app, label(&output, "production"));
            assert_eq!(app.env_diff.rows[0].selected, Source::File2);
            assert_eq!(app.env_diff.rows[0].value, "production");
            let _ = click(&ctx, &mut app, label(&output, "right"));
            assert_eq!(app.env_diff.rows[4].value, "right");
            // Focus the actual Result widget and type a custom suffix.
            let id = egui::Id::new(("env-diff-result", "TOKEN"));
            ctx.memory_mut(|memory| memory.request_focus(id));
            let mut state = egui::TextEdit::load_state(&ctx, id).unwrap();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(5),
                )));
            state.store(&ctx, id);
            let _ = frame(&ctx, &mut app, vec![egui::Event::Text("custom".into())]);
            assert_eq!(app.env_diff.rows[2].value, "a=b==custom");
            let output = frame(&ctx, &mut app, vec![egui::Event::Paste("\r\n".into())]);
            assert_eq!(app.env_diff.rows[2].value, "a=b==custom");
            app.tool = Tool::Json;
            let _ = frame(&ctx, &mut app, vec![]);
            app.tool = Tool::EnvDiff;
            let _ = frame(&ctx, &mut app, vec![]);
            let copied = click(&ctx, &mut app, label(&output, "Copy env"));
            assert!(copied.platform_output.commands.iter().any(|command| matches!(command,
                egui::OutputCommand::CopyText(text) if text == "HOST=production\nLEFT=left\nTOKEN=a=b==custom\nRIGHT=right"
            )));
            let output = frame(&ctx, &mut app, vec![]);
            let _ = click(&ctx, &mut app, label(&output, "Clear"));
            assert!(app.env_diff.files.iter().all(Option::is_none));
            assert!(app.env_diff.rows.is_empty());
        }
    }
}
