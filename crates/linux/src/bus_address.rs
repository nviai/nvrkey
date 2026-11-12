//! Where ibus-daemon listens: its private D-Bus address, as `ibus address` finds it
//! (`ibus_get_address` and `ibus_get_socket_path` in `src/ibusshare.c`).

use std::path::{Path, PathBuf};

/// The name of the daemon's address file in `~/.config/ibus/bus/`:
/// `<machine id>-<host>-<display number>`, from `$WAYLAND_DISPLAY` (host `unix`) or else
/// `$DISPLAY` (`host:number.screen`, an empty host being `unix`).
pub fn socket_file_name(machine_id: &str, display: Option<&str>, wayland: Option<&str>) -> String {
    let (host, number) = match (wayland, display) {
        (Some(wayland), _) => ("unix", wayland),
        (None, Some(display)) => {
            let (host, rest) = display.split_once(':').unwrap_or((display, ""));
            (host, rest.split('.').next().unwrap_or(""))
        }
        (None, None) => ("unix", "0"),
    };
    let host = if host.is_empty() { "unix" } else { host };
    let number = if number.is_empty() { "0" } else { number };
    format!("{machine_id}-{host}-{number}")
}

/// The address and daemon process id in an address file (`IBUS_ADDRESS=…`,
/// `IBUS_DAEMON_PID=…` lines, `#` comments).
pub fn parse_address_file(text: &str) -> Option<(String, Option<u32>)> {
    let mut address = None;
    let mut pid = None;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("IBUS_ADDRESS=") {
            address = Some(value.trim().to_owned()).filter(|a| !a.is_empty());
        } else if let Some(value) = line.strip_prefix("IBUS_DAEMON_PID=") {
            pid = value.trim().parse().ok();
        }
    }
    address.map(|a| (a, pid))
}

/// `$XDG_CONFIG_HOME`, or `~/.config`.
pub fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".config")))
}

/// The daemon's address: `$IBUS_ADDRESS`, or the address file for this display, or else the
/// newest address file whose daemon is alive.
#[cfg(target_os = "linux")]
pub fn find() -> Result<String, String> {
    use std::fs;
    use std::time::SystemTime;

    if let Ok(address) = std::env::var("IBUS_ADDRESS") {
        if !address.is_empty() {
            return Ok(address);
        }
    }
    let alive =
        |pid: Option<u32>| pid.is_none_or(|pid| Path::new(&format!("/proc/{pid}")).exists());
    let read = |path: &Path| {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| parse_address_file(&text))
            .filter(|(_, pid)| alive(*pid))
            .map(|(address, _)| address)
    };
    if let Some(path) = std::env::var_os("IBUS_ADDRESS_FILE") {
        return read(Path::new(&path))
            .ok_or_else(|| "no IBus address in $IBUS_ADDRESS_FILE".into());
    }
    let dir = config_dir()
        .ok_or("no home folder")?
        .join("ibus")
        .join("bus");
    if let Some(id) = machine_id() {
        let display = std::env::var("DISPLAY").ok();
        let wayland = std::env::var("WAYLAND_DISPLAY").ok();
        let name = socket_file_name(&id, display.as_deref(), wayland.as_deref());
        if let Some(address) = read(&dir.join(name)) {
            return Ok(address);
        }
    }
    // another display than the daemon's (started from a terminal over ssh…)
    let mut files: Vec<(SystemTime, PathBuf)> = fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            Some((entry.metadata().ok()?.modified().ok()?, entry.path()))
        })
        .collect();
    files.sort();
    files
        .iter()
        .rev()
        .find_map(|(_, path)| read(path))
        .ok_or_else(|| format!("no running IBus daemon found in {}", dir.display()))
}

/// The D-Bus machine id, as `ibus_get_local_machine_id` reads it.
#[cfg(target_os = "linux")]
pub fn machine_id() -> Option<String> {
    ["/var/lib/dbus/machine-id", "/etc/machine-id"]
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names() {
        assert_eq!(socket_file_name("abc", Some(":0"), None), "abc-unix-0");
        assert_eq!(socket_file_name("abc", Some(":1.0"), None), "abc-unix-1");
        assert_eq!(
            socket_file_name("abc", Some("localhost:10.0"), None),
            "abc-localhost-10"
        );
        assert_eq!(
            socket_file_name("abc", Some(":0"), Some("wayland-0")),
            "abc-unix-wayland-0"
        );
        assert_eq!(socket_file_name("abc", None, None), "abc-unix-0");
    }

    #[test]
    fn address_files() {
        let text = "# This file is created by ibus-daemon, please do not modify it.\n\
                    # This file allows processes on the machine to find the\n\
                    IBUS_ADDRESS=unix:path=/home/u/.cache/ibus/dbus-XyZ,guid=0123\n\
                    IBUS_DAEMON_PID=1234\n";
        assert_eq!(
            parse_address_file(text),
            Some((
                "unix:path=/home/u/.cache/ibus/dbus-XyZ,guid=0123".into(),
                Some(1234)
            ))
        );
        assert_eq!(parse_address_file("IBUS_ADDRESS=\n"), None);
    }
}
