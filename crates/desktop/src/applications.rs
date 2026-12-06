//! Bounded application table with search, combined filters, user sorting and detail entry.
use crate::{
    app::Services,
    catalog::error_message,
    draft::controls::{CONTRACTS, STATUSES},
};
use career_application::{
    ApplicationQuery, ApplicationRow, ApplicationSort, PAGE_SIZE, SortColumn, SortDirection,
};
use career_domain::{Application, CivilDate, ContractType, EntityId};
use gpui_kit::component::{
    ActiveTheme, Disableable, Selectable, WindowExt,
    button::{Button, ButtonVariant, ButtonVariants},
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
pub(crate) struct EditApplication(pub Application);
pub(crate) struct ApplicationsChanged;
pub(crate) struct ShowApplication(pub ApplicationRow);

#[derive(Clone)]
struct FilterChoice {
    label: SharedString,
    value: String,
}
impl SelectItem for FilterChoice {
    type Value = String;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &String {
        &self.value
    }
}
type Choices = Entity<SelectState<SearchableVec<FilterChoice>>>;

pub(crate) fn label<'a>(items: &[(&str, &'a str)], code: &'a str) -> &'a str {
    items
        .iter()
        .find(|(value, _)| *value == code)
        .map(|(_, label)| *label)
        .unwrap_or(code)
}
/// Civil dates are stored as ISO; the UI displays and edits them as jj/mm/aaaa.
pub(crate) fn french_date(date: CivilDate) -> String {
    let iso = date.to_string();
    let mut parts = iso.split('-');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(year), Some(month), Some(day)) => format!("{day}/{month}/{year}"),
        _ => iso,
    }
}
/// Parses a jj/mm/aaaa entry (empty means absent); returns None when malformed.
pub(crate) fn parse_french_date(value: &str) -> Option<CivilDate> {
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
    format!("{year:04}-{month:02}-{day:02}").parse().ok()
}

pub(crate) struct ApplicationList {
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    rows: Vec<ApplicationRow>,
    total: u32,
    active: u32,
    page: u32,
    loading: bool,
    busy: bool,
    error: Option<String>,
    search: Entity<InputState>,
    category: Choices,
    status: Choices,
    contract: Choices,
    country: Entity<InputState>,
    applied_from: Entity<InputState>,
    applied_to: Entity<InputState>,
    show_advanced: bool,
    show_archived: bool,
    sort: ApplicationSort,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<EditApplication> for ApplicationList {}
impl EventEmitter<ApplicationsChanged> for ApplicationList {}
impl EventEmitter<ShowApplication> for ApplicationList {}

fn filter_select(
    items: &[(&str, &str)],
    all_label: &str,
    window: &mut Window,
    cx: &mut Context<ApplicationList>,
) -> Choices {
    cx.new(|cx| {
        let mut choices = vec![FilterChoice {
            label: all_label.into(),
            value: String::new(),
        }];
        choices.extend(items.iter().map(|(code, label)| FilterChoice {
            label: (*label).into(),
            value: (*code).to_owned(),
        }));
        let mut state = SelectState::new(SearchableVec::new(choices), None, window, cx);
        state.set_selected_value(&String::new(), window, cx);
        state
    })
}
fn filter_input(
    placeholder: &'static str,
    window: &mut Window,
    cx: &mut Context<ApplicationList>,
) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
}

impl ApplicationList {
    pub fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = filter_input("Entreprise ou poste…", window, cx);
        let category = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(vec![FilterChoice {
                    label: "Toutes".into(),
                    value: String::new(),
                }]),
                None,
                window,
                cx,
            )
        });
        category.update(cx, |state, cx| {
            state.set_selected_value(&String::new(), window, cx)
        });
        let status = filter_select(STATUSES, "Tous", window, cx);
        let contract = filter_select(CONTRACTS, "Tous", window, cx);
        let country = filter_input("FR, CH…", window, cx);
        let applied_from = filter_input("JJ/MM/AAAA", window, cx);
        let applied_to = filter_input("JJ/MM/AAAA", window, cx);
        let mut this = Self {
            services,
            runtime,
            rows: Vec::new(),
            total: 0,
            active: 0,
            page: 0,
            loading: false,
            busy: false,
            error: None,
            search,
            category,
            status,
            contract,
            country,
            applied_from,
            applied_to,
            show_advanced: false,
            show_archived: false,
            sort: ApplicationSort::default(),
            _subscriptions: Vec::new(),
        };
        let mut subscriptions = vec![cx.subscribe(&this.search, |this, _, _: &InputEvent, cx| {
            this.page = 0;
            this.refresh(cx);
        })];
        for select in [&this.category, &this.status, &this.contract] {
            subscriptions.push(cx.subscribe(
                select,
                |this, _, _: &SelectEvent<SearchableVec<FilterChoice>>, cx| {
                    this.page = 0;
                    this.refresh(cx);
                },
            ));
        }
        for input in [&this.country, &this.applied_from, &this.applied_to] {
            subscriptions.push(cx.subscribe(input, |this, _, _: &InputEvent, cx| {
                this.page = 0;
                this.refresh(cx);
            }));
        }
        this._subscriptions = subscriptions;
        this.refresh_choices(window, cx);
        this.refresh(cx);
        this
    }
    pub fn is_busy(&self) -> bool {
        self.busy
    }
    fn selected(select: &Choices, cx: &App) -> String {
        select
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_default()
    }
    fn text(input: &Entity<InputState>, cx: &App) -> String {
        input.read(cx).value().to_string()
    }
    fn query(&self, cx: &App) -> ApplicationQuery {
        let date = |input: &Entity<InputState>| {
            let value = Self::text(input, cx);
            if value.trim().is_empty() {
                None
            } else {
                parse_french_date(&value)
            }
        };
        let category = Self::selected(&self.category, cx);
        let status = Self::selected(&self.status, cx);
        let contract = Self::selected(&self.contract, cx);
        let country = Self::text(&self.country, cx);
        ApplicationQuery {
            search: Self::text(&self.search, cx),
            category_id: if category.is_empty() {
                None
            } else {
                category.parse().ok()
            },
            status: if status.is_empty() {
                None
            } else {
                status.parse().ok()
            },
            contract: if contract.is_empty() {
                None
            } else {
                contract.parse::<ContractType>().ok()
            },
            country: if country.trim().is_empty() {
                None
            } else {
                Some(country.trim().to_owned())
            },
            applied_from: date(&self.applied_from),
            applied_to: date(&self.applied_to),
            show_archived: self.show_archived,
            sort: self.sort,
        }
    }
    pub fn refresh_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let services = self.services.clone();
        let runtime = self.runtime.clone();
        let selected = self.category.read(cx).selected_value().cloned();
        cx.spawn_in(window, async move |this, cx| {
            let task = runtime.spawn(async move { services.catalog().await });
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    if let Ok(Ok(catalog)) = result {
                        let mut choices = vec![FilterChoice {
                            label: "Toutes".into(),
                            value: String::new(),
                        }];
                        choices.extend(
                            catalog
                                .categories
                                .iter()
                                .filter(|category| category.archived_at.is_none())
                                .map(|category| FilterChoice {
                                    label: category.name.clone().into(),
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
    fn reset_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |state, cx| state.set_value("", window, cx));
        for select in [&self.category, &self.status, &self.contract] {
            select.update(cx, |state, cx| {
                state.set_selected_value(&String::new(), window, cx)
            });
        }
        for input in [&self.country, &self.applied_from, &self.applied_to] {
            input.update(cx, |state, cx| state.set_value("", window, cx));
        }
        self.show_archived = false;
        self.sort = ApplicationSort::default();
        self.page = 0;
        self.refresh(cx);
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
            .spawn(async move { services.set_application_archived(id, archived).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(Ok(())) => {
                        cx.emit(ApplicationsChanged);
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
    fn toggle_sort(&mut self, column: SortColumn, cx: &mut Context<Self>) {
        self.sort = if self.sort.column == column {
            ApplicationSort {
                column,
                direction: self.sort.direction.toggled(),
            }
        } else {
            ApplicationSort {
                column,
                direction: match column {
                    SortColumn::Created => SortDirection::Desc,
                    _ => SortDirection::Asc,
                },
            }
        };
        self.refresh(cx);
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
        let offset = self.page.saturating_mul(PAGE_SIZE);
        let task = self
            .runtime
            .spawn(async move { services.application_page(&query, offset).await });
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
                        this.active = page.active;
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
            .spawn(async move { services.delete_application(id).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(Ok(())) => {
                        cx.emit(ApplicationsChanged);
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
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        window.open_alert_dialog(cx,move|dialog,_,_|{
            let weak=weak.clone();
            dialog.confirm().title("Supprimer cette candidature ?").description(format!("« {title} » et son historique, ses entretiens et rappels seront définitivement supprimés. Les contacts et fichiers CV sont conservés."))
                .ok_text("Supprimer définitivement").cancel_text("Annuler").ok_variant(ButtonVariant::Danger)
                .on_ok(move|_,_,cx|{let _=weak.update(cx,|this,cx|this.delete(id,cx));true})
        });
    }
    fn sort_head(
        &self,
        column: SortColumn,
        title: &'static str,
        cx: &mut Context<Self>,
    ) -> TableHead {
        let active = self.sort.column == column;
        let direction = match self.sort.direction {
            SortDirection::Asc => "croissant",
            SortDirection::Desc => "décroissant",
        };
        TableHead::new().child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new(SharedString::from(format!("sort-{title}")))
                        .ghost()
                        .label(title)
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_sort(column, cx))),
                )
                .when(active, |this| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(direction),
                    )
                }),
        )
    }
}
impl Render for ApplicationList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let disabled = self.loading || self.busy;
        let filtered = !self.query(cx).is_default();
        let mut body = TableBody::new();
        for row in &self.rows {
            let row = row.clone();
            let archived = row.archived;
            let application = row.application.clone();
            let draft = application.draft();
            let id = application.id();
            let title = draft.title().as_str().to_owned();
            let mut item = TableRow::new()
                .child(TableCell::new().child(row.company_name.clone()))
                .child(TableCell::new().child(title.clone()))
                .child(
                    TableCell::new().child(label(CONTRACTS, draft.fields().contract_type.as_str())),
                )
                .child(
                    TableCell::new().child(
                        draft
                            .applied_date()
                            .map(french_date)
                            .unwrap_or_else(|| "—".into()),
                    ),
                )
                .child(TableCell::new().child(if row.archived {
                    "Archivée".to_owned()
                } else {
                    label(STATUSES, draft.status().as_str()).to_owned()
                }));
            item = item.child(
                TableCell::new().child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            Button::new(SharedString::from(format!("application-details-{id}")))
                                .ghost()
                                .label("Détails")
                                .disabled(disabled)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(ShowApplication(row.clone()))
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("application-edit-{id}")))
                                .ghost()
                                .label("Modifier")
                                .disabled(disabled)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(EditApplication(application.clone()))
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("application-archive-{id}")))
                                .ghost()
                                .label(if archived { "Restaurer" } else { "Archiver" })
                                .disabled(disabled)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_archived(id, !archived, cx)
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("application-delete-{id}")))
                                .ghost()
                                .label("Supprimer…")
                                .disabled(disabled)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.confirm_delete(id, title.clone(), window, cx)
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
                    "Aucune candidature ne correspond à cette recherche ou ces filtres.",
                )
            } else {
                (
                    "Aucune candidature",
                    "Retrouvez les offres et candidatures que vous suivez.",
                )
            };
            body = body.child(TableRow::new().child(
                TableCell::new().col_span(6).text_center().child(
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
                                    .aria_label("Rechercher une entreprise ou un poste")
                                    .w(gpui_kit::px(340.)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Catégorie"),
                            )
                            .child(
                                Select::new(&self.category)
                                    .accessibility_label("Filtrer par catégorie")
                                    .disabled(disabled)
                                    .w(gpui_kit::px(180.)),
                            ),
                    )
                    .child(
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
                            .child(
                                Select::new(&self.status)
                                    .accessibility_label("Filtrer par statut")
                                    .disabled(disabled)
                                    .w(gpui_kit::px(180.)),
                            ),
                    )
                    .child(
                        Button::new("toggle-advanced-filters")
                            .ghost()
                            .label(if self.show_advanced {
                                "Masquer les filtres avancés"
                            } else {
                                "Filtres avancés"
                            })
                            .selected(self.show_advanced)
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_advanced = !this.show_advanced;
                                cx.notify();
                            })),
                    )
                    .when(filtered && !self.loading, |this| {
                        this.child(
                            Button::new("reset-filters")
                                .ghost()
                                .label("Réinitialiser les filtres")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.reset_filters(window, cx)
                                })),
                        )
                    })
                    .child(
                        Button::new("toggle-archived")
                            .ghost()
                            .label(if self.show_archived {
                                "Masquer les archivées"
                            } else {
                                "Afficher les archivées"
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
            .when(self.show_advanced, |this| {
                this.child(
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
                                        .child("Contrat"),
                                )
                                .child(
                                    Select::new(&self.contract)
                                        .accessibility_label("Filtrer par type de contrat")
                                        .disabled(disabled)
                                        .w(gpui_kit::px(180.)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Pays"),
                                )
                                .child(
                                    Input::new(&self.country)
                                        .aria_label("Filtrer par code pays")
                                        .w(gpui_kit::px(90.)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Candidature du"),
                                )
                                .child(
                                    Input::new(&self.applied_from)
                                        .aria_label("Date de candidature minimale")
                                        .w(gpui_kit::px(130.)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("au"),
                                )
                                .child(
                                    Input::new(&self.applied_to)
                                        .aria_label("Date de candidature maximale")
                                        .w(gpui_kit::px(130.)),
                                ),
                        ),
                )
            })
            .child(
                Table::new()
                    .accessibility_label("Candidatures")
                    .child(TableHeader::new().child(TableRow::new().children([
                        self.sort_head(SortColumn::Company, "Entreprise", cx),
                        self.sort_head(SortColumn::Title, "Poste", cx),
                        self.sort_head(SortColumn::Contract, "Contrat", cx),
                        self.sort_head(SortColumn::AppliedDate, "Date", cx),
                        self.sort_head(SortColumn::Status, "Statut", cx),
                        TableHead::new().child("Actions"),
                    ])))
                    .child(body),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_2()
                    .child(format!(
                        "{} candidature{} · {} active{} · page {}",
                        self.total,
                        if self.total > 1 { "s" } else { "" },
                        self.active,
                        if self.active > 1 { "s" } else { "" },
                        self.page + 1
                    ))
                    .child(
                        Button::new("applications-previous")
                            .label("Précédent")
                            .disabled(disabled || self.page == 0)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.page = this.page.saturating_sub(1);
                                this.refresh(cx);
                            })),
                    )
                    .child(
                        Button::new("applications-next")
                            .label("Suivant")
                            .disabled(disabled || (self.page + 1) * PAGE_SIZE >= self.total)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.page = this.page.saturating_add(1);
                                this.refresh(cx);
                            })),
                    )
                    .child(
                        Button::new("applications-refresh")
                            .ghost()
                            .label("Actualiser")
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                    ),
            )
    }
}
