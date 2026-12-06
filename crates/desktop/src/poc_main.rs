#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod poc;
mod theme;
fn main() -> anyhow::Result<()> {
    poc::run()
}
