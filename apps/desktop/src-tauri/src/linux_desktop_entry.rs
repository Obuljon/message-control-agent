//! Linux desktop integration: GNOME's dash/dock (and most other Linux panels)
//! ignore the icon a Wayland window sets on itself and look the window up by
//! its app id in a `.desktop` entry instead. Without one the dock shows a
//! generic gear. On start-up we make sure a per-user entry and icon exist.
//!
//! Only files under the user's own `$XDG_DATA_HOME` are written, and only when
//! their content changed. Debug builds get `NoDisplay=true`: the entry is used
//! for icon matching only, because a debug binary needs the Vite dev server
//! and must not appear as a launcher in the app grid.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Matches the window's app id / `WM_CLASS` (the executable name).
const APP_ID: &str = "wall-e-desktop";
const ICON_PNG: &[u8] = include_bytes!("../icons/icon.png");

pub fn ensure_installed() {
    let Some(data_home) = data_home() else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    // A packaged install (.deb under /usr) ships its own launcher entry;
    // writing a second per-user one would show WALL-E twice in the app grid.
    if is_packaged_install(&exe) {
        return;
    }
    if let Err(error) = install(&data_home, &exe, cfg!(debug_assertions)) {
        eprintln!("WALL-E: could not install the Linux desktop entry: {error}");
    }
}

fn is_packaged_install(exe: &Path) -> bool {
    !cfg!(debug_assertions) && exe.starts_with("/usr")
}

fn data_home() -> Option<PathBuf> {
    match std::env::var_os("XDG_DATA_HOME") {
        Some(path) if Path::new(&path).is_absolute() => Some(PathBuf::from(path)),
        _ => std::env::var_os("HOME")
            .filter(|home| Path::new(home).is_absolute())
            .map(|home| PathBuf::from(home).join(".local/share")),
    }
}

fn install(data_home: &Path, exe: &Path, debug: bool) -> io::Result<()> {
    let icon = data_home.join("icons/hicolor/512x512/apps").join(format!("{APP_ID}.png"));
    write_if_changed(&icon, ICON_PNG)?;
    let entry = data_home.join("applications").join(format!("{APP_ID}.desktop"));
    write_if_changed(&entry, desktop_entry(exe, &icon, debug).as_bytes())
}

fn write_if_changed(path: &Path, contents: &[u8]) -> io::Result<()> {
    if fs::read(path).is_ok_and(|current| current == contents) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension("tmp");
    fs::write(&temp, contents)?;
    fs::rename(&temp, path)
}

fn desktop_entry(exe: &Path, icon: &Path, debug: bool) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=WALL-E\n\
         Comment=Local-first message control agent\n\
         Exec={exec}\n\
         Icon={icon}\n\
         Terminal=false\n\
         Categories=Network;Chat;\n\
         StartupWMClass={APP_ID}\n\
         StartupNotify=true\n\
         NoDisplay={no_display}\n",
        exec = quote_exec(&exe.to_string_lossy()),
        icon = icon.to_string_lossy().replace(['\n', '\r'], ""),
        no_display = debug,
    )
}

/// Quotes a path for the `Exec` key per the Desktop Entry spec.
fn quote_exec(path: &str) -> String {
    let mut quoted = String::from("\"");
    for character in path.chars() {
        match character {
            '"' | '`' | '$' | '\\' => {
                quoted.push('\\');
                quoted.push(character);
            }
            '\n' | '\r' => {}
            '%' => quoted.push_str("%%"),
            _ => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_paths_are_quoted_and_escaped() {
        assert_eq!(quote_exec("/opt/WALL-E/wall-e"), "\"/opt/WALL-E/wall-e\"");
        assert_eq!(quote_exec("/home/a b/$x`y\"z\\%"), "\"/home/a b/\\$x\\`y\\\"z\\\\%%\"");
    }

    #[test]
    fn debug_entries_are_hidden_launchers_matching_the_window() {
        let entry = desktop_entry(Path::new("/x/wall-e-desktop"), Path::new("/i.png"), true);
        assert!(entry.contains("StartupWMClass=wall-e-desktop\n"));
        assert!(entry.contains("NoDisplay=true\n"));
        assert!(entry.contains("Icon=/i.png\n"));
        let release = desktop_entry(Path::new("/x/wall-e-desktop"), Path::new("/i.png"), false);
        assert!(release.contains("NoDisplay=false\n"));
    }

    #[test]
    fn install_writes_entry_and_icon_once() {
        let root = std::env::temp_dir().join(format!("walle-desktop-entry-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        install(&root, Path::new("/x/wall-e-desktop"), true).unwrap();
        let entry = root.join("applications/wall-e-desktop.desktop");
        let icon = root.join("icons/hicolor/512x512/apps/wall-e-desktop.png");
        assert_eq!(fs::read(&icon).unwrap(), ICON_PNG);
        let first = fs::metadata(&entry).unwrap().modified().unwrap();
        install(&root, Path::new("/x/wall-e-desktop"), true).unwrap();
        assert_eq!(fs::metadata(&entry).unwrap().modified().unwrap(), first);
        let _ = fs::remove_dir_all(&root);
    }
}
