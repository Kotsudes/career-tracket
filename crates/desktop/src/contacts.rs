//! Contact list (search, pagination, archive) and its inline editor; N:M linking lives in the application sheet.
use crate::{app::Services, catalog::error_message};
use career_application::{CONTACT_PAGE_SIZE, ContactQuery, ContactRow};
use career_domain::{Contact, ContactDraft, EntityId};
use gpui_kit::component::{
    ActiveTheme, Disableable, Selectable, WindowExt,
    button::{Button, ButtonVariant, ButtonVariants},
    form::{Field, Form},
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState},
    spinner::Spinner,
    table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow},
};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use std::sync::Arc;

pub(crate) struct ContactsChanged;
pub(crate) struct ContactSaved;
pub(crate) struct ContactCanceled;

#[derive(Clone)]
struct CompanyChoice {
    label: SharedString,
    value: String,
}
impl SelectItem for CompanyChoice {
    type Value = String;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &String {
        &self.value
    }
}
type CompanyChoices = Entity<SelectState<SearchableVec<CompanyChoice>>>;

pub(crate) struct ContactsView {
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    rows: Vec<ContactRow>,
    total: u32,
    page: u32,
    loading: bool,
    busy: bool,
    error: Option<String>,
    search: Entity<InputState>,
    show_archived: bool,
    editor: Option<Entity<ContactForm>>,
    _search_subscription: Subscription,
    _editor_subscriptions: Vec<Subscription>,
}
impl EventEmitter<ContactsChanged> for ContactsView {}

impl ContactsView {
    pub fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Nom, entreprise, poste…"));
        let search_subscription = cx.subscribe(&search, |this, _, _: &InputEvent, cx| {
            this.page = 0;
            this.refresh(cx);
        });
        let mut this = Self {
            services,
            runtime,
            rows: Vec::new(),
            total: 0,
            page: 0,
            loading: false,
            busy: false,
            error: None,
            search,
            show_archived: false,
            editor: None,
            _search_subscription: search_subscription,
            _editor_subscriptions: Vec::new(),
        };
        this.refresh(cx);
        this
    }
    pub fn is_busy(&self, cx: &App) -> bool {
        self.busy
            || self
                .editor
                .as_ref()
                .is_some_and(|form| form.read(cx).is_busy())
    }
    pub fn is_dirty(&self, cx: &App) -> bool {
        self.editor
            .as_ref()
            .is_some_and(|form| form.read(cx).is_dirty(cx))
    }
    pub fn editor_is_none(&self) -> bool {
        self.editor.is_none()
    }
    fn query(&self, cx: &App) -> ContactQuery {
        ContactQuery {
            search: self.search.read(cx).value().to_string(),
            show_archived: self.show_archived,
        }
    }
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.busy {
            return;
        }
        self.loading = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let query = self.query(cx);
        let offset = self.page.saturating_mul(CONTACT_PAGE_SIZE);
        let task = self
            .runtime
            .spawn(async move { services.contact_page(&query, offset).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok(Ok(page)) => {
                        if page.rows.is_empty() && this.page > 0 {
                            this.page -= 1;
                            this.refresh(cx);
                            return;
                        }
                        this.total = page.total;
                        this.rows = page.rows;
                    }
                    Ok(Err(error)) => this.error = Some(error_message(error)),
                    Err(_) => this.error = Some("Chargement interrompu. Réessayez.".into()),
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub fn open_editor(
        &mut self,
        before: Option<Contact>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = cx.new(|cx| {
            ContactForm::new(
                self.services.clone(),
                self.runtime.clone(),
                before,
                window,
                cx,
            )
        });
        self._editor_subscriptions = vec![
            cx.subscribe_in(&form, window, |this, _, _: &ContactSaved, _, cx| {
                this.editor = None;
                this._editor_subscriptions.clear();
                cx.emit(ContactsChanged);
                this.refresh(cx);
            }),
            cx.subscribe_in(&form, window, |this, _, _: &ContactCanceled, window, cx| {
                this.close_editor(window, cx)
            }),
        ];
        self.editor = Some(form);
        cx.notify();
    }
    fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                .title("Abandonner ce contact ?")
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
    fn set_archived(&mut self, id: EntityId, archived: bool, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let task = self
            .runtime
            .spawn(async move { services.set_contact_archived(id, archived).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(Ok(())) => {
                        cx.emit(ContactsChanged);
                        this.refresh(cx);
                    }
                    Ok(Err(error)) => this.error = Some(error_message(error)),
                    Err(_) => this.error = Some("Archivage interrompu. Réessayez.".into()),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn delete(&mut self, id: EntityId, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let task = self
            .runtime
            .spawn(async move { services.delete_contact(id).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(Ok(())) => {
                        cx.emit(ContactsChanged);
                        this.refresh(cx);
                    }
                    Ok(Err(error)) => this.error = Some(error_message(error)),
                    Err(_) => this.error = Some("Suppression interrompue. Réessayez.".into()),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn confirm_delete(
        &self,
        id: EntityId,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let weak = weak.clone();
            dialog.confirm().title("Supprimer ce contact ?").description(format!("« {name} » sera supprimé et retiré des candidatures associées. L’historique textuel des événements est conservé."))
                .ok_text("Supprimer définitivement").cancel_text("Annuler").ok_variant(ButtonVariant::Danger)
                .on_ok(move |_, _, cx| { let _ = weak.update(cx, |this, cx| this.delete(id, cx)); true })
        });
    }
}
impl Render for ContactsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(editor) = &self.editor {
            return editor.clone().into_any_element();
        }
        let disabled = self.loading || self.busy;
        let filtered = !self.query(cx).is_default();
        let mut body = TableBody::new();
        for row in &self.rows {
            let contact = row.contact.clone();
            let id = contact.id();
            let name = contact.draft().full_name();
            let archived = row.archived;
            let mut item = TableRow::new()
                .child(TableCell::new().child(name.clone()))
                .child(
                    TableCell::new().child(row.company_name.clone().unwrap_or_else(|| "—".into())),
                )
                .child(
                    TableCell::new().child(
                        contact
                            .draft()
                            .job_title
                            .clone()
                            .unwrap_or_else(|| "—".into()),
                    ),
                )
                .child(
                    TableCell::new().child(
                        contact
                            .draft()
                            .phone
                            .clone()
                            .unwrap_or_else(|| "Non renseigné".into()),
                    ),
                )
                .child(TableCell::new().child(row.applications.to_string()))
                .child(TableCell::new().child(if archived { "Archivé" } else { "" }));
            item = item.child(
                TableCell::new().child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            Button::new(SharedString::from(format!("contact-edit-{id}")))
                                .ghost()
                                .label("Modifier")
                                .disabled(disabled)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_editor(Some(contact.clone()), window, cx)
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("contact-archive-{id}")))
                                .ghost()
                                .label(if archived { "Restaurer" } else { "Archiver" })
                                .disabled(disabled)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_archived(id, !archived, cx)
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("contact-delete-{id}")))
                                .ghost()
                                .label("Supprimer…")
                                .disabled(disabled)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.confirm_delete(id, name.clone(), window, cx)
                                })),
                        ),
                ),
            );
            body = body.child(item);
        }
        if self.rows.is_empty() && !self.loading && self.error.is_none() {
            let (title, description) = if filtered {
                (
                    "Aucun résultat",
                    "Aucun contact ne correspond à cette recherche.",
                )
            } else {
                ("Aucun contact", "Ajoutez vos recruteurs et interlocuteurs.")
            };
            body = body.child(TableRow::new().child(
                TableCell::new().col_span(7).text_center().child(
                    crate::shell::components::EmptyState::new(title, description),
                ),
            ));
        }
        div()
            .flex()
            .flex_col()
            .gap_4()
            .when(self.loading, |this| this.child(Spinner::new()))
            .when_some(self.error.clone(), |this, error| {
                this.child(div().text_color(cx.theme().danger).child(error))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Recherche"),
                            )
                            .child(
                                Input::new(&self.search)
                                    .aria_label("Rechercher un contact")
                                    .w(gpui_kit::px(340.)),
                            ),
                    )
                    .child(
                        Button::new("contacts-toggle-archived")
                            .ghost()
                            .label(if self.show_archived {
                                "Masquer les archivés"
                            } else {
                                "Afficher les archivés"
                            })
                            .selected(self.show_archived)
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_archived = !this.show_archived;
                                this.page = 0;
                                this.refresh(cx);
                            })),
                    ),
            )
            .child(
                Table::new()
                    .accessibility_label("Contacts")
                    .child(
                        TableHeader::new().child(
                            TableRow::new().children(
                                [
                                    "Nom",
                                    "Entreprise",
                                    "Poste",
                                    "Téléphone",
                                    "Candidatures",
                                    "État",
                                    "Actions",
                                ]
                                .map(|text| TableHead::new().child(text)),
                            ),
                        ),
                    )
                    .child(body),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_2()
                    .child(format!(
                        "{} contact{} · page {}",
                        self.total,
                        if self.total > 1 { "s" } else { "" },
                        self.page + 1
                    ))
                    .child(
                        Button::new("contacts-previous")
                            .label("Précédent")
                            .disabled(disabled || self.page == 0)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.page = this.page.saturating_sub(1);
                                this.refresh(cx);
                            })),
                    )
                    .child(
                        Button::new("contacts-next")
                            .label("Suivant")
                            .disabled(disabled || (self.page + 1) * CONTACT_PAGE_SIZE >= self.total)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.page = this.page.saturating_add(1);
                                this.refresh(cx);
                            })),
                    )
                    .child(
                        Button::new("contacts-refresh")
                            .ghost()
                            .label("Actualiser")
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                    ),
            )
            .into_any_element()
    }
}

pub(crate) struct ContactForm {
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    before: Option<Contact>,
    first_name: Entity<InputState>,
    last_name: Entity<InputState>,
    company: CompanyChoices,
    job_title: Entity<InputState>,
    phone: Entity<InputState>,
    email: Entity<InputState>,
    linkedin: Entity<InputState>,
    role: Entity<InputState>,
    notes: Entity<TextareaState>,
    busy: bool,
    error: Option<String>,
    invalid: Option<&'static str>,
    duplicates: Vec<String>,
    baseline: Vec<String>,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<ContactSaved> for ContactForm {}
impl EventEmitter<ContactCanceled> for ContactForm {}

impl ContactForm {
    pub fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        before: Option<Contact>,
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
        let draft = before.as_ref().map(|c| c.draft().clone());
        let company = cx.new(|cx| {
            let mut state = SelectState::new(
                SearchableVec::new(vec![CompanyChoice {
                    label: "Aucune entreprise".into(),
                    value: String::new(),
                }]),
                None,
                window,
                cx,
            );
            if let Some(company) = draft.as_ref().and_then(|d| d.company_id) {
                state.set_selected_value(&company.to_string(), window, cx);
            } else {
                state.set_selected_value(&String::new(), window, cx);
            }
            state
        });
        let first_name = input(
            window,
            cx,
            draft
                .as_ref()
                .map(|d| d.first_name.clone())
                .unwrap_or_default(),
            "Prénom",
        );
        let last_name = input(
            window,
            cx,
            draft
                .as_ref()
                .map(|d| d.last_name.clone())
                .unwrap_or_default(),
            "Nom",
        );
        let job_title = input(
            window,
            cx,
            draft
                .as_ref()
                .and_then(|d| d.job_title.clone())
                .unwrap_or_default(),
            "Poste",
        );
        let phone = input(
            window,
            cx,
            draft
                .as_ref()
                .and_then(|d| d.phone.clone())
                .unwrap_or_default(),
            "Téléphone",
        );
        let email = input(
            window,
            cx,
            draft
                .as_ref()
                .and_then(|d| d.email.clone())
                .unwrap_or_default(),
            "prenom.nom@entreprise.fr",
        );
        let linkedin = input(
            window,
            cx,
            draft
                .as_ref()
                .and_then(|d| d.linkedin_url.clone())
                .unwrap_or_default(),
            "https://www.linkedin.com/in/…",
        );
        let role = input(
            window,
            cx,
            draft
                .as_ref()
                .and_then(|d| d.role.clone())
                .unwrap_or_default(),
            "RH, recruteur, manager…",
        );
        let notes = cx.new(|cx| {
            TextareaState::new(window, cx)
                .default_value(draft.as_ref().map(|d| d.notes.clone()).unwrap_or_default())
        });
        let mut this = Self {
            services,
            runtime,
            before,
            first_name,
            last_name,
            company,
            job_title,
            phone,
            email,
            linkedin,
            role,
            notes,
            busy: false,
            error: None,
            invalid: None,
            duplicates: Vec::new(),
            baseline: Vec::new(),
            _subscriptions: Vec::new(),
        };
        this.baseline = this.snapshot(cx);
        let mut subscriptions = Vec::new();
        subscriptions.push(
            cx.subscribe(&this.first_name, |this, _, _: &InputEvent, cx| {
                this.refresh_duplicates(cx);
                cx.notify()
            }),
        );
        subscriptions.push(
            cx.subscribe(&this.last_name, |this, _, _: &InputEvent, cx| {
                this.refresh_duplicates(cx);
                cx.notify()
            }),
        );
        subscriptions.push(cx.subscribe(
            &this.company,
            |this, _, _: &SelectEvent<SearchableVec<CompanyChoice>>, cx| {
                this.refresh_duplicates(cx);
                cx.notify()
            },
        ));
        this._subscriptions = subscriptions;
        this.refresh_companies(window, cx);
        this.refresh_duplicates(cx);
        this
    }
    fn text(&self, input: &Entity<InputState>, cx: &App) -> String {
        input.read(cx).value().to_string()
    }
    fn snapshot(&self, cx: &App) -> Vec<String> {
        let mut values = vec![
            self.text(&self.first_name, cx),
            self.text(&self.last_name, cx),
            self.company
                .read(cx)
                .selected_value()
                .cloned()
                .unwrap_or_default(),
            self.text(&self.job_title, cx),
            self.text(&self.phone, cx),
            self.text(&self.email, cx),
            self.text(&self.linkedin, cx),
            self.text(&self.role, cx),
            self.notes.read(cx).value().to_string(),
        ];
        values.shrink_to_fit();
        values
    }
    pub fn is_dirty(&self, cx: &App) -> bool {
        self.snapshot(cx) != self.baseline
    }
    pub fn is_busy(&self) -> bool {
        self.busy
    }
    fn refresh_companies(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let services = self.services.clone();
        let runtime = self.runtime.clone();
        let selected = self.company.read(cx).selected_value().cloned();
        cx.spawn_in(window, async move |this, cx| {
            let task = runtime.spawn(async move { services.catalog().await });
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    if let Ok(Ok(catalog)) = result {
                        let mut choices = vec![CompanyChoice {
                            label: "Aucune entreprise".into(),
                            value: String::new(),
                        }];
                        choices.extend(
                            catalog
                                .companies
                                .iter()
                                .filter(|company| {
                                    company.archived_at.is_none()
                                        || this
                                            .before
                                            .as_ref()
                                            .and_then(|c| c.draft().company_id)
                                            .is_some_and(|id| id == company.id)
                                })
                                .map(|company| CompanyChoice {
                                    label: company.name.as_str().to_owned().into(),
                                    value: company.id.to_string(),
                                }),
                        );
                        this.company.update(cx, |state, cx| {
                            state.set_items(SearchableVec::new(choices), window, cx);
                            if let Some(selected) = &selected {
                                state.set_selected_value(selected, window, cx);
                            }
                        });
                    }
                    cx.notify();
                })
            });
        })
        .detach();
    }
    fn refresh_duplicates(&mut self, cx: &mut Context<Self>) {
        let draft = self.draft(cx);
        if draft.first_name.trim().is_empty() && draft.last_name.trim().is_empty() {
            self.duplicates = Vec::new();
            return;
        }
        let services = self.services.clone();
        let except = self.before.as_ref().map(|c| c.id());
        let task = self
            .runtime
            .spawn(async move { services.contact_duplicates(draft, except).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(Ok(rows)) = result {
                    this.duplicates = rows
                        .iter()
                        .map(|row| row.contact.draft().full_name())
                        .collect();
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn draft(&self, cx: &App) -> ContactDraft {
        let optional = |value: String| {
            let value = value.trim().to_owned();
            (!value.is_empty()).then_some(value)
        };
        ContactDraft {
            first_name: self.text(&self.first_name, cx),
            last_name: self.text(&self.last_name, cx),
            company_id: {
                let value = self
                    .company
                    .read(cx)
                    .selected_value()
                    .cloned()
                    .unwrap_or_default();
                if value.is_empty() {
                    None
                } else {
                    value.parse().ok()
                }
            },
            job_title: optional(self.text(&self.job_title, cx)),
            phone: optional(self.text(&self.phone, cx)),
            email: optional(self.text(&self.email, cx)),
            linkedin_url: optional(self.text(&self.linkedin, cx)),
            role: optional(self.text(&self.role, cx)),
            notes: self.notes.read(cx).value().to_string(),
        }
    }
    pub fn save(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let draft = self.draft(cx);
        let validated = draft.clone().validated();
        if let Err(error) = validated {
            self.invalid = Some(error.field());
            self.error = Some(error.message().into());
            cx.notify();
            return;
        }
        self.busy = true;
        self.error = None;
        self.invalid = None;
        cx.notify();
        let services = self.services.clone();
        let before = self.before.clone();
        let task = self
            .runtime
            .spawn(async move { services.save_contact(before, draft).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(Ok(_)) => cx.emit(ContactSaved),
                    Ok(Err(error)) => {
                        this.error = Some(error_message(error));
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
impl Render for ContactForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editing = self.before.is_some();
        div()
            .flex()
            .flex_col()
            .gap_4()
            .when_some(self.error.clone(), |this, error| {
                this.child(div().text_color(cx.theme().danger).child(error))
            })
            .when(!self.duplicates.is_empty(), |this| {
                this.child(
                    div()
                        .text_color(cx.theme().warning)
                        .child(format!("Doublon possible : {}", self.duplicates.join(", "))),
                )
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
                            .label("Prénom")
                            .child(Input::new(&self.first_name).disabled(self.busy)),
                    )
                    .child(
                        Field::new()
                            .label("Nom")
                            .required(true)
                            .child(Input::new(&self.last_name).disabled(self.busy)),
                    )
                    .child(
                        Field::new().label("Entreprise").child(
                            Select::new(&self.company)
                                .accessibility_label("Entreprise du contact")
                                .placeholder("Aucune entreprise…")
                                .search_placeholder("Rechercher…")
                                .disabled(self.busy),
                        ),
                    )
                    .child(
                        Field::new()
                            .label("Poste")
                            .child(Input::new(&self.job_title).disabled(self.busy)),
                    )
                    .child(
                        Field::new()
                            .label("Téléphone")
                            .child(Input::new(&self.phone).disabled(self.busy)),
                    )
                    .child(
                        Field::new()
                            .label("E-mail")
                            .child(Input::new(&self.email).disabled(self.busy)),
                    )
                    .child(
                        Field::new()
                            .label("LinkedIn")
                            .child(Input::new(&self.linkedin).disabled(self.busy)),
                    )
                    .child(
                        Field::new()
                            .label("Rôle")
                            .child(Input::new(&self.role).disabled(self.busy)),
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
                        Button::new("cancel-contact")
                            .label("Annuler")
                            .disabled(self.busy)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ContactCanceled))),
                    )
                    .child(
                        Button::new("save-contact")
                            .primary()
                            .label(if self.busy {
                                "Enregistrement…"
                            } else if editing {
                                "Enregistrer"
                            } else {
                                "Créer le contact"
                            })
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            )
    }
}
