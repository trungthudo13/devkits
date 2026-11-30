use super::*;

const LABELS: [&str; 3] = ["Toggle word wrap", "Format", "Format (alternate)"];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Binding {
    key: egui::Key,
    ctrl: bool,
    alt: bool,
    shift: bool,
    mac_cmd: bool,
}
impl Binding {
    fn from_event(key: egui::Key, m: egui::Modifiers) -> Self {
        Self {
            key,
            ctrl: m.ctrl,
            alt: m.alt,
            shift: m.shift,
            mac_cmd: m.mac_cmd,
        }
    }
    fn label(self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.mac_cmd {
            parts.push("Cmd");
        }
        parts.push(self.key.name());
        parts.join("+")
    }
    fn parse(text: &str) -> Option<Self> {
        let mut parts: Vec<_> = text.split('+').collect();
        let key = egui::Key::from_name(parts.pop()?)?;
        if parts
            .iter()
            .any(|p| !["Ctrl", "Alt", "Shift", "Cmd"].contains(p))
        {
            return None;
        }
        Some(Self {
            key,
            ctrl: parts.contains(&"Ctrl"),
            alt: parts.contains(&"Alt"),
            shift: parts.contains(&"Shift"),
            mac_cmd: parts.contains(&"Cmd"),
        })
    }
}

pub(super) struct Shortcuts([Binding; 3]);
impl Default for Shortcuts {
    fn default() -> Self {
        Self([
            Binding::parse("Alt+Z").unwrap(),
            Binding::parse("Alt+Shift+F").unwrap(),
            Binding::parse(if cfg!(target_os = "macos") {
                "Cmd+Enter"
            } else {
                "Ctrl+Enter"
            })
            .unwrap(),
        ])
    }
}
impl Shortcuts {
    pub fn load() -> Self {
        self_devkits::adapter::settings::load_shortcuts()
            .and_then(|s| Self::decode(&s))
            .unwrap_or_default()
    }
    fn decode(text: &str) -> Option<Self> {
        let labels: [String; 3] = serde_json::from_str(text).ok()?;
        let bindings = [
            Binding::parse(&labels[0])?,
            Binding::parse(&labels[1])?,
            Binding::parse(&labels[2])?,
        ];
        if bindings
            .iter()
            .enumerate()
            .any(|(i, b)| bindings[..i].contains(b))
        {
            return None;
        }
        Some(Self(bindings))
    }
    fn save(&self) -> Result<(), String> {
        let data =
            serde_json::to_string_pretty(&self.0.map(Binding::label)).map_err(|e| e.to_string())?;
        self_devkits::adapter::settings::save_shortcuts(&data)
    }
    pub fn format_hint(&self) -> String {
        format!("{} / {} to format", self.0[1].label(), self.0[2].label())
    }
}
impl DevKits {
    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.screen != Screen::Home || self.tool.lang().is_none() {
            return;
        }
        let mut actions = [false; 3];
        ctx.input_mut(|input| {
            // Backends can emit Text as well as Key for Alt combinations.
            // Consume the text belonging to a handled press before TextEdit sees it.
            let mut shortcut_text = false;
            input.events.retain(|event| {
                if let egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat,
                    ..
                } = event
                {
                    shortcut_text = false;
                    let binding = Binding::from_event(*key, *modifiers);
                    if let Some(i) = self.shortcuts.0.iter().position(|b| *b == binding) {
                        shortcut_text = true;
                        if !repeat {
                            actions[i] = true;
                        }
                        return false;
                    }
                }
                if matches!(event, egui::Event::Text(_)) && shortcut_text {
                    shortcut_text = false;
                    return false;
                }
                true
            })
        });
        if actions[0] {
            self.word_wrap[self.tool.index()] ^= true;
        }
        if actions[1] || actions[2] {
            match self.tool {
                Tool::Json => self.json_action(Action::Format),
                Tool::Xml => self.xml_action(Action::Format),
                Tool::Sql => self.sql_action(Action::Format),
                _ => {}
            }
        }
    }
    fn save_shortcuts(&mut self) {
        self.settings_message = match self.shortcuts.save() {
            Ok(()) => "Shortcuts saved.".into(),
            Err(e) => format!("Shortcuts apply for this session, but could not be saved: {e}"),
        };
    }
    pub(super) fn settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.label("Applies to JSON Editor, SQL Editor and XML Editor.");
        ui.label("Choose Change, then press a key combination. Escape cancels.");
        if let Some(index) = self.shortcut_edit {
            let event = ui.input_mut(|input| {
                let event = input.events.iter().find_map(|e| match e {
                    egui::Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        repeat: false,
                        ..
                    } => Some((*key, *modifiers)),
                    _ => None,
                });
                if event.is_some() {
                    input.events.clear();
                }
                event
            });
            if let Some((key, modifiers)) = event {
                if key == egui::Key::Escape {
                    self.shortcut_edit = None;
                } else if !modifiers.ctrl && !modifiers.alt && !modifiers.mac_cmd {
                    self.settings_message = "Include Ctrl, Alt or Cmd in the shortcut.".into();
                } else {
                    let binding = Binding::from_event(key, modifiers);
                    if let Some(other) = self
                        .shortcuts
                        .0
                        .iter()
                        .enumerate()
                        .find_map(|(i, b)| (i != index && *b == binding).then_some(i))
                    {
                        self.settings_message = format!(
                            "Already assigned to {}. Choose another shortcut.",
                            LABELS[other]
                        );
                    } else {
                        self.shortcuts.0[index] = binding;
                        self.shortcut_edit = None;
                        self.save_shortcuts();
                    }
                }
            }
        }
        ui.add_space(12.);
        egui::Grid::new("shortcut-settings")
            .spacing([24., 12.])
            .show(ui, |ui| {
                for (i, label) in LABELS.iter().enumerate() {
                    ui.label(*label);
                    ui.monospace(self.shortcuts.0[i].label());
                    if ui
                        .button(if self.shortcut_edit == Some(i) {
                            "Press shortcut…"
                        } else {
                            "Change"
                        })
                        .clicked()
                    {
                        self.shortcut_edit = Some(i);
                        self.settings_message.clear();
                    }
                    ui.end_row();
                }
            });
        ui.add_space(12.);
        if ui.button("Restore defaults").clicked() {
            self.shortcuts = Shortcuts::default();
            self.shortcut_edit = None;
            self.save_shortcuts();
        }
        ui.label(
            "An assigned shortcut takes priority over the editor's built-in keys (including Undo).",
        );
        if !self.settings_message.is_empty() {
            ui.label(&self.settings_message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_format_binding_formats_each_editor_and_consumes_the_key() {
        for (tool, source) in [
            (Tool::Json, "{\"a\":1}"),
            (Tool::Xml, "<root><item/></root>"),
            (Tool::Sql, "select id from users"),
        ] {
            let ctx = egui::Context::default();
            let mut app = DevKits {
                tool,
                ..Default::default()
            };
            app.docs[tool.index()].input = source.into();
            app.shortcuts.0[1] = Binding::parse("Ctrl+Shift+F").unwrap();
            let _ = ctx.run(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: egui::Key::F,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers {
                            ctrl: true,
                            shift: true,
                            ..Default::default()
                        },
                    }],
                    ..Default::default()
                },
                |ctx| {
                    app.handle_shortcuts(ctx);
                    assert!(ctx.input(|i| i.events.is_empty()));
                },
            );
            assert_ne!(app.docs[tool.index()].input, source);
            assert!(!app.docs[tool.index()].error);
        }
    }

    #[test]
    fn alt_shortcuts_do_not_type_into_a_focused_editor() {
        for tool in [Tool::Json, Tool::Xml, Tool::Sql] {
            for (key, typed, shift) in [(egui::Key::Z, "z", false), (egui::Key::F, "F", true)] {
                for repeat in [false, true] {
                    let ctx = egui::Context::default();
                    let mut app = DevKits {
                        tool,
                        ..Default::default()
                    };
                    let mut text = String::from("original");
                    let id = egui::Id::new("shortcut-text-regression");
                    // egui derives repeat from whether the key was already held.
                    let initial = egui::RawInput {
                        events: if repeat {
                            vec![egui::Event::Key {
                                key,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers: egui::Modifiers {
                                    alt: true,
                                    shift,
                                    ..Default::default()
                                },
                            }]
                        } else {
                            vec![]
                        },
                        ..Default::default()
                    };
                    let _ = ctx.run(initial, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            ui.add(egui::TextEdit::multiline(&mut text).id(id))
                                .request_focus();
                        });
                    });
                    let press = |key, modifiers, repeat| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat,
                        modifiers,
                    };
                    let _ = ctx.run(
                        egui::RawInput {
                            events: vec![
                                press(
                                    key,
                                    egui::Modifiers {
                                        alt: true,
                                        shift,
                                        ..Default::default()
                                    },
                                    repeat,
                                ),
                                egui::Event::Text(typed.into()),
                                // A normal key in the same frame must still insert text.
                                press(egui::Key::X, egui::Modifiers::NONE, false),
                                egui::Event::Text("x".into()),
                                egui::Event::Paste("pasted".into()),
                            ],
                            ..Default::default()
                        },
                        |ctx| {
                            app.handle_shortcuts(ctx);
                            assert_eq!(
                                ctx.input(|i| i
                                    .events
                                    .iter()
                                    .filter(|e| matches!(e, egui::Event::Text(_)))
                                    .count()),
                                1
                            );
                            egui::CentralPanel::default().show(ctx, |ui| {
                                ui.add(egui::TextEdit::multiline(&mut text).id(id));
                            });
                        },
                    );
                    assert_eq!(text, "originalxpasted");
                    assert_eq!(app.word_wrap[tool.index()], key == egui::Key::Z && !repeat);
                }
            }
        }
    }

    #[test]
    fn settings_round_trip_and_reject_conflicts() {
        let defaults = Shortcuts::default();
        let json = serde_json::to_string(&defaults.0.map(Binding::label)).unwrap();
        assert_eq!(Shortcuts::decode(&json).unwrap().0, defaults.0);
        assert!(Shortcuts::decode(r#"["Ctrl+Z","Ctrl+Z","Ctrl+Enter"]"#).is_none());
        assert!(Shortcuts::decode(r#"["invalid","Alt+Shift+F","Ctrl+Enter"]"#).is_none());
    }
    #[test]
    fn shortcuts_consume_events_and_only_affect_editors() {
        for tool in Tool::ALL {
            let ctx = egui::Context::default();
            let mut app = DevKits {
                tool,
                ..Default::default()
            };
            let _ = ctx.run(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: egui::Key::Z,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::ALT,
                    }],
                    ..Default::default()
                },
                |ctx| {
                    app.handle_shortcuts(ctx);
                    assert_eq!(app.word_wrap[tool.index()], tool.lang().is_some());
                    assert_eq!(ctx.input(|i| i.events.is_empty()), tool.lang().is_some());
                },
            );
        }
    }

    #[test]
    fn settings_leave_editor_shortcut_events_available_and_preserve_documents() {
        for tool in [Tool::Json, Tool::Xml, Tool::Sql] {
            let ctx = egui::Context::default();
            let mut app = DevKits {
                screen: Screen::Settings,
                tool,
                ..Default::default()
            };
            let source = "unchanged source";
            app.docs[tool.index()].input = source.into();
            let events: Vec<_> = [
                (egui::Key::Z, egui::Modifiers::ALT),
                (
                    egui::Key::F,
                    egui::Modifiers {
                        alt: true,
                        shift: true,
                        ..Default::default()
                    },
                ),
                (egui::Key::Enter, egui::Modifiers::COMMAND),
            ]
            .into_iter()
            .map(|(key, modifiers)| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            })
            .collect();
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    app.handle_shortcuts(ctx);
                    assert_eq!(ctx.input(|input| input.events.len()), 3);
                },
            );
            assert_eq!(app.word_wrap, [false; 3]);
            assert_eq!(app.docs[tool.index()].input, source);
            assert!(app.docs[tool.index()].message.is_empty());
        }
    }
}
