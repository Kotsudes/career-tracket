//! Native-window verification through GPUI's public input API, without test-support.
//! This checks application behavior, not pixels, OS input injection or a screen reader.
use super::{AppearanceChoice, Command, Shell};
use anyhow::{Context as _, Result, ensure};
use gpui_kit::{
    App, AsyncApp, KeyUpEvent, Keystroke, PlatformInput, component::ActiveTheme, px, size,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc::Sender,
    time::Duration,
};
use tokio::sync::{mpsc::UnboundedSender, oneshot};

type SharedShell = Rc<RefCell<Shell>>;

async fn frame(shell: &SharedShell, cx: &mut AsyncApp) -> Result<()> {
    let (sender, receiver) = oneshot::channel();
    cx.update(|cx| {
        shell
            .borrow()
            .window
            .context("Verification window is absent")?
            .update(cx, |_, window, _| {
                window.on_next_frame(move |_, _| {
                    let _ = sender.send(());
                })
            })?;
        Ok::<_, anyhow::Error>(())
    })?;
    receiver.await?;
    Ok(())
}

async fn key(shell: &SharedShell, cx: &mut AsyncApp, key: &'static str) -> Result<()> {
    let key = Keystroke::parse(key)?;
    cx.update(|cx| {
        shell
            .borrow()
            .window
            .context("Verification window is absent")?
            .update(cx, |_, window, cx| {
                window.dispatch_keystroke(key.clone(), cx);
                // Native GPUI buttons activate on release, so a keystroke must
                // include both halves rather than only dispatch_keystroke's key-down.
                window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: key }), cx);
            })?;
        Ok::<_, anyhow::Error>(())
    })?;
    frame(shell, cx).await
}

fn count(shell: &SharedShell, cx: &mut AsyncApp) -> u64 {
    cx.update(|cx| shell.borrow().view.read(cx).count)
}

async fn wait_for_result(shell: &SharedShell, cx: &mut AsyncApp, expected: &str) -> Result<()> {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let (busy, status) = cx.update(|cx| {
            let shell = shell.borrow();
            let view = shell.view.read(cx);
            (view.busy, view.status.clone())
        });
        if !busy {
            ensure!(
                status.contains(expected),
                "Unexpected async status: {status}"
            );
            return Ok(());
        }
        ensure!(
            std::time::Instant::now() < deadline,
            "Tokio did not report its result within five seconds"
        );
        cx.background_executor()
            .timer(Duration::from_millis(20))
            .await;
    }
}

async fn verify(shell: &SharedShell, cx: &mut AsyncApp) -> Result<()> {
    frame(shell, cx).await?;
    key(shell, cx, "ctrl-i").await?;
    ensure!(count(shell, cx) == 1, "Ctrl+I did not increment once");
    key(shell, cx, "tab").await?;
    key(shell, cx, "space").await?;
    ensure!(
        count(shell, cx) == 2,
        "Tab/Space did not activate Increment"
    );
    key(shell, cx, "tab").await?;
    key(shell, cx, "enter").await?;
    ensure!(
        cx.update(|cx| shell.borrow().view.read(cx).busy),
        "Enter did not start Tokio"
    );
    key(shell, cx, "enter").await?;
    ensure!(
        cx.update(|cx| shell.borrow().view.read(cx).busy),
        "A disabled async button changed the pending operation"
    );
    key(shell, cx, "ctrl-i").await?;
    ensure!(
        count(shell, cx) == 3,
        "Counter froze during the async operation"
    );
    wait_for_result(shell, cx, "Résultat Tokio reçu").await?;
    // Reset the normal root focus, then traverse to the error probe by keyboard.
    cx.update(|cx| {
        let shell = shell.borrow();
        let focus = shell.view.read(cx).focus.clone();
        shell
            .window
            .context("Verification window absent")?
            .update(cx, |_, window, cx| focus.focus(window, cx))?;
        Ok::<_, anyhow::Error>(())
    })?;
    frame(shell, cx).await?;
    for _ in 0..3 {
        key(shell, cx, "tab").await?;
    }
    key(shell, cx, "enter").await?;
    ensure!(
        cx.update(|cx| shell.borrow().view.read(cx).busy),
        "Error button did not start"
    );
    wait_for_result(shell, cx, "Erreur simulée").await?;
    // Focus is owned by the disabled control and may be cleared while loading.
    cx.update(|cx| {
        let shell = shell.borrow();
        let focus = shell.view.read(cx).focus.clone();
        shell
            .window
            .context("Verification window absent")?
            .update(cx, |_, window, cx| focus.focus(window, cx))?;
        Ok::<_, anyhow::Error>(())
    })?;
    frame(shell, cx).await?;
    for _ in 0..4 {
        key(shell, cx, "tab").await?;
    }
    for choice in [
        AppearanceChoice::Light,
        AppearanceChoice::Dark,
        AppearanceChoice::System,
    ] {
        key(shell, cx, "enter").await?;
        cx.update(|cx| {
            ensure!(
                shell.borrow().view.read(cx).appearance == choice,
                "Theme selector ignored Enter"
            );
            ensure!(
                cx.theme().mode == choice.mode(cx.window_appearance()),
                "Resolved theme differs from its choice"
            );
            Ok::<_, anyhow::Error>(())
        })?;
        key(shell, cx, "tab").await?;
    }
    println!(
        "PASS: keyboard counter, async success/error, responsive UI, light/dark/system selection"
    );
    for cycle in 0..10 {
        cx.update(|cx| {
            shell.borrow_mut().hide(cx);
        });
        cx.update(|cx| shell.borrow_mut().show(cx))?;
        frame(shell, cx).await?;
        key(shell, cx, "ctrl-i").await?;
        ensure!(
            count(shell, cx) == 4 + cycle,
            "Counter/focus lost after close/reopen"
        );
    }
    cx.update(|cx| {
        shell
            .borrow()
            .window
            .context("Verification window absent")?
            .update(cx, |_, window, _| window.resize(size(px(540.), px(560.))))?;
        Ok::<_, anyhow::Error>(())
    })?;
    frame(shell, cx).await?;
    key(shell, cx, "ctrl-i").await?;
    ensure!(count(shell, cx) == 14, "Counter failed after resize");
    ensure!(
        shell
            .borrow()
            .tray
            .as_ref()
            .and_then(tray_icon::TrayIcon::rect)
            .is_some(),
        "Windows Shell cannot locate the tray"
    );
    println!("PASS: ten close/reopen cycles preserve state/focus; resize; registered tray");
    Ok(())
}

pub(super) fn start(
    shell: SharedShell,
    commands: UnboundedSender<Command>,
    errors: Sender<String>,
    cx: &mut App,
) {
    let finished = Rc::new(Cell::new(false));
    let watchdog_finished = finished.clone();
    let watchdog_commands = commands.clone();
    let watchdog_errors = errors.clone();
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_secs(20))
            .await;
        if !watchdog_finished.get() {
            let _ = watchdog_errors.send("Native UI verification exceeded twenty seconds".into());
            let _ = watchdog_commands.send(Command::Quit);
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        if let Err(error) = verify(&shell, cx).await {
            let _ = errors.send(format!("Native UI verification failed: {error:#}"));
        } else {
            println!("PASS: native UI verification complete");
        }
        finished.set(true);
        let _ = commands.send(Command::Quit);
    })
    .detach();
}
