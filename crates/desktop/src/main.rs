#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod poc;

fn main() -> anyhow::Result<()> {
    poc::run()
}
