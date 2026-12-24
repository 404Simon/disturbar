mod bar;
mod battery;
mod canvas;
mod font;
mod hyprland;
mod input_backend;
mod memory;
mod probe;
mod song;
mod status;
mod view;
mod volume;

use anyhow::bail;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => bar::run(),
        ["--input-backend"] => input_backend::run(),
        _ => bail!("usage: disturbar [--input-backend]"),
    }
}
