use super::{Services, error_message};
use career_domain::EntityId;
use gpui_kit::component::{
    ActiveTheme,
    button::Button,
    form::{Field, Form},
    select::{SearchableVec, Select, SelectItem, SelectState},
};
use gpui_kit::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled, Window,
    div, prelude::FluentBuilder,
};
use std::sync::Arc;

#[derive(Clone)]
struct Choice {
    id: EntityId,
    label: SharedString,
}
impl SelectItem for Choice {
    type Value = EntityId;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &EntityId {
        &self.id
    }
}
type Choices = Entity<SelectState<SearchableVec<Choice>>>;
pub(crate) struct CatalogSelectors {
    company: Choices,
    category: Choices,
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    loading: bool,
    error: Option<String>,
    initial: Option<(EntityId, EntityId)>,
    initialized: bool,
    disabled: bool,
    _subscriptions: Vec<gpui_kit::Subscription>,
}
impl CatalogSelectors {
    pub fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        initial: Option<(EntityId, EntityId)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let company = cx.new(|cx| {
            SelectState::new(SearchableVec::new(Vec::<Choice>::new()), None, window, cx)
                .searchable(true)
        });
        let category = cx.new(|cx| {
            SelectState::new(SearchableVec::new(Vec::<Choice>::new()), None, window, cx)
                .searchable(true)
        });
        let subscriptions = [&company, &category]
            .into_iter()
            .map(|entity| cx.observe(entity, |_, _, cx| cx.notify()))
            .collect();
        let mut this = Self {
            company,
            category,
            services,
            runtime,
            loading: false,
            error: None,
            initial,
            initialized: false,
            disabled: false,
            _subscriptions: subscriptions,
        };
        this.refresh(window, cx);
        this
    }
    pub fn selection(&self, cx: &gpui_kit::App) -> Option<(EntityId, EntityId)> {
        Some((
            *self.company.read(cx).selected_value()?,
            *self.category.read(cx).selected_value()?,
        ))
    }
    pub fn is_ready(&self) -> bool {
        !self.loading && self.error.is_none()
    }
    pub fn changed(&self, cx: &gpui_kit::App) -> bool {
        if !self.initialized {
            return false;
        }
        let current = (
            self.company.read(cx).selected_value().copied(),
            self.category.read(cx).selected_value().copied(),
        );
        let initial = self
            .initial
            .map(|(company, category)| (Some(company), Some(category)))
            .unwrap_or((None, None));
        current != initial
    }
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        cx.notify();
    }
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.error = None;
        cx.notify();
        let services = self.services.clone();
        let task = self.runtime.spawn(async move { services.catalog().await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    this.loading = false;
                    match result {
                        Ok(Ok(catalog)) => {
                            let companies = catalog
                                .companies
                                .into_iter()
                                .filter(|company| {
                                    company.archived_at.is_none()
                                        || this.initial.is_some_and(|(id, _)| id == company.id)
                                })
                                .map(|company| Choice {
                                    id: company.id,
                                    label: format!(
                                        "{}{}{}",
                                        company.name.as_str(),
                                        company
                                            .country
                                            .as_ref()
                                            .map(|country| format!(" · {country}"))
                                            .unwrap_or_default(),
                                        if company.archived_at.is_some() {
                                            " · archivée"
                                        } else {
                                            ""
                                        }
                                    )
                                    .into(),
                                })
                                .collect::<Vec<_>>();
                            let categories = catalog
                                .categories
                                .into_iter()
                                .filter(|category| {
                                    category.archived_at.is_none()
                                        || this.initial.is_some_and(|(_, id)| id == category.id)
                                })
                                .map(|category| Choice {
                                    id: category.id,
                                    label: format!(
                                        "{}{}",
                                        category.name,
                                        if category.archived_at.is_some() {
                                            " · archivée"
                                        } else {
                                            ""
                                        }
                                    )
                                    .into(),
                                })
                                .collect::<Vec<_>>();
                            this.company.update(cx, |state, cx| {
                                state.set_items(SearchableVec::new(companies), window, cx)
                            });
                            this.category.update(cx, |state, cx| {
                                state.set_items(SearchableVec::new(categories), window, cx)
                            });
                            if !this.initialized {
                                if let Some((company, category)) = this.initial {
                                    this.company.update(cx, |state, cx| {
                                        state.set_selected_value(&company, window, cx)
                                    });
                                    this.category.update(cx, |state, cx| {
                                        state.set_selected_value(&category, window, cx)
                                    });
                                }
                                this.initialized = true;
                            }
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
}
impl Render for CatalogSelectors {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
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
                        Field::new().label("Entreprise").required(true).child(
                            Select::new(&self.company)
                                .placeholder("Rechercher une entreprise…")
                                .search_placeholder("Rechercher…")
                                .accessibility_label("Entreprise")
                                .disabled(self.loading || self.disabled),
                        ),
                    )
                    .child(
                        Field::new().label("Catégorie").required(true).child(
                            Select::new(&self.category)
                                .placeholder("Choisir une catégorie…")
                                .search_placeholder("Rechercher…")
                                .accessibility_label("Catégorie")
                                .disabled(self.loading || self.disabled),
                        ),
                    ),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(div().text_color(cx.theme().danger).child(error))
                    .child(
                        Button::new("retry-catalog-choices")
                            .label("Réessayer")
                            .on_click(cx.listener(|this, _, window, cx| this.refresh(window, cx))),
                    )
            })
    }
}
