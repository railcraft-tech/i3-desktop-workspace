use agents::{Provider, Session, Snapshot, Usage};
use chrono::{DateTime, Duration, Local, NaiveDateTime, TimeZone, Utc};
use i18n::{tr, trf};
use schedule::{Job, JobKind, JobStatus, WatchTarget};
use std::collections::HashSet;

pub const PANEL_DEFAULT_SIZE: [f32; 2] = [760.0, 580.0];
pub const PANEL_MIN_SIZE: [f32; 2] = [640.0, 440.0];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum PromptWhen {
    #[default]
    AtTime,
    AfterLimit,
}

pub enum PanelCommand {
    Add(Job),
    CancelSuspend,
}

#[derive(Default)]
pub struct Panel {
    pub filter: Option<Provider>,
    prompt: String,
    when: String,
    selected: HashSet<String>,
    message: String,
    schedule_open: bool,
    prompt_when: PromptWhen,
    dialog_message: String,
}

impl Panel {
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &Snapshot,
        jobs: &[Job],
        mut command: impl FnMut(PanelCommand),
    ) -> bool {
        let mut close = false;
        ui.horizontal(|ui| {
            ui.heading(tr("Agents"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = close_button(ui);
            });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.filter.is_none(), tr("All"))
                .clicked()
            {
                self.filter = None;
            }
            for provider in Provider::ALL {
                if ui
                    .selectable_label(self.filter == Some(provider), provider.label())
                    .clicked()
                {
                    self.filter = Some(provider);
                }
            }
        });

        ui.separator();
        ui.label(tr("Limits"));
        for usage in &snapshot.usage {
            if self
                .filter
                .is_some_and(|provider| provider != usage.provider)
            {
                continue;
            }
            ui.label(usage_line(usage));
        }

        ui.separator();
        let sleep_pending = pending_suspend(jobs);
        egui::Panel::bottom("agent-actions")
            .resizable(false)
            .frame(glass::bar_frame())
            .show_separator_line(true)
            .show(ui, |ui| {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr("Schedule prompt")).clicked() {
                        self.open_schedule_dialog();
                    }
                    if sleep_pending {
                        if ui.button(tr("Cancel computer sleep")).clicked() {
                            command(PanelCommand::CancelSuspend);
                            self.message = tr("Computer sleep cancelled");
                        }
                    } else if ui
                        .button(tr("Sleep the computer when these conversations finish"))
                        .clicked()
                    {
                        self.message = self.schedule_sleep(snapshot, &mut command);
                    }
                });
                if !self.message.is_empty() {
                    ui.label(&self.message);
                }
                let visible_jobs = jobs
                    .iter()
                    .rev()
                    .filter(|job| job.status == JobStatus::Pending)
                    .take(4)
                    .collect::<Vec<_>>();
                if !visible_jobs.is_empty() {
                    ui.add_space(4.0);
                    ui.label(tr("Scheduled"));
                    for job in visible_jobs {
                        ui.label(job_line(job));
                    }
                }
                ui.add_space(4.0);
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        let filter = self.filter;
                        let sessions = snapshot
                            .sessions
                            .iter()
                            .filter(|session| {
                                filter
                                    .map(|provider| provider == session.provider)
                                    .unwrap_or(true)
                            })
                            .collect::<Vec<_>>();
                        for session in sessions {
                            self.session_row(ui, session);
                        }
                    });
            });

        self.schedule_dialog(ui, snapshot, &mut command);
        close
    }

    fn session_row(&mut self, ui: &mut egui::Ui, session: &Session) {
        let height = 24.0;
        let width = ui.available_width();
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        if response.hovered() {
            ui.painter()
                .rect_filled(rect.shrink2(egui::vec2(2.0, 1.0)), 8.0, glass::hover());
        }
        let mut row_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(egui::vec2(4.0, 2.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let key = session_key(session);
        let mut checked = self.selected.contains(&key);
        if row_ui.checkbox(&mut checked, "").changed() {
            if checked {
                self.selected.insert(key);
            } else {
                self.selected.remove(&key);
            }
        }
        row_ui.add_sized(
            [68.0, 18.0],
            egui::Label::new(session.provider.label()).truncate(),
        );
        row_ui.add_sized(
            [78.0, 18.0],
            egui::Label::new(tr(session.state.label())).truncate(),
        );
        let date = activity_label(session.updated_at);
        let date_width = 132.0;
        let title_width = (row_ui.available_width() - date_width - 8.0).max(48.0);
        row_ui.add_sized(
            [title_width, 18.0],
            egui::Label::new(display_title(&session.title)).truncate(),
        );
        row_ui.add_sized([date_width, 18.0], egui::Label::new(date));
    }

    fn open_schedule_dialog(&mut self) {
        if self.when.is_empty() {
            self.when = (Local::now() + Duration::minutes(5))
                .format("%Y-%m-%d %H:%M")
                .to_string();
        }
        self.dialog_message.clear();
        self.schedule_open = true;
    }

    fn schedule_dialog(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &Snapshot,
        command: &mut impl FnMut(PanelCommand),
    ) {
        if !self.schedule_open {
            return;
        }
        let mut schedule = false;
        let mut cancel = false;
        let response = egui::Modal::new(egui::Id::unique("schedule-prompt")).show(ui.ctx(), |ui| {
            ui.set_width(460.0);
            ui.heading(tr("Schedule prompt"));
            ui.add_space(6.0);
            ui.label(tr("Prompt"));
            ui.add(
                egui::TextEdit::multiline(&mut self.prompt)
                    .desired_width(f32::INFINITY)
                    .desired_rows(4),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.prompt_when, PromptWhen::AtTime, tr("At a time"));
                ui.radio_value(
                    &mut self.prompt_when,
                    PromptWhen::AfterLimit,
                    tr("After limit refresh"),
                );
            });
            if self.prompt_when == PromptWhen::AtTime {
                ui.horizontal(|ui| {
                    ui.label(tr("Time"));
                    ui.text_edit_singleline(&mut self.when);
                });
            }
            if !self.dialog_message.is_empty() {
                ui.add_space(4.0);
                ui.label(&self.dialog_message);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Schedule")).clicked() {
                    schedule = true;
                }
                if ui.button(tr("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        if schedule {
            let result = self.schedule_prompt(snapshot, command);
            let ok = result == tr("Prompt scheduled")
                || result == tr("Prompt after limit refresh scheduled");
            if ok {
                self.message = result;
                self.schedule_open = false;
            } else {
                self.dialog_message = result;
            }
        } else if cancel || response.should_close() {
            self.schedule_open = false;
            self.dialog_message.clear();
        }
    }

    fn schedule_prompt(
        &self,
        snapshot: &Snapshot,
        command: &mut impl FnMut(PanelCommand),
    ) -> String {
        let sessions = selected_sessions(snapshot, &self.selected);
        if sessions.is_empty() {
            return tr("Select at least one conversation");
        }
        if self.prompt.trim().is_empty() {
            return tr("Enter a prompt");
        }
        if self.prompt_when == PromptWhen::AfterLimit {
            let mut by_provider: Vec<(Provider, Vec<String>)> = Vec::new();
            for session in sessions {
                if let Some((_, ids)) = by_provider
                    .iter_mut()
                    .find(|(provider, _)| *provider == session.provider)
                {
                    ids.push(session.id.clone());
                } else {
                    by_provider.push((session.provider, vec![session.id.clone()]));
                }
            }
            for (provider, session_ids) in by_provider {
                let fire_at = snapshot
                    .usage_for(provider)
                    .and_then(|usage| usage.next_reset());
                command(PanelCommand::Add(new_job(JobKind::PromptAfterLimit {
                    provider,
                    session_ids,
                    prompt: self.prompt.clone(),
                    fire_at,
                })));
            }
            tr("Prompt after limit refresh scheduled")
        } else {
            let Some(at) = parse_local(&self.when) else {
                return tr("Invalid time");
            };
            for session in sessions {
                command(PanelCommand::Add(new_job(JobKind::PromptAt {
                    provider: session.provider,
                    session_id: session.id.clone(),
                    prompt: self.prompt.clone(),
                    at,
                })));
            }
            tr("Prompt scheduled")
        }
    }

    fn schedule_sleep(
        &self,
        snapshot: &Snapshot,
        command: &mut impl FnMut(PanelCommand),
    ) -> String {
        let targets = selected_sessions(snapshot, &self.selected)
            .into_iter()
            .map(|session| WatchTarget {
                provider: session.provider,
                session_id: session.id.clone(),
                seen_active: session.state.is_active(),
            })
            .collect::<Vec<_>>();
        if targets.is_empty() {
            return tr("Select at least one conversation");
        }
        command(PanelCommand::Add(new_job(JobKind::SuspendWhenDone {
            targets,
        })));
        tr("Sleep after finish scheduled")
    }
}

fn pending_suspend(jobs: &[Job]) -> bool {
    jobs.iter().any(|job| {
        job.status == JobStatus::Pending
            && matches!(
                job.kind,
                JobKind::SuspendAt { .. } | JobKind::SuspendWhenDone { .. }
            )
    })
}

fn activity_label(updated_at: Option<DateTime<Utc>>) -> String {
    updated_at
        .map(|stamp| {
            stamp
                .with_timezone(&Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| tr("unknown"))
}

fn close_button(ui: &mut egui::Ui) -> bool {
    let size = egui::Vec2::splat(28.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let visuals = ui.style().interact(&response);
    ui.painter().rect_filled(rect, 6.0, visuals.weak_bg_fill);
    let stroke = egui::Stroke::new(1.8, visuals.fg_stroke.color);
    let inset = 8.0;
    ui.painter().line_segment(
        [
            rect.left_top() + egui::vec2(inset, inset),
            rect.right_bottom() - egui::vec2(inset, inset),
        ],
        stroke,
    );
    ui.painter().line_segment(
        [
            rect.right_top() + egui::vec2(-inset, inset),
            rect.left_bottom() + egui::vec2(inset, -inset),
        ],
        stroke,
    );
    response.on_hover_text(tr("Close")).clicked()
}

fn selected_sessions<'a>(snapshot: &'a Snapshot, selected: &HashSet<String>) -> Vec<&'a Session> {
    snapshot
        .sessions
        .iter()
        .filter(|session| selected.contains(&session_key(session)))
        .collect()
}

fn session_key(session: &Session) -> String {
    format!("{}:{}", session.provider.label(), session.id)
}

fn display_title(title: &str) -> String {
    match title {
        "Claude conversation" | "Codex conversation" | "Grok conversation" => tr(title),
        _ => title.to_string(),
    }
}

fn usage_line(usage: &Usage) -> String {
    if usage.windows.is_empty() {
        let detail = usage
            .detail
            .as_deref()
            .map(translate_detail)
            .unwrap_or_else(|| tr("no data"));
        return format!("{}: {detail}", usage.provider.label());
    }
    let windows = usage
        .windows
        .iter()
        .map(|window| {
            let reset = window
                .resets_at
                .map(|stamp| {
                    stamp
                        .with_timezone(&Local)
                        .format("%m-%d %H:%M")
                        .to_string()
                })
                .unwrap_or_else(|| tr("reset unknown"));
            format!("{} {:.0}% ({reset})", tr(&window.name), window.used_percent)
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("{}: {windows}", usage.provider.label())
}

fn translate_detail(detail: &str) -> String {
    if let Some(plan) = detail.strip_prefix("Plan ") {
        trf("Plan {plan}", &[("plan", plan)])
    } else {
        tr(detail)
    }
}

fn job_line(job: &Job) -> String {
    let status = match job.status {
        JobStatus::Pending => tr("pending"),
        JobStatus::Done => tr("done"),
        JobStatus::Skipped => tr("skipped"),
        JobStatus::Failed => tr("failed"),
    };
    let kind = match &job.kind {
        JobKind::PromptAt { provider, at, .. } => trf(
            "prompt {provider} at {time}",
            &[
                ("provider", provider.label()),
                (
                    "time",
                    &at.with_timezone(&Local).format("%m-%d %H:%M").to_string(),
                ),
            ],
        ),
        JobKind::PromptAfterLimit { provider, .. } => trf(
            "prompt {provider} after limit",
            &[("provider", provider.label())],
        ),
        JobKind::SuspendAt { at } => trf(
            "sleep at {time}",
            &[(
                "time",
                &at.with_timezone(&Local).format("%m-%d %H:%M").to_string(),
            )],
        ),
        JobKind::SuspendWhenDone { .. } => tr("sleep after agent"),
    };
    match &job.note {
        Some(note) => format!("{status}: {kind} · {}", translate_note(note)),
        None => format!("{status}: {kind}"),
    }
}

fn translate_note(note: &str) -> String {
    if let Some(id) = note
        .strip_prefix("Conversation ")
        .and_then(|rest| rest.strip_suffix(" not found"))
    {
        trf("Conversation {id} not found", &[("id", id)])
    } else {
        tr(note)
    }
}

fn new_job(kind: JobKind) -> Job {
    Job {
        id: format!("{}", Utc::now().timestamp_millis()),
        kind,
        status: JobStatus::Pending,
        created_at: Utc::now(),
        note: None,
    }
}

fn parse_local(text: &str) -> Option<DateTime<Utc>> {
    let naive = NaiveDateTime::parse_from_str(text.trim(), "%Y-%m-%d %H:%M").ok()?;
    Local
        .from_local_datetime(&naive)
        .single()
        .map(|stamp| stamp.with_timezone(&Utc))
}
