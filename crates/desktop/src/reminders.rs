//! Settings tab: reminder rules with inline edition (offset, unit, enabled). Saving a rule
//! regenerates every automatic reminder in the same transaction.
use crate::{
    app::Services, catalog::error_message, interviews::OpenApplication,
    shell::components::EmptyState,
};
use career_application::Clock;
use career_domain::{
    EntityId, OffsetUnit, Reminder, ReminderOrigin, ReminderRule, ReminderStatus, UtcInstant,
};
use career_infrastructure::clock::SystemClock;
use gpui_kit::component::{
    ActiveTheme, Disableable, StyledExt,
    button::Button,
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState},
    select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState},
    spinner::Spinner,
};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div,
};
use std::sync::Arc;

pub(crate) struct ReminderRulesChanged;

#[derive(Clone)]
struct UnitChoice {
    label: SharedString,
    value: OffsetUnit,
}
impl SelectItem for UnitChoice {
    type Value = OffsetUnit;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &OffsetUnit {
        &self.value
    }
}
type UnitChoices = Entity<SelectState<SearchableVec<UnitChoice>>>;

struct RuleRow {
    rule: ReminderRule,
    offset: Entity<InputState>,
    unit: UnitChoices,
    enabled: bool,
}

pub(crate) struct ReminderRulesView {
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    rows: Vec<RuleRow>,
    loading: bool,
    busy: bool,
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<ReminderRulesChanged> for ReminderRulesView {}

impl ReminderRulesView {
    pub fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            services,
            runtime,
            rows: Vec::new(),
            loading: false,
            busy: false,
            error: None,
            _subscriptions: Vec::new(),
        };
        this.refresh(window, cx);
        this
    }
    pub fn is_busy(&self) -> bool {
        self.busy || self.loading
    }
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.busy {
            return;
        }
        self.loading = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let task = self
            .runtime
            .spawn(async move { services.reminder_rules().await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.loading = false;
                    match result {
                        Ok(Ok(rules)) => this.rebuild(rules, window, cx),
                        Ok(Err(error)) => this.error = Some(error_message(error)),
                        Err(_) => {
                            this.error = Some("Chargement interrompu. Réessayez.".into());
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }
    fn rebuild(&mut self, rules: Vec<ReminderRule>, window: &mut Window, cx: &mut Context<Self>) {
        let mut rows = Vec::new();
        let mut subscriptions = Vec::new();
        for rule in rules {
            let id = rule.id;
            let offset = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("0")
                    .default_value(rule.offset_value.to_string())
            });
            let choices = vec![
                UnitChoice {
                    label: "Jours".into(),
                    value: OffsetUnit::Days,
                },
                UnitChoice {
                    label: "Heures".into(),
                    value: OffsetUnit::Hours,
                },
            ];
            let unit = cx.new(|cx| {
                let mut state = SelectState::new(SearchableVec::new(choices), None, window, cx);
                state.set_selected_value(&rule.offset_unit, window, cx);
                state
            });
            let enabled = rule.enabled;
            subscriptions.push(cx.subscribe_in(
                &offset,
                window,
                move |this, _, _: &InputEvent, window, cx| this.save(id, window, cx),
            ));
            subscriptions.push(cx.subscribe_in(
                &unit,
                window,
                move |this, _, _: &SelectEvent<SearchableVec<UnitChoice>>, window, cx| {
                    this.save(id, window, cx)
                },
            ));
            rows.push(RuleRow {
                rule,
                offset,
                unit,
                enabled,
            });
        }
        self.rows = rows;
        self._subscriptions = subscriptions;
    }
    fn toggle(&mut self, id: EntityId, value: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.rule.id == id) {
            row.enabled = value;
        }
        self.save(id, window, cx);
    }
    fn save(&mut self, id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(index) = self.rows.iter().position(|row| row.rule.id == id) else {
            return;
        };
        let offset_text = self.rows[index].offset.read(cx).value().to_string();
        let offset_value: i32 = match offset_text.trim().parse() {
            Ok(value) => value,
            Err(_) => {
                self.error = Some("Délai invalide : un nombre entier est attendu.".into());
                cx.notify();
                return;
            }
        };
        let unit = self.rows[index]
            .unit
            .read(cx)
            .selected_value()
            .copied()
            .unwrap_or(OffsetUnit::Days);
        let enabled = self.rows[index].enabled;
        self.busy = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let task = self.runtime.spawn(async move {
            services
                .update_reminder_rule(id, offset_value, unit, enabled)
                .await
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.busy = false;
                    match result {
                        Ok(Ok(())) => {
                            if let Some(row) = this.rows.iter_mut().find(|row| row.rule.id == id) {
                                row.rule.offset_value = offset_value;
                                row.rule.offset_unit = unit;
                                row.rule.enabled = enabled;
                            }
                        }
                        Ok(Err(error)) => this.error = Some(error_message(error)),
                        Err(_) => this.error = Some("Enregistrement interrompu. Réessayez.".into()),
                    }
                    cx.notify();
                    let _ = window;
                });
            });
        })
        .detach();
    }
}

impl Render for ReminderRulesView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div().flex().flex_col().gap_3();
        if self.loading && self.rows.is_empty() {
            content = content.child(
                div()
                    .flex()
                    .gap_3()
                    .child(Spinner::new())
                    .child("Chargement des règles…"),
            );
        }
        if let Some(error) = &self.error {
            content = content.child(div().text_color(cx.theme().danger).child(error.clone()));
        }
        if !self.loading && self.rows.is_empty() && self.error.is_none() {
            content = content.child("Aucune règle de rappel définie.");
        }
        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .children(self.rows.iter().map(|row| {
                    let id = row.rule.id;
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .w_64()
                                .overflow_hidden()
                                .child(row.rule.event_type.label()),
                        )
                        .child(
                            div()
                                .w_20()
                                .child(Input::new(&row.offset).disabled(self.busy)),
                        )
                        .child(
                            div().w_32().child(
                                Select::new(&row.unit)
                                    .disabled(self.busy)
                                    .accessibility_label("Unité"),
                            ),
                        )
                        .child(
                            Checkbox::new(format!("reminder-enabled-{id}"))
                                .label("Activée")
                                .checked(row.enabled)
                                .disabled(self.busy)
                                .on_change(cx.listener(move |this, value, window, cx| {
                                    this.toggle(id, *value, window, cx)
                                })),
                        )
                })),
        );
        content
    }
}

pub(crate) struct RemindersChanged;

/// Tomorrow 09:00 Europe/Paris as a UTC instant (snooze shortcut), None if the zone is unusable.
fn paris_tomorrow_nine(now: UtcInstant) -> Option<UtcInstant> {
    let zone = jiff::tz::TimeZone::get("Europe/Paris").ok()?;
    let zoned = jiff::Timestamp::from_millisecond(now.to_millis())
        .ok()?
        .to_zoned_datetime(zone);
    let at_nine = zoned
        .tomorrow()
        .ok()?
        .with()
        .hour(9)
        .minute(0)
        .second(0)
        .nanosecond(0)
        .build()
        .ok()?;
    UtcInstant::from_millis(at_nine.timestamp().as_millisecond()).ok()
}

pub(crate) struct RemindersView {
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    rows: Vec<Reminder>,
    loading: bool,
    busy: bool,
    error: Option<String>,
    snooze_date: Entity<InputState>,
}
impl EventEmitter<RemindersChanged> for RemindersView {}
impl EventEmitter<OpenApplication> for RemindersView {}

impl RemindersView {
    pub fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let snooze_date = cx.new(|cx| InputState::new(window, cx).placeholder("JJ/MM/AAAA"));
        let mut this = Self {
            services,
            runtime,
            rows: Vec::new(),
            loading: false,
            busy: false,
            error: None,
            snooze_date,
        };
        this.refresh(window, cx);
        this
    }
    pub fn is_busy(&self) -> bool {
        self.busy || self.loading
    }
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.busy {
            return;
        }
        self.loading = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let task = self
            .runtime
            .spawn(async move { services.pending_reminders().await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.loading = false;
                    match result {
                        Ok(Ok(rows)) => this.rows = rows,
                        Ok(Err(error)) => this.error = Some(error_message(error)),
                        Err(_) => {
                            this.error = Some("Chargement interrompu. Réessayez.".into());
                        }
                    }
                    cx.notify();
                    let _ = window;
                });
            });
        })
        .detach();
    }
    fn run_action(
        &mut self,
        task: impl std::future::Future<Output = Result<(), crate::app::LoadError>> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let task = self.runtime.spawn(task);
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.busy = false;
                    match result {
                        Ok(Ok(())) => this.refresh(window, cx),
                        Ok(Err(error)) => this.error = Some(error_message(error)),
                        Err(_) => this.error = Some("Action interrompue. Réessayez.".into()),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }
    fn complete(&mut self, id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let services = self.services.clone();
        self.run_action(
            async move {
                services
                    .set_reminder_status(id, ReminderStatus::Completed)
                    .await
            },
            window,
            cx,
        );
    }
    fn cancel(&mut self, id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let services = self.services.clone();
        self.run_action(
            async move {
                services
                    .set_reminder_status(id, ReminderStatus::Cancelled)
                    .await
            },
            window,
            cx,
        );
    }
    fn snooze(
        &mut self,
        id: EntityId,
        until: Option<UtcInstant>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(until) = until else {
            self.error = Some("Date de report invalide (JJ/MM/AAAA attendu).".into());
            cx.notify();
            return;
        };
        let services = self.services.clone();
        self.run_action(
            async move { services.snooze_reminder(id, until).await },
            window,
            cx,
        );
    }
    fn snooze_targets(
        &self,
        cx: &App,
    ) -> (Option<UtcInstant>, Option<UtcInstant>, Option<UtcInstant>) {
        let now = SystemClock.now().ok();
        let in_one_hour = now.and_then(|n| UtcInstant::from_millis(n.to_millis() + 3_600_000).ok());
        let tomorrow = now.and_then(paris_tomorrow_nine);
        let date_text = self.snooze_date.read(cx).value().to_string();
        let picked = crate::interviews::local_to_utc_instant(&date_text, "09:00", "Europe/Paris");
        (in_one_hour, tomorrow, picked)
    }
}

impl Render for RemindersView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (in_one_hour, tomorrow, picked) = self.snooze_targets(cx);
        let mut content = div().flex().flex_col().gap_3();
        if self.loading && self.rows.is_empty() {
            content = content.child(
                div()
                    .flex()
                    .gap_3()
                    .child(Spinner::new())
                    .child("Chargement des rappels…"),
            );
        }
        if let Some(error) = &self.error {
            content = content.child(div().text_color(cx.theme().danger).child(error.clone()));
        }
        if !self.loading && self.rows.is_empty() && self.error.is_none() {
            content = content.child(EmptyState::new(
                "Aucun rappel à traiter",
                "Les rappels dus apparaîtront ici.",
            ));
        }
        if !self.rows.is_empty() {
            content = content
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child("Reporter à la date :")
                        .child(Input::new(&self.snooze_date).w_32().disabled(self.busy)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(self.rows.iter().map(|row| {
                            let id = row.id;
                            let application_id = row.application_id;
                            let origin = match row.origin {
                                ReminderOrigin::Manual => "manuel",
                                ReminderOrigin::Automatic => "auto",
                            };
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .child(div().font_semibold().child(row.title.clone()))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(format!(
                                                    "{} · {} · échéance {}",
                                                    origin,
                                                    row.application_id,
                                                    crate::application_details::french_instant(
                                                        row.due_at
                                                    )
                                                )),
                                        ),
                                )
                                .child(
                                    Button::new(format!("reminder-open-{id}"))
                                        .label("Ouvrir")
                                        .disabled(self.busy)
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.emit(OpenApplication(application_id))
                                        })),
                                )
                                .child(
                                    Button::new(format!("reminder-done-{id}"))
                                        .label("Terminer")
                                        .disabled(self.busy)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.complete(id, window, cx)
                                        })),
                                )
                                .child(
                                    Button::new(format!("reminder-1h-{id}"))
                                        .label("Dans 1 h")
                                        .disabled(self.busy || in_one_hour.is_none())
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.snooze(id, in_one_hour, window, cx)
                                        })),
                                )
                                .child(
                                    Button::new(format!("reminder-tomorrow-{id}"))
                                        .label("Demain 9 h")
                                        .disabled(self.busy || tomorrow.is_none())
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.snooze(id, tomorrow, window, cx)
                                        })),
                                )
                                .child(
                                    Button::new(format!("reminder-date-{id}"))
                                        .label("À la date")
                                        .disabled(self.busy || picked.is_none())
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.snooze(id, picked, window, cx)
                                        })),
                                )
                                .child(
                                    Button::new(format!("reminder-cancel-{id}"))
                                        .label("Annuler")
                                        .disabled(self.busy)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.cancel(id, window, cx)
                                        })),
                                )
                        })),
                );
        }
        content
    }
}
