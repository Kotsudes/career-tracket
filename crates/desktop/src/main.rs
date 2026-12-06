#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod metrics;
mod shell;
mod theme;

fn main() -> anyhow::Result<()> {
    app::run()
}
