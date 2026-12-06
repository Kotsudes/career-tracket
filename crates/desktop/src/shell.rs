//! Owns shell navigation, page input state and the async bootstrap presentation.
mod components;
mod route;
mod verification;
use crate::{
    app::{Options, Services, Snapshot},
    metrics,
    theme::AppearanceChoice,
};
use career_application::Appearance;
use components::{EmptyState, Navigation, empty_table};
use gpui_kit::component::{
    ActiveTheme, Collapsible, Disableable, Selectable, StyledExt,
    button::{Button, ButtonVariants},
    form::{Field, Form},
    input::{Input, InputState},
    scroll::ScrollableElement,
    sidebar::Sidebar,
    spinner::Spinner,
};
use gpui_kit::{
    AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyBinding,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, TitlebarOptions,
    Window, WindowBounds, WindowOptions, div, prelude::FluentBuilder, px, rems, size,
};
use route::Route;
use std::{rc::Rc, sync::Arc};

gpui_kit::actions!(workspace, [Quit, Refresh, NextSection, PreviousSection]);
enum LoadState {
    Loading,
    Ready(Snapshot),
    Failed,
}
struct AppShell {
    route: Route,
    state: LoadState,
    appearance: AppearanceChoice,
    saving: bool,
    message: Option<&'static str>,
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    focus: FocusHandle,
    search: Entity<InputState>,
    _appearance_subscription: Subscription,
}
impl AppShell {
    fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.observe_window_appearance(window, |this, _, cx| {
            if this.appearance == AppearanceChoice::System {
                this.appearance.apply(cx);
                cx.notify();
            }
        });
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Entreprise ou poste…"));
        let mut this = Self {
            route: Route::Dashboard,
            state: LoadState::Failed,
            appearance: AppearanceChoice::System,
            saving: false,
            message: None,
            services,
            runtime,
            focus: cx.focus_handle(),
            search,
            _appearance_subscription: subscription,
        };
        this.appearance.apply(cx);
        this.focus.focus(window, cx);
        this.refresh(cx);
        this
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state, LoadState::Loading) || self.saving {
            return;
        }
        self.state = LoadState::Loading;
        self.message = None;
        cx.notify();
        let services = self.services.clone();
        let task = self.runtime.spawn(async move { services.load().await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(Ok(snapshot)) => {
                        this.appearance = match snapshot.appearance {
                            Appearance::Light => AppearanceChoice::Light,
                            Appearance::Dark => AppearanceChoice::Dark,
                            Appearance::System => AppearanceChoice::System,
                        };
                        this.appearance.apply(cx);
                        this.state = LoadState::Ready(snapshot);
                    }
                    _ => {
                        this.state = LoadState::Failed;
                        this.message = Some(
                            "Impossible d’ouvrir vos données. Vérifiez le dossier et réessayez.",
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn choose_appearance(&mut self, choice: AppearanceChoice, cx: &mut Context<Self>) {
        if self.saving || !matches!(self.state, LoadState::Ready(_)) || self.appearance == choice {
            return;
        }
        self.saving = true;
        self.message = None;
        cx.notify();
        let appearance = match choice {
            AppearanceChoice::Light => Appearance::Light,
            AppearanceChoice::Dark => Appearance::Dark,
            AppearanceChoice::System => Appearance::System,
        };
        let services = self.services.clone();
        let task = self
            .runtime
            .spawn(async move { services.set_appearance(appearance).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                if matches!(result, Ok(Ok(()))) {
                    this.appearance = choice;
                    this.appearance.apply(cx);
                    if let LoadState::Ready(snapshot) = &mut this.state {
                        snapshot.appearance = appearance;
                    }
                } else {
                    this.message = Some("Le thème n’a pas été enregistré. Réessayez.");
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        self.route = route;
        cx.notify();
    }
    fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let choices = div().flex().flex_wrap().gap_2().children(
            [
                AppearanceChoice::Light,
                AppearanceChoice::Dark,
                AppearanceChoice::System,
            ]
            .into_iter()
            .map(|choice| {
                Button::new(match choice {
                    AppearanceChoice::Light => "theme-light",
                    AppearanceChoice::Dark => "theme-dark",
                    AppearanceChoice::System => "theme-system",
                })
                .label(choice.label())
                .selected(self.appearance == choice)
                .disabled(self.saving)
                .h(rems(metrics::CONTROL_HEIGHT))
                .on_click(cx.listener(move |this, _, _, cx| this.choose_appearance(choice, cx)))
            }),
        );
        Form::new()
            .child(Field::new().label("Thème").child(choices))
            .child(Field::new().label("Langue").child("Français"))
    }
    fn render_content(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        match &self.state {
            LoadState::Loading => {
                return div()
                    .flex()
                    .gap_3()
                    .p_6()
                    .child(Spinner::new())
                    .child("Chargement des données…")
                    .into_any_element();
            }
            LoadState::Failed => {
                return div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_6()
                    .child(EmptyState::new(
                        "Données indisponibles",
                        "Vos données restent conservées.",
                    ))
                    .child(
                        Button::new("retry")
                            .label("Réessayer")
                            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                    )
                    .into_any_element();
            }
            LoadState::Ready(_) => {}
        }
        if self.route == Route::Settings {
            return self.render_settings(cx).into_any_element();
        }
        let LoadState::Ready(snapshot) = &self.state else {
            return div().into_any_element();
        };
        let count = match self.route {
            Route::Applications | Route::Dashboard | Route::Statistics => {
                snapshot.summary.applications
            }
            Route::Contacts => snapshot.summary.contacts,
            Route::Interviews => snapshot.summary.interviews,
            Route::Reminders => snapshot.summary.reminders,
            Route::Resumes => snapshot.summary.resumes,
            Route::Templates => snapshot.summary.templates,
            Route::Settings => 0,
        };
        let title = if count == 0 {
            match self.route {
                Route::Applications | Route::Dashboard | Route::Statistics => "Aucune candidature",
                Route::Contacts => "Aucun contact",
                Route::Interviews => "Aucun entretien",
                Route::Reminders => "Aucun rappel à traiter",
                Route::Resumes => "Aucun CV",
                Route::Templates => "Aucun modèle",
                Route::Settings => "",
            }
            .to_owned()
        } else {
            format!("{count} éléments enregistrés")
        };
        let empty = EmptyState::new(title, self.route.description());
        if self.route == Route::Applications {
            return div()
                .flex()
                .flex_col()
                .gap_4()
                .child(Input::new(&self.search).disabled(true))
                .child(empty_table(
                    "Candidatures",
                    &["Entreprise", "Poste", "Contrat", "Date", "Statut"],
                    empty,
                ))
                .into_any_element();
        }
        empty.into_any_element()
    }
}
impl Render for AppShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let compact = window.viewport_size().width < px(metrics::COMPACT_THRESHOLD);
        // Adapt the callback explicitly: Navigation owns only semantic route dispatch.
        let weak = cx.entity().downgrade();
        let navigation = Navigation::new(
            self.route,
            Rc::new(move |route, _, _, cx| {
                let _ = weak.update(cx, |this, cx| this.navigate(route, cx));
            }),
        );
        let footer = navigation.clone().collapsed(compact).item(Route::Settings);
        let sidebar = Sidebar::new("workspace-sidebar")
            .w(rems(metrics::SIDEBAR))
            .collapsed(compact)
            .header(div().flex().flex_col().gap_2().when(!compact, |this| {
                this.child(div().font_semibold().child("Career Tracker"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Espace de travail"),
                    )
            }))
            .child(navigation)
            .footer(footer);
        let header = div()
            .flex()
            .justify_between()
            .items_start()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(rems(metrics::PAGE_TITLE))
                            .font_semibold()
                            .child(self.route.title()),
                    )
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(self.route.description()),
                    ),
            )
            .child(
                Button::new("refresh")
                    .ghost()
                    .label("Actualiser")
                    .disabled(matches!(self.state, LoadState::Loading) || self.saving)
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            );
        let content = div()
            .flex()
            .flex_col()
            .gap_6()
            .p(rems(metrics::PAGE_INSET))
            .child(header)
            .when_some(self.message, |this, message| {
                this.child(
                    div()
                        .id("shell-error")
                        .role(gpui_kit::Role::Alert)
                        .text_color(cx.theme().danger)
                        .child(message),
                )
            })
            .child(self.render_content(cx));
        div()
            .size_full()
            .flex()
            .items_stretch()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .key_context("Workspace")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.refresh(cx)))
            .on_action(
                cx.listener(|this, _: &NextSection, _, cx| {
                    this.navigate(this.route.next(false), cx)
                }),
            )
            .on_action(cx.listener(|this, _: &PreviousSection, _, cx| {
                this.navigate(this.route.next(true), cx)
            }))
            .child(sidebar)
            .child(
                div()
                    .id("page-scroll")
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .h_full()
                    .overflow_y_scrollbar()
                    .child(content),
            )
    }
}

pub(crate) fn run(
    services: Arc<Services>,
    runtime: tokio::runtime::Handle,
    options: Options,
) -> anyhow::Result<()> {
    let (errors, receiver) = std::sync::mpsc::channel::<String>();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.bind_keys([
                KeyBinding::new("ctrl-q", Quit, None),
                KeyBinding::new("f5", Refresh, Some("Workspace")),
                KeyBinding::new("ctrl-tab", NextSection, Some("Workspace")),
                KeyBinding::new("ctrl-shift-tab", PreviousSection, Some("Workspace")),
            ]);
            cx.on_action(|_: &Quit, cx| cx.quit());
            // Physical pixels here define the native Windows boundary, not content spacing.
            let window_options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Career Tracker".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(gpui_kit::Bounds::centered(
                    None,
                    size(px(1200.), px(760.)),
                    cx,
                ))),
                window_min_size: Some(size(px(900.), px(600.))),
                ..Default::default()
            };
            match gpui_kit::open_window(window_options, cx, move |window, cx| {
                cx.new(|cx| AppShell::new(services, runtime, window, cx))
            }) {
                Ok((window, view)) => {
                    if options.verify_shell {
                        verification::start(window, view, options.expect_load_error, errors, cx);
                    }
                }
                Err(error) => {
                    let _ = errors.send(error.to_string());
                    cx.quit();
                }
            }
        });
    if let Some(error) = receiver.try_iter().next() {
        anyhow::bail!(error);
    }
    Ok(())
}
