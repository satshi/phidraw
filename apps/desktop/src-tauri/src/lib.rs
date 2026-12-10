use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use phidraw_core::pdf::{export_vector_pdf_with_options, PdfExportOptions};
use phidraw_core::svg::{export_svg_with_options, import_svg, SvgExportOptions};
use phidraw_core::FontSet;
use serde::Serialize;
use tauri::{Manager, WindowEvent};

static NATIVE_FONTS: OnceLock<FontSet> = OnceLock::new();
static DOC_DIRTY: AtomicBool = AtomicBool::new(false);

fn native_fonts() -> &'static FontSet {
    NATIVE_FONTS.get_or_init(|| {
        let mut fonts = FontSet::new();
        fonts.load_font(
            "math",
            include_bytes!("../../../web/public/fonts/latinmodern-math.otf").to_vec(),
        );
        fonts.load_font(
            "roman_regular",
            include_bytes!("../../../web/public/fonts/lmroman10-regular.otf").to_vec(),
        );
        fonts.load_font(
            "roman_italic",
            include_bytes!("../../../web/public/fonts/lmroman10-italic.otf").to_vec(),
        );
        fonts.load_font(
            "roman_bold",
            include_bytes!("../../../web/public/fonts/lmroman10-bold.otf").to_vec(),
        );
        fonts.load_font(
            "roman_bold_italic",
            include_bytes!("../../../web/public/fonts/lmroman10-bolditalic.otf").to_vec(),
        );

        // Load OS Japanese serif/sans CFF font for 100% vector-outlined Japanese text in PDF/SVG
        let cjk_candidates = [
            "/System/Library/Fonts/ヒラギノ明朝 ProN.ttc",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/Library/Fonts/NotoSerifJP-Regular.otf",
            "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
            "C:\\Windows\\Fonts\\yumin.ttf",
        ];
        for path in cjk_candidates {
            if let Ok(bytes) = fs::read(path) {
                if fonts.load_font("cjk", bytes) {
                    break;
                }
            }
        }
        fonts
    })
}

#[derive(Serialize)]
pub struct OpenedFilePayload {
    pub path: String,
    pub name: String,
    pub content: String,
}

#[derive(Serialize)]
pub struct SavedFilePayload {
    pub path: String,
    pub name: String,
}

#[tauri::command]
async fn open_svg_file() -> Result<Option<OpenedFilePayload>, String> {
    let picked = rfd::AsyncFileDialog::new()
        .add_filter("SVG Diagram", &["svg"])
        .pick_file()
        .await;

    let Some(handle) = picked else {
        return Ok(None);
    };
    read_svg_from_path(handle.path().to_path_buf()).map(Some)
}

#[tauri::command]
async fn read_svg_path(path: String) -> Result<OpenedFilePayload, String> {
    read_svg_from_path(PathBuf::from(path))
}

fn read_svg_from_path(path_buf: PathBuf) -> Result<OpenedFilePayload, String> {
    let content = fs::read_to_string(&path_buf).map_err(|e| e.to_string())?;
    let name = path_buf
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("diagram.svg")
        .to_string();

    Ok(OpenedFilePayload {
        path: path_buf.to_string_lossy().to_string(),
        name,
        content,
    })
}

#[tauri::command]
async fn save_svg_file(
    content: String,
    path: Option<String>,
    suggested_name: String,
) -> Result<Option<SavedFilePayload>, String> {
    let target: PathBuf = if let Some(existing) = path.filter(|p| !p.is_empty()) {
        PathBuf::from(existing)
    } else {
        let picked = rfd::AsyncFileDialog::new()
            .set_file_name(&suggested_name)
            .add_filter("PhiDraw SVG Diagram", &["svg"])
            .save_file()
            .await;
        let Some(handle) = picked else {
            return Ok(None);
        };
        handle.path().to_path_buf()
    };

    fs::write(&target, content.as_bytes()).map_err(|e| e.to_string())?;
    let name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("diagram.svg")
        .to_string();

    Ok(Some(SavedFilePayload {
        path: target.to_string_lossy().to_string(),
        name,
    }))
}

#[tauri::command]
async fn save_png_file(base64_png: String, suggested_name: String) -> Result<bool, String> {
    let picked = rfd::AsyncFileDialog::new()
        .set_file_name(&suggested_name)
        .add_filter("PNG Image", &["png"])
        .save_file()
        .await;

    let Some(handle) = picked else {
        return Ok(false);
    };
    let bytes = decode_base64(&base64_png).map_err(|e| e.to_string())?;
    fs::write(handle.path(), &bytes).map_err(|e| e.to_string())?;
    Ok(true)
}

#[tauri::command]
async fn save_pdf_file(base64_pdf: String, suggested_name: String) -> Result<bool, String> {
    let picked = rfd::AsyncFileDialog::new()
        .set_file_name(&suggested_name)
        .add_filter("Vector PDF Document", &["pdf"])
        .save_file()
        .await;

    let Some(handle) = picked else {
        return Ok(false);
    };
    let bytes = decode_base64(&base64_pdf).map_err(|e| e.to_string())?;
    fs::write(handle.path(), &bytes).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Exports a publication-grade vector PDF directly on the native side using bundled Latin Modern
/// Math/Roman OTFs + macOS Hiragino Mincho ProN for 100% vector-outlined math & Japanese text.
#[tauri::command]
async fn export_native_pdf(
    roundtrip_svg: String,
    crop_margin_px: Option<f32>,
    pt_per_px: Option<f32>,
    suggested_name: String,
) -> Result<Option<String>, String> {
    let doc = import_svg(&roundtrip_svg)?;
    let opts = PdfExportOptions {
        crop_margin_px,
        pt_per_px: pt_per_px.unwrap_or(0.75),
    };
    let pdf_bytes = export_vector_pdf_with_options(&doc, Some(native_fonts()), &opts);

    let picked = rfd::AsyncFileDialog::new()
        .set_file_name(&suggested_name)
        .add_filter("Vector PDF Document", &["pdf"])
        .save_file()
        .await;

    let Some(handle) = picked else {
        return Ok(None);
    };
    fs::write(handle.path(), &pdf_bytes).map_err(|e| e.to_string())?;
    let name = handle
        .path()
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&suggested_name)
        .to_string();
    Ok(Some(name))
}

/// Exports a standalone outlined SVG (all LaTeX math and Japanese glyphs baked to vector `<path>`).
#[tauri::command]
async fn export_native_outlined_svg(
    roundtrip_svg: String,
    crop_margin_px: Option<f32>,
    physical_mm: Option<bool>,
    suggested_name: String,
) -> Result<Option<String>, String> {
    let doc = import_svg(&roundtrip_svg)?;
    let opts = SvgExportOptions {
        include_metadata: false,
        outline_text: true,
        crop_margin_px,
        physical_mm: physical_mm.unwrap_or(true),
    };
    let svg_out = export_svg_with_options(&doc, Some(native_fonts()), &opts);

    let picked = rfd::AsyncFileDialog::new()
        .set_file_name(&suggested_name)
        .add_filter("Outlined Vector SVG", &["svg"])
        .save_file()
        .await;

    let Some(handle) = picked else {
        return Ok(None);
    };
    fs::write(handle.path(), svg_out.as_bytes()).map_err(|e| e.to_string())?;
    let name = handle
        .path()
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&suggested_name)
        .to_string();
    Ok(Some(name))
}

#[tauri::command]
fn set_window_state(window: tauri::Window, title: String, dirty: bool) -> Result<(), String> {
    DOC_DIRTY.store(dirty, Ordering::Relaxed);
    window.set_title(&title).map_err(|e| e.to_string())
}

fn decode_base64(input: &str) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        if b.is_ascii_whitespace() || b == b'=' {
            continue;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err("Invalid base64 byte"),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .on_window_event(|window, event| match event {
            WindowEvent::DragDrop(tauri::DragDropEvent::Enter { .. }) => {
                if let Some(wv) = window.app_handle().get_webview_window(window.label()) {
                    let _ = wv.eval(
                        "window.dispatchEvent(new CustomEvent('phidraw-native-drag', { detail: true }))",
                    );
                }
            }
            WindowEvent::DragDrop(tauri::DragDropEvent::Leave) => {
                if let Some(wv) = window.app_handle().get_webview_window(window.label()) {
                    let _ = wv.eval(
                        "window.dispatchEvent(new CustomEvent('phidraw-native-drag', { detail: false }))",
                    );
                }
            }
            WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
                if let Some(wv) = window.app_handle().get_webview_window(window.label()) {
                    let _ = wv.eval(
                        "window.dispatchEvent(new CustomEvent('phidraw-native-drag', { detail: false }))",
                    );
                    if let Some(svg_path) = paths.iter().find(|p| {
                        p.extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("svg"))
                            .unwrap_or(false)
                    }) {
                        let pstr = svg_path.to_string_lossy().to_string();
                        if let Ok(json_path) = serde_json::to_string(&pstr) {
                            let script = format!(
                                "window.dispatchEvent(new CustomEvent('phidraw-native-drop', {{ detail: {json_path} }}))"
                            );
                            let _ = wv.eval(&script);
                        }
                    }
                }
            }
            WindowEvent::CloseRequested { api, .. } => {
                if DOC_DIRTY.load(Ordering::Relaxed) {
                    let choice = rfd::MessageDialog::new()
                        .set_title("未保存の変更があります")
                        .set_description(
                            "現在の図版に未保存の変更があります。保存せずに PhiDraw を終了しますか？",
                        )
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show();
                    if choice != rfd::MessageDialogResult::Yes {
                        api.prevent_close();
                    }
                }
            }
            _ => {}
        })
        .setup(|app| {
            // Warm up native fonts on a background thread so the first PDF export is instantaneous
            let _ = app.handle();
            std::thread::spawn(|| {
                let _ = native_fonts();
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_svg_file,
            read_svg_path,
            save_svg_file,
            save_png_file,
            save_pdf_file,
            export_native_pdf,
            export_native_outlined_svg,
            set_window_state
        ])
        .run(tauri::generate_context!())
        .expect("error while running PhiDraw desktop application");
}
