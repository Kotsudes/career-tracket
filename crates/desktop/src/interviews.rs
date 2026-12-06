//! Interview editor embedded in the application sheet; instants stay UTC, the IANA zone drives display.
use crate::{app::Services, catalog::error_message};
use career_application::{EventEntry, ServiceError, UpcomingInterview};
use career_domain::{
    EntityId, Interview, InterviewDraft, InterviewState, InterviewType, UtcInstant,
};
use gpui_kit::component::{
    ActiveTheme, Disableable, StyledExt,
    button::{Button, ButtonVariants},
    form::{Field, Form},
    input::{Input, InputState, Textarea, TextareaState},
    select::{SearchableVec, Select, SelectItem, SelectState},
    spinner::Spinner,
};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use std::sync::Arc;

pub(crate) struct InterviewSaved;
pub(crate) struct InterviewCanceled;

pub(crate) const INTERVIEW_TYPES: &[(&str, &str)] = &[
    ("hr", "RH"),
    ("technical", "Technique"),
    ("manager", "Manager"),
    ("test", "Test"),
    ("other", "Autre"),
];

pub(crate) fn type_label(code: &str) -> &'static str {
    INTERVIEW_TYPES
        .iter()
        .find(|(value, _)| *value == code)
        .map(|(_, label)| *label)
        .unwrap_or("Autre")
}

pub(crate) fn state_label(state: InterviewState) -> &'static str {
    match state {
        InterviewState::Planned => "Planifié",
        InterviewState::Completed => "Terminé",
        InterviewState::Cancelled => "Annulé",
    }
}

#[derive(Clone)]
struct TypeChoice {
    label: SharedString,
    value: String,
}
impl SelectItem for TypeChoice {
    type Value = String;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &String {
        &self.value
    }
}
type TypeChoices = Entity<SelectState<SearchableVec<TypeChoice>>>;

/// Parses a jj/mm/aaaa entry into jiff civil date parts.
fn parse_jj_mm_aaaa(value: &str) -> Option<(i16, i8, i8)> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let mut parts = value.split('/');
    let (Some(day), Some(month), Some(year), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    let (Ok(day), Ok(month), Ok(year)) = (
        day.trim().parse::<u32>(),
        month.trim().parse::<u32>(),
        year.trim().parse::<u32>(),
    ) else {
        return None;
    };
    Some((year as i16, month as i8, day as i8))
}

/// Parses a HH:MM 24h entry.
fn parse_hh_mm(value: &str) -> Option<(i8, i8)> {
    let value = value.trim();
    let mut parts = value.split(':');
    let (Some(hour), Some(minute), None) = (parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    let (Ok(hour), Ok(minute)) = (hour.trim().parse::<u32>(), minute.trim().parse::<u32>()) else {
        return None;
    };
    if hour > 23 || minute > 59 {
        return None;
    }
    Some((hour as i8, minute as i8))
}

/// Converts a local wall-clock entry (jj/mm/aaaa HH:MM in the given IANA zone) to a UTC instant.
pub(crate) fn local_to_utc_instant(date: &str, time: &str, timezone: &str) -> Option<UtcInstant> {
    let (year, month, day) = parse_jj_mm_aaaa(date)?;
    let (hour, minute) = parse_hh_mm(time)?;
    let zone = jiff::tz::TimeZone::get(timezone.trim()).ok()?;
    let date = jiff::civil::Date::new(year, month, day).ok()?;
    let local = date.at(hour, minute, 0, 0).to_zoned_datetime(zone).ok()?;
    UtcInstant::from_millis(local.timestamp().as_millisecond()).ok()
}

/// Converts a UTC instant to (jj/mm/aaaa, HH:MM) wall-clock strings in the given IANA zone.
fn utc_to_local_parts(millis: i64, timezone: &str) -> Option<(String, String)> {
    let zone = jiff::tz::TimeZone::get(timezone.trim()).ok()?;
    let zoned = jiff::Timestamp::from_millisecond(millis)
        .ok()?
        .to_zoned_datetime(zone);
    let date = zoned.date();
    Some((
        format!("{:02}/{:02}/{:04}", date.day(), date.month(), date.year()),
        format!("{:02}:{:02}", zoned.hour(), zoned.minute()),
    ))
}

/// Displays a UTC instant in the interview's own zone as jj/mm/aaaa HH:mm (UTC fallback).
pub(crate) fn french_local_instant(value: UtcInstant, timezone: &str) -> String {
    match utc_to_local_parts(value.to_millis(), timezone) {
        Some((date, time)) => format!("{date} {time}"),
        None => {
            let iso = value.to_string();
            let mut parts = iso.split('T');
            let date = parts.next().unwrap_or("");
            let time = parts.next().unwrap_or("");
            let mut d = date.split('-');
            let (y, m, day) = (d.next(), d.next(), d.next());
            let hour = &time[..time.len().min(5)];
            match (y, m, day) {
                (Some(y), Some(m), Some(day)) => format!("{day}/{m}/{y} {hour} UTC"),
                _ => iso,
            }
        }
    }
}

pub(crate) struct InterviewForm {
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    application_id: EntityId,
    before: Option<Interview>,
    title: Entity<InputState>,
    kind: TypeChoices,
    date: Entity<InputState>,
    time: Entity<InputState>,
    timezone: Entity<InputState>,
    duration: Entity<InputState>,
    location: Entity<InputState>,
    meeting_url: Entity<InputState>,
    result: Entity<InputState>,
    notes: Entity<TextareaState>,
    busy: bool,
    error: Option<String>,
    baseline: Vec<String>,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<InterviewSaved> for InterviewForm {}
impl EventEmitter<InterviewCanceled> for InterviewForm {}

impl InterviewForm {
    pub fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        application_id: EntityId,
        before: Option<Interview>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = |window: &mut Window,
                     cx: &mut Context<Self>,
                     value: String,
                     placeholder: &'static str| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(value)
            })
        };
        let draft = before.as_ref().map(|i| i.draft().clone());
        let (date_value, time_value) = draft
            .as_ref()
            .and_then(|d| utc_to_local_parts(d.starts_at.to_millis(), &d.timezone))
            .unwrap_or_default();
        let kind = cx.new(|cx| {
            let choices: Vec<TypeChoice> = INTERVIEW_TYPES
                .iter()
                .map(|(code, label)| TypeChoice {
                    label: (*label).into(),
                    value: (*code).to_owned(),
                })
                .collect();
            let mut state = SelectState::new(SearchableVec::new(choices), None, window, cx);
            let selected = draft
                .as_ref()
                .map(|d| d.kind.as_str().to_owned())
                .unwrap_or_else(|| InterviewType::Other.as_str().to_owned());
            state.set_selected_value(&selected, window, cx);
            state
        });
        let title = input(
            window,
            cx,
            draft.as_ref().map(|d| d.title.clone()).unwrap_or_default(),
            "Entretien RH, technique…",
        );
        let date = input(window, cx, date_value, "JJ/MM/AAAA");
        let time = input(window, cx, time_value, "HH:MM");
        let timezone = input(
            window,
            cx,
            draft
                .as_ref()
                .map(|d| d.timezone.clone())
                .unwrap_or_else(|| "Europe/Paris".to_owned()),
            "Europe/Paris",
        );
        let duration = input(
            window,
            cx,
            draft
                .as_ref()
                .and_then(|d| d.duration_minutes)
                .map(|value| value.to_string())
                .unwrap_or_default(),
            "45",
        );
        let location = input(
            window,
            cx,
            draft
                .as_ref()
                .and_then(|d| d.location.clone())
                .unwrap_or_default(),
            "Visio, bureau…",
        );
        let meeting_url = input(
            window,
            cx,
            draft
                .as_ref()
                .and_then(|d| d.meeting_url.clone())
                .unwrap_or_default(),
            "https://…",
        );
        let result = input(
            window,
            cx,
            draft
                .as_ref()
                .and_then(|d| d.result.clone())
                .unwrap_or_default(),
            "Retour, suite…",
        );
        let notes = cx.new(|cx| {
            TextareaState::new(window, cx)
                .default_value(draft.as_ref().map(|d| d.notes.clone()).unwrap_or_default())
        });
        let mut this = Self {
            services,
            runtime,
            application_id,
            before,
            title,
            kind,
            date,
            time,
            timezone,
            duration,
            location,
            meeting_url,
            result,
            notes,
            busy: false,
            error: None,
            baseline: Vec::new(),
            _subscriptions: Vec::new(),
        };
        this.baseline = this.snapshot(cx);
        let mut subscriptions = Vec::new();
        for entity in [
            &this.title,
            &this.date,
            &this.time,
            &this.timezone,
            &this.duration,
            &this.location,
            &this.meeting_url,
            &this.result,
        ] {
            subscriptions.push(cx.subscribe(
                entity,
                |this, _, _: &gpui_kit::component::input::InputEvent, cx| {
                    let _ = this;
                    cx.notify()
                },
            ));
        }
        subscriptions.push(cx.subscribe(
            &this.notes,
            |_, _, _: &gpui_kit::component::input::InputEvent, cx| cx.notify(),
        ));
        this._subscriptions = subscriptions;
        this
    }
    fn text(&self, input: &Entity<InputState>, cx: &App) -> String {
        input.read(cx).value().to_string()
    }
    fn snapshot(&self, cx: &App) -> Vec<String> {
        vec![
            self.text(&self.title, cx),
            self.kind
                .read(cx)
                .selected_value()
                .cloned()
                .unwrap_or_default(),
            self.text(&self.date, cx),
            self.text(&self.time, cx),
            self.text(&self.timezone, cx),
            self.text(&self.duration, cx),
            self.text(&self.location, cx),
            self.text(&self.meeting_url, cx),
            self.text(&self.result, cx),
            self.notes.read(cx).value().to_string(),
        ]
    }
    pub fn is_dirty(&self, cx: &App) -> bool {
        self.snapshot(cx) != self.baseline
    }
    pub fn is_busy(&self) -> bool {
        self.busy
    }
    fn draft(&self, cx: &App) -> Result<InterviewDraft, String> {
        let kind: InterviewType = self
            .kind
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_else(|| InterviewType::Other.as_str().to_owned())
            .parse()
            .map_err(|error: career_domain::ValidationError| error.message().to_owned())?;
        let timezone = self.text(&self.timezone, cx);
        let starts_at = local_to_utc_instant(
            &self.text(&self.date, cx),
            &self.text(&self.time, cx),
            &timezone,
        )
        .ok_or_else(|| {
            "Date JJ/MM/AAAA, heure HH:MM ou fuseau IANA invalide (ex. Europe/Paris)".to_owned()
        })?;
        let duration_text = self.text(&self.duration, cx);
        let duration_minutes = if duration_text.trim().is_empty() {
            None
        } else {
            Some(
                duration_text
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| "Durée en minutes invalide".to_owned())?,
            )
        };
        let optional = |value: String| {
            let value = value.trim().to_owned();
            (!value.is_empty()).then_some(value)
        };
        Ok(InterviewDraft {
            title: self.text(&self.title, cx),
            kind,
            starts_at,
            timezone,
            duration_minutes,
            location: optional(self.text(&self.location, cx)),
            meeting_url: optional(self.text(&self.meeting_url, cx)),
            result: optional(self.text(&self.result, cx)),
            notes: self.notes.read(cx).value().to_string(),
        })
    }
    pub fn save(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let draft = match self.draft(cx) {
            Ok(draft) => match draft.clone().validated() {
                Ok(_) => draft,
                Err(error) => {
                    self.error = Some(match error.field() {
                        "starts_at" => error.message().into(),
                        other => format!("{other} : {}", error.message()),
                    });
                    cx.notify();
                    return;
                }
            },
            Err(message) => {
                self.error = Some(message);
                cx.notify();
                return;
            }
        };
        let state = self
            .before
            .as_ref()
            .map(|i| i.state())
            .unwrap_or(InterviewState::Planned);
        self.busy = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let application_id = self.application_id;
        let before = self.before.clone();
        let task = self.runtime.spawn(async move {
            services
                .save_interview(application_id, before, draft, state)
                .await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(Ok(_)) => cx.emit(InterviewSaved),
                    Ok(Err(error)) => {
                        this.error = Some(match error {
                            crate::app::LoadError::Service(ServiceError::Validation(e)) => {
                                e.message().into()
                            }
                            other => error_message(other),
                        });
                        cx.notify();
                    }
                    Err(_) => {
                        this.error = Some("Enregistrement interrompu. Réessayez.".into());
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }
}
impl Render for InterviewForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editing = self.before.is_some();
        div()
            .flex()
            .flex_col()
            .gap_4()
            .when_some(self.error.clone(), |this, error| {
                this.child(div().text_color(cx.theme().danger).child(error))
            })
            .child(
                Form::new()
                    .columns(
                        if window.viewport_size().width
                            < gpui_kit::px(crate::metrics::FORM_TWO_COLUMNS_MIN_WIDTH)
                        {
                            1
                        } else {
                            2
                        },
                    )
                    .child(
                        Field::new()
                            .label("Titre")
                            .required(true)
                            .child(Input::new(&self.title).disabled(self.busy)),
                    )
                    .child(
                        Field::new().label("Type").child(
                            Select::new(&self.kind)
                                .accessibility_label("Type d’entretien")
                                .disabled(self.busy),
                        ),
                    )
                    .child(
                        Field::new()
                            .label("Date")
                            .required(true)
                            .child(Input::new(&self.date).disabled(self.busy)),
                    )
                    .child(
                        Field::new()
                            .label("Heure")
                            .required(true)
                            .child(Input::new(&self.time).disabled(self.busy)),
                    )
                    .child(
                        Field::new()
                            .label("Fuseau horaire")
                            .required(true)
                            .child(Input::new(&self.timezone).disabled(self.busy)),
                    )
                    .child(
                        Field::new()
                            .label("Durée (min)")
                            .child(Input::new(&self.duration).disabled(self.busy)),
                    )
                    .child(
                        Field::new()
                            .label("Lieu")
                            .child(Input::new(&self.location).disabled(self.busy)),
                    )
                    .child(
                        Field::new()
                            .label("URL de visio")
                            .child(Input::new(&self.meeting_url).disabled(self.busy)),
                    )
                    .child(
                        Field::new()
                            .label("Résultat")
                            .child(Input::new(&self.result).disabled(self.busy)),
                    )
                    .child(
                        Field::new()
                            .label("Notes")
                            .col_span(2)
                            .child(Textarea::new(&self.notes).h_24().disabled(self.busy)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("cancel-interview")
                            .label("Annuler")
                            .disabled(self.busy)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(InterviewCanceled))),
                    )
                    .child(
                        Button::new("save-interview")
                            .primary()
                            .label(if self.busy {
                                "Enregistrement…"
                            } else if editing {
                                "Enregistrer"
                            } else {
                                "Planifier l’entretien"
                            })
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            )
    }
}

pub(crate) struct OpenApplication(pub EntityId);
pub(crate) struct InterviewsChanged;

pub(crate) fn event_kind_label(kind: &str) -> &'static str {
    match kind {
        "applied" => "Candidature envoyée",
        "response" => "Réponse reçue",
        "call" => "Appel",
        "email" => "Mail",
        "follow_up" => "Relance",
        "note" => "Note",
        "interview" => "Entretien",
        "status_change" => "Changement de statut",
        _ => "Événement",
    }
}

/// Route « Entretiens » : prochaines échéances (planifiés, triées, annulés exclus) et timeline dérivée.
pub(crate) struct InterviewsView {
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    upcoming: Vec<UpcomingInterview>,
    last_interactions: std::collections::HashMap<EntityId, UtcInstant>,
    events: Vec<EventEntry>,
    loading: bool,
    error: Option<String>,
}
impl EventEmitter<OpenApplication> for InterviewsView {}
impl EventEmitter<InterviewsChanged> for InterviewsView {}

impl InterviewsView {
    pub fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            services,
            runtime,
            upcoming: Vec::new(),
            last_interactions: std::collections::HashMap::new(),
            events: Vec::new(),
            loading: false,
            error: None,
        };
        this.refresh(cx);
        this
    }
    pub fn is_busy(&self) -> bool {
        self.loading
    }
    pub(crate) fn upcoming(&self) -> &[UpcomingInterview] {
        &self.upcoming
    }
    pub(crate) fn events(&self) -> &[EventEntry] {
        &self.events
    }
    pub(crate) fn last_interaction_count(&self) -> usize {
        self.last_interactions.len()
    }
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let task = self.runtime.spawn(async move {
            let upcoming = services.upcoming_interviews().await?;
            let mut application_ids: Vec<EntityId> = upcoming
                .iter()
                .map(|row| row.interview.application_id())
                .collect();
            application_ids.sort_by(|a, b| a.to_string().cmp(&b.to_string()));
            application_ids.dedup();
            let mut last_interactions = std::collections::HashMap::new();
            for id in application_ids {
                if let Some(at) = services.last_interaction(id).await? {
                    last_interactions.insert(id, at);
                }
            }
            let events = services.recent_events(15).await?;
            Ok::<_, crate::app::LoadError>((upcoming, last_interactions, events))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok(Ok((upcoming, last_interactions, events))) => {
                        this.upcoming = upcoming;
                        this.last_interactions = last_interactions;
                        this.events = events;
                    }
                    Ok(Err(error)) => this.error = Some(error_message(error)),
                    Err(_) => this.error = Some("Chargement interrompu. Réessayez.".into()),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn card(title: &'static str, cx: &mut Context<Self>) -> gpui_kit::Div {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(cx.theme().radius_lg)
            .bg(cx.theme().group_box)
            .border_1()
            .border_color(cx.theme().border)
            .child(div().font_semibold().child(title))
    }
}
impl Render for InterviewsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div().flex().flex_col().gap_4();
        if self.loading && self.upcoming.is_empty() && self.events.is_empty() {
            content = content.child(Spinner::new());
        }
        if let Some(error) = self.error.clone() {
            content = content
                .child(div().text_color(cx.theme().danger).child(error))
                .child(
                    Button::new("interviews-retry")
                        .ghost()
                        .label("Réessayer")
                        .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                );
        }
        let muted = cx.theme().muted_foreground;
        let mut lines = Vec::new();
        for row in &self.upcoming {
            let interview = &row.interview;
            let draft = interview.draft();
            let id = interview.application_id();
            let when = french_local_instant(draft.starts_at, &draft.timezone);
            let mut meta = vec![
                type_label(draft.kind.as_str()).to_owned(),
                when,
                draft.title.clone(),
            ];
            if let Some(duration) = draft.duration_minutes {
                meta.push(format!("{duration} min"));
            }
            if let Some(location) = &draft.location {
                meta.push(location.clone());
            }
            let application_label = match &row.company_name {
                Some(company) => format!("{} · {company}", row.application_title),
                None => row.application_title.clone(),
            };
            let last = self
                .last_interactions
                .get(&id)
                .map(|at| crate::application_details::french_instant(*at))
                .unwrap_or_else(|| "—".to_owned());
            lines.push(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().font_semibold().child(meta.join(" · ")))
                            .child(div().text_xs().text_color(muted).child(format!(
                                "{application_label} · Dernière interaction : {last}"
                            ))),
                    )
                    .child(
                        Button::new(SharedString::from(format!("open-application-{id}")))
                            .ghost()
                            .label("Ouvrir la candidature")
                            .disabled(self.loading)
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(OpenApplication(id)))),
                    ),
            );
        }
        let mut upcoming_card = Self::card("Prochaines échéances", cx)
            .child(div().flex().flex_col().gap_2().children(lines));
        if self.upcoming.is_empty() && !self.loading && self.error.is_none() {
            upcoming_card = upcoming_card.child(crate::shell::components::EmptyState::new(
                "Aucun entretien à venir",
                "Les entretiens planifiés apparaîtront ici, triés par date.",
            ));
        }
        content = content.child(upcoming_card);
        let mut event_lines = Vec::new();
        for event in &self.events {
            let application_label = match &event.company_name {
                Some(company) => format!("{} · {company}", event.application_title),
                None => event.application_title.clone(),
            };
            event_lines.push(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x_3()
                    .gap_y_1()
                    .child(div().text_color(muted).child(
                        crate::application_details::french_instant(event.occurred_at),
                    ))
                    .child(div().font_semibold().child(event_kind_label(&event.kind)))
                    .child(div().text_color(muted).child(application_label))
                    .child(div().flex_1().child(event.notes.clone())),
            );
        }
        let mut timeline_card = Self::card("Activité récente", cx)
            .child(div().flex().flex_col().gap_2().children(event_lines));
        if self.events.is_empty() && !self.loading && self.error.is_none() {
            timeline_card = timeline_card.child(crate::shell::components::EmptyState::new(
                "Aucune activité",
                "Les événements des candidatures apparaîtront ici.",
            ));
        }
        content.child(timeline_card).child(
            Button::new("interviews-refresh")
                .ghost()
                .label("Actualiser")
                .disabled(self.loading)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh(cx);
                    cx.emit(InterviewsChanged)
                })),
        )
    }
}
