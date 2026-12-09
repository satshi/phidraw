use std::fs;
use std::path::PathBuf;

use serde::Serialize;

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
    let path_buf = handle.path().to_path_buf();
    let content = fs::read_to_string(&path_buf).map_err(|e| e.to_string())?;
    let name = path_buf
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("diagram.svg")
        .to_string();

    Ok(Some(OpenedFilePayload {
        path: path_buf.to_string_lossy().to_string(),
        name,
        content,
    }))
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
        .invoke_handler(tauri::generate_handler![
            open_svg_file,
            save_svg_file,
            save_png_file,
            save_pdf_file
        ])
        .run(tauri::generate_context!())
        .expect("error while running PhiDraw desktop application");
}
