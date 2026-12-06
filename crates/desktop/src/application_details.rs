//! Read-only application detail sheet; editing reuses the shared draft editor.
use crate::{
    app::Services,
    applications::{EditApplication, french_date, label},
    catalog::error_message,
    draft::controls::{CONTRACTS, STATUSES},
    interviews::{
        InterviewCanceled, InterviewForm, InterviewSaved, french_local_instant, state_label,
        type_label,
    },
};
use career_application::{ApplicationRow, ContactQuery, ContactRow, StatusHistoryEntry};
use career_domain::{EntityId, Interview, InterviewState, RemoteType, UtcInstant, format_salary};
use gpui_kit::component::{
    ActiveTheme, Disableable, StyledExt, WindowExt,
    button::{Button, ButtonVariants},
    select::{SearchableVec, Select, SelectItem, SelectState},
    spinner::Spinner,
};
use gpui_kit::{
    AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use std::sync::Arc;

pub(crate) struct CloseDetails;
pub(crate) struct DetailsChanged;

#[derive(Clone)]
struct ContactChoice {
    label: SharedString,
    value: String,
}
impl SelectItem for ContactChoice {
    type Value = String;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &String {
        &self.value
    }
}
type ContactChoices = Entity<SelectState<SearchableVec<ContactChoice>>>;

pub(crate) struct ApplicationDetails {
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    id: EntityId,
    row: Option<ApplicationRow>,
    history: Vec<StatusHistoryEntry>,
    contacts: Vec<ContactRow>,
    choices: ContactChoices,
    interviews: Vec<Interview>,
    editor: Option<Entity<InterviewForm>>,
    loading: bool,
    busy: bool,
    error: Option<String>,
    _editor_subscriptions: Vec<Subscription>,
}
impl EventEmitter<CloseDetails> for ApplicationDetails {}
impl EventEmitter<DetailsChanged> for ApplicationDetails {}
impl EventEmitter<EditApplication> for ApplicationDetails {}

/// UTC instants are displayed in local-style French short form jj/mm/aaaa HH:mm.
pub(crate) fn french_instant(value: UtcInstant) -> String {
    let iso = value.to_string();
    let mut parts = iso.split('T');
    let date = parts.next().unwrap_or("");
    let time = parts.next().unwrap_or("");
    let mut d = date.split('-');
    let (y, m, day) = (d.next(), d.next(), d.next());
    let hour = &time[..time.len().min(5)];
    match (y, m, day) {
        (Some(y), Some(m), Some(day)) => format!("{day}/{m}/{y} {hour}"),
        _ => iso,
    }
}

fn remote_label(value: Option<RemoteType>) -> &'static str {
    match value {
        None => "Non précisé",
        Some(RemoteType::Onsite) => "Sur site",
        Some(RemoteType::Hybrid) => "Hybride",
        Some(RemoteType::Remote) => "À distance",
    }
}

impl ApplicationDetails {
    pub fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        id: EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let choices = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(Vec::<ContactChoice>::new()),
                None,
                window,
                cx,
            )
        });
        let mut this = Self {
            services,
            runtime,
            id,
            row: None,
            history: Vec::new(),
            contacts: Vec::new(),
            choices,
            interviews: Vec::new(),
            editor: None,
            loading: false,
            busy: false,
            error: None,
            _editor_subscriptions: Vec::new(),
        };
        this.reload(window, cx);
        this
    }
    pub fn is_busy(&self, cx: &gpui_kit::App) -> bool {
        self.loading
            || self.busy
            || self
                .editor
                .as_ref()
                .is_some_and(|form| form.read(cx).is_busy())
    }
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let id = self.id;
        let task = self.runtime.spawn(async move {
            let row = services.application_row(id).await?;
            let history = services.application_history(id).await?;
            let contacts = services.application_contacts(id).await?;
            let interviews = services.application_interviews(id).await?;
            let page = services
                .contact_page(
                    &ContactQuery {
                        show_archived: false,
                        ..Default::default()
                    },
                    0,
                )
                .await?;
            Ok::<_, crate::app::LoadError>((row, history, contacts, interviews, page))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    this.loading = false;
                    match result {
                        Ok(Ok((row, history, contacts, interviews, page))) => {
                            this.row = row;
                            this.history = history;
                            this.interviews = interviews;
                            let linked: Vec<String> = contacts
                                .iter()
                                .map(|c| c.contact.id().to_string())
                                .collect();
                            this.contacts = contacts;
                            let mut choices: Vec<ContactChoice> = page
                                .rows
                                .into_iter()
                                .filter(|row| !linked.contains(&row.contact.id().to_string()))
                                .map(|row| ContactChoice {
                                    label: format!(
                                        "{}{}",
                                        row.contact.draft().full_name(),
                                        row.company_name
                                            .as_ref()
                                            .map(|name| format!(" · {name}"))
                                            .unwrap_or_default()
                                    )
                                    .into(),
                                    value: row.contact.id().to_string(),
                                })
                                .collect();
                            choices.sort_by(|a, b| a.label.cmp(&b.label));
                            this.choices.update(cx, |state, cx| {
                                state.set_items(SearchableVec::new(choices), window, cx)
                            });
                        }
                        Ok(Err(error)) => this.error = Some(error_message(error)),
                        Err(_) => this.error = Some("Chargement interrompu. Réessayez.".into()),
                    }
                    cx.notify();
                })
            });
        })
        .detach();
    }
    fn link_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(value) = self.choices.read(cx).selected_value().cloned() else {
            return;
        };
        let Ok(contact_id) = value.parse::<EntityId>() else {
            return;
        };
        if self.busy || self.loading {
            return;
        }
        self.busy = true;
        cx.notify();
        let services = self.services.clone();
        let id = self.id;
        let task = self
            .runtime
            .spawn(async move { services.associate_contact(id, contact_id).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    this.busy = false;
                    match result {
                        Ok(Ok(())) => {
                            cx.emit(DetailsChanged);
                            this.reload(window, cx);
                        }
                        Ok(Err(error)) => {
                            this.error = Some(error_message(error));
                            cx.notify();
                        }
                        Err(_) => {
                            this.error = Some("Association interrompue. Réessayez.".into());
                            cx.notify();
                        }
                    }
                })
            });
        })
        .detach();
    }
    fn unlink(&mut self, contact_id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        self.busy = true;
        cx.notify();
        let services = self.services.clone();
        let id = self.id;
        let task = self
            .runtime
            .spawn(async move { services.dissociate_contact(id, contact_id).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    this.busy = false;
                    match result {
                        Ok(Ok(())) => {
                            cx.emit(DetailsChanged);
                            this.reload(window, cx);
                        }
                        Ok(Err(error)) => {
                            this.error = Some(error_message(error));
                            cx.notify();
                        }
                        Err(_) => {
                            this.error = Some("Retrait interrompu. Réessayez.".into());
                            cx.notify();
                        }
                    }
                })
            });
        })
        .detach();
    }
    fn set_archived(&mut self, archived: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let id = self.id;
        let task = self
            .runtime
            .spawn(async move { services.set_application_archived(id, archived).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    this.busy = false;
                    match result {
                        Ok(Ok(())) => {
                            cx.emit(DetailsChanged);
                            this.reload(window, cx);
                        }
                        Ok(Err(error)) => this.error = Some(error_message(error)),
                        Err(_) => this.error = Some("Archivage interrompu. Réessayez.".into()),
                    }
                    cx.notify();
                })
            });
        })
        .detach();
    }
    pub fn open_interview_editor(
        &mut self,
        before: Option<Interview>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let services = self.services.clone();
        let runtime = self.runtime.clone();
        let application_id = self.id;
        let form =
            cx.new(|cx| InterviewForm::new(services, runtime, application_id, before, window, cx));
        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe_in(
            &form,
            window,
            |this, _, _: &InterviewSaved, window, cx| {
                this.editor = None;
                this._editor_subscriptions.clear();
                cx.emit(DetailsChanged);
                this.reload(window, cx);
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &form,
            window,
            |this, _, _: &InterviewCanceled, window, cx| this.close_interview_editor(window, cx),
        ));
        self._editor_subscriptions = subscriptions;
        self.editor = Some(form);
        cx.notify();
    }
    fn close_interview_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dirty = self
            .editor
            .as_ref()
            .is_some_and(|form| form.read(cx).is_dirty(cx));
        if !dirty {
            self.editor = None;
            self._editor_subscriptions.clear();
            cx.notify();
            return;
        }
        let weak = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let weak = weak.clone();
            dialog
                .confirm()
                .title("Abandonner cet entretien ?")
                .description("Les modifications non enregistrées seront perdues.")
                .ok_text("Abandonner")
                .cancel_text("Continuer la saisie")
                .on_ok(move |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.editor = None;
                        this._editor_subscriptions.clear();
                        cx.notify();
                    });
                    true
                })
        });
    }
    fn set_interview_state(
        &mut self,
        before: Interview,
        state: InterviewState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy || self.loading {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let id = self.id;
        let draft = before.draft().clone();
        let task = self.runtime.spawn(async move {
            services
                .save_interview(id, Some(before), draft, state)
                .await
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    this.busy = false;
                    match result {
                        Ok(Ok(_)) => {
                            cx.emit(DetailsChanged);
                            this.reload(window, cx);
                        }
                        Ok(Err(error)) => {
                            this.error = Some(error_message(error));
                            cx.notify();
                        }
                        Err(_) => {
                            this.error = Some("Mise à jour interrompue. Réessayez.".into());
                            cx.notify();
                        }
                    }
                })
            });
        })
        .detach();
    }
    fn history_line(entry: &StatusHistoryEntry, muted: gpui_kit::Hsla) -> impl IntoElement {
        let date = french_instant(entry.changed_at);
        let transition = match entry.old_status {
            None => format!("Création : {}", label(STATUSES, entry.new_status.as_str())),
            Some(old) => format!(
                "{} → {}",
                label(STATUSES, old.as_str()),
                label(STATUSES, entry.new_status.as_str())
            ),
        };
        div()
            .flex()
            .flex_wrap()
            .gap_x_4()
            .gap_y_1()
            .child(div().text_color(muted).child(date))
            .child(transition)
    }
    fn entry(label: &'static str, value: String, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(label),
            )
            .child(value)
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
impl Render for ApplicationDetails {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(editor) = &self.editor {
            return div()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    Button::new("details-back")
                        .ghost()
                        .label("Retour à la fiche")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.close_interview_editor(window, cx)
                        })),
                )
                .child(editor.clone().into_any_element());
        }
        let mut content = div().flex().flex_col().gap_4();
        if self.loading && self.row.is_none() {
            content = content.child(Spinner::new());
        }
        if let Some(error) = self.error.clone() {
            content = content
                .child(div().text_color(cx.theme().danger).child(error))
                .child(
                    Button::new("details-retry")
                        .ghost()
                        .label("Réessayer")
                        .on_click(cx.listener(|this, _, window, cx| this.reload(window, cx))),
                );
        }
        if let Some(row) = self.row.clone() {
            let application = row.application.clone();
            let for_edit = application.clone();
            let archived = row.archived;
            let draft = application.draft();
            let fields = draft.fields();
            let salary = match (fields.salary_min, fields.salary_max, &fields.currency) {
                (Some(min), Some(max), Some(currency)) => format!(
                    "{} – {} {}",
                    format_salary(Some(min)),
                    format_salary(Some(max)),
                    currency
                ),
                (Some(min), None, Some(currency)) => {
                    format!("dès {} {}", format_salary(Some(min)), currency)
                }
                (None, Some(max), Some(currency)) => {
                    format!("jusqu’à {} {}", format_salary(Some(max)), currency)
                }
                _ => "—".to_owned(),
            };
            let subtitle = [
                Some(row.company_name.clone()),
                fields.country.clone(),
                Some(label(CONTRACTS, fields.contract_type.as_str()).to_owned()),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
            content = content
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_between()
                        .items_start()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(gpui_kit::rems(crate::metrics::PAGE_TITLE))
                                        .font_semibold()
                                        .child(draft.title().as_str().to_owned()),
                                )
                                .child(
                                    div()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(subtitle),
                                ),
                        )
                        .child(
                            Button::new("details-archive")
                                .ghost()
                                .label(if row.archived {
                                    "Restaurer"
                                } else {
                                    "Archiver"
                                })
                                .disabled(self.loading || self.busy)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.set_archived(!archived, window, cx)
                                })),
                        )
                        .child(
                            Button::new("details-edit")
                                .label("Modifier")
                                .disabled(self.loading)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(EditApplication(for_edit.clone()))
                                })),
                        ),
                )
                .child(
                    div().flex().flex_wrap().gap_3().child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Statut"),
                            )
                            .child(label(STATUSES, draft.status().as_str())),
                    ),
                )
                .when(row.archived, |this| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Candidature archivée"),
                    )
                })
                .child(
                    Self::card("Informations", cx).child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_x_8()
                            .gap_y_3()
                            .child(Self::entry("Catégorie", row.category_name.clone(), cx))
                            .child(Self::entry(
                                "Candidature",
                                draft
                                    .applied_date()
                                    .map(french_date)
                                    .unwrap_or_else(|| "—".into()),
                                cx,
                            ))
                            .child(Self::entry(
                                "Pays",
                                fields.country.clone().unwrap_or_else(|| "—".into()),
                                cx,
                            ))
                            .child(Self::entry(
                                "Ville",
                                fields.city.clone().unwrap_or_else(|| "—".into()),
                                cx,
                            ))
                            .child(Self::entry(
                                "Début",
                                fields
                                    .start_date
                                    .map(french_date)
                                    .unwrap_or_else(|| "À convenir".into()),
                                cx,
                            ))
                            .child(Self::entry(
                                "Contrat",
                                label(CONTRACTS, fields.contract_type.as_str()).to_owned(),
                                cx,
                            ))
                            .child(Self::entry(
                                "Télétravail",
                                remote_label(fields.remote_type).to_owned(),
                                cx,
                            ))
                            .child(Self::entry(
                                "Source",
                                fields.source.clone().unwrap_or_else(|| "—".into()),
                                cx,
                            ))
                            .child(Self::entry("Salaire annuel", salary, cx))
                            .child(Self::entry(
                                "Intérêt",
                                fields
                                    .interest
                                    .map(|value| format!("{value}/5"))
                                    .unwrap_or_else(|| "—".into()),
                                cx,
                            ))
                            .child(Self::entry(
                                "URL de l’offre",
                                fields.offer_url.clone().unwrap_or_else(|| "—".into()),
                                cx,
                            )),
                    ),
                );
            let history = self.history.clone();
            let muted = cx.theme().muted_foreground;
            let mut lines = Vec::new();
            for entry in &history {
                lines.push(Self::history_line(entry, muted));
            }
            let history_card =
                Self::card("Historique", cx).child(div().flex().flex_col().gap_2().children(lines));
            content = content.child(history_card);
            let contacts = self.contacts.clone();
            let mut contact_lines = Vec::new();
            for contact in &contacts {
                let contact_id = contact.contact.id();
                let label = format!(
                    "{}{}",
                    contact.contact.draft().full_name(),
                    contact
                        .contact
                        .draft()
                        .role
                        .as_ref()
                        .map(|role| format!(" · {role}"))
                        .unwrap_or_default()
                );
                contact_lines.push(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(label)
                        .child(
                            Button::new(SharedString::from(format!("unlink-contact-{contact_id}")))
                                .ghost()
                                .label("Retirer")
                                .disabled(self.busy || self.loading)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.unlink(contact_id, window, cx)
                                })),
                        ),
                );
            }
            let mut contacts_card = Self::card("Contacts", cx)
                .child(div().flex().flex_col().gap_2().children(contact_lines))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .items_center()
                        .child(
                            Select::new(&self.choices)
                                .accessibility_label("Associer un contact")
                                .placeholder("Associer un contact…")
                                .search_placeholder("Rechercher…")
                                .disabled(self.busy || self.loading)
                                .flex_1(),
                        )
                        .child(
                            Button::new("link-contact")
                                .label("Associer")
                                .disabled(self.busy || self.loading)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.link_selected(window, cx)
                                })),
                        ),
                );
            if contacts.is_empty() {
                contacts_card = contacts_card.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Aucun contact associé."),
                );
            }
            content = content.child(contacts_card);
            let interviews = self.interviews.clone();
            let mut interview_lines = Vec::new();
            for interview in &interviews {
                let interview_id = interview.id();
                let draft = interview.draft();
                let when = french_local_instant(draft.starts_at, &draft.timezone);
                let mut meta = vec![
                    type_label(draft.kind.as_str()).to_owned(),
                    when,
                    state_label(interview.state()).to_owned(),
                ];
                if let Some(duration) = draft.duration_minutes {
                    meta.push(format!("{duration} min"));
                }
                if let Some(location) = &draft.location {
                    meta.push(location.clone());
                }
                let mut line = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_x_3()
                            .gap_y_1()
                            .child(div().font_semibold().child(draft.title.clone()))
                            .child(div().text_color(muted).child(meta.join(" · "))),
                    );
                if interview.state() == InterviewState::Planned {
                    let for_edit = interview.clone();
                    let for_complete = interview.clone();
                    let for_cancel = interview.clone();
                    line =
                        line.child(
                            div()
                                .flex()
                                .gap_2()
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "interview-edit-{interview_id}"
                                    )))
                                    .ghost()
                                    .label("Reporter")
                                    .disabled(self.busy || self.loading)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_interview_editor(
                                            Some(for_edit.clone()),
                                            window,
                                            cx,
                                        )
                                    })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "interview-complete-{interview_id}"
                                    )))
                                    .ghost()
                                    .label("Terminer")
                                    .disabled(self.busy || self.loading)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.set_interview_state(
                                            for_complete.clone(),
                                            InterviewState::Completed,
                                            window,
                                            cx,
                                        )
                                    })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "interview-cancel-{interview_id}"
                                    )))
                                    .ghost()
                                    .label("Annuler")
                                    .disabled(self.busy || self.loading)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.set_interview_state(
                                            for_cancel.clone(),
                                            InterviewState::Cancelled,
                                            window,
                                            cx,
                                        )
                                    })),
                                ),
                        );
                }
                interview_lines.push(line);
            }
            let mut interviews_card = Self::card("Entretiens", cx)
                .child(div().flex().flex_col().gap_2().children(interview_lines))
                .child(
                    Button::new("add-interview")
                        .ghost()
                        .label("+ Ajouter un entretien")
                        .disabled(self.busy || self.loading)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_interview_editor(None, window, cx)
                        })),
                );
            if interviews.is_empty() {
                interviews_card = interviews_card.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Aucun entretien pour cette candidature."),
                );
            }
            content = content.child(interviews_card);
            if !fields.description.is_empty() {
                content = content.child(
                    Self::card("Description de l’offre", cx).child(fields.description.clone()),
                );
            }
            if !fields.notes.is_empty() {
                content = content.child(Self::card("Notes", cx).child(fields.notes.clone()));
            }
        }
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                Button::new("details-back")
                    .ghost()
                    .label("Retour à la liste")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CloseDetails))),
            )
            .child(content)
    }
}
