import React, { useRef, useEffect } from "react";

export interface SnippetChip {
  label: string;
  insert: string;
  cursorBack?: number;
}

export const PHYSICS_MATH_SNIPPETS: SnippetChip[] = [
  { label: "$…$", insert: "$$", cursorBack: 1 },
  { label: "a/b", insert: "\\frac{}{}", cursorBack: 3 },
  { label: "√x", insert: "\\sqrt{}", cursorBack: 1 },
  { label: "∂f/∂x", insert: "\\pdv{}{}", cursorBack: 3 },
  { label: "df/dt", insert: "\\dv{}{t}", cursorBack: 4 },
  { label: "|ψ⟩", insert: "\\ket{\\psi}" },
  { label: "⟨φ|", insert: "\\bra{\\phi}" },
  { label: "⟨φ|ψ⟩", insert: "\\braket{\\phi}{\\psi}" },
  { label: "∫", insert: "\\int_{0}^{\\infty} " },
  { label: "∮", insert: "\\oint_{\\Gamma} " },
  { label: "∑", insert: "\\sum_{n=1}^{\\infty} " },
  { label: "x⃗", insert: "\\vec{}", cursorBack: 1 },
  { label: "Ĥ", insert: "\\hat{}", cursorBack: 1 },
  { label: "p̸ (Slash)", insert: "\\slashed{p}", cursorBack: 1 },
  { label: "→f", insert: "\\xrightarrow{f}", cursorBack: 1 },
  { label: "𝔤 (Lie)", insert: "\\mathfrak{g}", cursorBack: 1 },
  { label: "□枠", insert: "\\boxed{}", cursorBack: 1 },
  { label: "(matrix)", insert: "\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix}" },
  { label: "{cases", insert: "\\begin{cases} x & x \\geq 0 \\\\ -x & x < 0 \\end{cases}" },
  { label: "ℏ", insert: "\\hbar" },
  { label: "∇", insert: "\\nabla" },
  { label: "∂", insert: "\\partial" },
  { label: "ℝ", insert: "\\mathbb{R}" },
  { label: "ℂ", insert: "\\mathbb{C}" },
  { label: "ℋ", insert: "\\mathcal{H}" },
  { label: "ℒ", insert: "\\mathcal{L}" },
  { label: "ϕ", insert: "\\phi" },
  { label: "ψ", insert: "\\psi" },
  { label: "ω", insert: "\\omega" },
  { label: "⇒", insert: "\\implies " },
];

interface FloatingMathEditorProps {
  left: number;
  top: number;
  source: string;
  fontSize: number;
  onChangeSource: (next: string) => void;
  onChangeFontSize: (size: number) => void;
  onClose: () => void;
}

export const FloatingMathEditor: React.FC<FloatingMathEditorProps> = ({
  left,
  top,
  source,
  fontSize,
  onChangeSource,
  onChangeFontSize,
  onClose,
}) => {
  const areaRef = useRef<HTMLTextAreaElement | null>(null);
  const composingRef = useRef(false);

  useEffect(() => {
    const el = areaRef.current;
    if (el) {
      el.focus();
      el.setSelectionRange(el.value.length, el.value.length);
    }
  }, []);

  const insertSnippet = (chip: SnippetChip) => {
    const el = areaRef.current;
    if (!el) {
      onChangeSource(source + chip.insert);
      return;
    }
    const start = el.selectionStart ?? source.length;
    const end = el.selectionEnd ?? source.length;
    const next = source.slice(0, start) + chip.insert + source.slice(end);
    onChangeSource(next);
    const caret = start + chip.insert.length - (chip.cursorBack ?? 0);
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(caret, caret);
    });
  };

  return (
    <div
      className="floating-math-editor"
      style={{
        left: Math.max(12, Math.min(left, window.innerWidth - 560)),
        top: Math.max(12, Math.min(top, window.innerHeight - 250)),
      }}
      onPointerDown={(e) => e.stopPropagation()}
    >
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: 6,
          fontSize: 11.5,
          color: "#94a3b8",
        }}
      >
        <span>
          日本語テキスト＋LaTeX数式（インライン <code>$...$</code> / 独立式 <code>$$...$$</code>）
        </span>
        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
          <span>サイズ</span>
          <input
            type="number"
            className="input-num"
            style={{ width: 56 }}
            value={Math.round(fontSize)}
            min={8}
            max={140}
            onChange={(e) => onChangeFontSize(Number(e.target.value) || 18)}
          />
          <button className="btn btn-primary" style={{ padding: "3px 10px" }} onClick={onClose}>
            確定 (Esc)
          </button>
        </div>
      </div>

      <textarea
        ref={areaRef}
        className="math-textarea"
        value={source}
        placeholder="例: 波動関数 $\psi(x,t) = A e^{i(kx - \omega t)}$"
        onCompositionStart={() => {
          composingRef.current = true;
        }}
        onCompositionEnd={() => {
          composingRef.current = false;
        }}
        onChange={(e) => onChangeSource(e.target.value)}
        onKeyDown={(e) => {
          if (composingRef.current || e.nativeEvent.isComposing) return;
          if (e.key === "Escape") {
            e.preventDefault();
            onClose();
          } else if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
            e.preventDefault();
            onClose();
          }
        }}
      />

      <div className="quick-chips">
        {PHYSICS_MATH_SNIPPETS.map((chip) => (
          <button
            key={chip.label}
            type="button"
            className="chip-btn"
            title={chip.insert}
            onClick={() => insertSnippet(chip)}
          >
            {chip.label}
          </button>
        ))}
      </div>
    </div>
  );
};
