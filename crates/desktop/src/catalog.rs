//! Catalog editing and ID-backed choices; entities retain controls across navigation.
mod selectors;
use crate::app::{CatalogMutation, LoadError, Services};
use career_application::{Catalog, CategoryInput, CompanyInput, RepositoryError, ServiceError};
use career_domain::{EntityId, normalize_name};
use gpui_kit::component::{
    ActiveTheme, Disableable, StyledExt, WindowExt,
    button::{Button, ButtonVariant, ButtonVariants},
    checkbox::Checkbox,
    form::{Field, Form},
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    spinner::Spinner,
    tab::{Tab, TabBar},
    table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow},
};
use gpui_kit::{
    AppContext, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
pub(crate) use selectors::CatalogSelectors;
use std::sync::Arc;

pub(crate) struct CatalogChanged;
#[derive(Clone, Copy, PartialEq, Eq)]
enum CatalogKind {
    Company,
    Category,
}
pub(crate) struct CatalogView {
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    catalog: Catalog,
    kind: CatalogKind,
    editing: Option<EntityId>,
    dirty: bool,
    busy: bool,
    loading: bool,
    show_archived: bool,
    page: usize,
    error: Option<String>,
    invalid: Option<&'static str>,
    name: Entity<InputState>,
    website: Entity<InputState>,
    careers: Entity<InputState>,
    sector: Entity<InputState>,
    country: Entity<InputState>,
    color: Entity<InputState>,
    notes: Entity<TextareaState>,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<CatalogChanged> for CatalogView {}
pub(crate) fn error_message(error: LoadError) -> String {
    match error {
        LoadError::Service(ServiceError::Validation(error)) => error.message().into(),
        LoadError::Service(ServiceError::Repository(RepositoryError::Reference))
        | LoadError::Repository(RepositoryError::Reference) => {
            "Suppression impossible : cet élément est utilisé par une candidature ou d’autres données. Vous pouvez l’archiver.".into()
        }
        LoadError::Service(ServiceError::Repository(RepositoryError::Conflict)) => {
            "Une catégorie portant ce nom existe déjà.".into()
        }
        other => other.to_string(),
    }
}
impl CatalogView {
    pub fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let website = cx.new(|cx| InputState::new(window, cx).placeholder("https://…"));
        let careers = cx.new(|cx| InputState::new(window, cx).placeholder("https://…"));
        let sector = cx.new(|cx| InputState::new(window, cx));
        let country = cx.new(|cx| InputState::new(window, cx).placeholder("FR, CH…"));
        let color = cx.new(|cx| InputState::new(window, cx).default_value("#4879d7"));
        let notes = cx.new(|cx| TextareaState::new(window, cx));
        let mut subscriptions = Vec::new();
        for input in [&name, &website, &careers, &sector, &country, &color] {
            subscriptions.push(cx.subscribe(input, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.dirty = true;
                    this.invalid = None;
                    cx.notify();
                }
            }));
        }
        subscriptions.push(cx.subscribe(&notes, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.dirty = true;
                cx.notify();
            }
        }));
        let mut this = Self {
            services,
            runtime,
            catalog: Catalog::default(),
            kind: CatalogKind::Company,
            editing: None,
            dirty: false,
            busy: false,
            loading: false,
            show_archived: false,
            page: 0,
            error: None,
            invalid: None,
            name,
            website,
            careers,
            sector,
            country,
            color,
            notes,
            _subscriptions: subscriptions,
        };
        this.refresh(window, cx);
        this
    }
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
    pub fn is_busy(&self) -> bool {
        self.busy
    }
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dirty {
            self.error =
                Some("Enregistrez ou annulez les modifications avant d’actualiser.".into());
            cx.notify();
            return;
        }
        if self.loading || self.busy {
            return;
        }
        self.loading = true;
        let services = self.services.clone();
        let task = self.runtime.spawn(async move { services.catalog().await });
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    this.loading = false;
                    match result {
                        Ok(Ok(catalog)) => {
                            this.catalog = catalog;
                            this.error = None;
                            if let Some(id) = this.editing {
                                this.fill(Some(id), window, cx);
                            }
                            this.page = this
                                .page
                                .min(this.visible_rows().len().saturating_sub(1) / 25);
                        }
                        Ok(Err(error)) => this.error = Some(error_message(error)),
                        Err(_) => this.error = Some("Lecture interrompue. Réessayez.".into()),
                    }
                    cx.notify();
                })
            });
        })
        .detach();
    }
    fn fill(&mut self, id: Option<EntityId>, window: &mut Window, cx: &mut Context<Self>) {
        let mut values = [
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            "#4879d7".into(),
            String::new(),
        ];
        self.editing = id;
        match self.kind {
            CatalogKind::Company => {
                if let Some(company) = self
                    .catalog
                    .companies
                    .iter()
                    .find(|company| Some(company.id) == id)
                {
                    values[0] = company.name.as_str().into();
                    values[1] = company.website.clone().unwrap_or_default();
                    values[2] = company.careers_url.clone().unwrap_or_default();
                    values[3] = company.sector.clone().unwrap_or_default();
                    values[4] = company.country.clone().unwrap_or_default();
                    values[6] = company.notes.clone();
                } else {
                    self.editing = None;
                }
            }
            CatalogKind::Category => {
                if let Some(category) = self
                    .catalog
                    .categories
                    .iter()
                    .find(|category| Some(category.id) == id)
                {
                    values[0] = category.name.clone();
                    values[5] = category.color.clone();
                } else {
                    self.editing = None;
                }
            }
        }
        for (input, value) in [
            &self.name,
            &self.website,
            &self.careers,
            &self.sector,
            &self.country,
            &self.color,
        ]
        .into_iter()
        .zip(values.iter())
        {
            input.update(cx, |state, cx| state.set_value(value.clone(), window, cx));
        }
        self.notes.update(cx, |state, cx| {
            state.set_value(values[6].clone(), window, cx)
        });
        self.dirty = false;
        self.invalid = None;
    }
    fn edit(&mut self, id: Option<EntityId>, window: &mut Window, cx: &mut Context<Self>) {
        if self.dirty {
            self.error =
                Some("Enregistrez ou annulez les modifications avant de changer d’élément.".into());
            cx.notify();
            return;
        }
        self.error = None;
        self.fill(id, window, cx);
        self.name.update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        let mutation = if self.kind == CatalogKind::Company {
            let mut input = CompanyInput::new(self.name.read(cx).value().to_string());
            input.website = self.website.read(cx).value().to_string();
            input.careers_url = self.careers.read(cx).value().to_string();
            input.sector = self.sector.read(cx).value().to_string();
            input.country = self.country.read(cx).value().to_string();
            input.notes = self.notes.read(cx).value().to_string();
            CatalogMutation::SaveCompany(self.editing, input)
        } else {
            CatalogMutation::SaveCategory(
                self.editing,
                CategoryInput::new(
                    self.name.read(cx).value().to_string(),
                    self.color.read(cx).value().to_string(),
                ),
            )
        };
        self.mutate(mutation, window, cx);
    }
    fn mutate(&mut self, mutation: CatalogMutation, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        self.busy = true;
        self.error = None;
        self.invalid = None;
        cx.notify();
        let services = self.services.clone();
        let task = self
            .runtime
            .spawn(async move { services.mutate_catalog(mutation).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    this.busy = false;
                    match result {
                        Ok(Ok(id)) => {
                            this.editing = id;
                            this.dirty = false;
                            cx.emit(CatalogChanged);
                            this.refresh(window, cx);
                        }
                        Ok(Err(error)) => {
                            if let LoadError::Service(ServiceError::Validation(error)) = &error {
                                this.invalid = Some(error.field());
                            }
                            this.error = Some(error_message(error));
                        }
                        Err(_) => this.error = Some("Opération interrompue. Réessayez.".into()),
                    }
                    cx.notify();
                })
            });
        })
        .detach();
    }
    fn confirm_delete(
        &mut self,
        id: EntityId,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let operation = if self.kind == CatalogKind::Company {
            CatalogMutation::DeleteCompany(id)
        } else {
            CatalogMutation::DeleteCategory(id)
        };
        let weak = cx.entity().downgrade();
        window.open_alert_dialog(cx,move|dialog,_,_|{
            let operation=operation.clone();let weak=weak.clone();
            dialog.confirm().title(format!("Supprimer « {name} » ?")).description("La suppression est définitive. Les éléments encore utilisés ne peuvent pas être supprimés.")
                .ok_text("Supprimer").ok_variant(ButtonVariant::Danger).cancel_text("Annuler")
                .on_ok(move|_,window,cx|{let _=weak.update(cx,|this,cx|this.mutate(operation.clone(),window,cx));true})
        });
    }
    fn visible_rows(&self) -> Vec<(EntityId, String, bool)> {
        match self.kind {
            CatalogKind::Company => self
                .catalog
                .companies
                .iter()
                .filter(|company| self.show_archived || company.archived_at.is_none())
                .map(|company| {
                    (
                        company.id,
                        company.name.as_str().to_owned(),
                        company.archived_at.is_some(),
                    )
                })
                .collect(),
            CatalogKind::Category => self
                .catalog
                .categories
                .iter()
                .filter(|category| self.show_archived || category.archived_at.is_none())
                .map(|category| {
                    (
                        category.id,
                        category.name.clone(),
                        category.archived_at.is_some(),
                    )
                })
                .collect(),
        }
    }
    fn input_field(
        &self,
        key: &'static str,
        label: &'static str,
        input: &Entity<InputState>,
        cx: &Context<Self>,
    ) -> Field {
        let mut field = Field::new()
            .label(label)
            .required(key == "name")
            .child(Input::new(input).disabled(self.busy || self.loading));
        if self.invalid == Some(key) {
            let error = self.error.clone().unwrap_or_default();
            field = field.description_fn(move |_, cx| {
                div().text_color(cx.theme().danger).child(error.clone())
            });
        }
        let _ = cx;
        field
    }
}
impl Render for CatalogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.visible_rows();
        let count = rows.len();
        let kind = self.kind;
        let disabled = self.busy || self.loading;
        let duplicates = if kind == CatalogKind::Company {
            let name = normalize_name(&self.name.read(cx).value());
            !name.is_empty()
                && self.catalog.companies.iter().any(|company| {
                    Some(company.id) != self.editing && company.name.normalized() == name
                })
        } else {
            false
        };
        let columns: u16 = if window.viewport_size().width
            < gpui_kit::px(crate::metrics::FORM_TWO_COLUMNS_MIN_WIDTH)
        {
            1
        } else {
            2
        };
        let mut form = Form::new()
            .columns(usize::from(columns))
            .child(self.input_field("name", "Nom", &self.name, cx));
        if kind == CatalogKind::Company {
            form = form
                .child(self.input_field("website", "Site web", &self.website, cx))
                .child(self.input_field("careers_url", "Site carrière", &self.careers, cx))
                .child(self.input_field("sector", "Secteur", &self.sector, cx))
                .child(self.input_field("country", "Code pays", &self.country, cx))
                .child(
                    Field::new()
                        .label("Notes")
                        .col_span(columns)
                        .child(Textarea::new(&self.notes).disabled(disabled).h_24()),
                );
        } else {
            form = form.child(self.input_field("color", "Couleur (#RRGGBB)", &self.color, cx));
        }
        let form = form.footer(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("catalog-save")
                        .primary()
                        .label(if self.busy {
                            "Enregistrement…"
                        } else {
                            "Enregistrer"
                        })
                        .disabled(disabled || !self.dirty)
                        .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                )
                .child(
                    Button::new("catalog-cancel")
                        .label("Annuler")
                        .disabled(disabled)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.error = None;
                            this.fill(this.editing, window, cx);
                            cx.notify();
                        })),
                ),
        );
        let mut body = TableBody::new();
        for (id, name, archived) in rows.into_iter().skip(self.page * 25).take(25) {
            let label = name.clone();
            let row_disabled = disabled || self.dirty;
            body = body.child(
                TableRow::new()
                    .child(TableCell::new().child(name))
                    .child(TableCell::new().child(if archived { "Archivée" } else { "Active" }))
                    .child(
                        TableCell::new().child(
                            div()
                                .flex()
                                .gap_2()
                                .child(
                                    Button::new(SharedString::from(format!("edit-{id}")))
                                        .ghost()
                                        .label("Modifier")
                                        .disabled(row_disabled)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.edit(Some(id), window, cx)
                                        })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("archive-{id}")))
                                        .ghost()
                                        .label(if archived { "Restaurer" } else { "Archiver" })
                                        .disabled(row_disabled)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.mutate(
                                                if kind == CatalogKind::Company {
                                                    CatalogMutation::ArchiveCompany(id, !archived)
                                                } else {
                                                    CatalogMutation::ArchiveCategory(id, !archived)
                                                },
                                                window,
                                                cx,
                                            )
                                        })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("delete-{id}")))
                                        .ghost()
                                        .label("Supprimer…")
                                        .disabled(row_disabled)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.confirm_delete(id, label.clone(), window, cx)
                                        })),
                                ),
                        ),
                    ),
            );
        }
        div().flex().flex_col().gap_4()
            .child(TabBar::new("catalog-kind").selected_index(if kind==CatalogKind::Company{0}else{1}).child(Tab::new().label("Entreprises")).child(Tab::new().label("Catégories"))
                .on_click(cx.listener(|this,ix:&usize,window,cx|{if this.dirty||this.busy{return;}this.kind=if *ix==0{CatalogKind::Company}else{CatalogKind::Category};this.page=0;this.fill(None,window,cx);this.error=None;cx.notify();})))
            .child(div().flex().flex_wrap().justify_between().gap_3()
                .child(Button::new("catalog-new").label(if kind==CatalogKind::Company{"Nouvelle entreprise"}else{"Nouvelle catégorie"}).disabled(disabled||self.dirty).on_click(cx.listener(|this,_,window,cx|this.edit(None,window,cx))))
                .child(Checkbox::new("catalog-archived").label("Inclure les archives").checked(self.show_archived).on_change(cx.listener(|this,value,_,cx|{this.show_archived=*value;this.page=0;cx.notify();})))
                .child(Button::new("catalog-reload").ghost().label("Actualiser").disabled(disabled||self.dirty).on_click(cx.listener(|this,_,window,cx|this.refresh(window,cx)))))
            .when(self.loading,|this|this.child(Spinner::new()))
            .when_some(self.error.clone(),|this,message|this.child(div().id("catalog-error").role(gpui_kit::Role::Alert).text_color(cx.theme().danger).child(message)))
            .child(Table::new().accessibility_label(if kind==CatalogKind::Company{"Entreprises"}else{"Catégories"}).child(TableHeader::new().child(TableRow::new().child(TableHead::new().child("Nom")).child(TableHead::new().child("État")).child(TableHead::new().child("Actions")))).child(body))
            .when(count==0&&!self.loading,|this|this.child("Aucun élément. Ajoutez-en un avec le formulaire ci-dessous."))
            .child(div().flex().gap_3().items_center().child(format!("{} éléments · page {}",count,self.page+1))
                .child(Button::new("catalog-previous").label("Précédent").disabled(self.page==0).on_click(cx.listener(|this,_,_,cx|{this.page=this.page.saturating_sub(1);cx.notify();})))
                .child(Button::new("catalog-next").label("Suivant").disabled((self.page+1)*25>=count).on_click(cx.listener(|this,_,_,cx|{this.page+=1;cx.notify();}))))
            .child(div().font_semibold().child(if self.editing.is_some(){"Modifier"}else if kind==CatalogKind::Company{"Nouvelle entreprise"}else{"Nouvelle catégorie"}))
            .when(duplicates,|this|this.child("Une entreprise de ce nom existe déjà. Vous pouvez utiliser l’existante ou poursuivre pour créer un doublon."))
            .when(self.dirty,|this|this.child(div().text_color(cx.theme().muted_foreground).child("Modifications non enregistrées")))
            .child(form)
    }
}
