use super::*;

impl DevKits {
    pub(super) fn window_toolbar(&mut self, ui: &mut egui::Ui) {
        egui::TopBottomPanel::top("app-toolbar").show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button(icons::SIDEBAR)
                    .on_hover_text("Toggle sidebar")
                    .clicked()
                {
                    match self.screen {
                        Screen::Home => self.sidebar_open = !self.sidebar_open,
                        Screen::Settings => {
                            self.settings_sidebar_open = !self.settings_sidebar_open
                        }
                    }
                }
                if ui.checkbox(&mut self.pinned, "Always on top").changed() {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.pinned {
                            egui::WindowLevel::AlwaysOnTop
                        } else {
                            egui::WindowLevel::Normal
                        }));
                }
                ui.separator();
                egui::widgets::global_theme_preference_buttons(ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (icon, label) = match self.screen {
                        Screen::Home => (icons::GEAR, "Settings"),
                        Screen::Settings => (icons::HOUSE, "Home"),
                    };
                    let response = ui.button(icon).on_hover_text(label);
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
                    });
                    if response.clicked() {
                        self.screen = match self.screen {
                            Screen::Home => Screen::Settings,
                            Screen::Settings => Screen::Home,
                        };
                        self.shortcut_edit = None;
                        ui.ctx().request_repaint();
                    }
                });
            });
        });
    }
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
                screen_rect: Some(egui::Rect::from_min_size(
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

    fn text_bounds(output: &egui::FullOutput, label: &str) -> Vec<egui::Rect> {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == label => {
                    Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
                }
                _ => None,
            })
            .collect()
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
            850.,
        );
        let _ = frame(
            ctx,
            app,
            vec![egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
            850.,
        );
        frame(ctx, app, vec![], 850.)
    }

    #[test]
    fn screen_icons_share_the_toolbar_row_and_stay_at_the_right_edge() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            for width in [850., 1000., 1440.] {
                for screen in [Screen::Home, Screen::Settings] {
                    let ctx = egui::Context::default();
                    bootstrap::configure_typography(&ctx);
                    ctx.set_theme(theme);
                    let mut app = DevKits {
                        screen,
                        ..Default::default()
                    };
                    let output = frame(&ctx, &mut app, vec![], width);
                    let icon = if screen == Screen::Home {
                        icons::GEAR
                    } else {
                        icons::HOUSE
                    };
                    let icons = text_bounds(&output, icon);
                    assert_eq!(icons.len(), 1);
                    let icon = icons[0];
                    let pinned = text_bounds(&output, "Always on top")[0];
                    assert!((icon.center().y - pinned.center().y).abs() <= 1.);
                    assert!((4.0..=24.0).contains(&(width - icon.right())));
                    assert!(text_bounds(&output, "Home").is_empty());
                    if screen == Screen::Home {
                        assert!(text_bounds(&output, "Settings").is_empty());
                        assert!(text_bounds(&output, "Keyboard Shortcuts").is_empty());
                    } else {
                        assert!(text_bounds(&output, "Settings")
                            .iter()
                            .all(|rect| rect.top() > icon.bottom()));
                    }
                }
            }
        }
    }

    #[test]
    fn settings_navigation_and_home_restore_the_selected_tool_and_sources() {
        let ctx = egui::Context::default();
        bootstrap::configure_typography(&ctx);
        let mut app = DevKits {
            tool: Tool::Sql,
            search: "SQL".into(),
            ..Default::default()
        };
        app.docs[2].input = "select id from users".into();
        let output = frame(&ctx, &mut app, vec![], 850.);
        let output = click(
            &ctx,
            &mut app,
            text_bounds(&output, icons::GEAR)[0].center(),
        );
        assert_eq!(app.screen, Screen::Settings);
        assert!(app.tool == Tool::Sql);
        assert_eq!(app.docs[2].input, "select id from users");
        let sections = text_bounds(&output, "Keyboard Shortcuts");
        let sidebar_section = sections.iter().find(|rect| rect.right() < 204.).unwrap();
        let heading = sections.iter().find(|rect| rect.left() > 204.).unwrap();
        assert!(heading.top() < text_bounds(&output, "Local processing · No uploads")[0].top());
        assert_eq!(text_bounds(&output, "Change").len(), 3);
        assert!(text_bounds(&output, &app.shortcuts.format_hint()).is_empty());
        for tool in Tool::ALL {
            assert!(text_bounds(&output, tool.title())
                .iter()
                .all(|rect| rect.left() > 204.));
        }
        let output = click(&ctx, &mut app, sidebar_section.center());
        assert_eq!(app.settings_section, SettingsSection::KeyboardShortcuts);
        let output = click(&ctx, &mut app, text_bounds(&output, "Change")[0].center());
        assert_eq!(app.shortcut_edit, Some(0));
        let output = click(
            &ctx,
            &mut app,
            text_bounds(&output, icons::HOUSE)[0].center(),
        );
        assert_eq!(app.screen, Screen::Home);
        assert!(app.tool == Tool::Sql);
        assert_eq!(app.docs[2].input, "select id from users");
        assert_eq!(app.search, "SQL");
        assert!(app.shortcut_edit.is_none());
        assert!(app.sidebar_open);
        assert_eq!(text_bounds(&output, icons::GEAR).len(), 1);
        assert!(text_bounds(&output, "Keyboard Shortcuts").is_empty());
        assert!(text_bounds(&output, "SQL Editor")
            .iter()
            .any(|rect| rect.right() < 204.));
    }

    #[test]
    fn settings_sidebar_is_available_when_home_sidebar_was_closed() {
        let ctx = egui::Context::default();
        bootstrap::configure_typography(&ctx);
        let mut app = DevKits {
            tool: Tool::Regex,
            search: "Regex".into(),
            sidebar_open: false,
            ..Default::default()
        };
        let output = frame(&ctx, &mut app, vec![], 850.);
        let output = click(
            &ctx,
            &mut app,
            text_bounds(&output, icons::GEAR)[0].center(),
        );
        assert!(text_bounds(&output, "Keyboard Shortcuts")
            .iter()
            .any(|rect| rect.right() < 204.));
        let output = click(
            &ctx,
            &mut app,
            text_bounds(&output, icons::SIDEBAR)[0].center(),
        );
        assert!(!app.settings_sidebar_open && !app.sidebar_open);
        let output = click(
            &ctx,
            &mut app,
            text_bounds(&output, icons::HOUSE)[0].center(),
        );
        assert_eq!(app.screen, Screen::Home);
        assert!(!app.sidebar_open);
        assert!(app.tool == Tool::Regex);
        assert_eq!(app.search, "Regex");
        assert!(!text_bounds(&output, icons::GEAR).is_empty());
    }
}
