pub mod layout;
pub mod macros;
pub mod parser;
pub mod symbols;

pub use layout::{
    layout_rich_text, translate_svg_path, FontRole, PositionedGlyph, RichTextLayout, VectorPath,
};
pub use macros::MacroTable;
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
}
