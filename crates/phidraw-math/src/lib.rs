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
            "/../../apps/web/public/fonts/NewCMMath-Regular.otf"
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

    #[test]
    fn test_opentype_math_large_ops_delimiters_and_radicals() {
        let math_path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../apps/web/public/fonts/NewCMMath-Regular.otf"
        );
        let mut fonts = FontSet::new();
        assert!(fonts.load_font("math", std::fs::read(math_path).unwrap()));
        let mf = fonts.math.as_ref().unwrap();

        // 1. Display \sum & \int must use larger OpenType MATH variants than Text style
        let sum_text = mf.render_large_op('∑', false, 18.0, 4.5).unwrap();
        let sum_disp = mf.render_large_op('∑', true, 18.0, 4.5).unwrap();
        assert!(
            sum_disp.width > sum_text.width * 1.25 && sum_disp.ascent > sum_text.ascent * 1.2,
            "display sum should be larger than text sum: text={:?}, disp={:?}",
            (sum_text.width, sum_text.ascent),
            (sum_disp.width, sum_disp.ascent)
        );

        let int_text = mf.render_large_op('∫', false, 18.0, 4.5).unwrap();
        let int_disp = mf.render_large_op('∫', true, 18.0, 4.5).unwrap();
        assert!(
            int_disp.ascent + int_disp.descent > (int_text.ascent + int_text.descent) * 1.6,
            "display int should be ~2x taller than text int"
        );
        assert!(
            int_disp.italic_corr > 8.0,
            "display int must expose MATH italic correction, got {}",
            int_disp.italic_corr
        );

        // 2. Very tall delimiter triggers multi-part GlyphAssembly (bottom + extender + top)
        let tall_paren = mf.render_vert_stretch('(', -45.0, 45.0, 18.0).unwrap();
        assert!(
            tall_paren.paths.len() >= 3,
            "expected multi-part paren assembly, got {} parts",
            tall_paren.paths.len()
        );
        // Verify multi-part assembly parts produce valid non-empty outlines and positive height
        for p in &tall_paren.paths {
            assert!(p.starts_with('M') && p.ends_with('Z'), "invalid paren part outline: {p}");
        }
        assert!(
            tall_paren.ascent + tall_paren.descent > 80.0,
            "tall paren height should cover [-45, 45], got {:.2}",
            tall_paren.ascent + tall_paren.descent
        );
        let tall_brace = mf.render_vert_stretch('{', -45.0, 45.0, 18.0).unwrap();
        assert!(
            tall_brace.paths.len() >= 5,
            "expected multi-part brace assembly, got {} parts",
            tall_brace.paths.len()
        );

        // 3. Full layout_rich_text_with_fonts emits filled Latin Modern glyphs for \sum, \oint, \sqrt, and matrices
        let macros = MacroTable::with_physics_defaults();
        let res = layout_rich_text_with_fonts(
            r"$$\sum_{n=1}^{\infty} \oint_{\Gamma} \sqrt{\frac{k}{m}} \begin{pmatrix} a \\ b \\ c \\ d \end{pmatrix}$$",
            18.0,
            &macros,
            Some(&fonts),
        );
        let filled_count = res.paths.iter().filter(|p| p.fill).count();
        assert!(
            filled_count >= 10,
            "expected >=10 filled MATH paths (sum, oint, sqrt+bar, assembled parens), got {filled_count}"
        );
    }

    #[test]
    fn test_truetype_glyf_loca_simple_composite_and_cjk_ttc() {
        // Test TrueType single .ttf (simple + composite accented glyphs like 'é', 'Ö')
        let arial_path = "/System/Library/Fonts/Supplemental/Arial.ttf";
        if let Ok(bytes) = std::fs::read(arial_path) {
            let font = OtfFont::from_bytes(bytes).expect("failed to parse Arial.ttf (TrueType)");
            for ch in ['A', 'g', 'é', 'Ö'] {
                let gid = font
                    .glyph_id(ch)
                    .unwrap_or_else(|| panic!("no gid for {ch} in Arial.ttf"));
                let d = font
                    .glyph_outline_svg(gid, 10.0, 24.0, 16.0)
                    .unwrap_or_else(|| panic!("no outline for {ch} in Arial.ttf"));
                assert!(
                    d.starts_with('M') && d.ends_with('Z') && d.len() > 20,
                    "invalid TrueType outline for {ch}: {d}"
                );
                let bb = font.glyph_font_bbox(gid).expect("TrueType bbox");
                assert!(bb[2] > bb[0] && bb[3] > bb[1], "invalid bbox for {ch}: {bb:?}");
                for pair in d
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f32>().ok())
                    .collect::<Vec<_>>()
                    .chunks_exact(2)
                {
                    assert!(
                        pair[0] > 4.0 && pair[0] < 36.0 && pair[1] > 2.0 && pair[1] < 36.0,
                        "out-of-bounds TrueType coord {:?} for {ch}",
                        pair
                    );
                }
            }
        }

        // Test TrueType CJK .ttc collection (Songti.ttc — same structure as Windows msmincho.ttc / yumin.ttf)
        let songti_path = "/System/Library/Fonts/Supplemental/Songti.ttc";
        if let Ok(bytes) = std::fs::read(songti_path) {
            let mut fonts = FontSet::new();
            assert!(
                fonts.load_font("cjk", bytes),
                "failed to load Songti.ttc (TrueType CJK)"
            );
            for ch in ['あ', 'の', '波', '動', '関', '数'] {
                let (font, gid) = fonts
                    .resolve_glyph(ch, FontRole::Body, false, false)
                    .unwrap_or_else(|| panic!("failed to resolve TrueType CJK {ch}"));
                let d = font
                    .glyph_outline_svg(gid, 10.0, 24.0, 16.0)
                    .unwrap_or_else(|| panic!("no TrueType CJK outline for {ch}"));
                assert!(
                    d.starts_with('M') && d.contains('C') && d.ends_with('Z'),
                    "invalid TrueType CJK outline for {ch}: {d}"
                );
            }
        }
    }

    #[test]
    fn test_opentype_math_accents_and_horizontal_stretch() {
        let math_path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../apps/web/public/fonts/NewCMMath-Regular.otf"
        );
        let mut fonts = FontSet::new();
        assert!(fonts.load_font("math", std::fs::read(math_path).unwrap()));
        let mf = fonts.math.as_ref().unwrap();
        let macros = MacroTable::with_physics_defaults();

        // 1. Lowercase \hat{x} must sit cleanly above x-height (~0.44em), NOT floating at 0.74em!
        //    And uppercase \hat{H} must sit strictly higher than \hat{x}!
        let fs = 20.0;
        let hat_x = layout_rich_text_with_fonts(r"$\hat{x}$", fs, &macros, Some(&fonts));
        let hat_h = layout_rich_text_with_fonts(r"$\hat{H}$", fs, &macros, Some(&fonts));
        assert_eq!(hat_x.paths.len(), 1);
        assert!(hat_x.paths[0].fill, "hat accent must be a filled Latin Modern glyph");
        assert_eq!(hat_h.paths.len(), 1);
        assert!(hat_h.paths[0].fill);

        let path_y_bounds = |d: &str| -> (f32, f32) {
            let nums: Vec<f32> = d
                .split_whitespace()
                .filter_map(|t| t.parse::<f32>().ok())
                .collect();
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            for pair in nums.chunks_exact(2) {
                min_y = min_y.min(pair[1]);
                max_y = max_y.max(pair[1]);
            }
            (min_y, max_y)
        };

        let (_, hat_x_bot) = path_y_bounds(&hat_x.paths[0].d);
        let (_, hat_h_bot) = path_y_bounds(&hat_h.paths[0].d);
        let x_base_y = hat_x.glyphs[0].y;
        let h_base_y = hat_h.glyphs[0].y;
        let hat_x_above_base = x_base_y - hat_x_bot;
        let hat_h_above_base = h_base_y - hat_h_bot;
        assert!(
            hat_x_above_base > fs * 0.48 && hat_x_above_base < fs * 0.65,
            "hat over x should sit snugly above x-height (0.48..0.65 em), got {:.3} em",
            hat_x_above_base / fs
        );
        assert!(
            hat_h_above_base > hat_x_above_base + fs * 0.18,
            "hat over H ({:.3} em) must sit noticeably higher than hat over x ({:.3} em)",
            hat_h_above_base / fs,
            hat_x_above_base / fs
        );

        // 2. \tilde, \bar, \vec, \dot, \ddot, \check, \breve, \widehat, \widetilde, \overbrace, \underbrace, \overrightarrow
        //    must all render as filled authentic Latin Modern Math outlines!
        let exprs = [
            r"$\tilde{x}$",
            r"$\tilde{\psi}$",
            r"$\bar{q}$",
            r"$\vec{r}$",
            r"$\dot{q}$",
            r"$\ddot{q}$",
            r"$\check{a}$",
            r"$\breve{u}$",
            r"$\widehat{AB}$",
            r"$\widetilde{x+y}$",
            r"$\overrightarrow{AB}$",
            r"$\overbrace{a+b+c+d}$",
            r"$\underbrace{a+b+c+d}$",
            r"$\hat{\tilde{x}}$",
        ];
        for src in exprs {
            let res = layout_rich_text_with_fonts(src, fs, &macros, Some(&fonts));
            assert!(
                !res.paths.is_empty() && res.paths.iter().all(|p| p.fill),
                "expected filled Latin Modern MATH accent path(s) for {src}, got {:?}",
                res.paths
            );
        }

        // 3. \widehat{AB} must be strictly wider than \hat{x}
        let wide_hat = mf
            .render_top_accent('\u{0302}', true, fs * 1.4, fs * 0.70, fs * 0.70, fs)
            .unwrap();
        let narrow_hat = mf
            .render_top_accent('\u{0302}', false, fs * 0.55, fs * 0.44, fs * 0.33, fs)
            .unwrap();
        assert!(
            wide_hat.width > narrow_hat.width * 2.2,
            "widehat width ({:.2}) should be much wider than narrow hat ({:.2})",
            wide_hat.width,
            narrow_hat.width
        );
    }

    #[test]
    fn test_ams_blackboard_bold_and_full_newcm_math_coverage() {
        let math_path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../apps/web/public/fonts/NewCMMath-Regular.otf"
        );
        let mut fonts = FontSet::new();
        assert!(fonts.load_font("math", std::fs::read(math_path).unwrap()));
        let mf = fonts.math.as_ref().unwrap();

        // 1. Every uppercase A-Z, lowercase a-z, and digit 0-9 in \mathbb must resolve & outline cleanly
        for ch in ('A'..='Z').chain('a'..='z').chain('0'..='9') {
            let bb_str = symbols::to_blackboard_bold(ch);
            let bb_ch = bb_str.chars().next().unwrap();
            assert_ne!(bb_ch, ch, "expected blackboard mapping for {ch}");
            let (font, gid) = fonts
                .resolve_glyph(bb_ch, FontRole::MathSerif, false, false)
                .unwrap_or_else(|| panic!("missing blackboard glyph for {ch} ({bb_ch})"));
            let d = font
                .glyph_outline_svg(gid, 10.0, 24.0, 18.0)
                .unwrap_or_else(|| panic!("missing outline for blackboard {ch} ({bb_ch})"));
            assert!(
                d.starts_with('M') && d.ends_with('Z') && d.len() > 25,
                "invalid blackboard outline for {ch} ({bb_ch}): {d}"
            );
        }

        // 2. Classic AMS msbm10 \mathbb{R} has serifed outlines with substantially more segments than sans-serif LM
        let r_gid = mf.glyph_id('ℝ').expect("ℝ gid");
        let r_svg = mf.glyph_outline_svg(r_gid, 0.0, 0.0, 18.0).unwrap();
        assert!(
            r_svg.matches('C').count() >= 10,
            "expected rich serifed AMS ℝ outline, got: {r_svg}"
        );

        // 3. \mathbb, \mathbbm, \mathds, and \Bbbk parse and lay out cleanly
        let macros = MacroTable::with_physics_defaults();
        let res = layout_rich_text_with_fonts(
            r"$\mathbb{N, Z, Q, R, C, H, E, P} + \mathbbm{1} + \mathds{0} + \Bbbk$",
            18.0,
            &macros,
            Some(&fonts),
        );
        let text_joined: String = res.glyphs.iter().map(|g| g.text.as_str()).collect();
        for expected in ['ℕ', 'ℤ', 'ℚ', 'ℝ', 'ℂ', 'ℍ', '𝔼', 'ℙ', '𝟙', '𝟘', '𝕜'] {
            assert!(
                text_joined.contains(expected),
                "expected {expected} in layout output, got: {text_joined}"
            );
        }
    }

    #[test]
    fn test_tex_gyre_termes_times_math_font_and_for_times_view() {
        let fonts_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/web/public/fonts");
        let mut fonts = FontSet::new();
        assert!(fonts.load_font(
            "math",
            std::fs::read(format!("{fonts_dir}/NewCMMath-Regular.otf")).unwrap()
        ));
        assert!(!fonts.has_times());
        assert!(fonts.load_font(
            "times_math",
            std::fs::read(format!("{fonts_dir}/texgyretermes-math.otf")).unwrap()
        ));
        assert!(fonts.load_font(
            "times_regular",
            std::fs::read(format!("{fonts_dir}/texgyretermes-regular.otf")).unwrap()
        ));
        assert!(fonts.load_font(
            "times_italic",
            std::fs::read(format!("{fonts_dir}/texgyretermes-italic.otf")).unwrap()
        ));
        assert!(fonts.load_font(
            "times_bold",
            std::fs::read(format!("{fonts_dir}/texgyretermes-bold.otf")).unwrap()
        ));
        assert!(fonts.load_font(
            "times_bold_italic",
            std::fs::read(format!("{fonts_dir}/texgyretermes-bolditalic.otf")).unwrap()
        ));
        assert!(fonts.has_times());

        let times = fonts.for_times();
        let tf = times.math.as_ref().unwrap();

        // 1. Large ops, accents, and multi-part delimiters in TeX Gyre Termes Math
        let sum_text = tf.render_large_op('∑', false, 18.0, 4.5).unwrap();
        let sum_disp = tf.render_large_op('∑', true, 18.0, 4.5).unwrap();
        assert!(sum_disp.ascent > sum_text.ascent * 1.15);

        let int_disp = tf.render_large_op('∫', true, 18.0, 4.5).unwrap();
        assert!(int_disp.ascent + int_disp.descent > 24.0);

        let tall_paren = tf.render_vert_stretch('(', -45.0, 45.0, 18.0).unwrap();
        assert!(tall_paren.paths.len() >= 3);

        // 2. Full physics expression with \mathbb, \mathcal, \mathfrak, \hat, \tilde, \widehat, \overbrace
        let macros = MacroTable::with_physics_defaults();
        let res = layout_rich_text_with_fonts(
            r"$$\sum_{n=1}^{\infty} \int_0^\infty \hat{H} \tilde{\psi} \widehat{AB} \mathbb{N Z Q R C 1} \mathcal{H L} \mathfrak{g} \sqrt{\frac{1}{2}}$$",
            18.0,
            &macros,
            Some(&times),
        );
        let filled = res.paths.iter().filter(|p| p.fill).count();
        assert!(filled >= 6, "expected >=6 filled Termes MATH paths, got {filled}");

        // 3. Every A-Z, 0-9, k blackboard bold resolves & outlines cleanly in Times view
        for ch in ('A'..='Z').chain('0'..='9').chain(['k']) {
            let bb_ch = symbols::to_blackboard_bold(ch).chars().next().unwrap();
            let (font, gid) = times
                .resolve_glyph(bb_ch, FontRole::MathSerif, false, false)
                .unwrap_or_else(|| panic!("missing Termes blackboard glyph for {ch} ({bb_ch})"));
            let d = font
                .glyph_outline_svg(gid, 10.0, 24.0, 18.0)
                .unwrap_or_else(|| panic!("missing Termes outline for {ch} ({bb_ch})"));
            assert!(d.starts_with('M') && d.ends_with('Z') && d.len() > 20);
        }
    }
}
