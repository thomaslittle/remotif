//! Backups timeline. The saved backup is shown with its exact identity and the
//! TV it belongs to; restoring checks that identity again before any TV work.
//! Setup Undo and manual animation checkpoints have independent identities.
use super::*;
use crate::components::ButtonKind;
use crate::runtime::BackupId;

const HISTORY: [(&str, &str, &str); 3] = [
    (
        "Before preset: Clean",
        "12 Oct · 9:41 PM",
        "4 settings, 6 apps",
    ),
    (
        "Before widget changes",
        "9 Oct · 7:15 PM",
        "Home screen layout",
    ),
    (
        "Original setup",
        "2 Oct · 8:02 PM",
        "before Remotif's first change",
    ),
];

/// "Saved 3 min ago" from a millisecond session id; demo ids say so.
fn saved_when(session: &str) -> String {
    let Ok(ms) = session.parse::<u128>() else {
        return "Demo backup".into();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(ms);
    let minutes = now.saturating_sub(ms) / 60_000;
    match minutes {
        0 => "Saved just now".into(),
        1..=59 => format!("Saved {minutes} min ago"),
        60..=2879 => format!("Saved {} h ago", minutes / 60),
        _ => format!("Saved {} days ago", minutes / 1440),
    }
}

/// "24 Oct 2026" (UTC) from a millisecond backup session id.
fn date_label(ms: u64) -> String {
    let days = (ms / 86_400_000) as i64;
    // Civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    const NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{day} {} {year}", NAMES[(month - 1) as usize])
}

/// "Saved 24 Oct 2026", or just "Saved" when the session id is not a time.
fn saved_on(session: &str) -> String {
    session
        .parse::<u64>()
        .map(|ms| format!("Saved {}", date_label(ms)))
        .unwrap_or_else(|_| "Saved".into())
}

/// The single answer to "what backup does this TV have?", used by Overview's
/// Library card and by the Backups page, so the two can never disagree.
pub(super) struct BackupSummary {
    pub title: String,
    pub detail: String,
    /// A backup exists (real, or the demo sample).
    pub saved: bool,
    /// The summary describes sample data, not a TV.
    pub demo: bool,
}

/// One row of the timeline, newest first.
struct Entry {
    key: String,
    title: String,
    detail: String,
    backup: Option<BackupId>,
}

impl TvApp {
    /// The TV a backup belongs to, by name. Never shows the address.
    fn backup_owner(&self, state: &State, backup: &BackupId) -> Option<String> {
        state
            .devices
            .iter()
            .find(|tv| tv.id == backup.device)
            .map(|tv| self.private_text(&tv.name))
    }

    /// Real backups for the selected TV, newest first. The first backup is the
    /// oldest entry; it is not repeated when it is also the latest.
    fn real_entries(&self, state: &State) -> Vec<Entry> {
        let mut out: Vec<Entry> = Vec::new();
        let mut seen: Vec<BackupId> = Vec::new();
        let first = self.backups.first.clone();
        for (backup, title) in [
            (
                self.backups.restore_point.clone(),
                "Animation restore point",
            ),
            (
                self.backups.latest.clone(),
                "Backup before your last setup change",
            ),
        ] {
            let Some(backup) = backup else { continue };
            if seen.contains(&backup) || first.as_ref() == Some(&backup) {
                continue;
            }
            let owner = self
                .backup_owner(state, &backup)
                .unwrap_or_else(|| "another TV".into());
            out.push(Entry {
                key: backup.session.clone(),
                title: title.into(),
                detail: format!("{owner} · {}", saved_when(&backup.session)),
                backup: Some(backup.clone()),
            });
            seen.push(backup);
        }
        if let Some(backup) = first {
            out.push(Entry {
                key: backup.session.clone(),
                title: "Original setup".into(),
                detail: format!(
                    "{} · before Remotif's first change",
                    saved_on(&backup.session)
                ),
                backup: Some(backup),
            });
        }
        out
    }

    pub(super) fn backup_summary(&self, state: &State) -> BackupSummary {
        if state.demo {
            let (title, when, what) = HISTORY[0];
            return BackupSummary {
                title: title.into(),
                detail: format!("{when} · {what}"),
                saved: true,
                demo: true,
            };
        }
        if let Some(entry) = self.real_entries(state).into_iter().next() {
            return BackupSummary {
                title: entry.title,
                detail: entry.detail,
                saved: true,
                demo: false,
            };
        }
        if state.snapshot_available {
            return BackupSummary {
                title: "Original home and settings".into(),
                detail: customize::backup_status(state).into(),
                saved: true,
                demo: false,
            };
        }
        BackupSummary {
            title: "No backup yet".into(),
            detail: "Saved automatically before your first change.".into(),
            saved: false,
            demo: false,
        }
    }

    pub(super) fn backups_page(
        &mut self,
        state: &State,
        frame: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entries = self.real_entries(state);
        if self.studio.selected_backup.is_empty() {
            if let Some(entry) = entries.first() {
                self.studio.selected_backup = entry.key.clone();
            } else if state.demo {
                self.studio.selected_backup = "preview-0".into();
            }
        }
        // The demo timeline stands in only when there is no real backup, and the
        // empty state only when there is neither: never both.
        let demo_rows = state.demo && entries.is_empty();
        let empty = entries.is_empty() && !state.demo;
        let mut history = Vec::new();
        if demo_rows {
            for (index, (title, when, what)) in HISTORY.iter().enumerate() {
                history.push(self.timeline_entry(
                    format!("preview-{index}"),
                    title.to_string(),
                    format!("{when} · {what}"),
                    false,
                    cx,
                ));
            }
        }
        let saved_entries: Vec<Div> = entries
            .into_iter()
            .map(|entry| self.timeline_entry(entry.key, entry.title, entry.detail, true, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(if frame.compact { 12. } else { 16. }))
            .child(ui::page_header(
                "Library",
                "Backups",
                "Setup backups and animation restore points saved on this computer.",
                frame.display,
                None,
            ))
            .when_some(self.agent_bridge.undo.as_ref(), |d, undo| {
                d.child(
                    ui::card()
                        .p(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(ui::title("Restore apps changed by Motif"))
                                .child(ui::meta(&format!(
                                    "Saved for {}. Review app settings before restoring.",
                                    self.private_text(&undo.name)
                                ))),
                        )
                        .child(
                            components::action(
                                "backup-motif-restore",
                                "Review restore",
                                ButtonKind::Secondary,
                                !state.demo
                                    && !state.busy
                                    && !self.agent_bridge.busy
                                    && self
                                        .selected_tv(state)
                                        .is_some_and(|tv| tv.id == undo.target),
                                AgentReviewCleanupUndo,
                            )
                            .debug_selector(|| "backup-motif-restore".into()),
                        ),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .id("backups-timeline-scroll")
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(saved_entries)
                    .when(empty, |d| {
                        d.child(ui::card().mb(px(16.)).child(ui::empty_state(
                            glyph::ArchiveRestore,
                            "No backup on this computer yet",
                            "Remotif saves one automatically before your first change.",
                            None,
                        )))
                    })
                    .children(history)
                    .when(demo_rows, |d| {
                        d.child(ui::provenance(ui::Provenance::DemoData, None))
                    }),
            )
            .into_any_element()
    }

    fn timeline_entry(
        &self,
        key: String,
        title: String,
        detail: String,
        real: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let selected = self.studio.selected_backup == key;
        let id = SharedString::from(format!("backup-{key}"));
        // The latest real backup keeps the stable selector; older ones are unique.
        let selector = if real
            && self.backups.latest.as_ref().is_some_and(|b| b.session == key)
        {
            "backup-saved".to_string()
        } else if real {
            format!("backup-saved-{key}")
        } else {
            format!("backup-{key}")
        };
        div()
            .flex()
            .gap(px(16.))
            .child(
                div()
                    .w(px(16.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(div().h(px(22.)).w(px(1.)).bg(rgb(pal().border)))
                    .child(
                        div()
                            .size(px(10.))
                            .rounded_full()
                            .border(px(2.))
                            .border_color(rgb(if real { pal().success } else { pal().border_strong }))
                            .bg(crate::window_effects::surface(pal().surface_0)),
                    )
                    .child(div().flex_1().w(px(1.)).bg(rgb(pal().border))),
            )
            .child(
                div().flex_1().mb(px(8.)).child(
                    ui::row(id, Some(glyph::ArchiveRestore), title, detail)
                        .debug_selector(move || selector.clone())
                        .cursor_pointer()
                        .bg(rgb(if selected { pal().amber_tint } else { pal().surface_1 }))
                        .border(px(hairline()))
                        .when(!real, |d| d.border_dashed())
                        .border_color(rgb(if selected { pal().border_strong } else { pal().border }))
                        .rounded(px(RADIUS))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.studio.selected_backup = key.clone();
                            this.studio.restore_confirm = None;
                            cx.notify();
                        })),
                ),
            )
    }

    pub(super) fn backups_inspector(
        &mut self,
        state: &State,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let saved = self
            .real_entries(state)
            .into_iter()
            .filter_map(|entry| entry.backup)
            .find(|b| b.session == self.studio.selected_backup);
        let is_first = saved.is_some() && saved == self.backups.first;
        let selected_tv = self.selected_tv(state).map(|tv| tv.id.clone());
        let owner = saved.as_ref().and_then(|b| self.backup_owner(state, b));
        let mine = saved
            .as_ref()
            .is_some_and(|b| Some(&b.device) == selected_tv.as_ref());
        // The runtime restores only the backups it still holds; anything else
        // stays listed but cannot be restored from here.
        let restorable = saved.as_ref().is_some_and(|b| {
            !self
                .runtime
                .backup_scope(b)
                .starts_with("This backup is unavailable")
        });
        let can_restore = mine && restorable && !state.busy;
        let title = if is_first {
            "Original setup".to_string()
        } else if saved.is_some() {
            if saved == self.backups.restore_point {
                "Animation restore point"
            } else {
                "Backup before your last setup change"
            }
            .to_string()
        } else if state.demo {
            HISTORY
                .get(
                    self.studio
                        .selected_backup
                        .trim_start_matches("preview-")
                        .parse::<usize>()
                        .unwrap_or(0),
                )
                .map(|entry| entry.0.to_string())
                .unwrap_or_else(|| "Backup".into())
        } else {
            "No backup yet".into()
        };
        // A confirm only stands for the exact backup of the TV selected now.
        let confirm = self
            .studio
            .restore_confirm
            .clone()
            .filter(|b| mine && Some(b) == saved.as_ref());
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(ui::eyebrow("Backup"))
            .child(ui::heading(title))
            .child(match (&saved, &owner) {
                (Some(backup), Some(owner)) if is_first => ui::body(format!(
                    "Belongs to {owner}. {} · before Remotif's first change.",
                    saved_on(&backup.session)
                )),
                (Some(backup), Some(owner)) => ui::body(format!(
                    "Belongs to {owner}. {}.",
                    saved_when(&backup.session)
                )),
                (Some(_), None) => {
                    ui::body("Belongs to a TV that isn’t connected. Connect that TV to restore it.")
                }
                _ if state.demo => ui::body(
                    "Demo entry. Restoring is off in the demo; no TV is connected.",
                ),
                _ => ui::body("Remotif saves one automatically before your first change."),
            })
            .when(saved.is_some() && !mine, |d| {
                d.child(
                    ui::badge("Different TV · restore is off", ui::Tone::Amber)
                        .debug_selector(|| "backup-other-tv".into())
                        .self_start(),
                )
            })
            .child(ui::eyebrow("Restoring brings back"))
            .child(ui::meta(
                saved
                    .as_ref()
                    .map(|b| {
                        if is_first && !restorable {
                            "Your original Home and app settings, kept safely on this computer. Restoring this one from here is not available yet.".to_string()
                        } else {
                            self.runtime.backup_scope(b)
                        }
                    })
                    .unwrap_or_else(|| {
                        let demo_entry = state.demo.then(|| {
                            HISTORY.get(
                                self.studio
                                    .selected_backup
                                    .strip_prefix("preview-")
                                    .and_then(|n| n.parse::<usize>().ok())
                                    .unwrap_or(usize::MAX),
                            )
                        });
                        match demo_entry.flatten() {
                            Some(entry) => format!("{}. Demo entry: nothing is restored.", entry.2),
                            None => "Select a saved backup to see its restore scope.".into(),
                        }
                    }),
            ))
            .child(ui::divider())
            .child(
                components::action(
                    "save-backup",
                    "Save a backup now",
                    components::ButtonKind::Secondary,
                    !state.busy && !state.demo,
                    SaveBackup,
                )
                .debug_selector(|| "save-backup".into())
                .self_start(),
            )
            .child(
                components::action(
                    "save-restore-point",
                    "Save a restore point",
                    components::ButtonKind::Secondary,
                    !state.busy && !state.demo && selected_tv.is_some(),
                    SaveRestorePoint,
                )
                .debug_selector(|| "save-restore-point".into())
                .self_start(),
            )
            .when(confirm.is_none(), |d| {
                let target = saved.clone();
                d.child(
                    components::control(
                        "backup-restore",
                        "Review restore…",
                        components::ButtonKind::Secondary,
                        can_restore,
                    )
                    .debug_selector(|| "backup-restore".into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if can_restore {
                            this.studio.restore_confirm = target.clone();
                        }
                        cx.notify();
                    })),
                )
            })
            .when_some(confirm, |d, backup| {
                d.child(
                    ui::card()
                        .debug_selector(|| "backup-confirm".into())
                        .p(px(16.))
                        .rounded(px(RADIUS_SHEET))
                        .border_color(rgb(pal().border_strong))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(ui::title(format!(
                            "Put {} back to this backup?",
                            owner.clone().unwrap_or_else(|| "this TV".into())
                        )))
                        .child(ui::meta(format!(
                            "{}. Keep your TV on; this takes about 30 seconds.",
                            saved_when(&backup.session)
                        )))
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .child(
                                    components::control(
                                        "backup-cancel",
                                        "Cancel",
                                        components::ButtonKind::Secondary,
                                        true,
                                    )
                                    .flex_1()
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.studio.restore_confirm = None;
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    components::action(
                                        "backup-confirm-restore",
                                        "Restore",
                                        components::ButtonKind::Primary,
                                        can_restore,
                                        RestoreBackup {
                                            device: backup.device.clone(),
                                            session: backup.session.clone(),
                                        },
                                    )
                                    .debug_selector(|| "backup-confirm-restore".into())
                                    .flex_1(),
                                ),
                        ),
                )
            })
            .when(saved.is_none() && !state.demo, |d| {
                d.child(ui::meta("Only a saved backup can be restored."))
            })
            .into_any_element()
    }
}
