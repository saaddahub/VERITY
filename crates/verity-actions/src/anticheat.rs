//! Strict passive mode (docs/09-safety.md §2, "Anti-cheat caution"): which
//! games Verity must never touch, not even with a priority setting.
//!
//! Every check errs toward strict passive: a false alarm only means a game is
//! not optimized. Modules the game loaded in recorded sessions (kernel
//! image-load events) are checked, and so is the game's folder, since Easy
//! Anti-Cheat and BattlEye ship their modules beside the game.

use std::path::Path;

/// Games known to run kernel anti-cheat, by exe file name (lowercase).
const KERNEL_TITLES: [&str; 14] = [
    "valorant-win64-shipping.exe",
    "valorant.exe",
    "leagueclient.exe",
    "league of legends.exe",
    "fortniteclient-win64-shipping.exe",
    "r5apex.exe",
    "r5apex_dx12.exe",
    "cod.exe",
    "cod24-cod.exe",
    "modernwarfare.exe",
    "blackops6.exe",
    "rainbowsix.exe",
    "rainbowsix_be.exe",
    "pubg.exe",
];

/// File or folder names in a game's folder that mean anti-cheat ships with it.
/// Matched case-insensitively as substrings.
const FOLDER_MARKERS: [&str; 9] = [
    "easyanticheat",
    "battleye",
    "beclient",
    "beservice",
    "anticheat",
    "anti-cheat",
    "mhyprot",
    "xigncode",
    "gameguard",
];

/// Platform anti-cheat not tied to one game folder: while one runs, every
/// game is treated as strict passive.
/// (Vanguard's `vgc.exe` runs all the time once installed and guards only
/// Riot games, which the source check already covers.)
const PLATFORM_PROCESSES: [&str; 4] = [
    "faceit.exe",
    "faceitclient.exe",
    "faceitservice.exe",
    "eseaclient.exe",
];

/// How far up from the exe's folder to look for markers: games keep their
/// anti-cheat beside the exe or near the install root (`Binaries\Win64`).
const LEVELS_UP: usize = 3;

/// What the detector reads about one game.
pub struct GameFacts<'a> {
    /// Full path of the game exe.
    pub exe_path: &'a str,
    /// Library source, such as "steam" or "riot".
    pub source: &'a str,
    /// The user ticked "strict passive" for this game.
    pub user_flag: bool,
    /// Module file names the game loaded in its recorded sessions.
    pub modules: &'a [String],
}

/// Why a game is in strict passive mode, or None when Verity may apply the
/// game-targeted actions to it. `list_dir` returns the entry names of a
/// folder (empty when unreadable); `running` the names of running processes.
pub fn strict_passive(
    g: &GameFacts,
    list_dir: impl Fn(&Path) -> Vec<String>,
    running: &[String],
) -> Option<String> {
    if g.user_flag {
        return Some("you turned on strict passive for this game".into());
    }
    if g.source.eq_ignore_ascii_case("riot") {
        return Some("Riot games use the Vanguard kernel anti-cheat".into());
    }
    let path = Path::new(g.exe_path);
    let exe = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if KERNEL_TITLES.contains(&exe.as_str()) {
        return Some(format!("{exe} is known to use kernel anti-cheat"));
    }
    if let Some(m) = g.modules.iter().find(|m| {
        let lower = m.to_ascii_lowercase();
        FOLDER_MARKERS.iter().any(|k| lower.contains(k))
    }) {
        return Some(format!("the game loaded the anti-cheat module {m}"));
    }
    // Per-game anti-cheat (EAC, BattlEye) is found by its files below; a
    // running EAC process alone cannot be tied to one game.
    if let Some(name) = running
        .iter()
        .find(|n| PLATFORM_PROCESSES.iter().any(|p| p.eq_ignore_ascii_case(n)))
    {
        return Some(format!("anti-cheat {name} is running"));
    }
    let mut dir = path.parent();
    for _ in 0..=LEVELS_UP {
        let Some(d) = dir else { break };
        // A drive root says nothing about one game.
        if d.parent().is_none() {
            break;
        }
        for entry in list_dir(d) {
            let lower = entry.to_ascii_lowercase();
            if let Some(m) = FOLDER_MARKERS.iter().find(|m| lower.contains(*m)) {
                return Some(format!(
                    "its folder contains anti-cheat files ({entry}, \"{m}\")"
                ));
            }
        }
        dir = d.parent();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn fs(entries: &[(&str, &[&str])]) -> impl Fn(&Path) -> Vec<String> {
        let map: HashMap<String, Vec<String>> = entries
            .iter()
            .map(|(d, e)| (d.to_string(), e.iter().map(|s| s.to_string()).collect()))
            .collect();
        move |p: &Path| {
            map.get(&p.to_string_lossy().to_string())
                .cloned()
                .unwrap_or_default()
        }
    }

    fn game<'a>(exe_path: &'a str, source: &'a str) -> GameFacts<'a> {
        GameFacts {
            exe_path,
            source,
            user_flag: false,
            modules: &[],
        }
    }

    #[test]
    fn finds_each_kind_of_anti_cheat() {
        let none = fs(&[]);
        // Riot, a known title, the user's own switch.
        assert!(strict_passive(
            &game(r"C:\Riot Games\VALORANT\live\VALORANT.exe", "riot"),
            &none,
            &[]
        )
        .is_some());
        assert!(strict_passive(&game(r"D:\Games\Apex\r5apex.exe", "steam"), &none, &[]).is_some());
        let mut flagged = game(r"D:\Games\Calm\calm.exe", "manual");
        flagged.user_flag = true;
        assert!(strict_passive(&flagged, &none, &[]).is_some());
        // EAC beside the install root, two levels above the exe.
        let eac = fs(&[(r"D:\Games\Shooter", &["EasyAntiCheat", "Shooter.exe"])]);
        let why = strict_passive(
            &game(r"D:\Games\Shooter\Binaries\Win64\Shooter.exe", "epic"),
            &eac,
            &[],
        )
        .unwrap();
        assert!(why.contains("EasyAntiCheat"), "{why}");
        // Platform anti-cheat running covers every game.
        assert!(strict_passive(
            &game(r"D:\Games\Calm\calm.exe", "steam"),
            &none,
            &["FACEIT.exe".into()]
        )
        .is_some());
    }

    #[test]
    fn a_plain_game_is_not_flagged() {
        let plain = fs(&[(r"D:\Games\Calm", &["calm.exe", "data", "UnityPlayer.dll"])]);
        assert_eq!(
            strict_passive(
                &game(r"D:\Games\Calm\calm.exe", "steam"),
                &plain,
                &["chrome.exe".into()]
            ),
            None
        );
        // The drive root is never read: a stray file there says nothing.
        let root = fs(&[(r"D:\", &["anticheat-notes.txt"])]);
        assert_eq!(
            strict_passive(&game(r"D:\calm.exe", "manual"), &root, &[]),
            None
        );
    }

    #[test]
    fn a_loaded_anti_cheat_module_means_strict_passive() {
        let modules = ["d3d11.dll".to_string(), "EasyAntiCheat_EOS.dll".to_string()];
        let g = GameFacts {
            modules: &modules,
            ..game(r"C:\Games\Quiet\quiet.exe", "steam")
        };
        let why = strict_passive(&g, fs(&[]), &[]).unwrap();
        assert!(why.contains("EasyAntiCheat_EOS.dll"), "{why}");
        let clean = ["d3d11.dll".to_string()];
        let g = GameFacts {
            modules: &clean,
            ..game(r"C:\Games\Quiet\quiet.exe", "steam")
        };
        assert!(strict_passive(&g, fs(&[]), &[]).is_none());
    }
}
