pub mod layout;
pub mod macros;
pub mod otf;
pub mod parser;
pub mod symbols;

pub use layout::{
    layout_rich_text, layout_rich_text_with_fonts, translate_svg_path, FontRole, PositionedGlyph,
    RichTextLayout, VectorPath,
};
pub use macros::MacroTable;
pub use otf::{FontSet, OtfFont};
pub use parser::{segment_mixed_text, Segment};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mixed_japanese_and_inline_math() {
        let macros = MacroTable::with_physics_defaults();
        let res = layout_rich_text(
            r"波動関数 $\psi(x, t) = A e^{i(kx - \omega t)}$ の時間発展",
            16.0,
            &macros,
        );
        assert!(res.width > 120.0);
        assert!(res.height > 14.0);
        assert!(res.glyphs.iter().any(|g| g.text.contains("波動関数")));
        assert!(res.glyphs.iter().any(|g| g.text == "ψ"));
        assert!(res.glyphs.iter().any(|g| g.text == "ω"));
    }

    #[test]
    fn test_physics_macros_and_fractions_radicals() {
        let mut macros = MacroTable::with_physics_defaults();
        macros.parse_preamble(r"\newcommand{\Hhat}{\hat{\mathcal{H}}}");
        let res = layout_rich_text(
            r"$$i\hbar \pdv{}{t}\ket{\psi} = \Hhat\ket{\psi} = \left(-\frac{\hbar^2}{2m}\nabla^2 + V(\vec{r})\right)\ket{\psi}$$",
            18.0,
            &macros,
        );
        assert!(res.width > 150.0);
        assert!(!res.paths.is_empty()); // fraction bars, delimiters, \hat, \vec, \ket
        assert!(res.glyphs.iter().any(|g| g.text == "ℏ"));
        assert!(res.glyphs.iter().any(|g| g.text == "ℋ"));
    }

    #[test]
    fn test_incomplete_live_typing_does_not_panic() {
        let macros = MacroTable::with_physics_defaults();
        let res = layout_rich_text(r"途中入力 $\frac{\sqrt{x^2 + ", 16.0, &macros);
        assert!(res.width > 20.0);
        assert!(!res.paths.is_empty());
    }

    #[test]
    fn test_matrices_and_cases() {
        let macros = MacroTable::with_physics_defaults();
        let res = layout_rich_text(
            r"$$\sigma_y = \begin{pmatrix} 0 & -i \\ i & 0 \end{pmatrix}, \quad |x| = \begin{cases} x & x \geq 0 \\ -x & x < 0 \end{cases}$$",
            16.0,
            &macros,
        );
        assert!(res.width > 100.0);
        assert!(res.height > 30.0);
    }

    #[test]
    fn test_fraktur_slashed_extarrow_and_boxed() {
        let macros = MacroTable::with_physics_defaults();
        let res = layout_rich_text(
            r"$$\boxed{\mathcal{L}_{\mathrm{Dirac}} = \bar{\psi}(i\slashed{D} - m)\psi}, \quad \mathfrak{su}(N) \xrightarrow[\sim]{\mathrm{Ad}} \mathfrak{g}$$",
            18.0,
            &macros,
        );
        assert!(res.glyphs.iter().any(|g| g.text.contains("𝔰") || g.text.contains("𝔤")));
        assert!(res.paths.len() >= 3); // box + Feynman slash + extensible arrow
    }

    #[test]
    fn test_otf_cff_metrics_and_vector_outlines_for_latin_modern_and_cjk() {
        let math_path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../apps/web/public/fonts/latinmodern-math.otf"
        );
        let reg_path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../apps/web/public/fonts/lmroman10-regular.otf"
        );
        let ital_path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../apps/web/public/fonts/lmroman10-italic.otf"
        );

        let mut fonts = FontSet::new();
        assert!(fonts.load_font("math", std::fs::read(math_path).expect("read lm-math")));
        assert!(fonts.load_font("roman_regular", std::fs::read(reg_path).expect("read lm-reg")));
        assert!(fonts.load_font("roman_italic", std::fs::read(ital_path).expect("read lm-ital")));

        // Verify authentic Latin Modern Math metrics and cubic Bezier outlines
        for &(ch, italic) in &[
            ('x', true),
            ('h', true),
            ('ψ', true),
            ('ω', true),
            ('ℏ', false),
            ('ℋ', false),
            ('ℒ', false),
            ('ℝ', false),
            ('𝔤', false),
            ('∂', false),
            ('∇', false),
        ] {
            let (font, gid) = fonts
                .resolve_glyph(ch, FontRole::MathSerif, italic, false)
                .unwrap_or_else(|| panic!("failed to resolve {ch}"));
            let adv = font.advance_em(gid);
            assert!(adv > 0.2 && adv < 1.5, "unexpected advance {adv} for {ch}");
            let d = font
                .glyph_outline_svg(gid, 10.0, 20.0, 18.0)
                .unwrap_or_else(|| panic!("no outline for {ch}"));
            assert!(
                d.starts_with('M') && (d.contains('C') || d.contains('L')) && d.ends_with('Z'),
                "invalid outline for {ch}: {d}"
            );
            // Sanity-check coordinates stay within reasonable glyph bounds around origin (10, 20)
            let nums: Vec<f32> = d
                .split_whitespace()
                .filter_map(|t| t.parse::<f32>().ok())
                .collect();
            assert!(nums.len() >= 6);
            for pair in nums.chunks_exact(2) {
                let (gx, gy) = (pair[0], pair[1]);
                assert!(
                    gx > 0.0 && gx < 45.0 && gy > -10.0 && gy < 35.0,
                    "out-of-bounds glyph coord ({gx}, {gy}) for {ch}"
                );
            }
        }

        // Also test macOS Hiragino Mincho ProN (.ttc CID-keyed CFF) when present
        let hira_path = "/System/Library/Fonts/ヒラギノ明朝 ProN.ttc";
        if let Ok(bytes) = std::fs::read(hira_path) {
            assert!(fonts.load_font("cjk", bytes), "failed to load Hiragino TTC");
            for ch in ['波', '動', '関', '数', 'の', '電'] {
                let (font, gid) = fonts
                    .resolve_glyph(ch, FontRole::Body, false, false)
                    .unwrap_or_else(|| panic!("failed to resolve CJK {ch}"));
                let d = font
                    .glyph_outline_svg(gid, 10.0, 24.0, 16.0)
                    .unwrap_or_else(|| panic!("no CJK outline for {ch}"));
                assert!(
                    d.starts_with('M') && d.contains('C') && d.ends_with('Z'),
                    "invalid CJK outline for {ch}: {d}"
                );
                let nums: Vec<f32> = d
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f32>().ok())
                    .collect();
                for pair in nums.chunks_exact(2) {
                    let (gx, gy) = (pair[0], pair[1]);
                    assert!(
                        gx > 5.0 && gx < 32.0 && gy > 4.0 && gy < 32.0,
                        "out-of-bounds CJK coord ({gx}, {gy}) for {ch}"
                    );
                }
            }
        }
    }
}
