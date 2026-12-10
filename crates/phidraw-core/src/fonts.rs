use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use phidraw_math::FontSet;

/// Discovers candidate system CJK font files (`.otf`, `.ttf`, `.ttc`) across macOS, Windows, and Linux.
/// Checks `PHIDRAW_CJK_FONT` first, then optional explicit path, then standard OS serif/sans CJK paths.
pub fn discover_system_cjk_font_paths(preferred: Option<&Path>) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(p) = preferred {
        if !p.as_os_str().is_empty() {
            candidates.push(p.to_path_buf());
        }
    }

    if let Ok(env_path) = env::var("PHIDRAW_CJK_FONT") {
        let trimmed = env_path.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed));
        }
    }

    // macOS standard Japanese CFF & TrueType fonts
    let macos_paths = [
        "/System/Library/Fonts/ヒラギノ明朝 ProN.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/Library/Fonts/NotoSerifJP-Regular.otf",
        "/Library/Fonts/NotoSerifJP-Regular.ttf",
        "/System/Library/Fonts/Supplemental/Songti.ttc",
    ];
    for p in macos_paths {
        candidates.push(PathBuf::from(p));
    }

    // Windows standard Japanese TrueType/OpenType fonts (%WINDIR%\Fonts and user Fonts)
    let win_dir = env::var("WINDIR")
        .or_else(|_| env::var("SystemRoot"))
        .unwrap_or_else(|_| "C:\\Windows".to_string());
    let win_fonts_dir = PathBuf::from(&win_dir).join("Fonts");
    let win_names = [
        "yumin.ttf",         // Yu Mincho Regular (Win 8.1/10/11)
        "BIZ-UDMinchoM.ttc", // BIZ UDMincho Medium (Win 10/11)
        "msmincho.ttc",      // MS Mincho (all Windows)
        "yumindb.ttf",       // Yu Mincho Demibold
        "YuGothR.ttc",       // Yu Gothic Regular
        "meiryo.ttc",        // Meiryo
        "msgothic.ttc",      // MS Gothic
    ];
    for name in win_names {
        candidates.push(win_fonts_dir.join(name));
    }
    if let Ok(local_app) = env::var("LOCALAPPDATA") {
        let user_win_fonts = PathBuf::from(local_app)
            .join("Microsoft")
            .join("Windows")
            .join("Fonts");
        for name in [
            "NotoSerifJP-Regular.otf",
            "NotoSerifJP-Regular.ttf",
            "NotoSerifCJKjp-Regular.otf",
            "ipaexm.ttf",
            "ipam.ttf",
        ] {
            candidates.push(user_win_fonts.join(name));
        }
    }

    // Linux standard Japanese CFF & TrueType fonts (Debian/Ubuntu, Fedora/RHEL, Arch, openSUSE, NixOS)
    let linux_paths = [
        "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-serif-cjk-fonts/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-cjk/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/OTF/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/opentype/ipaexfont-mincho/ipaexm.ttf",
        "/usr/share/fonts/truetype/ipaexfont-mincho/ipaexm.ttf",
        "/usr/share/fonts/ipa-ex-mincho/ipaexm.ttf",
        "/usr/share/fonts/opentype/ipafont-mincho/ipam.ttf",
        "/usr/share/fonts/truetype/ipafont-mincho/ipam.ttf",
        "/usr/share/fonts/truetype/fonts-japanese-mincho.ttf",
        "/usr/share/fonts/truetype/takao-mincho/TakaoMincho.ttf",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/OTF/NotoSansCJK-Regular.ttc",
    ];
    for p in linux_paths {
        candidates.push(PathBuf::from(p));
    }

    // Scan user font directories (~/.local/share/fonts, ~/.fonts, ~/Library/Fonts) for CJK serif/mincho fonts
    if let Ok(home) = env::var("HOME") {
        let home_p = PathBuf::from(home);
        for dir in [
            home_p.join(".local/share/fonts"),
            home_p.join(".fonts"),
            home_p.join("Library/Fonts"),
            PathBuf::from("/usr/local/share/fonts"),
        ] {
            collect_user_cjk_fonts(&dir, 0, &mut candidates);
        }
    }

    candidates
}

fn collect_user_cjk_fonts(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    if depth > 2 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_user_cjk_fonts(&path, depth + 1, out);
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !(ext.eq_ignore_ascii_case("otf")
            || ext.eq_ignore_ascii_case("ttf")
            || ext.eq_ignore_ascii_case("ttc"))
        {
            continue;
        }
        let lower = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let looks_cjk = lower.contains("mincho")
            || lower.contains("notoserifjp")
            || lower.contains("notoserifcjk")
            || lower.contains("sourcehanserif")
            || lower.contains("ipaexm")
            || lower.contains("ipam")
            || lower.contains("yumin")
            || lower.contains("hiragino")
            || lower.contains("notosansjp")
            || lower.contains("notosanscjk")
            || lower.contains("biz-ud");
        if looks_cjk {
            out.push(path);
        }
    }
}

/// Attempts to load the first readable & valid system CJK font into `fonts`'s `"cjk"` slot.
/// Returns the loaded file's path on success.
pub fn load_system_cjk_font(fonts: &mut FontSet, preferred: Option<&Path>) -> Option<PathBuf> {
    for path in discover_system_cjk_font_paths(preferred) {
        if let Ok(bytes) = fs::read(&path) {
            if fonts.load_font("cjk", bytes) {
                return Some(path);
            }
        }
    }
    None
}
