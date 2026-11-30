// small commands for scripts and keybinds; the tui is the main interface

use std::fs;

use crate::Result;
use crate::device::Mouse;
use crate::persist;
use crate::protocol::{self, Dpi, MEMORY_SIZE, Settings};

fn number(text: &str, what: &str, max: usize) -> Result<usize> {
    match text.parse::<usize>() {
        Ok(n) if (1..=max).contains(&n) => Ok(n - 1),
        _ => Err(format!("{what} must be 1-{max}").into()),
    }
}

fn load() -> Result<(Mouse, Vec<u8>, Settings)> {
    let mouse = Mouse::open()?;
    let mem = mouse.read_memory()?;
    persist::auto_backup(&mem)?;
    let settings = Settings::decode(&mem);
    Ok((mouse, mem, settings))
}

// writes, then reads back to make sure the mouse took it
fn apply(mouse: &Mouse, old: &Settings, new: &Settings) -> Result<()> {
    mouse.apply(&new.diff(old))?;
    let check = Settings::decode(&mouse.read_memory()?);
    if !check.diff(new).is_empty() {
        return Err("the mouse did not keep every change".into());
    }
    Ok(())
}

pub fn show() -> Result<()> {
    let (mouse, _, s) = load()?;
    println!("Redragon M711 Cobra on {}", mouse.path.display());
    println!("active profile: {}", s.active_profile + 1);

    for (i, p) in s.profiles.iter().enumerate() {
        println!("\nprofile {}", i + 1);
        println!("  polling rate  {} Hz", p.polling_hz);
        println!("  scroll speed  {}", p.scroll_speed);
        for (l, level) in p.levels.iter().enumerate() {
            let current = if l == p.current_level as usize {
                "  <- current"
            } else {
                ""
            };
            let state = if level.enabled { "on " } else { "off" };
            let approx = if level.x.is_exact() { "" } else { "≈" };
            let y = if level.linked {
                String::new()
            } else {
                format!(" / Y {}", level.y.value())
            };
            println!(
                "  dpi {}  {state}  {approx}{}{y}{current}",
                l + 1,
                level.x.value()
            );
        }
        let light = &p.lighting;
        println!(
            "  lighting      {}  #{:02x}{:02x}{:02x}  speed {}  brightness {}",
            light.mode.name(),
            light.color[0],
            light.color[1],
            light.color[2],
            light.speed,
            light.brightness
        );
        for (b, action) in p.buttons.iter().enumerate() {
            println!("  {:<22} {}", protocol::BUTTON_NAMES[b], action.label());
        }
    }

    for (m, events) in s.macros.iter().enumerate() {
        if !events.is_empty() {
            println!("\nmacro {} ({} events)", m + 1, events.len());
        }
    }
    Ok(())
}

pub fn set_dpi(level: &str, value: &str, profile: Option<&str>) -> Result<()> {
    let level = number(level, "level", protocol::DPI_LEVELS)?;
    let dpi: u32 = value
        .trim_end_matches(|c: char| c.is_alphabetic())
        .parse()
        .map_err(|_| "dpi must be a number, like 1600")?;

    let (mouse, _, old) = load()?;
    let profile = match profile {
        Some(p) => number(p, "profile", protocol::PROFILES)?,
        None => old.active_profile as usize,
    };

    let mut new = old.clone();
    let l = &mut new.profiles[profile].levels[level];
    l.x = Dpi::Step(protocol::dpi_to_step(dpi));
    if l.linked {
        l.y = l.x;
    }
    let real = l.x.value();
    apply(&mouse, &old, &new)?;
    println!("profile {} dpi {}: {real}", profile + 1, level + 1);
    Ok(())
}

fn parse_color(text: &str) -> Result<[u8; 3]> {
    let hex = text.trim_start_matches('#');
    let bad = || format!("color must look like ff8800, got {text}");
    if hex.len() != 6 {
        return Err(bad().into());
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| bad());
    Ok([channel(0)?, channel(2)?, channel(4)?])
}

// light MODE [COLOR] [BRIGHTNESS] [SPEED] for the active profile
pub fn set_light(args: &[&str]) -> Result<()> {
    let Some((mode_name, rest)) = args.split_first() else {
        return Err("usage: light MODE [COLOR] [BRIGHTNESS] [SPEED]".into());
    };
    let mode = protocol::LIGHT_MODES
        .into_iter()
        .find(|m| m.name().to_lowercase().replace(' ', "-") == mode_name.to_lowercase())
        .ok_or_else(|| {
            let names: Vec<String> = protocol::LIGHT_MODES
                .iter()
                .map(|m| m.name().to_lowercase().replace(' ', "-"))
                .collect();
            format!("unknown mode, use one of: {}", names.join(", "))
        })?;

    let (mouse, _, old) = load()?;
    let mut new = old.clone();
    let light = &mut new.profiles[old.active_profile as usize].lighting;
    light.mode = mode;
    if let Some(color) = rest.first() {
        light.color = parse_color(color)?;
    }
    if let Some(b) = rest.get(1) {
        light.brightness = b.parse().map_err(|_| "brightness must be a number")?;
    }
    if let Some(s) = rest.get(2) {
        light.speed = number(s, "speed", protocol::SPEED_MAX as usize)? as u8 + 1;
    }
    apply(&mouse, &old, &new)?;
    println!("lighting: {}", mode.name());
    Ok(())
}

pub fn set_profile(n: &str) -> Result<()> {
    let n = number(n, "profile", protocol::PROFILES)?;
    let (mouse, _, old) = load()?;
    let mut new = old.clone();
    new.active_profile = n as u8;
    apply(&mouse, &old, &new)?;
    println!("active profile: {}", n + 1);
    Ok(())
}

pub fn backup(file: Option<&str>) -> Result<()> {
    let mouse = Mouse::open()?;
    let mem = mouse.read_memory()?;
    let path = match file {
        Some(f) => f.into(),
        None => {
            fs::create_dir_all(persist::state_dir())?;
            persist::state_dir().join(format!("backup-{}-manual.bin", persist::today()))
        }
    };
    fs::write(&path, &mem)?;
    println!("saved {}", std::path::Path::new(&path).display());
    Ok(())
}

pub fn restore(file: &str) -> Result<()> {
    let backup = fs::read(file)?;
    if backup.len() < MEMORY_SIZE {
        return Err(format!("{file} is not a cobra-deck backup").into());
    }
    let wanted = Settings::decode(&backup);
    let (mouse, _, old) = load()?;
    apply(&mouse, &old, &wanted)?;
    println!("restored settings from {file}");
    Ok(())
}
