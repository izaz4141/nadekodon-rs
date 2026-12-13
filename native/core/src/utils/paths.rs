use std::env;
use std::sync::OnceLock;

use nadeko_core::Paths;

static NADEKO_HOME: OnceLock<String> = OnceLock::new();

pub fn nadeko_home() -> &'static String {
    NADEKO_HOME.get_or_init(|| {
        env::var("NADEKO_HOME")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "/home/nadeko".to_string())
    })
}

/// Sets the process-wide Nadek home once. A repeated identical value is a
/// no-op; a different value is rejected so every path keeps one root.
pub fn set_nadeko_home(path: &str) -> Result<(), String> {
    let env_home = env::var("NADEKO_HOME").ok();
    let home = resolve_home(path, env_home.as_deref())?;
    if NADEKO_HOME.set(home.clone()).is_ok() {
        return Ok(());
    }
    match NADEKO_HOME.get() {
        Some(existing) if existing == &home => Ok(()),
        Some(existing) => Err(format!(
            "nadek home is already set to `{existing}`, cannot change it to `{home}`"
        )),
        None => Err("nadek home could not be set".to_string()),
    }
}

fn resolve_home(requested: &str, env_home: Option<&str>) -> Result<String, String> {
    if let Some(home) = env_home.filter(|value| !value.trim().is_empty()) {
        return Ok(home.to_string());
    }
    let requested = requested.trim();
    if requested.is_empty() {
        return Err("nadek home path is empty".to_string());
    }
    Ok(requested.to_string())
}

fn paths() -> Paths {
    Paths::new(nadeko_home().as_str())
}

pub fn config_dir() -> String {
    paths().config_dir().to_string_lossy().into_owned()
}

pub fn master_key_path() -> String {
    paths().master_key_path().to_string_lossy().into_owned()
}

pub fn config_path() -> String {
    paths().config_path().to_string_lossy().into_owned()
}

pub fn data_dir() -> String {
    paths().data_dir().to_string_lossy().into_owned()
}

pub fn downloads_dir() -> String {
    paths().downloads_dir().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_home_wins_over_the_argument() {
        assert_eq!(
            resolve_home("/requested", Some("/from-env")),
            Ok("/from-env".to_string())
        );
    }

    #[test]
    fn argument_is_used_when_the_environment_is_empty() {
        assert_eq!(
            resolve_home("/requested", Some("   ")),
            Ok("/requested".to_string())
        );
        assert_eq!(
            resolve_home("/requested", None),
            Ok("/requested".to_string())
        );
    }

    #[test]
    fn empty_home_is_rejected() {
        assert_eq!(
            resolve_home("   ", Some("")),
            Err("nadek home path is empty".to_string())
        );
    }
}
