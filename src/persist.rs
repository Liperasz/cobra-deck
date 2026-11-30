use std::env;
use std::fs;
use std::path::PathBuf;

use crate::Result;

fn home() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(fallback))
}

// theme.toml and macro names
pub fn config_dir() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("cobra-deck")
}

// memory backups
pub fn state_dir() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("cobra-deck")
}

// macro names live here because the mouse only stores the events
pub fn load_macro_names() -> Vec<String> {
    let text = fs::read_to_string(config_dir().join("macros.txt")).unwrap_or_default();
    text.lines().map(|l| l.trim().to_string()).collect()
}

pub fn save_macro_names(names: &[String]) -> Result<()> {
    fs::create_dir_all(config_dir())?;
    fs::write(config_dir().join("macros.txt"), names.join("\n") + "\n")?;
    Ok(())
}

// first backup of the day is kept as the "before changes" copy
pub fn auto_backup(mem: &[u8]) -> Result<Option<PathBuf>> {
    let dir = state_dir();
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("backup-{}.bin", today()));
    if path.exists() {
        return Ok(None);
    }
    fs::write(&path, mem)?;
    Ok(Some(path))
}

// yyyy-mm-dd without pulling a date crate
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    // civil-from-days (howard hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}
