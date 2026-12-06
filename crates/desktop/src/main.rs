#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod application_details;
mod applications;
mod catalog;
mod contacts;
mod draft;
mod interviews;
mod metrics;
mod reminders;
mod resumes;
mod shell;
mod theme;

fn main() -> anyhow::Result<()> {
    app::run()
}
