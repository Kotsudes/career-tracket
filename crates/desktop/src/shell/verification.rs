//! Native input verification only; never a pixel, DPI or human visual assertion.
use super::{AppShell, LoadState, Route};
use crate::theme::AppearanceChoice;
use anyhow::{Context as _, Result, ensure};
use gpui_kit::{
    AnyWindowHandle, App, AsyncApp, Entity, KeyUpEvent, Keystroke, PlatformInput, px, size,
};
use std::{cell::Cell, rc::Rc, sync::mpsc::Sender, time::Duration};

async fn frame(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<()> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    cx.update(|cx| {
        window.update(cx, |_, window, _| {
            window.on_next_frame(move |_, _| {
                let _ = sender.send(());
            })
        })
    })?;
    receiver.await?;
    Ok(())
}
async fn key(window: AnyWindowHandle, cx: &mut AsyncApp, value: &'static str) -> Result<()> {
    let key = Keystroke::parse(value)?;
    cx.update(|cx| {
        window.update(cx, |_, window, cx| {
            window.dispatch_keystroke(key.clone(), cx);
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: key }), cx);
        })
    })?;
    frame(window, cx).await
}
async fn loaded(view: &Entity<AppShell>, cx: &mut AsyncApp, expect_error: bool) -> Result<()> {
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    loop {
        let (loading, failed, saving) = cx.update(|cx| {
            let state = view.read(cx);
            (
                matches!(state.state, LoadState::Loading),
                matches!(state.state, LoadState::Failed),
                state.saving,
            )
        });
        if !loading && !saving {
            ensure!(failed == expect_error, "Unexpected loading/error state");
            return Ok(());
        }
        ensure!(std::time::Instant::now() < deadline, "Shell load timed out");
        cx.background_executor()
            .timer(Duration::from_millis(20))
            .await;
    }
}
async fn verify(
    window: AnyWindowHandle,
    view: Entity<AppShell>,
    expect_error: bool,
    cx: &mut AsyncApp,
) -> Result<()> {
    frame(window, cx).await?;
    loaded(&view, cx, expect_error).await?;
    // Both events are required for native Button activation.
    key(window, cx, "tab").await?;
    key(window, cx, "space").await?;
    key(window, cx, "tab").await?;
    key(window, cx, "enter").await?;
    ensure!(
        cx.update(|cx| view.read(cx).route) == Route::Applications,
        "Tab/Enter did not activate application navigation"
    );
    for expected in [
        Route::Contacts,
        Route::Interviews,
        Route::Reminders,
        Route::Resumes,
        Route::Templates,
        Route::Statistics,
        Route::Settings,
        Route::Dashboard,
        Route::Applications,
    ] {
        key(window, cx, "ctrl-tab").await?;
        ensure!(
            cx.update(|cx| view.read(cx).route) == expected,
            "Next section shortcut did not update selected route"
        );
    }
    key(window, cx, "f5").await?;
    loaded(&view, cx, expect_error).await?;
    if !expect_error {
        key(window, cx, "ctrl-shift-tab").await?;
        key(window, cx, "ctrl-shift-tab").await?;
        ensure!(
            cx.update(|cx| view.read(cx).route) == Route::Settings,
            "Reverse navigation failed"
        );
        // The settings shortcut places focus on the first appearance choice;
        // avoid assuming the number of unrelated controls in the tab order.
        key(window, cx, "ctrl-,").await?;
        key(window, cx, "space").await?;
        loaded(&view, cx, false).await?;
        ensure!(
            cx.update(|cx| view.read(cx).appearance) == AppearanceChoice::Light,
            "Keyboard did not select light theme"
        );
        key(window, cx, "f5").await?;
        loaded(&view, cx, false).await?;
        ensure!(
            cx.update(|cx| view.read(cx).appearance) == AppearanceChoice::Light,
            "Theme did not survive database reload"
        );
    }
    cx.update(|cx| window.update(cx, |_, window, _| window.resize(size(px(900.), px(600.)))))?;
    frame(window, cx).await?;
    ensure!(
        cx.update(|cx| view.read(cx).route)
            == if expect_error {
                Route::Applications
            } else {
                Route::Settings
            },
        "Resize reset the route"
    );
    println!(
        "PASS: native shell navigation, refresh, resize and {}",
        if expect_error {
            "recoverable load error"
        } else {
            "persisted theme"
        }
    );
    Ok(())
}
/// Scripted scenario for the Interviews route: keystroke navigation only, state assertions only
/// (never a pixel, DPI or human visual assertion).
async fn verify_interviews(
    window: AnyWindowHandle,
    view: Entity<AppShell>,
    cx: &mut AsyncApp,
) -> Result<()> {
    use career_domain::InterviewState;
    frame(window, cx).await?;
    loaded(&view, cx, false).await?;
    // Reach the Interviews route with real keystrokes (ctrl-tab cycles the sidebar).
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    loop {
        if cx.update(|cx| view.read(cx).route) == Route::Interviews {
            break;
        }
        ensure!(
            std::time::Instant::now() < deadline,
            "Could not reach Interviews route"
        );
        key(window, cx, "ctrl-tab").await?;
    }
    // Wait for the view refresh, then assert the derived invariants.
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    let (count, sorted, all_planned, events, last_interactions) = loop {
        let snapshot = cx.update(|cx| {
            let shell = view.read(cx);
            let view = shell.interviews.read(cx);
            let upcoming = view.upcoming();
            (
                view.is_busy(),
                upcoming.len(),
                upcoming.windows(2).all(|pair| {
                    pair[0].interview.draft().starts_at <= pair[1].interview.draft().starts_at
                }),
                upcoming
                    .iter()
                    .all(|row| row.interview.state() == InterviewState::Planned),
                view.events().len(),
                view.last_interaction_count(),
            )
        });
        if !snapshot.0 {
            let (_, count, sorted, all_planned, events, last_interactions) = snapshot;
            break (count, sorted, all_planned, events, last_interactions);
        }
        ensure!(
            std::time::Instant::now() < deadline,
            "Interviews view load timed out"
        );
        cx.background_executor()
            .timer(Duration::from_millis(20))
            .await;
    };
    println!(
        "interviews route: upcoming={count} sorted={sorted} all_planned={all_planned} events={events} last_interactions={last_interactions}"
    );
    ensure!(
        count > 0,
        "Expected at least one planned interview on the isolated session"
    );
    ensure!(
        sorted,
        "Upcoming interviews are not sorted by start instant"
    );
    ensure!(
        all_planned,
        "Cancelled or completed interviews leaked into upcoming"
    );
    ensure!(
        events > 0 && last_interactions > 0,
        "Timeline or derived last interaction is empty"
    );
    println!(
        "PASS: interviews route shows sorted planned interviews, derived last interaction and timeline"
    );
    Ok(())
}
/// Scripted scenario for the Resumes route: keystroke navigation + state assertions only.
async fn verify_resumes(
    window: AnyWindowHandle,
    view: Entity<AppShell>,
    cx: &mut AsyncApp,
) -> Result<()> {
    frame(window, cx).await?;
    loaded(&view, cx, false).await?;
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    loop {
        if cx.update(|cx| view.read(cx).route) == Route::Resumes {
            break;
        }
        ensure!(
            std::time::Instant::now() < deadline,
            "Could not reach Resumes route"
        );
        key(window, cx, "ctrl-tab").await?;
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    let (count, editor_open) = loop {
        let snapshot = cx.update(|cx| {
            let shell = view.read(cx);
            let view = shell.resumes.read(cx);
            (view.is_busy(cx), shell.resumes.read(cx).row_count())
        });
        if !snapshot.0 {
            break (snapshot.1, false);
        }
        ensure!(
            std::time::Instant::now() < deadline,
            "Resumes view load timed out"
        );
        cx.background_executor()
            .timer(Duration::from_millis(20))
            .await;
    };
    let _ = editor_open;
    println!("resumes route: rows={count}");
    println!("PASS: resumes route loads its library list");
    Ok(())
}
pub(super) fn start_resumes(
    window: AnyWindowHandle,
    view: Entity<AppShell>,
    errors: Sender<String>,
    cx: &mut App,
) {
    let completed = Rc::new(Cell::new(false));
    let watchdog = completed.clone();
    let timeout_errors = errors.clone();
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_secs(25))
            .await;
        if !watchdog.get() {
            let _ = timeout_errors.send("Resumes scenario timed out".into());
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        if let Err(error) = verify_resumes(window, view, cx)
            .await
            .context("Resumes scenario")
        {
            let _ = errors.send(error.to_string());
        }
        completed.set(true);
        cx.update(|cx| cx.quit());
    })
    .detach();
}
pub(super) fn start_interviews(
    window: AnyWindowHandle,
    view: Entity<AppShell>,
    errors: Sender<String>,
    cx: &mut App,
) {
    let completed = Rc::new(Cell::new(false));
    let watchdog = completed.clone();
    let timeout_errors = errors.clone();
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_secs(25))
            .await;
        if !watchdog.get() {
            let _ = timeout_errors.send("Interviews scenario timed out".into());
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        if let Err(error) = verify_interviews(window, view, cx)
            .await
            .context("Interviews scenario")
        {
            let _ = errors.send(error.to_string());
        }
        completed.set(true);
        cx.update(|cx| cx.quit());
    })
    .detach();
}
pub(super) fn start(
    window: AnyWindowHandle,
    view: Entity<AppShell>,
    expect_error: bool,
    errors: Sender<String>,
    cx: &mut App,
) {
    let completed = Rc::new(Cell::new(false));
    let watchdog = completed.clone();
    let timeout_errors = errors.clone();
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_secs(25))
            .await;
        if !watchdog.get() {
            let _ = timeout_errors.send("Native shell verification timed out".into());
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        if let Err(error) = verify(window, view, expect_error, cx)
            .await
            .context("Native shell verification")
        {
            let _ = errors.send(error.to_string());
        }
        completed.set(true);
        cx.update(|cx| cx.quit());
    })
    .detach();
}
