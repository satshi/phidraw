use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use phidraw_core::geometry::compute_content_bbox;
use phidraw_core::pdf::{export_vector_pdf_with_options, PdfExportOptions};
use phidraw_core::svg::{export_svg_with_options, import_svg, SvgExportOptions};
use phidraw_core::{FontSet, MathFontPreset};
use phidraw_math::MacroTable;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutputFormat {
    Pdf,
    Svg,
}

#[derive(Debug)]
struct ExportArgs {
    inputs: Vec<PathBuf>,
    output: Option<PathBuf>,
    out_dir: Option<PathBuf>,
    format: Option<OutputFormat>,
    crop_pt: Option<f32>,
    crop_px: Option<f32>,
    no_crop: bool,
    pt_per_px: f32,
    outline: bool,
    physical_mm: bool,
    keep_metadata: bool,
    changed_only: bool,
    cjk_font: Option<PathBuf>,
    no_cjk: bool,
    math_font_override: Option<MathFontPreset>,
    quiet: bool,
}

impl Default for ExportArgs {
    fn default() -> Self {
        Self {
            inputs: Vec::new(),
            output: None,
            out_dir: None,
            format: None,
            crop_pt: Some(6.0),
            crop_px: None,
            no_crop: false,
            pt_per_px: 0.75,
            outline: true,
            physical_mm: true,
            keep_metadata: false,
            changed_only: false,
            cjk_font: None,
            no_cjk: false,
            math_font_override: None,
            quiet: false,
        }
    }
}

fn load_fonts(cjk_override: Option<&Path>, no_cjk: bool) -> Result<FontSet, String> {
    let mut fonts = FontSet::new();
    fonts.load_font(
        "math",
        include_bytes!("../../../apps/web/public/fonts/NewCMMath-Regular.otf").to_vec(),
    );
    fonts.load_font(
        "roman_regular",
        include_bytes!("../../../apps/web/public/fonts/lmroman10-regular.otf").to_vec(),
    );
    fonts.load_font(
        "roman_italic",
        include_bytes!("../../../apps/web/public/fonts/lmroman10-italic.otf").to_vec(),
    );
    fonts.load_font(
        "roman_bold",
        include_bytes!("../../../apps/web/public/fonts/lmroman10-bold.otf").to_vec(),
    );
    fonts.load_font(
        "roman_bold_italic",
        include_bytes!("../../../apps/web/public/fonts/lmroman10-bolditalic.otf").to_vec(),
    );

    if !no_cjk {
        if let Some(custom_path) = cjk_override {
            let bytes = fs::read(custom_path).map_err(|e| {
                format!(
                    "failed to read --cjk-font '{}': {e}",
                    custom_path.display()
                )
            })?;
            if !fonts.load_font("cjk", bytes) {
                return Err(format!(
                    "failed to parse OpenType/TrueType font '{}'",
                    custom_path.display()
                ));
            }
        } else {
            let _ = phidraw_core::fonts::load_system_cjk_font(&mut fonts, None);
        }
    }

    Ok(fonts)
}

fn ensure_times_fonts(fonts: &mut FontSet) {
    if fonts.has_times() {
        return;
    }
    fonts.load_font(
        "times_math",
        include_bytes!("../../../apps/web/public/fonts/texgyretermes-math.otf").to_vec(),
    );
    fonts.load_font(
        "times_regular",
        include_bytes!("../../../apps/web/public/fonts/texgyretermes-regular.otf").to_vec(),
    );
    fonts.load_font(
        "times_italic",
        include_bytes!("../../../apps/web/public/fonts/texgyretermes-italic.otf").to_vec(),
    );
    fonts.load_font(
        "times_bold",
        include_bytes!("../../../apps/web/public/fonts/texgyretermes-bold.otf").to_vec(),
    );
    fonts.load_font(
        "times_bold_italic",
        include_bytes!("../../../apps/web/public/fonts/texgyretermes-bolditalic.otf").to_vec(),
    );
}

fn print_usage() {
    println!(
        "phidraw-cli {VERSION} — Headless PDF/SVG exporter for PhiDraw diagrams\n\
         \n\
         USAGE:\n\
           phidraw-cli export <input.svg>... [OPTIONS]\n\
           phidraw-cli info <input.svg>...\n\
         \n\
         EXPORT OPTIONS:\n\
           -o, --output <FILE>     Output file path (single input only)\n\
           --out-dir <DIR>         Output directory for single or batch export\n\
           -f, --format <pdf|svg>  Output format (default: pdf, or inferred from -o)\n\
           --crop-pt <PT>          Auto-crop margin in pt (default: 6.0)\n\
           --crop-px <PX>          Auto-crop margin in CSS px (overrides --crop-pt)\n\
           --no-crop               Keep full artboard size without auto-crop\n\
           --pt-per-px <SCALE>     PDF points per CSS px (default: 0.75 = 96dpi->72pt)\n\
           --outline               Bake math & Japanese text to SVG <path> (default for svg)\n\
           --no-outline            Keep <text> elements in SVG output\n\
           --mm                    Use physical mm width/height in SVG (default)\n\
           --px                    Use raw px width/height in SVG\n\
           --keep-metadata         Preserve xmlns:phi round-trip metadata in SVG\n\
           --changed               Skip files whose output is newer than the input\n\
           --cjk-font <FILE>       Custom CJK OTF/TTC font file for Japanese outlining\n\
           --no-cjk                Disable automatic OS CJK font loading\n\
           --math-font <cm|times>  Override document math font (cm=Computer Modern, times=TeX Gyre Termes)\n\
           -q, --quiet             Suppress progress messages\n\
           -h, --help              Show this help\n\
           -V, --version           Show version\n\
         \n\
         EXAMPLES:\n\
           phidraw-cli export fig1.svg -o fig1.pdf\n\
           phidraw-cli export figs/*.svg --out-dir build/figs --changed\n\
           phidraw-cli export fig1.svg -f svg --outline --mm -o fig1-out.svg\n\
           phidraw-cli info fig1.svg"
    );
}

fn parse_export_args(args: &[String]) -> Result<ExportArgs, String> {
    let mut cfg = ExportArgs::default();
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-o" | "--output" => {
                i += 1;
                let v = args.get(i).ok_or("missing value for --output")?;
                cfg.output = Some(PathBuf::from(v));
            }
            "--out-dir" => {
                i += 1;
                let v = args.get(i).ok_or("missing value for --out-dir")?;
                cfg.out_dir = Some(PathBuf::from(v));
            }
            "-f" | "--format" => {
                i += 1;
                let v = args.get(i).ok_or("missing value for --format")?;
                cfg.format = Some(match v.to_ascii_lowercase().as_str() {
                    "pdf" => OutputFormat::Pdf,
                    "svg" => OutputFormat::Svg,
                    other => return Err(format!("unsupported format '{other}' (expected pdf or svg)")),
                });
            }
            "--crop-pt" => {
                i += 1;
                let v = args.get(i).ok_or("missing value for --crop-pt")?;
                let pt: f32 = v
                    .parse()
                    .map_err(|_| format!("invalid float for --crop-pt: '{v}'"))?;
                cfg.crop_pt = Some(pt.max(0.0));
                cfg.crop_px = None;
                cfg.no_crop = false;
            }
            "--crop-px" => {
                i += 1;
                let v = args.get(i).ok_or("missing value for --crop-px")?;
                let px: f32 = v
                    .parse()
                    .map_err(|_| format!("invalid float for --crop-px: '{v}'"))?;
                cfg.crop_px = Some(px.max(0.0));
                cfg.no_crop = false;
            }
            "--no-crop" => {
                cfg.no_crop = true;
            }
            "--pt-per-px" => {
                i += 1;
                let v = args.get(i).ok_or("missing value for --pt-per-px")?;
                let s: f32 = v
                    .parse()
                    .map_err(|_| format!("invalid float for --pt-per-px: '{v}'"))?;
                if s <= 0.0 || !s.is_finite() {
                    return Err("--pt-per-px must be a positive number".to_string());
                }
                cfg.pt_per_px = s;
            }
            "--outline" => {
                cfg.outline = true;
            }
            "--no-outline" => {
                cfg.outline = false;
            }
            "--mm" => {
                cfg.physical_mm = true;
            }
            "--px" => {
                cfg.physical_mm = false;
            }
            "--keep-metadata" => {
                cfg.keep_metadata = true;
            }
            "--changed" => {
                cfg.changed_only = true;
            }
            "--cjk-font" => {
                i += 1;
                let v = args.get(i).ok_or("missing value for --cjk-font")?;
                cfg.cjk_font = Some(PathBuf::from(v));
                cfg.no_cjk = false;
            }
            "--no-cjk" => {
                cfg.no_cjk = true;
            }
            "--math-font" => {
                i += 1;
                let v = args.get(i).ok_or("missing value for --math-font")?;
                cfg.math_font_override = Some(match v.to_ascii_lowercase().as_str() {
                    "cm" | "lm" | "newcm" => MathFontPreset::ComputerModern,
                    "times" | "termes" | "tx" => MathFontPreset::Times,
                    other => {
                        return Err(format!(
                            "unknown --math-font '{other}' (expected 'cm' or 'times')"
                        ))
                    }
                });
            }
            "-q" | "--quiet" => {
                cfg.quiet = true;
            }
            "-h" | "--help" => {
                print_usage();
                std::process::exit(0);
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option '{other}' (run with --help)"));
            }
            path_str => {
                cfg.inputs.push(PathBuf::from(path_str));
            }
        }
        i += 1;
    }

    if cfg.inputs.is_empty() {
        return Err("no input .svg files specified".to_string());
    }
    if cfg.output.is_some() && cfg.inputs.len() > 1 {
        return Err("--output cannot be used with multiple inputs; use --out-dir instead".to_string());
    }
    Ok(cfg)
}

fn resolve_format(cfg: &ExportArgs) -> OutputFormat {
    if let Some(fmt) = cfg.format {
        return fmt;
    }
    if let Some(ref out) = cfg.output {
        if let Some(ext) = out.extension().and_then(|e| e.to_str()) {
            if ext.eq_ignore_ascii_case("svg") {
                return OutputFormat::Svg;
            }
        }
    }
    OutputFormat::Pdf
}

fn resolve_output_path(input: &Path, cfg: &ExportArgs, format: OutputFormat) -> PathBuf {
    if let Some(ref explicit) = cfg.output {
        return explicit.clone();
    }
    let ext = match format {
        OutputFormat::Pdf => "pdf",
        OutputFormat::Svg => "svg",
    };
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("diagram");
    let file_name = if format == OutputFormat::Svg && cfg.out_dir.is_none() {
        format!("{stem}.outlined.{ext}")
    } else {
        format!("{stem}.{ext}")
    };
    if let Some(ref dir) = cfg.out_dir {
        dir.join(file_name)
    } else {
        input.with_file_name(file_name)
    }
}

fn is_output_up_to_date(input: &Path, output: &Path) -> bool {
    let Ok(in_meta) = fs::metadata(input) else {
        return false;
    };
    let Ok(out_meta) = fs::metadata(output) else {
        return false;
    };
    let (Ok(in_mod), Ok(out_mod)) = (in_meta.modified(), out_meta.modified()) else {
        return false;
    };
    out_mod >= in_mod
}

fn run_export(args: &[String]) -> Result<(), String> {
    let cfg = parse_export_args(args)?;
    let format = resolve_format(&cfg);

    let crop_margin_px = if cfg.no_crop {
        None
    } else if let Some(px) = cfg.crop_px {
        Some(px)
    } else {
        cfg.crop_pt.map(|pt| pt / cfg.pt_per_px)
    };

    // Check if any work is needed before loading fonts
    let plan: Vec<(PathBuf, PathBuf)> = cfg
        .inputs
        .iter()
        .map(|inp| (inp.clone(), resolve_output_path(inp, &cfg, format)))
        .collect();

    let work_needed = !cfg.changed_only
        || plan
            .iter()
            .any(|(inp, out)| !is_output_up_to_date(inp, out));
    if !work_needed {
        if !cfg.quiet {
            println!("phidraw-cli: all {} file(s) up to date.", plan.len());
        }
        return Ok(());
    }

    let mut fonts = load_fonts(cfg.cjk_font.as_deref(), cfg.no_cjk)?;
    let mut exported_count = 0usize;
    let mut skipped_count = 0usize;

    for (input, output) in plan {
        if cfg.changed_only && is_output_up_to_date(&input, &output) {
            skipped_count += 1;
            continue;
        }
        let svg_text = fs::read_to_string(&input)
            .map_err(|e| format!("failed to read '{}': {e}", input.display()))?;
        let mut doc = import_svg(&svg_text)
            .map_err(|e| format!("failed to parse '{}': {e}", input.display()))?;
        if let Some(override_font) = cfg.math_font_override {
            doc.math_font = override_font;
        }
        if doc.math_font == MathFontPreset::Times {
            ensure_times_fonts(&mut fonts);
        }

        if let Some(parent) = output.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    format!("failed to create directory '{}': {e}", parent.display())
                })?;
            }
        }

        let bytes = match format {
            OutputFormat::Pdf => {
                let opts = PdfExportOptions {
                    crop_margin_px,
                    pt_per_px: cfg.pt_per_px,
                };
                export_vector_pdf_with_options(&doc, Some(&fonts), &opts)
            }
            OutputFormat::Svg => {
                let opts = SvgExportOptions {
                    include_metadata: cfg.keep_metadata,
                    outline_text: cfg.outline,
                    crop_margin_px,
                    physical_mm: cfg.physical_mm,
                };
                export_svg_with_options(&doc, Some(&fonts), &opts).into_bytes()
            }
        };

        fs::write(&output, &bytes)
            .map_err(|e| format!("failed to write '{}': {e}", output.display()))?;
        exported_count += 1;

        if !cfg.quiet {
            println!(
                "phidraw-cli: {} -> {} ({:.1} KB)",
                input.display(),
                output.display(),
                bytes.len() as f64 / 1024.0
            );
        }
    }

    if !cfg.quiet && skipped_count > 0 {
        println!(
            "phidraw-cli: exported {exported_count}, skipped {skipped_count} unchanged."
        );
    }

    Ok(())
}

fn run_info(args: &[String]) -> Result<(), String> {
    let inputs: Vec<PathBuf> = args
        .iter()
        .filter(|a| !a.starts_with('-'))
        .map(PathBuf::from)
        .collect();
    if inputs.is_empty() {
        return Err("usage: phidraw-cli info <input.svg>...".to_string());
    }

    let fonts = load_fonts(None, false)?;
    let px_to_mm = 25.4 / 96.0;
    let px_to_pt = 0.75;

    for input in inputs {
        let svg_text = fs::read_to_string(&input)
            .map_err(|e| format!("failed to read '{}': {e}", input.display()))?;
        let doc = import_svg(&svg_text)
            .map_err(|e| format!("failed to parse '{}': {e}", input.display()))?;

        let mut macros = MacroTable::with_physics_defaults();
        macros.parse_preamble(&doc.latex_preamble);

        let visible_nodes = doc.nodes.iter().filter(|n| n.visible).count();
        let group_count = doc.group_names.len();
        let custom_macro_lines = doc
            .latex_preamble
            .lines()
            .filter(|l| l.trim().starts_with("\\newcommand") || l.trim().starts_with("\\def"))
            .count();

        println!("{}", input.display());
        println!(
            "  Artboard : {:.1} x {:.1} px ({:.1} x {:.1} mm / {:.1} x {:.1} pt)",
            doc.width,
            doc.height,
            doc.width * px_to_mm,
            doc.height * px_to_mm,
            doc.width * px_to_pt,
            doc.height * px_to_pt
        );
        if let Some(cb) = compute_content_bbox(&doc, None, &macros, Some(&fonts)) {
            println!(
                "  Content  : {:.1} x {:.1} px ({:.1} x {:.1} mm / {:.1} x {:.1} pt)",
                cb.width(),
                cb.height(),
                cb.width() * px_to_mm,
                cb.height() * px_to_mm,
                cb.width() * px_to_pt,
                cb.height() * px_to_pt
            );
        } else {
            println!("  Content  : (empty)");
        }
        println!(
            "  Objects  : {} total ({} visible), {} named group(s), {} custom macro(s)",
            doc.nodes.len(),
            visible_nodes,
            group_count,
            custom_macro_lines
        );
        println!("  Bg       : {}", doc.background);
    }

    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        return ExitCode::SUCCESS;
    }

    let result = match args[0].as_str() {
        "export" => run_export(&args[1..]),
        "info" => run_info(&args[1..]),
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        "-V" | "--version" => {
            println!("phidraw-cli {VERSION}");
            Ok(())
        }
        other => Err(format!(
            "unknown subcommand '{other}' (expected 'export' or 'info'; run with --help)"
        )),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("phidraw-cli error: {msg}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phidraw_core::PhiDrawEngine;

    #[test]
    fn test_cli_export_pdf_outlined_svg_and_changed_skip() {
        let tmp_dir = env::temp_dir().join("phidraw_cli_unit_test");
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();

        let mut engine = PhiDrawEngine::new();
        engine.load_template("feynman");
        let svg_in = tmp_dir.join("diagram.svg");
        let pdf_out = tmp_dir.join("diagram.pdf");
        let svg_out = tmp_dir.join("diagram_outlined.svg");
        fs::write(&svg_in, phidraw_core::svg::export_svg(&engine.doc, true)).unwrap();

        // 1. Export to cropped vector PDF
        run_export(&[
            svg_in.to_string_lossy().to_string(),
            "-o".to_string(),
            pdf_out.to_string_lossy().to_string(),
            "--crop-pt".to_string(),
            "6".to_string(),
            "--quiet".to_string(),
        ])
        .expect("CLI PDF export failed");
        let pdf_bytes = fs::read(&pdf_out).unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
        assert!(pdf_bytes.ends_with(b"%%EOF\n"));
        assert!(pdf_bytes.len() > 20_000);

        // 2. --changed skips re-export cleanly when output is up to date
        assert!(is_output_up_to_date(&svg_in, &pdf_out));
        run_export(&[
            svg_in.to_string_lossy().to_string(),
            "-o".to_string(),
            pdf_out.to_string_lossy().to_string(),
            "--changed".to_string(),
            "--quiet".to_string(),
        ])
        .expect("CLI --changed check failed");

        // 3. Export to outlined physical-mm SVG
        run_export(&[
            svg_in.to_string_lossy().to_string(),
            "-o".to_string(),
            svg_out.to_string_lossy().to_string(),
            "--outline".to_string(),
            "--mm".to_string(),
            "--quiet".to_string(),
        ])
        .expect("CLI SVG export failed");
        let svg_str = fs::read_to_string(&svg_out).unwrap();
        assert!(svg_str.contains("mm\""));
        assert!(!svg_str.contains("xmlns:phi"));
        assert!(svg_str.contains("<path d=\"M "));

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
