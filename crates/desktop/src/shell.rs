//! Owns shell navigation, page input state and the async bootstrap presentation.
pub(crate) mod components;
mod route;
mod verification;
use crate::{
    app::{Options, Services, Snapshot},
    application_details::{ApplicationDetails, CloseDetails, DetailsChanged},
    applications::{ApplicationList, ApplicationsChanged, EditApplication, ShowApplication},
    catalog::{CatalogChanged, CatalogView},
    contacts::{ContactsChanged, ContactsView},
    draft::{DraftCanceled, DraftSaved, DraftView, ManageCatalog},
    interviews::{InterviewsChanged, InterviewsView, OpenApplication},
    metrics,
    reminders::{ReminderRulesChanged, ReminderRulesView, RemindersChanged, RemindersView},
    resumes::{ResumesChanged, ResumesView},
    theme::AppearanceChoice,
};
use career_application::{Appearance, NotificationService};
use components::{EmptyState, Navigation};
use gpui_kit::component::{
    ActiveTheme, Collapsible, Disableable, Selectable, StyledExt, WindowExt,
    button::{Button, ButtonVariants},
    form::{Field, Form},
    scroll::ScrollableElement,
    sidebar::Sidebar,
    spinner::Spinner,
    tab::{Tab, TabBar},
};
use gpui_kit::{
    AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyBinding,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, TitlebarOptions,
    Window, WindowBounds, WindowOptions, div, prelude::FluentBuilder, px, rems, size,
};
use route::Route;
use std::{rc::Rc, sync::Arc};

gpui_kit::actions!(
    workspace,
    [
        Quit,
        Refresh,
        NextSection,
        PreviousSection,
        OpenSettings,
        NewApplication,
        SaveApplication
    ]
);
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
    catalog: Entity<CatalogView>,
    settings_tab: usize,
    reminder_rules: Entity<ReminderRulesView>,
    reminders: Entity<RemindersView>,
    draft: Option<Entity<DraftView>>,
    appearance_focus: FocusHandle,
    _catalog_subscription: Subscription,
    _reminder_rules_subscription: Subscription,
    _reminders_subscriptions: Vec<Subscription>,
    applications: Entity<ApplicationList>,
    contacts: Entity<ContactsView>,
    interviews: Entity<InterviewsView>,
    resumes: Entity<ResumesView>,
    details: Option<Entity<ApplicationDetails>>,
    _application_subscriptions: Vec<Subscription>,
    _contacts_subscription: Subscription,
    _interviews_subscriptions: Vec<Subscription>,
    _resumes_subscription: Subscription,
    _details_subscriptions: Vec<Subscription>,
    _draft_subscriptions: Vec<Subscription>,
    _appearance_subscription: Subscription,
}
impl AppShell {
    fn new(
        services: Arc<Services>,
        runtime: tokio::runtime::Handle,
        delivered: tokio::sync::mpsc::UnboundedReceiver<career_domain::Reminder>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.observe_window_appearance(window, |this, _, cx| {
            if this.appearance == AppearanceChoice::System {
                this.appearance.apply(cx);
                cx.notify();
            }
        });
        let catalog = cx.new(|cx| CatalogView::new(services.clone(), runtime.clone(), window, cx));
        let catalog_subscription = cx.subscribe_in(
            &catalog,
            window,
            |this, _, _: &CatalogChanged, window, cx| {
                this.message = None;
                if let Some(draft) = &this.draft {
                    draft.update(cx, |draft, cx| draft.refresh_choices(window, cx));
                }
                this.applications
                    .update(cx, |list, cx| list.refresh_choices(window, cx));
                cx.notify();
            },
        );
        let reminder_rules =
            cx.new(|cx| ReminderRulesView::new(services.clone(), runtime.clone(), window, cx));
        let reminder_rules_subscription = cx
            .subscribe(&reminder_rules, |this, _, _: &ReminderRulesChanged, cx| {
                this.refresh(cx)
            });
        let reminders =
            cx.new(|cx| RemindersView::new(services.clone(), runtime.clone(), window, cx));
        let reminders_subscriptions = vec![
            cx.subscribe(&reminders, |this, _, _: &RemindersChanged, cx| {
                this.refresh(cx)
            }),
            cx.subscribe_in(
                &reminders,
                window,
                |this, _, event: &OpenApplication, window, cx| {
                    this.open_details(event.0, window, cx)
                },
            ),
        ];
        // Delivered reminders: refresh the list and toast when the window is not active.
        // If the OS blocks the toast, the reminder stays visible in the Rappels list.
        {
            let reminders_view = reminders.downgrade();
            cx.spawn(async move |_this, cx| {
                let mut delivered = delivered;
                while let Some(reminder) = delivered.recv().await {
                    let _ = cx.update(|cx| {
                        let Some(window) = cx.windows().into_iter().next() else {
                            return;
                        };
                        let _ = window.update(cx, |_, window, cx| {
                            if !window.is_window_active() {
                                let _ = career_infrastructure::windows_poc::WindowsNotification
                                    .show("Career Tracker — Rappel", &reminder.title);
                            }
                            if let Some(view) = reminders_view.upgrade() {
                                view.update(cx, |view, cx| view.refresh(window, cx));
                            }
                        });
                    });
                }
            })
            .detach();
        }
        let weak = cx.entity().downgrade();
        let applications =
            cx.new(|cx| ApplicationList::new(services.clone(), runtime.clone(), window, cx));
        let application_subscriptions = vec![
            cx.subscribe_in(
                &applications,
                window,
                |this, _, event: &EditApplication, window, cx| {
                    this.open_editor(Some(event.0.clone()), window, cx)
                },
            ),
            cx.subscribe_in(
                &applications,
                window,
                |this, _, event: &ShowApplication, window, cx| {
                    this.open_details(event.0.application.id(), window, cx)
                },
            ),
            cx.subscribe(&applications, |this, _, _: &ApplicationsChanged, cx| {
                this.refresh(cx)
            }),
        ];
        let contacts =
            cx.new(|cx| ContactsView::new(services.clone(), runtime.clone(), window, cx));
        let contacts_subscription = cx.subscribe(&contacts, |this, _, _: &ContactsChanged, cx| {
            this.refresh(cx)
        });
        let resumes = cx.new(|cx| ResumesView::new(services.clone(), runtime.clone(), window, cx));
        let resumes_subscription =
            cx.subscribe(&resumes, |this, _, _: &ResumesChanged, cx| this.refresh(cx));
        let interviews =
            cx.new(|cx| InterviewsView::new(services.clone(), runtime.clone(), window, cx));
        let interviews_subscriptions = vec![
            cx.subscribe(&interviews, |this, _, _: &InterviewsChanged, cx| {
                this.refresh(cx)
            }),
            cx.subscribe_in(
                &interviews,
                window,
                |this, _, event: &OpenApplication, window, cx| {
                    this.open_details(event.0, window, cx)
                },
            ),
        ];
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| this.before_close(window, cx))
                .unwrap_or(true)
        });
        let mut this = Self {
            route: Route::Dashboard,
            state: LoadState::Failed,
            appearance: AppearanceChoice::System,
            saving: false,
            message: None,
            services,
            runtime,
            focus: cx.focus_handle(),
            catalog,
            settings_tab: 0,
            reminder_rules,
            reminders,
            _reminder_rules_subscription: reminder_rules_subscription,
            _reminders_subscriptions: reminders_subscriptions,
            draft: None,
            appearance_focus: cx.focus_handle().tab_stop(true),
            _catalog_subscription: catalog_subscription,
            applications,
            contacts,
            interviews,
            resumes,
            details: None,
            _application_subscriptions: application_subscriptions,
            _contacts_subscription: contacts_subscription,
            _interviews_subscriptions: interviews_subscriptions,
            _resumes_subscription: resumes_subscription,
            _details_subscriptions: Vec::new(),
            _draft_subscriptions: Vec::new(),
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
    fn is_dirty(&self, cx: &gpui_kit::App) -> bool {
        self.catalog.read(cx).is_dirty()
            || self.contacts.read(cx).is_dirty(cx)
            || self.resumes.read(cx).is_dirty(cx)
            || self
                .draft
                .as_ref()
                .is_some_and(|draft| draft.read(cx).is_dirty(cx))
    }
    fn is_busy(&self, cx: &gpui_kit::App) -> bool {
        self.saving
            || self.applications.read(cx).is_busy()
            || self.contacts.read(cx).is_busy(cx)
            || self.interviews.read(cx).is_busy()
            || self.resumes.read(cx).is_busy(cx)
            || self.catalog.read(cx).is_busy()
            || self.reminder_rules.read(cx).is_busy()
            || self.reminders.read(cx).is_busy()
            || self
                .details
                .as_ref()
                .is_some_and(|details| details.read(cx).is_busy(cx))
            || self
                .draft
                .as_ref()
                .is_some_and(|draft| draft.read(cx).is_busy())
    }
    fn before_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if window.has_active_dialog(cx) {
            return false;
        }
        if self.is_busy(cx) {
            self.message = Some("Enregistrement en cours. Patientez avant de quitter.");
            cx.notify();
            return false;
        }
        if !self.is_dirty(cx) {
            return true;
        }
        window.open_alert_dialog(cx, |dialog, _, _| {
            dialog
                .confirm()
                .title("Quitter sans enregistrer ?")
                .description("Les modifications non enregistrées seront perdues.")
                .ok_text("Quitter")
                .cancel_text("Continuer la saisie")
                .on_ok(|_, _, cx| {
                    cx.quit();
                    true
                })
        });
        false
    }
    fn new_application(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_editor(None, window, cx);
    }
    fn open_editor(
        &mut self,
        before: Option<career_domain::Application>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.state, LoadState::Ready(_)) {
            return;
        }
        self.route = Route::Applications;
        if self.draft.is_some() && before.is_some() {
            self.message = Some(
                "Un formulaire est déjà ouvert. Enregistrez-le ou annulez-le avant d’ouvrir une autre candidature.",
            );
        }
        if self.draft.is_none() {
            let draft = cx.new(|cx| {
                DraftView::new(
                    self.services.clone(),
                    self.runtime.clone(),
                    before,
                    window,
                    cx,
                )
            });
            self._draft_subscriptions = vec![
                cx.subscribe_in(&draft, window, |this, _, _: &DraftSaved, _, cx| {
                    this.draft = None;
                    this._draft_subscriptions.clear();
                    this.details = None;
                    this._details_subscriptions.clear();
                    this.message = None;
                    this.applications.update(cx, |list, cx| list.refresh(cx));
                    this.refresh(cx);
                }),
                cx.subscribe_in(&draft, window, |this, _, _: &DraftCanceled, window, cx| {
                    this.cancel_draft(window, cx)
                }),
                cx.subscribe_in(&draft, window, |this, _, _: &ManageCatalog, _, cx| {
                    this.route = Route::Settings;
                    this.settings_tab = 1;
                    cx.notify();
                }),
            ];
            self.draft = Some(draft);
        }
        cx.notify();
    }
    fn open_details(
        &mut self,
        id: career_domain::EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.state, LoadState::Ready(_)) {
            return;
        }
        self.route = Route::Applications;
        if self.draft.is_some() {
            self.message = Some(
                "Un formulaire est déjà ouvert. Enregistrez-le ou annulez-le avant d’ouvrir la fiche.",
            );
            cx.notify();
            return;
        }
        let details = cx.new(|cx| {
            ApplicationDetails::new(self.services.clone(), self.runtime.clone(), id, window, cx)
        });
        self._details_subscriptions = vec![
            cx.subscribe_in(&details, window, |this, _, _: &CloseDetails, _, cx| {
                this.details = None;
                this._details_subscriptions.clear();
                cx.notify();
            }),
            cx.subscribe_in(
                &details,
                window,
                |this, _, event: &EditApplication, window, cx| {
                    this.open_editor(Some(event.0.clone()), window, cx)
                },
            ),
            cx.subscribe(&details, |this, _, _: &DetailsChanged, cx| {
                this.applications.update(cx, |list, cx| list.refresh(cx));
                this.interviews.update(cx, |view, cx| view.refresh(cx));
                this.refresh(cx);
            }),
        ];
        self.details = Some(details);
        cx.notify();
    }
    fn cancel_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.read(cx).is_dirty(cx))
        {
            self.draft = None;
            self._draft_subscriptions.clear();
            cx.notify();
            return;
        }
        let weak = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let weak = weak.clone();
            dialog
                .confirm()
                .title("Abandonner ce brouillon ?")
                .description("La candidature ne sera pas enregistrée.")
                .ok_text("Abandonner")
                .cancel_text("Continuer la saisie")
                .on_ok(move |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.draft = None;
                        this._draft_subscriptions.clear();
                        cx.notify();
                    });
                    true
                })
        });
    }
    fn refresh_visible(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.route == Route::Settings && self.settings_tab == 1 {
            self.catalog
                .update(cx, |catalog, cx| catalog.refresh(window, cx));
        } else if self.route == Route::Settings && self.settings_tab == 2 {
            self.reminder_rules
                .update(cx, |view, cx| view.refresh(window, cx));
        } else if self.route == Route::Applications && self.draft.is_some() {
            if let Some(draft) = &self.draft {
                draft.update(cx, |draft, cx| draft.refresh_choices(window, cx));
            }
        } else {
            if self.route == Route::Applications {
                self.applications.update(cx, |list, cx| list.refresh(cx));
                if let Some(details) = &self.details {
                    details.update(cx, |details, cx| details.reload(window, cx));
                }
            } else if self.route == Route::Contacts {
                self.contacts.update(cx, |list, cx| list.refresh(cx));
            } else if self.route == Route::Interviews {
                self.interviews.update(cx, |view, cx| view.refresh(cx));
            } else if self.route == Route::Resumes {
                self.resumes.update(cx, |view, cx| view.refresh(window, cx));
            } else if self.route == Route::Reminders {
                self.reminders
                    .update(cx, |view, cx| view.refresh(window, cx));
            }
            self.refresh(cx);
        }
    }
    fn render_settings(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let tabs = TabBar::new("settings-tabs")
            .selected_index(self.settings_tab)
            .child(Tab::new().label("Apparence"))
            .child(Tab::new().label("Données"))
            .child(Tab::new().label("Rappels"))
            .on_click(cx.listener(|this, ix: &usize, _, cx| {
                this.settings_tab = *ix;
                cx.notify();
            }));
        if self.settings_tab == 2 {
            return div()
                .flex()
                .flex_col()
                .gap_4()
                .child(tabs)
                .child(self.reminder_rules.clone())
                .into_any_element();
        }
        if self.settings_tab == 1 {
            return div()
                .flex()
                .flex_col()
                .gap_4()
                .child(tabs)
                .when(self.draft.is_some(), |this| {
                    this.child(
                        Button::new("return-to-draft")
                            .label("Revenir à la candidature")
                            .on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.navigate(Route::Applications, cx)
                                }),
                            ),
                    )
                })
                .child(self.catalog.clone())
                .into_any_element();
        }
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
                .when(choice == AppearanceChoice::Light, |button| {
                    button.track_focus(&self.appearance_focus)
                })
                .selected(self.appearance == choice)
                .disabled(self.saving)
                .h(rems(metrics::CONTROL_HEIGHT))
                .on_click(cx.listener(move |this, _, _, cx| this.choose_appearance(choice, cx)))
            }),
        );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(tabs)
            .child(
                Form::new()
                    .child(Field::new().label("Thème").child(choices))
                    .child(Field::new().label("Langue").child("Français")),
            )
            .into_any_element()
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
        if self.route == Route::Applications
            && let Some(draft) = &self.draft
        {
            return draft.clone().into_any_element();
        }
        if self.route == Route::Applications
            && let Some(details) = &self.details
        {
            return details.clone().into_any_element();
        }
        if self.route == Route::Applications {
            return self.applications.clone().into_any_element();
        }
        if self.route == Route::Contacts {
            return self.contacts.clone().into_any_element();
        }
        if self.route == Route::Interviews {
            return self.interviews.clone().into_any_element();
        }
        if self.route == Route::Resumes {
            return self.resumes.clone().into_any_element();
        }
        if self.route == Route::Reminders {
            return self.reminders.clone().into_any_element();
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
                            .child(
                                if self.route == Route::Applications && self.draft.is_some() {
                                    if self
                                        .draft
                                        .as_ref()
                                        .is_some_and(|draft| draft.read(cx).is_editing())
                                    {
                                        "Modifier la candidature"
                                    } else {
                                        "Nouvelle candidature"
                                    }
                                } else {
                                    self.route.title()
                                },
                            ),
                    )
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(self.route.description()),
                    ),
            )
            .when(
                (matches!(self.route, Route::Applications | Route::Dashboard)
                    && self.draft.is_none()
                    && !(self.route == Route::Applications && self.details.is_some()))
                    || (self.route == Route::Contacts && self.contacts.read(cx).editor_is_none()),
                |this| {
                    let (id, label, action): (
                        &'static str,
                        &'static str,
                        fn(&mut Self, &mut Window, &mut Context<Self>),
                    ) = if self.route == Route::Contacts {
                        ("new-contact", "Nouveau contact", |this, window, cx| {
                            this.contacts
                                .update(cx, |list, cx| list.open_editor(None, window, cx))
                        })
                    } else {
                        (
                            "new-application",
                            "Nouvelle candidature",
                            |this, window, cx| this.new_application(window, cx),
                        )
                    };
                    this.child(
                        Button::new(id)
                            .label(label)
                            .disabled(!matches!(self.state, LoadState::Ready(_)))
                            .on_click(
                                cx.listener(move |this, _, window, cx| action(this, window, cx)),
                            ),
                    )
                },
            )
            .child(
                Button::new("refresh")
                    .ghost()
                    .label("Actualiser")
                    .disabled(matches!(self.state, LoadState::Loading) || self.saving)
                    .on_click(cx.listener(|this, _, window, cx| this.refresh_visible(window, cx))),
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
            .on_action(
                cx.listener(|this, _: &Refresh, window, cx| this.refresh_visible(window, cx)),
            )
            .on_action(cx.listener(|this, _: &Quit, window, cx| {
                if this.before_close(window, cx) {
                    cx.quit();
                }
            }))
            .on_action(
                cx.listener(|this, _: &NewApplication, window, cx| {
                    this.new_application(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &SaveApplication, window, cx| {
                if this.route == Route::Applications {
                    if let Some(draft) = &this.draft {
                        draft.update(cx, |draft, cx| draft.save(window, cx));
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.route = Route::Settings;
                this.settings_tab = 0;
                this.appearance_focus.focus(window, cx);
                cx.notify();
            }))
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
    delivered: tokio::sync::mpsc::UnboundedReceiver<career_domain::Reminder>,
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
                KeyBinding::new("ctrl-,", OpenSettings, Some("Workspace")),
                KeyBinding::new("ctrl-n", NewApplication, Some("Workspace")),
                KeyBinding::new("ctrl-s", SaveApplication, Some("Workspace")),
            ]);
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
                cx.new(|cx| AppShell::new(services, runtime, delivered, window, cx))
            }) {
                Ok((window, view)) => {
                    if options.verify_shell {
                        verification::start(window, view, options.expect_load_error, errors, cx);
                    } else if options.verify_interviews {
                        verification::start_interviews(window, view, errors, cx);
                    } else if options.verify_resumes {
                        verification::start_resumes(window, view, errors, cx);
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
