use anyhow::{Context as _, Result, bail};
mod native_probe;
use crate::theme;

use career_application::AutoStartService;
use career_infrastructure::{
    instance::{InstanceCommand, WindowsInstance, forward, receive},
    poc_scheduler::{DeliveryEvent, PocScheduler},
    probe::ProbeStore,
    storage::{StorageNamespace, StoragePaths},
    windows_poc::{AutoStartPreview, WindowsAutoStart, WindowsNotification},
};
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyBinding, ParentElement, QuitMode, Render, Styled, Subscription, TitlebarOptions, Window,
    WindowOptions,
    component::{ActiveTheme, Disableable, Selectable, button::Button, scroll::ScrollableElement},
    div, px, size,
};
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use theme::AppearanceChoice;
use tokio::sync::{mpsc, watch};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

gpui_kit::actions!(poc, [Increment, Quit]);

#[derive(Default)]
struct Options {
    directory: Option<PathBuf>,
    background: bool,
    reminder: bool,
    reminder_delay_seconds: Option<u32>,
    preview: bool,
    self_check: bool,
    new_application: bool,
    autostart: Option<String>,
    smoke_seconds: Option<u64>,
    verify_ui: bool,
}

impl Options {
    fn parse(arguments: impl Iterator<Item = String>) -> Result<Self> {
        let mut options = Self::default();
        let mut arguments = arguments;
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--data-dir" => {
                    options.directory = Some(PathBuf::from(
                        arguments.next().context("--data-dir requires a path")?,
                    ))
                }
                "--background" => options.background = true,
                "--reminder" => options.reminder = true,
                "--reminder-delay-seconds" => {
                    let seconds: u32 = arguments
                        .next()
                        .context("--reminder-delay-seconds requires 10..3600")?
                        .parse()?;
                    if !(10..=3600).contains(&seconds) {
                        bail!("--reminder-delay-seconds requires 10..3600");
                    }
                    options.reminder_delay_seconds = Some(seconds);
                }
                "--autostart-preview" => options.preview = true,
                "--self-check" => options.self_check = true,
                "--verify-ui" => options.verify_ui = true,
                "--new-application" => options.new_application = true,
                "--smoke-seconds" => {
                    let seconds: u64 = arguments
                        .next()
                        .context("--smoke-seconds requires 1..30")?
                        .parse()?;
                    if !(1..=30).contains(&seconds) {
                        bail!("--smoke-seconds requires 1..30");
                    }
                    options.smoke_seconds = Some(seconds);
                }
                "--autostart-status" | "--autostart-enable" | "--autostart-disable" => {
                    if options.autostart.replace(argument).is_some() {
                        bail!("Choose one autostart command");
                    }
                }
                _ => bail!("Unknown argument: {argument}"),
            }
        }
        if options.verify_ui
            && (options.background
                || options.smoke_seconds.is_some()
                || options.reminder
                || options.autostart.is_some()
                || options.preview
                || options.self_check)
        {
            bail!(
                "--verify-ui is an isolated interactive check; do not combine it with other modes"
            );
        }
        if options.reminder_delay_seconds.is_some()
            && (!options.reminder
                || options.self_check
                || options.preview
                || options.autostart.is_some())
        {
            bail!("--reminder-delay-seconds requires --reminder in the running POC");
        }
        Ok(options)
    }
}

enum Command {
    Show,
    Hide,
    NewApplication,
    Quit,
    ReminderStatus(String),
}

struct ProbeView {
    count: u64,
    status: String,
    reminder: String,
    busy: bool,
    runtime: tokio::runtime::Handle,
    focus: FocusHandle,
    appearance: AppearanceChoice,
    appearance_subscription: Option<Subscription>,
}

impl ProbeView {
    fn increment(&mut self, _: &Increment, _: &mut Window, cx: &mut gpui_kit::Context<Self>) {
        self.count += 1;
        cx.notify();
    }

    fn probe_async(&mut self, fail: bool, cx: &mut gpui_kit::Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = "Calcul en cours… Le compteur reste utilisable".into();
        cx.notify();
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let result: Result<&str, &str> = if fail {
                Err("Erreur simulée ; vous pouvez réessayer")
            } else {
                Ok("Résultat Tokio reçu sans bloquer la fenêtre")
            };
            let _ = sender.send(result);
        });
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                this.status = match result {
                    Ok(Ok(message)) | Ok(Err(message)) => message.into(),
                    Err(_) => "Tâche interrompue ; vous pouvez réessayer".into(),
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn choose_appearance(&mut self, choice: AppearanceChoice, cx: &mut gpui_kit::Context<Self>) {
        self.appearance = choice;
        choice.apply(cx);
        cx.notify();
    }
}

impl Render for ProbeView {
    fn render(&mut self, _: &mut Window, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        let content = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .p_4()
            .gap_3()
            .child("Career Tracker — Phase 0")
            .child(format!("Compteur : {}", self.count))
            .child(
                Button::new("increment")
                    .label("Incrémenter (Ctrl+I)")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.increment(&Increment, window, cx)),
                    ),
            )
            .child(
                Button::new("async")
                    .label("Tester Tokio")
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.probe_async(false, cx))),
            )
            .child(
                Button::new("error")
                    .label("Tester une erreur")
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.probe_async(true, cx))),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("theme-light")
                            .label("Clair")
                            .selected(self.appearance == AppearanceChoice::Light)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.choose_appearance(AppearanceChoice::Light, cx)
                            })),
                    )
                    .child(
                        Button::new("theme-dark")
                            .label("Sombre")
                            .selected(self.appearance == AppearanceChoice::Dark)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.choose_appearance(AppearanceChoice::Dark, cx)
                            })),
                    )
                    .child(
                        Button::new("theme-system")
                            .label("Système")
                            .selected(self.appearance == AppearanceChoice::System)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.choose_appearance(AppearanceChoice::System, cx)
                            })),
                    ),
            )
            .child(self.status.clone())
            .child(format!("Thème : {}", self.appearance.label()))
            .child(self.reminder.clone())
            .child(
                "Fermer cette fenêtre conserve le processus. Quitter : menu de l’icône ou Ctrl+Q",
            );
        div()
            .key_context("Phase0")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::increment))
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .overflow_y_scrollbar()
            .id("poc-scroll")
            .child(content)
    }
}

struct Shell {
    view: Entity<ProbeView>,
    window: Option<AnyWindowHandle>,
    tray: Option<TrayIcon>,
}

impl Shell {
    fn show(&mut self, cx: &mut App) -> Result<()> {
        if let Some(window) = self.window
            && window
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
        {
            return Ok(());
        }
        let view = self.view.clone();
        // Pixels here describe the OS window boundary, not product spacing.
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("Career Tracker — POC".into()),
                ..Default::default()
            }),
            window_min_size: Some(size(px(540.), px(560.))),
            ..Default::default()
        };
        let (window, _) = gpui_kit::open_window(options, cx, move |window, cx| {
            view.update(cx, |view, cx| {
                view.appearance.apply(cx);
                view.appearance_subscription =
                    Some(cx.observe_window_appearance(window, |view, _, cx| {
                        if view.appearance == AppearanceChoice::System {
                            view.appearance.apply(cx);
                            cx.notify();
                        }
                    }));
            });
            let focus = view.read(cx).focus.clone();
            focus.focus(window, cx);
            view
        })?;
        self.window = Some(window);
        Ok(())
    }

    fn hide(&mut self, cx: &mut App) {
        if let Some(window) = self.window.take() {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    }
}

fn create_tray(sender: mpsc::UnboundedSender<Command>) -> Result<TrayIcon> {
    let click_sender = sender.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            let _ = click_sender.send(Command::Show);
        }
    }));
    let menu = Menu::new();
    let show = MenuItem::with_id("show", "Afficher", true, None);
    let hide = MenuItem::with_id("hide", "Masquer", true, None);
    let new_application = MenuItem::with_id("new", "Nouvelle candidature (POC)", true, None);
    let quit = MenuItem::with_id("quit", "Quitter", true, None);
    menu.append_items(&[&show, &hide, &new_application, &quit])?;
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let command = match event.id.0.as_str() {
            "show" => Command::Show,
            "hide" => Command::Hide,
            "new" => Command::NewApplication,
            "quit" => Command::Quit,
            _ => return,
        };
        let _ = sender.send(command);
    }));
    // A POC raster marker, not a product icon or UI color token.
    let icon = Icon::from_rgba([48, 112, 192, 255].repeat(16 * 16), 16, 16)?;
    Ok(TrayIconBuilder::new()
        .with_tooltip("Career Tracker — Phase 0")
        .with_icon(icon)
        .with_menu(Box::new(menu))
        .build()?)
}

fn now() -> Result<i64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_secs()
        .try_into()?)
}

pub fn run() -> Result<()> {
    let options = Options::parse(std::env::args().skip(1))?;
    if options.preview {
        println!(
            "{}",
            AutoStartPreview::default().command(&std::env::current_exe()?)?
        );
        return Ok(());
    }
    if let Some(action) = options.autostart {
        let service = WindowsAutoStart;
        match action.as_str() {
            "--autostart-status" => println!("{:?}", service.current()?),
            "--autostart-enable" | "--autostart-disable" => {
                let executable = std::env::current_exe()?;
                if let Some(existing) = service.current()?
                    && existing != service.command(&executable)?
                {
                    bail!(
                        "CareerTracker Run value belongs to another executable; refusing modification"
                    );
                }
                if action == "--autostart-enable" {
                    service.enable(&executable)?;
                } else {
                    service.disable()?;
                }
            }
            _ => bail!("Invalid autostart action"),
        }
        return Ok(());
    }
    // The fallback belongs to this POC installation, never the product data folder.
    let directory = match options.directory {
        Some(path) => path,
        None => std::env::current_exe()?
            .parent()
            .context("Executable has no parent")?
            .join("phase0-data"),
    };
    StoragePaths::new(&directory, StorageNamespace::Phase0).initialize()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    if options.self_check {
        runtime.block_on(async {
            let store = ProbeStore::open(&directory.join("phase0.sqlite")).await?;
            if store.read(1).await?.is_none() {
                store.insert(1, "POC synthetic persistent row").await?;
            }
            println!("SQLite persisted probe: {:?}", store.read(1).await?);
            println!(
                "POC reminder (UTC deadline, Windows accepted): {:?}",
                store.reminder_status().await?
            );
            store.close().await;
            Ok::<_, anyhow::Error>(())
        })?;
        return Ok(());
    }
    let instance = WindowsInstance::acquire()?;
    if !instance.is_primary() {
        runtime.block_on(forward(
            instance.pipe_name(),
            if options.new_application {
                InstanceCommand::NewApplication
            } else {
                InstanceCommand::Show
            },
        ))?;
        return Ok(());
    }
    let server = {
        let _entered = runtime.enter();
        instance.server(true)?
    };
    let store = runtime.block_on(ProbeStore::open(&directory.join("phase0.sqlite")))?;
    if options.reminder {
        let due_at = now()?
            .checked_add(i64::from(options.reminder_delay_seconds.unwrap_or(10)))
            .context("POC reminder deadline overflow")?;
        runtime.block_on(store.schedule_once(due_at))?;
    }
    let reminder_status = match runtime.block_on(store.reminder_status())? {
        None => "Aucun rappel POC. Relancer avec --reminder pour programmer un rappel à +10 s"
            .to_string(),
        Some((due, delivered)) => format!(
            "Rappel POC conservé — échéance UTC (secondes Unix) : {due} ; notification acceptée par Windows : {delivered}"
        ),
    };
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let (shutdown, shutdown_receiver) = watch::channel(false);
    let shutdown_after_run = shutdown.clone();
    let (delivery_sender, mut delivery_receiver) = mpsc::unbounded_channel();
    let status_sender = sender.clone();
    let scheduler = runtime.spawn(
        PocScheduler::new(store, WindowsNotification).run(shutdown_receiver, delivery_sender),
    );
    let delivery_bridge = runtime.spawn(async move {
        while let Some(event) = delivery_receiver.recv().await {
            let message = match event {
                DeliveryEvent::Accepted => "Rappel POC échu — notification acceptée par Windows, affichage à vérifier".into(),
                DeliveryEvent::Retry { attempt, error } => format!("Rappel conservé ; tentative {attempt}/3 refusée : {error}. Nouvel essai dans 30 s"),
                DeliveryEvent::Exhausted { error } => format!("Rappel conservé ; trois tentatives refusées : {error}. Relancer le POC pour réessayer"),
                DeliveryEvent::DatabaseError(error) => format!("Lecture du rappel impossible ; scheduler arrêté : {error}"),
                DeliveryEvent::ClockUnavailable => "Horloge UTC indisponible ; scheduler arrêté, rappel conservé".into(),
            };
            if status_sender.send(Command::ReminderStatus(message)).is_err() { break; }
        }
    });
    let handle = runtime.handle().clone();
    let (fatal_sender, fatal_receiver) = std::sync::mpsc::channel::<String>();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.bind_keys([
                KeyBinding::new("ctrl-i", Increment, Some("Phase0")),
                KeyBinding::new("ctrl-q", Quit, None),
            ]);
            cx.on_action(|_: &Quit, cx| cx.quit());
            let tray = match create_tray(sender.clone()) {
                Ok(tray) => tray,
                Err(error) => {
                    eprintln!("Tray creation failed: {error}");
                    let _ = fatal_sender.send(format!("Tray creation failed: {error}"));
                    cx.quit();
                    return;
                }
            };
            let view = cx.new(|cx| ProbeView {
                count: 0,
                status: "Prêt — données POC isolées".into(),
                reminder: reminder_status,
                busy: false,
                runtime: handle.clone(),
                focus: cx.focus_handle(),
                appearance: AppearanceChoice::default(),
                appearance_subscription: None,
            });
            let shell = Rc::new(RefCell::new(Shell {
                view,
                window: None,
                tray: Some(tray),
            }));
            if !options.background
                && let Err(error) = shell.borrow_mut().show(cx)
            {
                eprintln!("Window failed: {error}");
                let _ = fatal_sender.send(format!("Window failed: {error}"));
                cx.quit();
                return;
            }
            let quit_shell = shell.clone();
            let ipc_shutdown = shutdown.subscribe();
            cx.on_app_quit(move |_| {
                quit_shell.borrow_mut().tray.take();
                let _ = shutdown.send(true);
                async {}
            })
            .detach();
            if options.verify_ui {
                native_probe::start(shell.clone(), sender.clone(), fatal_sender.clone(), cx);
            }
            if let Some(seconds) = options.smoke_seconds {
                let smoke_sender = sender.clone();
                let smoke_shell = shell.clone();
                let smoke_errors = fatal_sender.clone();
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(Duration::from_secs(seconds))
                        .await;
                    if smoke_shell
                        .borrow()
                        .tray
                        .as_ref()
                        .and_then(TrayIcon::rect)
                        .is_none()
                    {
                        let _ = smoke_errors.send(
                            "Windows Shell did not confirm a registered tray rectangle".into(),
                        );
                    } else {
                        println!("POC tray rectangle confirmed by Windows Shell");
                    }
                    let _ = smoke_sender.send(Command::Quit);
                })
                .detach();
            }
            let ipc_sender = sender.clone();
            cx.spawn(async move |cx| {
                let mut server = server;
                loop {
                    let mut stopping = ipc_shutdown.clone();
                    let result = handle
                        .spawn(async move {
                            let result = tokio::select! {
                                _ = stopping.changed() => None,
                                result = receive(&mut server) => Some(result),
                            };
                            (server, result)
                        })
                        .await;
                    let (old_server, command) = match result {
                        Ok(value) => value,
                        Err(_) => break,
                    };
                    let Some(command) = command else {
                        break;
                    };
                    match command {
                        Ok(InstanceCommand::Show) => {
                            let _ = ipc_sender.send(Command::Show);
                        }
                        Ok(InstanceCommand::NewApplication) => {
                            let _ = ipc_sender.send(Command::NewApplication);
                        }
                        Err(error) => {
                            eprintln!("IPC rejected: {error}");
                        }
                    }
                    drop(old_server);
                    let next = {
                        let _entered = handle.enter();
                        instance.server(false)
                    };
                    match next {
                        Ok(next) => server = next,
                        Err(error) => {
                            eprintln!("IPC stopped: {error}");
                            cx.update(|cx| cx.quit());
                            break;
                        }
                    }
                }
            })
            .detach();
            cx.spawn(async move |cx| {
                while let Some(command) = receiver.recv().await {
                    cx.update(|cx| {
                        if matches!(command, Command::Quit) {
                            cx.quit();
                            return;
                        }
                        let mut shell = shell.borrow_mut();
                        match command {
                            Command::Show | Command::NewApplication => {
                                if matches!(command, Command::NewApplication) {
                                    shell.view.update(cx, |view, cx| {
                                        view.status =
                                            "Commande Nouvelle candidature reçue (POC uniquement)"
                                                .into();
                                        cx.notify();
                                    });
                                }
                                if let Err(error) = shell.show(cx) {
                                    eprintln!("Window failed: {error}");
                                }
                            }
                            Command::Hide => shell.hide(cx),
                            Command::Quit => cx.quit(),
                            Command::ReminderStatus(message) => {
                                shell.view.update(cx, |view, cx| {
                                    view.reminder = message;
                                    cx.notify();
                                })
                            }
                        }
                    });
                }
            })
            .detach();
        });
    // Outside GPUI callbacks: stop all workers and close SQLite before exit.
    let _ = shutdown_after_run.send(true);
    runtime.block_on(scheduler)?;
    runtime.block_on(delivery_bridge)?;
    runtime.shutdown_timeout(Duration::from_secs(3));
    if let Ok(error) = fatal_receiver.try_recv() {
        bail!(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Options;

    #[test]
    fn rejects_unknown_and_missing_arguments() {
        assert!(Options::parse(["--execute=bad".into()].into_iter()).is_err());
        assert!(Options::parse(["--data-dir".into()].into_iter()).is_err());
        assert!(Options::parse(["--background".into()].into_iter()).is_ok());
        assert!(Options::parse(["--smoke-seconds".into(), "0".into()].into_iter()).is_err());
        assert!(Options::parse(["--smoke-seconds".into(), "3".into()].into_iter()).is_ok());
    }

    #[test]
    fn validates_reminder_delay_for_manual_sleep_checks() {
        for seconds in ["10", "120", "3600"] {
            let options = Options::parse(
                [
                    "--reminder".into(),
                    "--reminder-delay-seconds".into(),
                    seconds.into(),
                ]
                .into_iter(),
            )
            .expect("valid reminder delay");
            assert_eq!(
                options.reminder_delay_seconds,
                Some(seconds.parse().expect("numeric fixture"))
            );
        }
        for seconds in ["0", "9", "3601", "-1", "invalid"] {
            assert!(
                Options::parse(
                    [
                        "--reminder".into(),
                        "--reminder-delay-seconds".into(),
                        seconds.into()
                    ]
                    .into_iter()
                )
                .is_err()
            );
        }
        assert!(
            Options::parse(["--reminder-delay-seconds".into(), "120".into()].into_iter()).is_err()
        );
        assert!(
            Options::parse(["--reminder".into(), "--reminder-delay-seconds".into()].into_iter())
                .is_err()
        );
        assert!(
            Options::parse(
                [
                    "--self-check".into(),
                    "--reminder".into(),
                    "--reminder-delay-seconds".into(),
                    "120".into()
                ]
                .into_iter()
            )
            .is_err()
        );
    }
}
