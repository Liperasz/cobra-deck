mod app;
mod cli;
mod device;
mod keys;
mod persist;
mod protocol;
mod theme;
mod ui;

use std::env;
use std::process::ExitCode;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const USAGE: &str = "\
Usage: cobra-deck [COMMAND]

Without a command, opens the settings app.

Commands:
  show                       print the settings stored on the mouse
  dpi LEVEL VALUE [PROFILE]  set a dpi level (1-5) of a profile (1-5, default: active)
  profile N                  switch the mouse to profile N (1-5)
  light MODE [COLOR] [BRIGHTNESS] [SPEED]
                             set the lighting of the active profile, e.g. light static 00ff00
  backup [FILE]              save the mouse memory (default: ~/.local/state/cobra-deck)
  restore FILE               write the settings from a backup back to the mouse
  -h, --help                 show this help
  -V, --version";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();

    let result = match args.as_slice() {
        [] => run_tui(),
        ["show"] => cli::show(),
        ["dpi", level, value] => cli::set_dpi(level, value, None),
        ["dpi", level, value, profile] => cli::set_dpi(level, value, Some(profile)),
        ["profile", n] => cli::set_profile(n),
        ["light", rest @ ..] => cli::set_light(rest),
        ["backup"] => cli::backup(None),
        ["backup", file] => cli::backup(Some(file)),
        ["restore", file] => cli::restore(file),
        ["-h" | "--help"] => {
            println!("{USAGE}");
            Ok(())
        }
        ["-V" | "--version"] => {
            println!("cobra-deck {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => Err(format!("unknown arguments\n\n{USAGE}").into()),
    };

    if let Err(e) = result {
        eprintln!("cobra-deck: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

// reads the mouse before touching the terminal, so a missing mouse is a plain error message
fn run_tui() -> Result<()> {
    let mut app = app::App::new()?;

    // ratatui::init also restores the terminal if the app panics
    let mut terminal = ratatui::init();
    let result = app.run(&mut terminal);
    ratatui::restore();

    result
}
