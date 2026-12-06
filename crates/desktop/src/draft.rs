//! Retained application editor. Input conversion lives here; validation in domain.
pub(crate) mod controls;
use crate::{
    app::{LoadError, Services},
    catalog::{CatalogSelectors, error_message},
};
use career_domain::{Application, ApplicationDraft, ValidationError};
use controls::Controls;
use gpui_kit::component::{
    ActiveTheme, Disableable, WindowExt,
    button::{Button, ButtonVariants},
    form::{Field, Form},
    input::InputEvent,
    select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState},
};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use std::sync::Arc;

pub(crate) struct DraftSaved;
pub(crate) struct DraftCanceled;
pub(crate) struct ManageCatalog;

#[derive(Clone)]
struct VersionChoice {
    label: SharedString,
    value: String,
}
impl SelectItem for VersionChoice {
    type Value = String;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &String {
        &self.value
    }
}
type VersionChoices = Entity<SelectState<SearchableVec<VersionChoice>>>;

pub(crate) struct DraftView {
    controls: Controls,
    choices: Entity<CatalogSelectors>,
    resume: VersionChoices,
    resume_touched: bool,
    before: Option<Application>,
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    busy: bool,
    error: Option<String>,
    invalid: Option<&'static str>,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<DraftSaved> for DraftView {}
impl EventEmitter<DraftCanceled> for DraftView {}
impl EventEmitter<ManageCatalog> for DraftView {}
impl DraftView {
    pub fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        before: Option<Application>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let controls = Controls::new(before.as_ref().map(|app| app.draft()), window, cx);
        let initial = before
            .as_ref()
            .map(|app| (app.draft().company_id(), app.draft().category_id()));
        let choices = cx.new(|cx| {
            CatalogSelectors::new(services.clone(), runtime.clone(), initial, window, cx)
        });
        let resume = cx.new(|cx| {
            let mut state = SelectState::new(
                SearchableVec::new(vec![VersionChoice {
                    label: "Aucun CV".into(),
                    value: String::new(),
                }]),
                None,
                window,
                cx,
            );
            let selected = before
                .as_ref()
                .and_then(|app| app.draft().fields().resume_version_id)
                .map(|id| id.to_string())
                .unwrap_or_default();
            state.set_selected_value(&selected, window, cx);
            state
        });
        let mut subscriptions = vec![
            cx.observe(&choices, |this, _, cx| {
                this.apply_category_default(cx);
                cx.notify();
            }),
            cx.observe(&controls.status, |_, _, cx| cx.notify()),
            cx.subscribe(
                &resume,
                |this, _, _: &SelectEvent<SearchableVec<VersionChoice>>, cx| {
                    this.resume_touched = true;
                    cx.notify();
                },
            ),
        ];
        for (_, _, input) in controls.inputs() {
            subscriptions.push(cx.subscribe(input, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.invalid = None;
                    this.error = None;
                    cx.notify();
                }
            }));
        }
        controls
            .title
            .update(cx, |state, cx| state.focus(window, cx));
        let this = Self {
            controls,
            choices,
            resume,
            resume_touched: false,
            before,
            services,
            runtime,
            busy: false,
            error: None,
            invalid: None,
            _subscriptions: subscriptions,
        };
        this.refresh_resumes(window, cx);
        this
    }
    pub fn is_dirty(&self, cx: &App) -> bool {
        self.controls.changed(cx)
            || self.choices.read(cx).changed(cx)
            || self.resume_touched
                && self
                    .resume
                    .read(cx)
                    .selected_value()
                    .cloned()
                    .unwrap_or_default()
                    != self
                        .before
                        .as_ref()
                        .and_then(|app| app.draft().fields().resume_version_id)
                        .map(|id| id.to_string())
                        .unwrap_or_default()
    }
    pub fn is_busy(&self) -> bool {
        self.busy
    }
    pub fn is_editing(&self) -> bool {
        self.before.is_some()
    }
    pub fn refresh_choices(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.choices
            .update(cx, |state, cx| state.refresh(window, cx));
        self.refresh_resumes(window, cx);
    }
    fn refresh_resumes(&self, window: &mut Window, cx: &mut Context<Self>) {
        let services = self.services.clone();
        let runtime = self.runtime.clone();
        let resume = self.resume.clone();
        let selected = self.resume.read(cx).selected_value().cloned();
        cx.spawn_in(window, async move |_, cx| {
            let task = runtime.spawn(async move { services.resume_version_choices().await });
            let result = task.await;
            let _ = cx.update(|window, cx| {
                resume.update(cx, |state, cx| {
                    let mut choices = vec![VersionChoice {
                        label: "Aucun CV".into(),
                        value: String::new(),
                    }];
                    choices.extend(
                        result
                            .ok()
                            .and_then(|inner| inner.ok())
                            .unwrap_or_default()
                            .into_iter()
                            .map(|row| VersionChoice {
                                label: format!(
                                    "{} · v{} ({})",
                                    row.resume_name, row.version_number, row.original_name
                                )
                                .into(),
                                value: row.version_id.to_string(),
                            }),
                    );
                    state.set_items(SearchableVec::new(choices), window, cx);
                    if let Some(selected) = &selected {
                        state.set_selected_value(selected, window, cx);
                    }
                });
            });
        })
        .detach();
    }
    /// On category change while creating, preselect the category's default resume (latest version).
    fn apply_category_default(&self, cx: &mut Context<Self>) {
        if self.before.is_some() || self.resume_touched {
            return;
        }
        let Some((_, category)) = self.choices.read(cx).selection(cx) else {
            return;
        };
        let services = self.services.clone();
        let runtime = self.runtime.clone();
        let resume = self.resume.clone();
        cx.spawn(async move |_, cx| {
            let task = runtime.spawn(async move {
                let default = services.default_resume_for_category(category).await?;
                let choices = services.resume_version_choices().await?;
                Ok::<_, LoadError>((default, choices))
            });
            let result = task.await;
            let _ = cx.update(|cx| {
                if let Some(window) = cx.windows().into_iter().next() {
                    let _ = window.update(cx, |_, window, cx| {
                        resume.update(cx, |state, cx| {
                            if let Ok(Ok((Some(default_resume), choices))) = &result {
                                let latest = choices
                                    .iter()
                                    .filter(|row| row.resume_id == *default_resume)
                                    .max_by_key(|row| row.version_number)
                                    .map(|row| row.version_id.to_string());
                                if let Some(value) = latest {
                                    state.set_selected_value(&value, window, cx);
                                }
                            }
                        });
                    });
                }
            });
        })
        .detach();
    }
    fn set_busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        self.busy = busy;
        self.choices
            .update(cx, |state, cx| state.set_disabled(busy, cx));
        cx.notify();
    }
    fn validation_error(&mut self, error: ValidationError, cx: &mut Context<Self>) {
        self.invalid = Some(error.field());
        self.error = Some(error.message().into());
        cx.notify();
    }
    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.choices.read(cx).is_ready() {
            return;
        }
        let Some((company, category)) = self.choices.read(cx).selection(cx) else {
            self.validation_error(
                ValidationError::new("catalog", "Choisissez une entreprise et une catégorie"),
                cx,
            );
            return;
        };
        let resume_value = self
            .resume
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_default();
        let resume = if resume_value.is_empty() {
            None
        } else {
            resume_value.parse().ok()
        };
        let draft = match self.controls.draft(company, category, resume, cx) {
            Ok(draft) => draft,
            Err(error) => {
                self.validation_error(error, cx);
                return;
            }
        };
        self.invalid = None;
        self.error = None;
        self.set_busy(true, cx);
        let services = self.services.clone();
        let check = draft.clone();
        let except = self.before.as_ref().map(|app| app.id());
        let task = self
            .runtime
            .spawn(async move { services.application_duplicates(check, except).await });
        cx.spawn_in(window,async move |this,cx| {
            let result=task.await;
            let _=cx.update(|window,cx|this.update(cx,|this,cx| {
                this.set_busy(false,cx);
                match result {
                    Ok(Ok(duplicates)) if !duplicates.is_empty()=>{
                        let weak=cx.entity().downgrade();
                        let names=duplicates.iter().take(3).map(|row|format!("{} — {}",row.company_name,row.application.draft().title().as_str())).collect::<Vec<_>>().join("\n");
                        window.open_alert_dialog(cx,move |dialog,_,_|{
                            let weak=weak.clone();let draft=draft.clone();
                            dialog.confirm().title("Candidature similaire détectée").description(format!("Une URL identique ou un même poste dans cette entreprise existe déjà :\n{names}\nVous pouvez poursuivre si ce doublon est souhaité."))
                                .ok_text("Enregistrer quand même").cancel_text("Revenir au formulaire")
                                .on_ok(move |_,_,cx|{let _=weak.update(cx,|this,cx|this.persist(draft.clone(),cx));true})
                        });
                    },
                    Ok(Ok(_))=>this.persist(draft,cx),
                    Ok(Err(error))=>this.error=Some(error_message(error)),
                    Err(_)=>this.error=Some("Vérification interrompue. Réessayez.".into()),
                }
                cx.notify();
            }));
        }).detach();
    }
    fn persist(&mut self, draft: ApplicationDraft, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.set_busy(true, cx);
        let services = self.services.clone();
        let before = self.before.clone();
        let task = self
            .runtime
            .spawn(async move { services.save_application(before, draft).await });
        cx.spawn(async move |this,cx|{
            let result=task.await;
            let _=this.update(cx,|this,cx|{
                this.set_busy(false,cx);
                match result {
                    Ok(Ok(_))=>cx.emit(DraftSaved),
                    Ok(Err(LoadError::Repository(career_application::RepositoryError::Conflict)))
                    | Ok(Err(LoadError::Service(career_application::ServiceError::Repository(career_application::RepositoryError::Conflict)))) =>this.error=Some("Cette candidature a changé depuis son ouverture. Conservez votre saisie, puis annulez et rouvrez-la pour actualiser.".into()),
                    Ok(Err(error))=>this.error=Some(error_message(error)),
                    Err(_)=>this.error=Some("Enregistrement interrompu. Réessayez.".into()),
                }
                cx.notify();
            });
        }).detach();
    }
}
impl Render for DraftView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let columns: u16 = if window.viewport_size().width
            < gpui_kit::px(crate::metrics::FORM_TWO_COLUMNS_MIN_WIDTH)
        {
            1
        } else {
            2
        };
        let mut text_fields = self
            .controls
            .text_fields(self.busy, self.invalid, self.error.clone(), cx)
            .into_iter();
        let identity = Form::new()
            .columns(usize::from(columns))
            .children(text_fields.by_ref().take(2));
        let form = Form::new()
            .columns(usize::from(columns))
            .children(text_fields)
            .children(
                self.controls
                    .select_fields(self.busy, self.invalid, self.error.clone()),
            )
            .child(
                Field::new().label("CV envoyé").child(
                    Select::new(&self.resume)
                        .accessibility_label("Version de CV envoyée")
                        .placeholder("Aucun CV…")
                        .search_placeholder("Rechercher…")
                        .disabled(self.busy),
                ),
            )
            .children(self.controls.long_fields(self.busy, columns));
        div().flex().flex_col().gap_4()
            .child(identity)
            .child(self.choices.clone())
            .child(Button::new("manage-draft-catalog").label("Gérer les entreprises et catégories…").disabled(self.busy).on_click(cx.listener(|_,_,_,cx|cx.emit(ManageCatalog))))
            .when_some(self.error.clone(),|this,error|this.child(div().text_color(cx.theme().danger).child(error)))
            .child(form)
            .child(div().text_sm().text_color(cx.theme().muted_foreground).child("Salaires annuels en EUR, CHF, USD, GBP ou CAD, avec au plus deux décimales. Le CV par défaut d’une catégorie est présélectionné à la création."))
            .child(div().flex().justify_end().gap_2()
                .child(Button::new("cancel-draft").label("Annuler").disabled(self.busy).on_click(cx.listener(|_,_,_,cx|cx.emit(DraftCanceled))))
                .child(Button::new("save-draft").primary().label(if self.busy{"Enregistrement…"}else{"Enregistrer"}).disabled(self.busy||!self.choices.read(cx).is_ready()).on_click(cx.listener(|this,_,window,cx|this.save(window,cx)))))
    }
}
