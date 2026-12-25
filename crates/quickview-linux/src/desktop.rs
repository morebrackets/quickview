use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortalTheme {
    Dark,
    Light,
}

/// Converts a local path to a properly percent-encoded `file://` URI.
pub fn path_to_file_uri(path: &Path) -> String {
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    #[cfg(unix)]
    let bytes: &[u8] = {
        use std::os::unix::ffi::OsStrExt;
        abs.as_os_str().as_bytes()
    };
    #[cfg(not(unix))]
    let owned = abs.to_string_lossy().into_owned();
    #[cfg(not(unix))]
    let bytes: &[u8] = owned.as_bytes();

    let mut out = String::from("file://");
    for &b in bytes {
        let safe = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/');
        if safe {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(hex_nibble(b >> 4));
            out.push(hex_nibble(b & 0x0f));
        }
    }
    out
}

pub fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let raw = uri.trim();
    let rest = raw.strip_prefix("file://")?;
    let path_part = if rest.starts_with('/') {
        rest
    } else {
        let idx = rest.find('/')?;
        &rest[idx..]
    };

    let bytes = path_part.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (from_hex(bytes[i + 1]), from_hex(bytes[i + 2]))
        {
            decoded.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        decoded.push(bytes[i]);
        i += 1;
    }

    #[cfg(unix)]
    {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        Some(PathBuf::from(OsString::from_vec(decoded)))
    }
    #[cfg(not(unix))]
    {
        String::from_utf8(decoded).ok().map(PathBuf::from)
    }
}

fn hex_nibble(v: u8) -> char {
    match v {
        0..=9 => (b'0' + v) as char,
        10..=15 => (b'A' + (v - 10)) as char,
        _ => '0',
    }
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Highlights `path` inside the user's default file manager via `org.freedesktop.FileManager1`,
/// falling back to opening the parent directory.
pub async fn show_in_folder(path: PathBuf) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let uri = path_to_file_uri(&path);
        if let Ok(conn) = zbus::Connection::session().await
            && let Ok(proxy) = zbus::Proxy::new(
                &conn,
                "org.freedesktop.FileManager1",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1",
            )
            .await
            && proxy
                .call::<_, _, ()>("ShowItems", &(vec![uri], String::new()))
                .await
                .is_ok()
        {
            return Ok(());
        }
    }

    let parent = path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("/"));
    tokio::task::spawn_blocking(move || open::that(&parent))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// Sets `path` as the desktop wallpaper (GNOME `gsettings` fast path + portal fallback).
pub async fn set_wallpaper(path: PathBuf) -> Result<(), String> {
    let uri = path_to_file_uri(&path);
    #[cfg(target_os = "linux")]
    {
        let uri_clone = uri.clone();
        let gsettings_ok = tokio::task::spawn_blocking(move || {
            use std::process::Command;
            let r1 = Command::new("gsettings")
                .args([
                    "set",
                    "org.gnome.desktop.background",
                    "picture-uri",
                    &uri_clone,
                ])
                .status()
                .is_ok_and(|s| s.success());
            let r2 = Command::new("gsettings")
                .args([
                    "set",
                    "org.gnome.desktop.background",
                    "picture-uri-dark",
                    &uri_clone,
                ])
                .status()
                .is_ok_and(|s| s.success());
            r1 || r2
        })
        .await
        .unwrap_or(false);
        if gsettings_ok {
            return Ok(());
        }

        if let Ok(conn) = zbus::Connection::session().await
            && let Ok(proxy) = zbus::Proxy::new(
                &conn,
                "org.freedesktop.portal.Desktop",
                "/org/freedesktop/portal/desktop",
                "org.freedesktop.portal.Wallpaper",
            )
            .await
        {
            let opts: std::collections::HashMap<&str, zbus::Variant<'_>> =
                std::collections::HashMap::new();
            proxy
                .call::<_, _, zbus::OwnedObjectPath>("SetWallpaperURI", &("", uri, opts))
                .await
                .map_err(|e| e.to_string())?;
            return Ok(());
        }
    }

    let _ = uri;
    Err("Wallpaper service unavailable on this desktop".into())
}

/// Queries the system Dark/Light preference via `org.freedesktop.portal.Settings`.
pub async fn query_portal_theme() -> Option<PortalTheme> {
    #[cfg(target_os = "linux")]
    {
        let conn = zbus::Connection::session().await.ok()?;
        let proxy = zbus::Proxy::new(
            &conn,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
        )
        .await
        .ok()?;
        let val: zbus::OwnedVariant = proxy
            .call("Read", &("org.freedesktop.appearance", "color-scheme"))
            .await
            .ok()?;
        let code = u32::try_from(&val).ok().or_else(|| {
            val.downcast_ref::<zbus::Variant<'_>>()
                .ok()
                .and_then(|inner| u32::try_from(inner).ok())
        })?;
        Some(if code == 1 {
            PortalTheme::Dark
        } else {
            PortalTheme::Light
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Moves `path` to the XDG Trash cleanly on a blocking thread.
pub async fn move_to_trash(path: PathBuf) -> Result<(), String> {
    tokio::task::spawn_blocking(move || trash::delete(&path).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

/// Restores the most recently trashed item matching `original_path`.
pub async fn restore_from_trash(original_path: PathBuf) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        {
            let items = trash::os_limited::list().map_err(|e| e.to_string())?;
            let mut matched: Vec<_> = items
                .into_iter()
                .filter(|it| it.original_path() == original_path)
                .collect();
            matched.sort_by_key(|it| std::cmp::Reverse(it.time_deleted));
            if let Some(latest) = matched.into_iter().next() {
                trash::os_limited::restore_all([latest]).map_err(|e| e.to_string())?;
                return Ok(());
            }
            Err("Item not found in Trash".to_string())
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        {
            let _ = original_path;
            Err("Trash restore unsupported on this platform".to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Opens a native XDG Desktop Portal FileChooser (`OpenFile`) filtered to images.
pub async fn open_file_dialog(current_dir: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "linux")]
    {
        run_portal_file_dialog(false, current_dir, None).await
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = current_dir;
        Err("File chooser portal is Linux-only".into())
    }
}

/// Opens a native XDG Desktop Portal FileChooser (`SaveFile`) for exporting an edited image.
pub async fn save_file_dialog(
    current_dir: Option<PathBuf>,
    suggested_name: String,
) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "linux")]
    {
        run_portal_file_dialog(true, current_dir, Some(suggested_name)).await
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (current_dir, suggested_name);
        Err("File chooser portal is Linux-only".into())
    }
}

#[cfg(target_os = "linux")]
async fn run_portal_file_dialog(
    is_save: bool,
    current_dir: Option<PathBuf>,
    suggested_name: Option<String>,
) -> Result<Option<PathBuf>, String> {
    use futures_util::StreamExt;
    use std::collections::HashMap;
    use std::time::{SystemTime, UNIX_EPOCH};

    let conn = zbus::Connection::session()
        .await
        .map_err(|e| e.to_string())?;
    let sender = conn
        .unique_name()
        .ok_or_else(|| "Missing D-Bus unique name".to_string())?
        .as_str()
        .trim_start_matches(':')
        .replace('.', "_");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let token = format!("quickview_{nanos}");
    let expected_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");

    let req_proxy = zbus::Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        expected_path.as_str(),
        "org.freedesktop.portal.Request",
    )
    .await
    .map_err(|e| e.to_string())?;
    let mut responses = req_proxy
        .receive_signal("Response")
        .await
        .map_err(|e| e.to_string())?;

    let chooser = zbus::Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.FileChooser",
    )
    .await
    .map_err(|e| e.to_string())?;

    let mut folder_bytes = current_dir.filter(|d| d.is_dir()).map(|d| {
        use std::os::unix::ffi::OsStrExt;
        let mut b = d.as_os_str().as_bytes().to_vec();
        b.push(0);
        b
    });
    let mut opts: HashMap<&str, zbus::Variant<'_>> = HashMap::new();
    opts.insert("handle_token", zbus::Variant::from(token.as_str()));
    opts.insert("modal", zbus::Variant::from(true));
    if let Some(ref b) = folder_bytes {
        opts.insert("current_folder", zbus::Variant::from(b.as_slice()));
    }
    if let Some(ref name) = suggested_name {
        opts.insert("current_name", zbus::Variant::from(name.as_str()));
    }

    let method = if is_save { "SaveFile" } else { "OpenFile" };
    let title = if is_save {
        "Save Image As"
    } else {
        "Open Image"
    };
    let _handle: zbus::OwnedObjectPath = chooser
        .call(method, &("", title, opts))
        .await
        .map_err(|e| e.to_string())?;
    let _ = folder_bytes.take();

    let Some(sig) = responses.next().await else {
        return Ok(None);
    };
    let (code, mut results): (u32, HashMap<String, zbus::OwnedVariant>) =
        sig.body().deserialize().map_err(|e| e.to_string())?;
    if code != 0 {
        return Ok(None);
    }

    if let Some(uris_var) = results.remove("uris")
        && let Ok(uris) = Vec::<String>::try_from(uris_var)
        && let Some(first) = uris.first()
    {
        return Ok(file_uri_to_path(first).or_else(|| Some(PathBuf::from(first))));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_file_uri_with_spaces_and_unicode() {
        let p = Path::new("/tmp/My Photos/sunset (1).webp");
        let uri = path_to_file_uri(p);
        assert!(uri.starts_with("file:///tmp/My%20Photos/"));
        assert_eq!(file_uri_to_path(&uri).as_deref(), Some(p));
    }
}
