//! Game cover art from Steam's own local cache, read in the app under the
//! user's account. Nothing is downloaded; a game without cached art gets a
//! drawn tile in the UI instead.

use std::path::{Path, PathBuf};

use tauri::ipc::Response;

/// Larger files are refused rather than sent to the page.
const MAX_BYTES: u64 = 8 << 20;

/// The image kinds the UI asks for, and the file names Steam gives them.
/// Steam keeps them under `librarycache\<appid>\` (one hashed folder deeper
/// on current clients) or, on older clients, as `<appid>_<name>`.
fn names(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "capsule" => &["library_600x900.jpg", "library_capsule.jpg"],
        "hero" => &["library_hero.jpg"],
        "logo" => &["logo.png"],
        "header" => &["library_header.jpg", "header.jpg"],
        _ => return None,
    })
}

fn find(cache: &Path, appid: &str, kind: &str) -> Option<PathBuf> {
    let names = names(kind)?;
    let dir = cache.join(appid);
    for name in names {
        let flat = dir.join(name);
        if flat.is_file() {
            return Some(flat);
        }
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path().join(name);
                if e.file_type().is_ok_and(|t| t.is_dir()) && p.is_file() {
                    return Some(p);
                }
            }
        }
        let legacy = cache.join(format!("{appid}_{name}"));
        if legacy.is_file() {
            return Some(legacy);
        }
    }
    None
}

/// The cached image for a Steam game, as raw bytes. `appid` must be a Steam
/// app id (digits only) and `kind` one of capsule, hero, logo, header, so no
/// path ever comes from the page.
#[tauri::command]
pub fn cover_art(appid: String, kind: String) -> Result<Response, String> {
    if appid.is_empty() || appid.len() > 10 || !appid.bytes().all(|b| b.is_ascii_digit()) {
        return Err("not a Steam app id".into());
    }
    let steam = verity_sys::games::steam_install_dir().ok_or("Steam is not installed")?;
    let path = find(&steam.join(r"appcache\librarycache"), &appid, &kind).ok_or("no cached art")?;
    let len = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if len > MAX_BYTES {
        return Err("cached art is too large".into());
    }
    std::fs::read(&path)
        .map(Response::new)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_current_flat_and_legacy_layouts() {
        let cache = std::env::temp_dir().join(format!("verity-art-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&cache);
        let nested = cache.join("10").join("ab12");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("library_capsule.jpg"), b"x").unwrap();
        std::fs::create_dir_all(cache.join("20")).unwrap();
        std::fs::write(cache.join("20").join("library_hero.jpg"), b"x").unwrap();
        std::fs::write(cache.join("30_logo.png"), b"x").unwrap();

        assert_eq!(
            find(&cache, "10", "capsule"),
            Some(nested.join("library_capsule.jpg"))
        );
        assert_eq!(
            find(&cache, "20", "hero"),
            Some(cache.join("20").join("library_hero.jpg"))
        );
        assert_eq!(find(&cache, "30", "logo"), Some(cache.join("30_logo.png")));
        assert_eq!(find(&cache, "10", "hero"), None);
        assert_eq!(find(&cache, "10", "../../x"), None);
        let _ = std::fs::remove_dir_all(&cache);
    }
}
