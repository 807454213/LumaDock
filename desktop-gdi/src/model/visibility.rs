/// Called only for a borderless window covering a monitor. A browser tab title,
/// an installation directory or a generic GPU window is not proof of a game.
pub(crate) fn game_or_player(path: &str, class: &str) -> bool {
    let file = path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let app = file.strip_suffix(".exe").unwrap_or(&file);
    if matches!(
        app,
        "chrome"
            | "chromium"
            | "msedge"
            | "firefox"
            | "brave"
            | "vivaldi"
            | "opera"
            | "opera_gx"
            | "360se"
            | "360chrome"
            | "qqbrowser"
            | "twinkstar"
            | "thorium"
            | "waterfox"
            | "zen"
            | "arc"
            | "browser"
            | "iexplore"
    ) {
        return false;
    }
    if matches!(
        app,
        "vlc"
            | "mpv"
            | "mpvnet"
            | "smplayer"
            | "potplayer"
            | "potplayer64"
            | "potplayermini"
            | "potplayermini64"
            | "wmplayer"
            | "microsoft.media.player"
            | "video.ui"
            | "mpc-hc"
            | "mpc-hc64"
            | "mpc-be"
            | "mpc-be64"
            | "kmplayer"
            | "kmplayer64"
            | "qqplayer"
            | "baofeng"
            | "gom"
            | "gom64"
            | "bilibili"
            | "infuse"
            | "hplayer"
    ) {
        return true;
    }
    if class.starts_with("Chrome_WidgetWin_") || class == "MozillaWindowClass" {
        return false;
    }
    matches!(
        class,
        "UnityWndClass"
            | "UnrealWindow"
            | "Valve001"
            | "grcWindow"
            | "LWJGL"
            | "PotPlayer"
            | "PotPlayer64"
            | "MediaPlayerClassicW"
            | "mpv"
    ) || (class == "GLFW30" && matches!(app, "java" | "javaw"))
        || app.ends_with("-win64-shipping")
        || app.ends_with("-win32-shipping")
        || matches!(
            app,
            "cs2"
                | "csgo"
                | "dota2"
                | "league of legends"
                | "overwatch"
                | "tslgame"
                | "r5apex"
                | "genshinimpact"
                | "yuanshen"
                | "starrail"
                | "zenlesszonezero"
                | "minecraft.windows"
                | "gta5"
                | "gta5_enhanced"
                | "eldenring"
                | "sekiro"
                | "rdr2"
                | "cyberpunk2077"
                | "witcher3"
                | "wow"
                | "wowclassic"
                | "ffxiv_dx11"
                | "warframe.x64"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browsers_and_unrecognized_fullscreen_apps_keep_the_bar() {
        for (path, class) in [
            (r"C:\Games\vlc\Chrome.EXE", "UnrealWindow"),
            ("msedge.exe", "Chrome_WidgetWin_1"),
            ("firefox.exe", "MozillaWindowClass"),
            ("unknown-win64-shipping.exe", "Chrome_WidgetWin_1"),
            ("POWERPNT.EXE", "screenClass"),
            (r"D:\SteamApps\common\tool\viewer.exe", "SDL_app"),
            ("javaw.exe", "SunAwtFrame"),
            ("", ""),
        ] {
            assert!(!game_or_player(path, class), "{path}");
        }
    }

    #[test]
    fn standalone_players_and_games_can_hide_the_bar() {
        for (path, class) in [
            (r"C:\Player\PotPlayerMini64.EXE", "PotPlayer64"),
            ("vlc.exe", "Qt5QWindowIcon"),
            ("mpv.exe", "mpv"),
            ("Microsoft.Media.Player.exe", "WinUIDesktopWin32WindowClass"),
            ("cs2.exe", "SDL_app"),
            ("game.exe", "UnityWndClass"),
            ("game.exe", "UnrealWindow"),
            ("VALORANT-Win64-Shipping.exe", ""),
            ("javaw.exe", "GLFW30"),
        ] {
            assert!(game_or_player(path, class), "{path}");
        }
    }
}
