//! Resume library: list, inline editor, atomic version import via the native file picker.
use crate::{app::Services, catalog::error_message};
use career_application::ResumeRow;
use career_domain::{EntityId, Resume, ResumeDraft, ResumeVersion};
use gpui_kit::component::{
    ActiveTheme, Disableable, StyledExt, WindowExt,
    button::{Button, ButtonVariants},
    form::{Field, Form},
    input::{Input, InputEvent, InputState},
    select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState},
    spinner::Spinner,
    table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow},
};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use std::sync::Arc;

pub(crate) struct ResumesChanged;
pub(crate) struct ResumeSaved;
pub(crate) struct ResumeCanceled;

#[derive(Clone)]
struct CategoryChoice {
    label: SharedString,
    value: String,
}
impl SelectItem for CategoryChoice {
    type Value = String;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &String {
        &self.value
    }
}
type CategoryChoices = Entity<SelectState<SearchableVec<CategoryChoice>>>;

pub(crate) struct ResumesView {
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    rows: Vec<ResumeRow>,
    versions: Vec<ResumeVersion>,
    selected: Option<EntityId>,
    loading: bool,
    busy: bool,
    error: Option<String>,
    editor: Option<Entity<ResumeForm>>,
    _editor_subscriptions: Vec<Subscription>,
}
impl EventEmitter<ResumesChanged> for ResumesView {}

impl ResumesView {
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
            versions: Vec::new(),
            selected: None,
            loading: false,
            busy: false,
            error: None,
            editor: None,
            _editor_subscriptions: Vec::new(),
        };
        this.refresh(window, cx);
        this
    }
    pub fn is_busy(&self, cx: &App) -> bool {
        self.busy
            || self.loading
            || self
                .editor
                .as_ref()
                .is_some_and(|form| form.read(cx).is_busy())
    }
    pub(crate) fn row_count(&self) -> usize {
        self.rows.len()
    }
    pub fn is_dirty(&self, cx: &App) -> bool {
        self.editor
            .as_ref()
            .is_some_and(|form| form.read(cx).is_dirty(cx))
    }
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.busy {
            return;
        }
        self.loading = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let selected = self.selected;
        let task = self.runtime.spawn(async move {
            let rows = services.resume_list().await?;
            let versions = match selected {
                Some(id) => services.resume_versions(id).await?,
                None => Vec::new(),
            };
            Ok::<_, crate::app::LoadError>((rows, versions))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    this.loading = false;
                    match result {
                        Ok(Ok((rows, versions))) => {
                            this.rows = rows;
                            this.versions = versions;
                        }
                        Ok(Err(error)) => this.error = Some(error_message(error)),
                        Err(_) => this.error = Some("Chargement interrompu. Réessayez.".into()),
                    }
                    cx.notify();
                    let _ = window;
                })
            });
        })
        .detach();
    }
    pub fn open_editor(
        &mut self,
        before: Option<Resume>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = cx.new(|cx| {
            ResumeForm::new(
                self.services.clone(),
                self.runtime.clone(),
                before,
                window,
                cx,
            )
        });
        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe_in(
            &form,
            window,
            |this, _, _: &ResumeSaved, window, cx| {
                this.editor = None;
                this._editor_subscriptions.clear();
                cx.emit(ResumesChanged);
                this.refresh(window, cx);
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &form,
            window,
            |this, _, _: &ResumeCanceled, window, cx| this.close_editor(window, cx),
        ));
        self._editor_subscriptions = subscriptions;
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
                .title("Abandonner ce CV ?")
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
    fn set_archived(
        &mut self,
        before: Resume,
        archived: bool,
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
        let draft = ResumeDraft {
            name: before.name().to_owned(),
            category_id: before.category_id(),
            language: before.language().to_owned(),
        };
        let task = self
            .runtime
            .spawn(async move { services.save_resume(Some(before), draft, archived).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    this.busy = false;
                    match result {
                        Ok(Ok(_)) => {
                            cx.emit(ResumesChanged);
                            this.refresh(window, cx);
                        }
                        Ok(Err(error)) => {
                            this.error = Some(error_message(error));
                            cx.notify();
                        }
                        Err(_) => {
                            this.error = Some("Archivage interrompu. Réessayez.".into());
                            cx.notify();
                        }
                    }
                })
            });
        })
        .detach();
    }
    fn select(&mut self, id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = Some(id);
        self.refresh(window, cx);
    }
    fn pick_and_import(
        &mut self,
        resume_id: EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy || self.loading {
            return;
        }
        let receiver = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choisir un fichier CV (pdf, docx, odt)".into()),
        });
        let services = self.services.clone();
        let task = self.runtime.spawn(async move {
            let picked = receiver.await;
            let path = match picked {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => return Ok(None),
                Ok(Err(error)) => {
                    return Err(crate::app::LoadError::Service(
                        career_application::ServiceError::Document(
                            career_application::DocumentError::Io(error.to_string()),
                        ),
                    ));
                }
                Err(_) => {
                    return Err(crate::app::LoadError::Service(
                        career_application::ServiceError::Document(
                            career_application::DocumentError::Io("Sélection annulée".into()),
                        ),
                    ));
                }
            };
            match path {
                Some(path) => Ok(Some(services.import_resume_version(resume_id, path).await?)),
                None => Ok(None),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| match result {
                    Ok(Ok(Some(_))) => {
                        cx.emit(ResumesChanged);
                        this.refresh(window, cx);
                    }
                    Ok(Ok(None)) => cx.notify(),
                    Ok(Err(error)) => {
                        this.error = Some(error_message(error));
                        cx.notify();
                    }
                    Err(_) => {
                        this.error = Some("Import interrompu. Réessayez.".into());
                        cx.notify();
                    }
                })
            });
        })
        .detach();
    }
}
impl Render for ResumesView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(editor) = &self.editor {
            return editor.clone().into_any_element();
        }
        let disabled = self.loading || self.busy;
        let mut body = TableBody::new();
        for row in &self.rows {
            let resume = row.resume.clone();
            let id = resume.id();
            let archived = resume.is_archived();
            let selected = self.selected == Some(id);
            let for_edit = resume.clone();
            let for_archive = resume.clone();
            let mut item = TableRow::new()
                .child(TableCell::new().child(resume.name().to_owned()))
                .child(
                    TableCell::new().child(
                        row.resume
                            .category_id()
                            .map(|_| "Catégorie liée".to_owned())
                            .unwrap_or_else(|| "—".into()),
                    ),
                )
                .child(TableCell::new().child(resume.language().to_owned()))
                .child(TableCell::new().child(row.version_count.to_string()))
                .child(TableCell::new().child(if archived { "Archivé" } else { "" }));
            item = item.child(
                TableCell::new().child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            Button::new(SharedString::from(format!("resume-versions-{id}")))
                                .ghost()
                                .label(if selected {
                                    "Versions (sélectionné)"
                                } else {
                                    "Versions"
                                })
                                .disabled(disabled)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.select(id, window, cx)
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("resume-import-{id}")))
                                .ghost()
                                .label("Importer un CV…")
                                .disabled(disabled)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.pick_and_import(id, window, cx)
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("resume-edit-{id}")))
                                .ghost()
                                .label("Modifier")
                                .disabled(disabled)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_editor(Some(for_edit.clone()), window, cx)
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("resume-archive-{id}")))
                                .ghost()
                                .label(if archived { "Restaurer" } else { "Archiver" })
                                .disabled(disabled)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.set_archived(for_archive.clone(), !archived, window, cx)
                                })),
                        ),
                ),
            );
            body = body.child(item);
        }
        if self.rows.is_empty() && !self.loading && self.error.is_none() {
            body = body.child(TableRow::new().child(
                TableCell::new().col_span(6).text_center().child(
                    crate::shell::components::EmptyState::new(
                        "Aucun CV",
                        "Importez votre premier CV (pdf, docx ou odt).",
                    ),
                ),
            ));
        }
        let mut content = div()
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
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("resumes-refresh")
                            .ghost()
                            .label("Actualiser")
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, window, cx| this.refresh(window, cx))),
                    )
                    .child(
                        Button::new("new-resume")
                            .primary()
                            .label("Nouveau CV")
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_editor(None, window, cx)
                            })),
                    ),
            )
            .child(
                Table::new()
                    .accessibility_label("CV")
                    .child(
                        TableHeader::new().child(
                            TableRow::new().children(
                                ["Nom", "Catégorie", "Langue", "Versions", "État", "Actions"]
                                    .map(|text| TableHead::new().child(text)),
                            ),
                        ),
                    )
                    .child(body),
            );
        if let Some(selected) = self.selected {
            let title = self
                .rows
                .iter()
                .find(|row| row.resume.id() == selected)
                .map(|row| row.resume.name().to_owned())
                .unwrap_or_default();
            let mut lines = Vec::new();
            for version in &self.versions {
                let v_id = version.id();
                let mut line = div()
                    .flex()
                    .flex_wrap()
                    .gap_x_3()
                    .gap_y_1()
                    .child(
                        div()
                            .font_semibold()
                            .child(format!("v{}", version.version_number())),
                    )
                    .child(version.original_name().to_owned())
                    .child(div().text_color(cx.theme().muted_foreground).child(format!(
                        "{} o · {} · sha256 {}",
                        version.size_bytes(),
                        crate::application_details::french_instant(version.created_at()),
                        &version.sha256()[..12]
                    )));
                line = line
                    .child(
                        Button::new(SharedString::from(format!("version-open-{v_id}")))
                            .ghost()
                            .label("Ouvrir une copie")
                            .disabled(disabled)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_copy(v_id, window, cx)
                            })),
                    )
                    .child(
                        Button::new(SharedString::from(format!("version-export-{v_id}")))
                            .ghost()
                            .label("Exporter…")
                            .disabled(disabled)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.export_dialog(v_id, window, cx)
                            })),
                    )
                    .child(
                        Button::new(SharedString::from(format!("version-usages-{v_id}")))
                            .ghost()
                            .label("Usages")
                            .disabled(disabled)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.show_usages(v_id, window, cx)
                            })),
                    )
                    .child(
                        Button::new(SharedString::from(format!("version-delete-{v_id}")))
                            .ghost()
                            .label("Supprimer…")
                            .disabled(disabled)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.confirm_delete_version(v_id, window, cx)
                            })),
                    );
                lines.push(line);
            }
            let mut card = div()
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded(cx.theme().radius_lg)
                .bg(cx.theme().group_box)
                .border_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .font_semibold()
                        .child(format!("Versions de « {title} »")),
                )
                .child(div().flex().flex_col().gap_2().children(lines));
            if self.versions.is_empty() && !self.loading {
                card = card.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Aucune version importée pour ce CV."),
                );
            }
            content = content.child(card);
        }
        content.into_any_element()
    }
}

impl ResumesView {
    /// Opens a private copy with the OS-associated application; the stored version is never opened for writing.
    fn open_copy(&mut self, version_id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let work_dir = services
            .cache_dir()
            .join("open")
            .join(version_id.to_string());
        let task = self
            .runtime
            .spawn(async move { services.prepare_version_copy(version_id, work_dir).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|_, cx| {
                this.update(cx, |this, cx| {
                    this.busy = false;
                    match result {
                        Ok(Ok(path)) => {
                            let opened = std::process::Command::new("explorer").arg(&path).spawn();
                            if let Err(error) = opened {
                                this.error = Some(format!(
                                    "Ouverture impossible : {error}. Copie disponible : {}",
                                    path.display()
                                ));
                            }
                            cx.notify();
                        }
                        Ok(Err(error)) => {
                            this.error = Some(error_message(error));
                            cx.notify();
                        }
                        Err(_) => {
                            this.error = Some("Copie interrompue. Réessayez.".into());
                            cx.notify();
                        }
                    }
                })
            });
        })
        .detach();
    }
    /// Export via the native directory picker; cancelling the picker is not an error.
    fn export_dialog(&mut self, version_id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        let receiver = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choisir le dossier d’export du CV".into()),
        });
        let services = self.services.clone();
        let task = self.runtime.spawn(async move {
            match receiver.await {
                Ok(Ok(Some(dirs))) => match dirs.into_iter().next() {
                    Some(dir) => Ok(Some(services.export_resume_version(version_id, dir).await?)),
                    None => Ok(None),
                },
                Ok(Ok(None)) => Ok(None),
                Ok(Err(error)) => Err(crate::app::LoadError::Service(
                    career_application::ServiceError::Document(
                        career_application::DocumentError::Io(error.to_string()),
                    ),
                )),
                Err(_) => Ok(None),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|_, cx| {
                this.update(cx, |this, cx| match result {
                    Ok(Ok(Some(path))) => {
                        this.error = None;
                        cx.notify();
                        let _ = path;
                    }
                    Ok(Ok(None)) => cx.notify(),
                    Ok(Err(error)) => {
                        this.error = Some(error_message(error));
                        cx.notify();
                    }
                    Err(_) => {
                        this.error = Some("Export interrompu. Réessayez.".into());
                        cx.notify();
                    }
                })
            });
        })
        .detach();
    }
    fn confirm_delete_version(
        &self,
        version_id: EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let weak = weak.clone();
            dialog
                .confirm()
                .title("Supprimer cette version ?")
                .description("La suppression est refusée si une candidature l’utilise encore. Le fichier versionné est supprimé du disque.")
                .ok_text("Supprimer")
                .cancel_text("Annuler")
                .on_ok(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.delete_version(version_id, window, cx)
                    });
                    true
                })
        });
    }
    fn delete_version(
        &mut self,
        version_id: EntityId,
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
        let task = self
            .runtime
            .spawn(async move { services.delete_resume_version(version_id).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    this.busy = false;
                    match result {
                        Ok(Ok(())) => {
                            cx.emit(ResumesChanged);
                            this.refresh(window, cx);
                        }
                        Ok(Err(error)) => {
                            this.error = Some(error_message(error));
                            cx.notify();
                        }
                        Err(_) => {
                            this.error = Some("Suppression interrompue. Réessayez.".into());
                            cx.notify();
                        }
                    }
                })
            });
        })
        .detach();
    }
    fn show_usages(&mut self, version_id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        self.busy = true;
        cx.notify();
        let services = self.services.clone();
        let task = self
            .runtime
            .spawn(async move { services.version_usages(version_id).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    this.busy = false;
                    match result {
                        Ok(Ok(count)) => {
                            let weak = cx.entity().downgrade();
                            window.open_alert_dialog(cx, move |dialog, _, _| {
                                dialog
                                    .confirm()
                                    .show_cancel(false)
                                    .ok_text("OK")
                                    .title("Usages de cette version")
                                    .description(format!(
                                        "{count} candidature(s) référence(nt) cette version de CV."
                                    ))
                            });
                            let _ = weak;
                        }
                        Ok(Err(error)) => {
                            this.error = Some(error_message(error));
                            cx.notify();
                        }
                        Err(_) => {
                            this.error = Some("Lecture interrompue. Réessayez.".into());
                            cx.notify();
                        }
                    }
                })
            });
        })
        .detach();
    }
}

pub(crate) struct ResumeForm {
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    before: Option<Resume>,
    name: Entity<InputState>,
    category: CategoryChoices,
    language: Entity<InputState>,
    busy: bool,
    error: Option<String>,
    baseline: Vec<String>,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<ResumeSaved> for ResumeForm {}
impl EventEmitter<ResumeCanceled> for ResumeForm {}

impl ResumeForm {
    pub fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        before: Option<Resume>,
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
        let category = cx.new(|cx| {
            let mut state = SelectState::new(
                SearchableVec::new(vec![CategoryChoice {
                    label: "Aucune catégorie".into(),
                    value: String::new(),
                }]),
                None,
                window,
                cx,
            );
            let selected = before
                .as_ref()
                .and_then(|r| r.category_id())
                .map(|id| id.to_string())
                .unwrap_or_default();
            state.set_selected_value(&selected, window, cx);
            state
        });
        let name = input(
            window,
            cx,
            before
                .as_ref()
                .map(|r| r.name().to_owned())
                .unwrap_or_default(),
            "CV Full Stack 2026",
        );
        let language = input(
            window,
            cx,
            before
                .as_ref()
                .map(|r| r.language().to_owned())
                .unwrap_or_else(|| "fr".to_owned()),
            "fr",
        );
        let mut this = Self {
            services,
            runtime,
            before,
            name,
            category,
            language,
            busy: false,
            error: None,
            baseline: Vec::new(),
            _subscriptions: Vec::new(),
        };
        this.baseline = this.snapshot(cx);
        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe(&this.name, |_, _, _: &InputEvent, cx| cx.notify()));
        subscriptions.push(cx.subscribe(&this.language, |_, _, _: &InputEvent, cx| cx.notify()));
        subscriptions.push(cx.subscribe(
            &this.category,
            |_, _, _: &SelectEvent<SearchableVec<CategoryChoice>>, cx| cx.notify(),
        ));
        this._subscriptions = subscriptions;
        this.refresh_categories(window, cx);
        this
    }
    fn text(&self, input: &Entity<InputState>, cx: &App) -> String {
        input.read(cx).value().to_string()
    }
    fn snapshot(&self, cx: &App) -> Vec<String> {
        vec![
            self.text(&self.name, cx),
            self.category
                .read(cx)
                .selected_value()
                .cloned()
                .unwrap_or_default(),
            self.text(&self.language, cx),
        ]
    }
    pub fn is_dirty(&self, cx: &App) -> bool {
        self.snapshot(cx) != self.baseline
    }
    pub fn is_busy(&self) -> bool {
        self.busy
    }
    fn refresh_categories(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let services = self.services.clone();
        let runtime = self.runtime.clone();
        let selected = self.category.read(cx).selected_value().cloned();
        cx.spawn_in(window, async move |this, cx| {
            let task = runtime.spawn(async move { services.catalog().await });
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    if let Ok(Ok(catalog)) = result {
                        let mut choices = vec![CategoryChoice {
                            label: "Aucune catégorie".into(),
                            value: String::new(),
                        }];
                        choices.extend(
                            catalog
                                .categories
                                .iter()
                                .filter(|category| category.archived_at.is_none())
                                .map(|category| CategoryChoice {
                                    label: category.name.as_str().to_owned().into(),
                                    value: category.id.to_string(),
                                }),
                        );
                        this.category.update(cx, |state, cx| {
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
    fn draft(&self, cx: &App) -> ResumeDraft {
        let value = self
            .category
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_default();
        ResumeDraft {
            name: self.text(&self.name, cx),
            category_id: if value.is_empty() {
                None
            } else {
                value.parse().ok()
            },
            language: self.text(&self.language, cx),
        }
    }
    pub fn set_category_default(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(resume) = &self.before else {
            return;
        };
        let category_value = self
            .category
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_default();
        let Ok(category_id) = category_value.parse::<EntityId>() else {
            self.error = Some("Choisissez d’abord une catégorie.".into());
            cx.notify();
            return;
        };
        self.busy = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let resume_id = resume.id();
        let task = self
            .runtime
            .spawn(async move { services.set_default_resume(category_id, resume_id).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(Ok(())) => cx.emit(ResumeSaved),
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
    pub fn save(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let draft = self.draft(cx);
        if let Err(error) = draft.clone().validated() {
            self.error = Some(error.message().into());
            cx.notify();
            return;
        }
        let archived = self.before.as_ref().is_some_and(|r| r.is_archived());
        self.busy = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let before = self.before.clone();
        let task = self
            .runtime
            .spawn(async move { services.save_resume(before, draft, archived).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(Ok(_)) => cx.emit(ResumeSaved),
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
impl Render for ResumeForm {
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
                            .label("Nom")
                            .required(true)
                            .child(Input::new(&self.name).disabled(self.busy)),
                    )
                    .child(
                        Field::new().label("Catégorie").child(
                            Select::new(&self.category)
                                .accessibility_label("Catégorie du CV")
                                .placeholder("Aucune catégorie…")
                                .search_placeholder("Rechercher…")
                                .disabled(self.busy),
                        ),
                    )
                    .child(
                        Field::new()
                            .label("Langue")
                            .required(true)
                            .child(Input::new(&self.language).disabled(self.busy)),
                    ),
            )
            .when(
                self.before
                    .as_ref()
                    .is_some_and(|r| r.category_id().is_some()),
                |this| {
                    this.child(
                        Button::new("resume-default-category")
                            .ghost()
                            .label("Définir comme CV par défaut de la catégorie")
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.set_category_default(window, cx)
                            })),
                    )
                },
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("cancel-resume")
                            .label("Annuler")
                            .disabled(self.busy)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ResumeCanceled))),
                    )
                    .child(
                        Button::new("save-resume")
                            .primary()
                            .label(if self.busy {
                                "Enregistrement…"
                            } else if editing {
                                "Enregistrer"
                            } else {
                                "Créer le CV"
                            })
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            )
    }
}
