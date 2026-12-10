import React, { useState } from "react";
import {
  ArcMode,
  ArrowKind,
  CustomPart,
  DashKind,
  DisplayUnit,
  ExportPrefs,
  FillKind,
  GradientStop,
  PathNodeEditMode,
  SceneNode,
  SceneState,
  ShapeStyle,
  StrokeDecoKind,
} from "../types";
import {
  ALT_KEY,
  CjkFontStatus,
  MOD_KEY,
  PX_PER_MM,
  PX_PER_PT,
  SHIFT_KEY,
  isTauriDesktop,
} from "../platform/platformBridge";

const PAPER_PRESETS: { id: string; label: string; widthMm: number; heightMm: number }[] = [
  { id: "paper_1col", label: "論文 1カラム (85 × 60 mm)", widthMm: 85, heightMm: 60 },
  { id: "paper_2col", label: "論文 2カラム全幅 (170 × 95 mm)", widthMm: 170, heightMm: 95 },
  { id: "beamer_169", label: "Beamer 16:9 (160 × 90 mm)", widthMm: 160, heightMm: 90 },
  { id: "beamer_43", label: "Beamer 4:3 (128 × 96 mm)", widthMm: 128, heightMm: 96 },
  { id: "square_100", label: "正方形図版 (100 × 100 mm)", widthMm: 100, heightMm: 100 },
];

function pxToUnit(px: number, unit: DisplayUnit): number {
  if (unit === "mm") return Math.round((px / PX_PER_MM) * 10) / 10;
  if (unit === "pt") return Math.round((px / PX_PER_PT) * 10) / 10;
  return Math.round(px);
}

function unitToPx(val: number, unit: DisplayUnit): number {
  if (unit === "mm") return Math.round(val * PX_PER_MM * 100) / 100;
  if (unit === "pt") return Math.round(val * PX_PER_PT * 100) / 100;
  return val;
}

export type PathNodeEditAction =
  | { kind: "insert_midpoints" }
  | { kind: "delete_nodes" }
  | { kind: "set_mode"; mode: PathNodeEditMode }
  | { kind: "convert_segments"; toCurve: boolean }
  | { kind: "toggle_closed" }
  | { kind: "reverse" };

const GRADIENT_PRESETS: {
  id: string;
  label: string;
  fillKind?: FillKind;
  angle?: number;
  focalX?: number;
  focalY?: number;
  stops: GradientStop[];
}[] = [
  {
    id: "quantum_blue",
    label: "量子井戸ブルー (3色)",
    stops: [
      { offset: 0, color: "#eff6ff", opacity: 1 },
      { offset: 0.45, color: "#60a5fa", opacity: 1 },
      { offset: 1, color: "#1d4ed8", opacity: 1 },
    ],
  },
  {
    id: "heatmap",
    label: "ヒートマップ / 場分布 (4色)",
    angle: 0,
    stops: [
      { offset: 0, color: "#1e3a8a", opacity: 1 },
      { offset: 0.35, color: "#06b6d4", opacity: 1 },
      { offset: 0.7, color: "#fde047", opacity: 1 },
      { offset: 1, color: "#dc2626", opacity: 1 },
    ],
  },
  {
    id: "spectrum",
    label: "光学スペクトル (5色)",
    angle: 0,
    stops: [
      { offset: 0, color: "#7c3aed", opacity: 1 },
      { offset: 0.25, color: "#2563eb", opacity: 1 },
      { offset: 0.5, color: "#10b981", opacity: 1 },
      { offset: 0.75, color: "#f59e0b", opacity: 1 },
      { offset: 1, color: "#ef4444", opacity: 1 },
    ],
  },
  {
    id: "sphere_3d",
    label: "3D 球体・粒子ハイライト (放射)",
    fillKind: "radial",
    focalX: 0.34,
    focalY: 0.32,
    stops: [
      { offset: 0, color: "#ffffff", opacity: 1 },
      { offset: 0.35, color: "#93c5fd", opacity: 1 },
      { offset: 1, color: "#1e3a8a", opacity: 1 },
    ],
  },
  {
    id: "metallic",
    label: "メタリック銀 (鏡・金属)",
    angle: 135,
    stops: [
      { offset: 0, color: "#f8fafc", opacity: 1 },
      { offset: 0.35, color: "#cbd5e1", opacity: 1 },
      { offset: 0.65, color: "#64748b", opacity: 1 },
      { offset: 1, color: "#e2e8f0", opacity: 1 },
    ],
  },
  {
    id: "alpha_fade",
    label: "透明フェード (領域強調)",
    angle: 90,
    stops: [
      { offset: 0, color: "#3b82f6", opacity: 0.85 },
      { offset: 1, color: "#3b82f6", opacity: 0.0 },
    ],
  },
];

function getSortedStops(style: ShapeStyle): GradientStop[] {
  if (style.gradStops && style.gradStops.length >= 2) {
    return [...style.gradStops].sort((a, b) => a.offset - b.offset);
  }
  return [
    { offset: 0, color: style.fillColor || "#dbeafe", opacity: 1 },
    { offset: 1, color: style.fillColor2 || "#3b82f6", opacity: 1 },
  ];
}

function hexToRgb(hex: string): [number, number, number] {
  const s = hex.replace(/^#/, "");
  if (s.length !== 6) return [59, 130, 246];
  return [
    parseInt(s.slice(0, 2), 16) || 0,
    parseInt(s.slice(2, 4), 16) || 0,
    parseInt(s.slice(4, 6), 16) || 0,
  ];
}

function rgbToHex(r: number, g: number, b: number): string {
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  return (
    "#" +
    [clamp(r), clamp(g), clamp(b)]
      .map((v) => v.toString(16).padStart(2, "0"))
      .join("")
  );
}

function sampleStopsAt(stops: GradientStop[], offset: number): { color: string; opacity: number } {
  const t = Math.max(0, Math.min(1, offset));
  if (stops.length === 0) return { color: "#60a5fa", opacity: 1 };
  if (t <= stops[0].offset) return { color: stops[0].color, opacity: stops[0].opacity };
  for (let i = 0; i < stops.length - 1; i++) {
    const a = stops[i];
    const b = stops[i + 1];
    if (t >= a.offset && t <= b.offset) {
      const span = b.offset - a.offset;
      const u = span > 1e-4 ? (t - a.offset) / span : 0.5;
      const [ar, ag, ab] = hexToRgb(a.color);
      const [br, bg, bb] = hexToRgb(b.color);
      return {
        color: rgbToHex(ar + (br - ar) * u, ag + (bg - ag) * u, ab + (bb - ab) * u),
        opacity: Math.round((a.opacity + (b.opacity - a.opacity) * u) * 100) / 100,
      };
    }
  }
  const last = stops[stops.length - 1];
  return { color: last.color, opacity: last.opacity };
}

function stopToCssRgba(stop: GradientStop): string {
  const [r, g, b] = hexToRgb(stop.color);
  return `rgba(${r}, ${g}, ${b}, ${stop.opacity.toFixed(2)})`;
}

interface InspectorPanelProps {
  scene: SceneState;
  defaultStyle: ShapeStyle;
  displayUnit: DisplayUnit;
  exportPrefs: ExportPrefs;
  savedDefaultPreamble: string | null;
  onChangeDisplayUnit: (unit: DisplayUnit) => void;
  onChangeExportPrefs: (patch: Partial<ExportPrefs>) => void;
  onFitCanvasToContent: (marginPx: number) => void;
  onApplyCanvasPreset: (widthPx: number, heightPx: number, label: string) => void;
  onSaveDefaultPreamble: (preamble: string) => void;
  onUpdateNode: (id: number, patch: Record<string, unknown>, recordUndo?: boolean) => void;
  onUpdateSelectedStyle: (patch: Partial<ShapeStyle>) => void;
  onUpdateDefaultStyle: (patch: Partial<ShapeStyle>) => void;
  onUpdateDoc: (patch: Record<string, unknown>) => void;
  onSelectIds: (ids: number[]) => void;
  onGroup: () => void;
  onUngroup: () => void;
  onEnterGroup: (groupId: number) => void;
  onExitGroup: () => void;
  onSetGroupProps: (
    groupId: number,
    patch: { name?: string; visible?: boolean; locked?: boolean }
  ) => void;
  onReorder: (dir: "front" | "back" | "forward" | "backward") => void;
  onAlign: (mode: "left" | "center_x" | "right" | "top" | "center_y" | "bottom") => void;
  onConvertToPath: () => void;
  onEnterNodeTool: () => void;
  onPathAction: (action: PathNodeEditAction) => void;
  selectedVertexCount: number;
  isNodeToolActive: boolean;
  onBooleanOp: (op: "union" | "difference" | "intersection") => void;
  onEditRichText: (node: SceneNode) => void;
  myParts: CustomPart[];
  onSaveMyPart: (name: string) => void;
  onInsertMyPart: (part: CustomPart) => void;
  onDeleteMyPart: (id: string) => void;
  onExportMyParts: () => void;
  onImportMyParts: () => void;
  cjkFontStatus: CjkFontStatus;
  onPickCjkFont: () => void;
  onResetCjkFont: () => void;
}

const ARROW_OPTIONS: { value: ArrowKind; label: string }[] = [
  { value: "none", label: "なし" },
  { value: "stealth", label: "ステルス ▶" },
  { value: "triangle", label: "三角 ▲" },
  { value: "open", label: "開矢印 >" },
  { value: "bar", label: "寸法端 |" },
  { value: "circle", label: "頂点丸 ●" },
];

export const InspectorPanel: React.FC<InspectorPanelProps> = ({
  scene,
  defaultStyle,
  displayUnit,
  exportPrefs,
  savedDefaultPreamble,
  onChangeDisplayUnit,
  onChangeExportPrefs,
  onFitCanvasToContent,
  onApplyCanvasPreset,
  onSaveDefaultPreamble,
  onUpdateNode,
  onUpdateSelectedStyle,
  onUpdateDefaultStyle,
  onUpdateDoc,
  onSelectIds,
  onGroup,
  onUngroup,
  onEnterGroup,
  onExitGroup,
  onSetGroupProps,
  onReorder,
  onAlign,
  onConvertToPath,
  onEnterNodeTool,
  onPathAction,
  selectedVertexCount,
  isNodeToolActive,
  onBooleanOp,
  onEditRichText,
  myParts,
  onSaveMyPart,
  onInsertMyPart,
  onDeleteMyPart,
  onExportMyParts,
  onImportMyParts,
  cjkFontStatus,
  onPickCjkFont,
  onResetCjkFont,
}) => {
  const [expandedGroups, setExpandedGroups] = useState<Record<number, boolean>>({});
  const [savingPart, setSavingPart] = useState(false);
  const [partNameDraft, setPartNameDraft] = useState("");
  const [activeStopIdx, setActiveStopIdx] = useState<number>(0);
  const selectedNodes = scene.nodes.filter((n) => scene.selectedIds.includes(n.id));
  const primary = selectedNodes.length === 1 ? selectedNodes[0] : null;
  const activeStyle = primary ? primary.style : selectedNodes[0]?.style ?? defaultStyle;
  const supportsStrokeDeco = selectedNodes.some(
    (n) => n.kind === "arc" || n.kind === "path" || n.kind === "line"
  );
  const activeStops = getSortedStops(activeStyle);
  const isGradientFill = activeStyle.fillKind === "gradient" || activeStyle.fillKind === "radial";

  const commitStops = (nextStops: GradientStop[]) => {
    const sorted = [...nextStops]
      .map((s) => ({
        offset: Math.round(Math.max(0, Math.min(1, s.offset)) * 1000) / 1000,
        color: s.color,
        opacity: Math.round(Math.max(0, Math.min(1, s.opacity)) * 100) / 100,
      }))
      .sort((a, b) => a.offset - b.offset);
    applyStyle({
      gradStops: sorted,
      fillColor: sorted[0]?.color ?? activeStyle.fillColor,
      fillColor2: sorted[sorted.length - 1]?.color ?? activeStyle.fillColor2,
    });
  };

  // Group awareness at current editing depth
  const activeDepth = (() => {
    if (scene.activeGroupId === null) return 0;
    for (const n of scene.nodes) {
      const idx = n.groupPath.indexOf(scene.activeGroupId);
      if (idx !== -1) return idx + 1;
    }
    return 0;
  })();

  const selectedSingleGroupId: number | null = (() => {
    if (selectedNodes.length < 2) return null;
    const gid = selectedNodes[0].groupPath[activeDepth];
    if (gid === undefined) return null;
    return selectedNodes.every((n) => n.groupPath[activeDepth] === gid) ? gid : null;
  })();

  const canGroup = selectedNodes.length >= 2 && selectedSingleGroupId === null;
  const canUngroup = selectedNodes.some((n) => n.groupPath.length > activeDepth);

  const applyStyle = (patch: Partial<ShapeStyle>) => {
    if (selectedNodes.length > 0) {
      onUpdateSelectedStyle(patch);
    } else {
      onUpdateDefaultStyle(patch);
    }
  };

  return (
    <aside className="inspector">
      {/* Multi-selection Align, Group & Boolean tools */}
      {(selectedNodes.length > 0 || scene.activeGroupId !== null) && (
        <div className="panel-section">
          <div className="section-title">
            <span>
              {selectedSingleGroupId !== null
                ? `グループ選択 (${selectedNodes.length}部品)`
                : `配置・グループ操作 (${selectedNodes.length}件選択)`}
            </span>
          </div>
          <div style={{ display: "flex", flexWrap: "wrap", gap: 4, marginBottom: 6 }}>
            {canGroup && (
              <button className="btn btn-primary" title={`グループ化 (${MOD_KEY}G)`} onClick={onGroup}>
                ▣ グループ化
              </button>
            )}
            {canUngroup && (
              <button className="btn" title={`グループ解除 (${MOD_KEY}${SHIFT_KEY}G)`} onClick={onUngroup}>
                ▢ 解除
              </button>
            )}
            {selectedSingleGroupId !== null && (
              <button
                className="btn"
                title="ダブルクリックでもグループ内に入れます"
                onClick={() => onEnterGroup(selectedSingleGroupId)}
              >
                中を編集
              </button>
            )}
            {scene.activeGroupId !== null && (
              <button className="btn" onClick={onExitGroup}>
                ↖ グループを抜ける
              </button>
            )}
            {selectedNodes.length > 0 && (
              <>
                <button className="btn" title="最前面へ" onClick={() => onReorder("front")}>
                  最前面
                </button>
                <button className="btn" title="1つ前面へ" onClick={() => onReorder("forward")}>
                  前面
                </button>
                <button className="btn" title="1つ背面へ" onClick={() => onReorder("backward")}>
                  背面
                </button>
                <button className="btn" title="最背面へ" onClick={() => onReorder("back")}>
                  最背面
                </button>
              </>
            )}
            {primary && primary.kind !== "richtext" && primary.kind !== "path" && (
              <button className="btn" onClick={onConvertToPath}>
                パスへ変換
              </button>
            )}
            {selectedNodes.length > 0 && !savingPart && (
              <button
                className="btn"
                title="選択中の図形・グループをマイパーツとして保存し、別の図でも1クリック挿入できます"
                onClick={() => {
                  const defaultName =
                    selectedSingleGroupId !== null
                      ? scene.groupNames[String(selectedSingleGroupId)] ?? "カスタムパーツ"
                      : primary
                      ? primary.name
                      : `マイパーツ (${selectedNodes.length}部品)`;
                  setPartNameDraft(defaultName);
                  setSavingPart(true);
                }}
              >
                ★ マイパーツ登録
              </button>
            )}
          </div>

          {selectedNodes.length > 0 && savingPart && (
            <form
              className="field-row"
              style={{ marginBottom: 6 }}
              onSubmit={(e) => {
                e.preventDefault();
                const trimmed = partNameDraft.trim();
                if (!trimmed) return;
                onSaveMyPart(trimmed);
                setSavingPart(false);
              }}
            >
              <input
                className="input-text"
                autoFocus
                placeholder="パーツ名を入力..."
                value={partNameDraft}
                onChange={(e) => setPartNameDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Escape") {
                    setSavingPart(false);
                  }
                }}
              />
              <button type="submit" className="btn btn-primary" style={{ padding: "3px 8px" }}>
                保存
              </button>
              <button
                type="button"
                className="btn"
                style={{ padding: "3px 6px" }}
                onClick={() => setSavingPart(false)}
              >
                ×
              </button>
            </form>
          )}

          {selectedSingleGroupId !== null && (
            <div className="field-row" style={{ marginBottom: 6 }}>
              <span className="field-label">グループ名</span>
              <input
                className="input-text"
                value={
                  scene.groupNames[String(selectedSingleGroupId)] ??
                  `グループ ${selectedSingleGroupId}`
                }
                onChange={(e) =>
                  onSetGroupProps(selectedSingleGroupId, { name: e.target.value })
                }
              />
            </div>
          )}

          {selectedNodes.length >= 2 && selectedSingleGroupId === null && (
            <>
              <div style={{ display: "flex", flexWrap: "wrap", gap: 4, marginBottom: 6 }}>
                <button className="btn" onClick={() => onAlign("left")}>左揃</button>
                <button className="btn" onClick={() => onAlign("center_x")}>中央</button>
                <button className="btn" onClick={() => onAlign("right")}>右揃</button>
                <button className="btn" onClick={() => onAlign("top")}>上揃</button>
                <button className="btn" onClick={() => onAlign("center_y")}>上下中</button>
                <button className="btn" onClick={() => onAlign("bottom")}>下揃</button>
              </div>
              {selectedNodes.length === 2 && (
                <div style={{ display: "flex", gap: 4 }}>
                  <button className="btn" onClick={() => onBooleanOp("union")}>
                    ∪ 合体
                  </button>
                  <button className="btn" onClick={() => onBooleanOp("difference")}>
                    − 差分
                  </button>
                  <button className="btn" onClick={() => onBooleanOp("intersection")}>
                    ∩ 交差
                  </button>
                </div>
              )}
            </>
          )}
        </div>
      )}

      {/* Single Selected Object Geometry / Physics / Math Parameters */}
      {primary && (
        <div className="panel-section">
          <div className="section-title">
            <span>オブジェクト属性 ({primary.kind})</span>
          </div>

          <div className="field-row">
            <span className="field-label">名前</span>
            <input
              className="input-text"
              value={primary.name}
              onChange={(e) => onUpdateNode(primary.id, { name: e.target.value }, true)}
            />
          </div>

          <div className="field-row">
            <span className="field-label">回転角 (°)</span>
            <input
              type="number"
              className="input-num"
              style={{ width: 90 }}
              value={Math.round(primary.rotationDeg)}
              onChange={(e) =>
                onUpdateNode(primary.id, { rotationDeg: Number(e.target.value) || 0 }, true)
              }
            />
          </div>

          {primary.kind === "richtext" && (
            <>
              <div className="field-row">
                <span className="field-label">文字サイズ</span>
                <input
                  type="number"
                  className="input-num"
                  style={{ width: 80 }}
                  min={8}
                  max={150}
                  value={Math.round(primary.fontSize ?? 18)}
                  onChange={(e) =>
                    onUpdateNode(primary.id, { fontSize: Number(e.target.value) || 18 }, true)
                  }
                />
              </div>
              <div className="field-row">
                <span className="field-label">文字色</span>
                <input
                  type="color"
                  className="color-swatch"
                  value={primary.color ?? "#0f172a"}
                  onChange={(e) => onUpdateNode(primary.id, { color: e.target.value }, true)}
                />
              </div>
              <div style={{ marginTop: 6 }}>
                <div className="field-label" style={{ marginBottom: 4 }}>
                  テキスト＋LaTeX ソース
                </div>
                <textarea
                  className="math-textarea"
                  style={{ minHeight: 74 }}
                  value={primary.source ?? ""}
                  onChange={(e) => onUpdateNode(primary.id, { source: e.target.value }, true)}
                />
                <button
                  className="btn btn-primary"
                  style={{ width: "100%", marginTop: 6, justifyContent: "center" }}
                  onClick={() => onEditRichText(primary)}
                >
                  数式パレット付きエディタを開く
                </button>
              </div>
            </>
          )}

          {primary.kind === "rect" && (
            <div className="field-grid">
              <label className="field-label">
                W
                <input
                  type="number"
                  className="input-num"
                  value={Math.round(primary.w ?? 0)}
                  onChange={(e) =>
                    onUpdateNode(primary.id, { w: Number(e.target.value) || 10 }, true)
                  }
                />
              </label>
              <label className="field-label">
                H
                <input
                  type="number"
                  className="input-num"
                  value={Math.round(primary.h ?? 0)}
                  onChange={(e) =>
                    onUpdateNode(primary.id, { h: Number(e.target.value) || 10 }, true)
                  }
                />
              </label>
              <label className="field-label">
                角丸 rx
                <input
                  type="number"
                  className="input-num"
                  min={0}
                  value={Math.round(primary.rx ?? 0)}
                  onChange={(e) =>
                    onUpdateNode(primary.id, { rx: Number(e.target.value) || 0 }, true)
                  }
                />
              </label>
            </div>
          )}

          {primary.kind === "arc" && (
            <div className="field-grid">
              <label className="field-label">
                半径 r
                <input
                  type="number"
                  className="input-num"
                  value={Math.round(primary.r ?? 40)}
                  onChange={(e) =>
                    onUpdateNode(primary.id, { r: Number(e.target.value) || 10 }, true)
                  }
                />
              </label>
              <label className="field-label">
                形状
                <select
                  className="select-compact"
                  style={{ width: "100%" }}
                  value={primary.arcMode ?? "open"}
                  onChange={(e) =>
                    onUpdateNode(primary.id, { arcMode: e.target.value as ArcMode }, true)
                  }
                >
                  <option value="open">開円弧 (角度θ)</option>
                  <option value="pie">扇形 (Pie)</option>
                  <option value="chord">弦 (Chord)</option>
                </select>
              </label>
              <label className="field-label">
                開始角 (°)
                <input
                  type="number"
                  className="input-num"
                  value={Math.round(primary.startDeg ?? -45)}
                  onChange={(e) =>
                    onUpdateNode(primary.id, { startDeg: Number(e.target.value) || 0 }, true)
                  }
                />
              </label>
              <label className="field-label">
                終了角 (°)
                <input
                  type="number"
                  className="input-num"
                  value={Math.round(primary.endDeg ?? 0)}
                  onChange={(e) =>
                    onUpdateNode(primary.id, { endDeg: Number(e.target.value) || 0 }, true)
                  }
                />
              </label>
            </div>
          )}

          {primary.kind === "spring" && (
            <>
              <div className="field-row">
                <span className="field-label">形状タイプ</span>
                <select
                  className="select-compact"
                  value={primary.helical ? "helical" : "zigzag"}
                  onChange={(e) =>
                    onUpdateNode(
                      primary.id,
                      { helical: e.target.value === "helical" },
                      true
                    )
                  }
                >
                  <option value="zigzag">機械ばね (折れ線)</option>
                  <option value="helical">グルーオン / らせんコイル</option>
                </select>
              </div>
              <div className="field-grid">
                <label className="field-label">
                  巻数
                  <input
                    type="number"
                    className="input-num"
                    min={1}
                    max={64}
                    value={primary.coils ?? 7}
                    onChange={(e) =>
                      onUpdateNode(primary.id, { coils: Number(e.target.value) || 6 }, true)
                    }
                  />
                </label>
                <label className="field-label">
                  振幅
                  <input
                    type="number"
                    className="input-num"
                    min={2}
                    max={80}
                    value={Math.round(primary.amplitude ?? 14)}
                    onChange={(e) =>
                      onUpdateNode(primary.id, { amplitude: Number(e.target.value) || 12 }, true)
                    }
                  />
                </label>
                <label className="field-label">
                  両端リード長
                  <input
                    type="number"
                    className="input-num"
                    min={0}
                    max={80}
                    value={Math.round(primary.lead ?? 14)}
                    onChange={(e) =>
                      onUpdateNode(primary.id, { lead: Number(e.target.value) || 0 }, true)
                    }
                  />
                </label>
                <label className="field-label">
                  曲率 (px)
                  <input
                    type="number"
                    step={5}
                    className="input-num"
                    min={-400}
                    max={400}
                    value={Math.round(primary.curve ?? 0)}
                    onChange={(e) =>
                      onUpdateNode(primary.id, { curve: Number(e.target.value) || 0 }, true)
                    }
                  />
                </label>
              </div>
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  marginTop: 5,
                  gap: 6,
                }}
              >
                <span style={{ fontSize: 10.5, color: "#94a3b8" }}>
                  中央の◆ハンドルをドラッグして曲げられます
                </span>
                {Math.abs(primary.curve ?? 0) > 0.1 && (
                  <button
                    type="button"
                    className="btn"
                    style={{ padding: "1px 6px", fontSize: 10.5 }}
                    onClick={() => onUpdateNode(primary.id, { curve: 0 }, true)}
                  >
                    直線に戻す
                  </button>
                )}
              </div>
            </>
          )}

          {primary.kind === "wave" && (
            <>
              <div className="field-grid">
                <label className="field-label">
                  波数 (λ数)
                  <input
                    type="number"
                    step="0.5"
                    className="input-num"
                    min={0.5}
                    max={40}
                    value={primary.wavelengths ?? 4}
                    onChange={(e) =>
                      onUpdateNode(
                        primary.id,
                        { wavelengths: Number(e.target.value) || 4 },
                        true
                      )
                    }
                  />
                </label>
                <label className="field-label">
                  振幅
                  <input
                    type="number"
                    className="input-num"
                    min={1}
                    max={80}
                    value={Math.round(primary.amplitude ?? 10)}
                    onChange={(e) =>
                      onUpdateNode(primary.id, { amplitude: Number(e.target.value) || 10 }, true)
                    }
                  />
                </label>
                <label className="field-label">
                  曲率 (px)
                  <input
                    type="number"
                    step={5}
                    className="input-num"
                    min={-400}
                    max={400}
                    value={Math.round(primary.curve ?? 0)}
                    onChange={(e) =>
                      onUpdateNode(primary.id, { curve: Number(e.target.value) || 0 }, true)
                    }
                  />
                </label>
              </div>
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  marginTop: 5,
                  gap: 6,
                }}
              >
                <span style={{ fontSize: 10.5, color: "#94a3b8" }}>
                  中央の◆ハンドルをドラッグして曲げられます
                </span>
                {Math.abs(primary.curve ?? 0) > 0.1 && (
                  <button
                    type="button"
                    className="btn"
                    style={{ padding: "1px 6px", fontSize: 10.5 }}
                    onClick={() => onUpdateNode(primary.id, { curve: 0 }, true)}
                  >
                    直線に戻す
                  </button>
                )}
              </div>
            </>
          )}

          {primary.kind === "path" && (
            <div style={{ marginTop: 6 }}>
              <div className="field-row" style={{ marginBottom: 6 }}>
                <span className="field-label">
                  ベジエパス ({primary.points?.length ?? 0}頂点 /{" "}
                  {primary.closed ? "閉曲線" : "開曲線"})
                </span>
                {!isNodeToolActive && (
                  <button
                    type="button"
                    className="btn btn-primary"
                    style={{ padding: "2px 8px", fontSize: 11 }}
                    onClick={onEnterNodeTool}
                  >
                    ⟡ 頂点編集 (N)
                  </button>
                )}
              </div>
              <div style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "2px 7px", fontSize: 11 }}
                  onClick={() => onPathAction({ kind: "insert_midpoints" })}
                >
                  ＋ 頂点追加
                </button>
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "2px 7px", fontSize: 11 }}
                  disabled={selectedVertexCount === 0 || (primary.points?.length ?? 0) <= 2}
                  onClick={() => onPathAction({ kind: "delete_nodes" })}
                >
                  − 頂点削除
                </button>
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "2px 7px", fontSize: 11 }}
                  onClick={() => onPathAction({ kind: "set_mode", mode: "sharp" })}
                >
                  ◇ 尖らせる
                </button>
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "2px 7px", fontSize: 11 }}
                  onClick={() => onPathAction({ kind: "set_mode", mode: "corner" })}
                >
                  ⟐ 独立角
                </button>
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "2px 7px", fontSize: 11 }}
                  onClick={() => onPathAction({ kind: "set_mode", mode: "smooth" })}
                >
                  □ なめらか
                </button>
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "2px 7px", fontSize: 11 }}
                  onClick={() => onPathAction({ kind: "set_mode", mode: "symmetric" })}
                >
                  ○ 対称
                </button>
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "2px 7px", fontSize: 11 }}
                  onClick={() => onPathAction({ kind: "set_mode", mode: "auto" })}
                >
                  ✦ 自動滑らか
                </button>
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "2px 7px", fontSize: 11 }}
                  onClick={() => onPathAction({ kind: "convert_segments", toCurve: false })}
                >
                  ╱ 直線化
                </button>
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "2px 7px", fontSize: 11 }}
                  onClick={() => onPathAction({ kind: "convert_segments", toCurve: true })}
                >
                  ∿ 曲線化
                </button>
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "2px 7px", fontSize: 11 }}
                  onClick={() => onPathAction({ kind: "toggle_closed" })}
                >
                  {primary.closed ? "⬡ パスを開く" : "⬡ パスを閉じる"}
                </button>
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "2px 7px", fontSize: 11 }}
                  onClick={() => onPathAction({ kind: "reverse" })}
                >
                  ⇄ 向き反転
                </button>
              </div>
              <div style={{ fontSize: 10.5, color: "#94a3b8", marginTop: 5, lineHeight: 1.4 }}>
                頂点ツール (N) で曲線ダブルクリック＝頂点追加、ドラッグ＝直接変形、{ALT_KEY}ハンドル＝独立角。
              </div>
            </div>
          )}
        </div>
      )}

      {/* Fill &Stroke Styling (applies to selection or default drawing style) */}
      {(!primary || primary.kind !== "richtext") && (
        <div className="panel-section">
          <div className="section-title">
            <span>{selectedNodes.length > 0 ? "塗りと線・矢印" : "新規描画のデフォルトスタイル"}</span>
          </div>

          <div className="field-row">
            <span className="field-label">塗り種類</span>
            <select
              className="select-compact"
              value={activeStyle.fillKind}
              onChange={(e) => {
                const nextKind = e.target.value as FillKind;
                if (nextKind === "gradient" || nextKind === "radial") {
                  applyStyle({
                    fillKind: nextKind,
                    gradStops: activeStops,
                  });
                } else {
                  applyStyle({ fillKind: nextKind });
                }
              }}
            >
              <option value="none">なし (透明)</option>
              <option value="solid">単色塗り</option>
              <option value="hatch">斜線ハッチング (壁・断面)</option>
              <option value="gradient">線形グラデーション</option>
              <option value="radial">放射状グラデーション ★</option>
            </select>
          </div>

          {(activeStyle.fillKind === "solid" || activeStyle.fillKind === "hatch") && (
            <div className="field-row">
              <span className="field-label">
                {activeStyle.fillKind === "hatch" ? "斜線色 / 背景色" : "塗り色"}
              </span>
              <div style={{ display: "flex", gap: 6 }}>
                <input
                  type="color"
                  className="color-swatch"
                  value={activeStyle.fillColor}
                  onChange={(e) => applyStyle({ fillColor: e.target.value })}
                />
                {activeStyle.fillKind === "hatch" && (
                  <input
                    type="color"
                    className="color-swatch"
                    value={
                      activeStyle.fillColor2.startsWith("#")
                        ? activeStyle.fillColor2
                        : "#f8fafc"
                    }
                    onChange={(e) => applyStyle({ fillColor2: e.target.value })}
                  />
                )}
              </div>
            </div>
          )}

          {isGradientFill && (
            <div
              style={{
                marginBottom: 8,
                padding: "7px 8px",
                borderRadius: 7,
                background: "rgba(15, 23, 42, 0.48)",
                border: "1px solid rgba(51, 65, 85, 0.75)",
              }}
            >
              {/* Gradient Presets */}
              <div className="field-row" style={{ marginBottom: 4 }}>
                <span className="field-label">プリセット</span>
                <select
                  className="select-compact"
                  style={{ maxWidth: 175 }}
                  value=""
                  onChange={(e) => {
                    const p = GRADIENT_PRESETS.find((g) => g.id === e.target.value);
                    if (!p) return;
                    const patch: Partial<ShapeStyle> = {
                      gradStops: p.stops,
                      fillColor: p.stops[0].color,
                      fillColor2: p.stops[p.stops.length - 1].color,
                    };
                    if (p.fillKind) patch.fillKind = p.fillKind;
                    if (p.angle !== undefined) patch.gradAngle = p.angle;
                    if (p.focalX !== undefined) patch.gradFocalX = p.focalX;
                    if (p.focalY !== undefined) patch.gradFocalY = p.focalY;
                    applyStyle(patch);
                    setActiveStopIdx(0);
                  }}
                >
                  <option value="" disabled>
                    配色プリセットを選択...
                  </option>
                  {GRADIENT_PRESETS.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.label}
                    </option>
                  ))}
                </select>
              </div>

              {/* Interactive Gradient Preview Bar (click to add stop) */}
              <div
                className="grad-preview-wrap"
                title="バー上をクリックするとその位置に色ストップを追加します"
                onClick={(e) => {
                  const rect = e.currentTarget.getBoundingClientRect();
                  const offset = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
                  const sampled = sampleStopsAt(activeStops, offset);
                  const next = [...activeStops, { offset, ...sampled }].sort(
                    (a, b) => a.offset - b.offset
                  );
                  const newIdx = next.findIndex((s) => Math.abs(s.offset - offset) < 1e-4);
                  commitStops(next);
                  if (newIdx >= 0) setActiveStopIdx(newIdx);
                }}
              >
                <div
                  className="grad-preview-fill"
                  style={{
                    background: `linear-gradient(90deg, ${activeStops
                      .map((s) => `${stopToCssRgba(s)} ${(s.offset * 100).toFixed(1)}%`)
                      .join(", ")})`,
                  }}
                />
                {activeStops.map((st, idx) => (
                  <div
                    key={idx}
                    className={`grad-stop-pin ${activeStopIdx === idx ? "active" : ""}`}
                    style={{
                      left: `${(st.offset * 100).toFixed(1)}%`,
                      background: st.color,
                    }}
                    title={`#${idx + 1}: ${Math.round(st.offset * 100)}% (${st.color})`}
                    onClick={(e) => {
                      e.stopPropagation();
                      setActiveStopIdx(idx);
                    }}
                  />
                ))}
              </div>

              {/* Linear Gradient Angle, Center & Span */}
              {activeStyle.fillKind === "gradient" && (
                <>
                  <div className="field-row" style={{ marginBottom: 4 }}>
                    <span className="field-label">角度 (°)</span>
                    <div style={{ display: "flex", alignItems: "center", gap: 6, flex: 1, justifyContent: "flex-end" }}>
                      <input
                        type="range"
                        min={0}
                        max={360}
                        step={1}
                        style={{ width: 92 }}
                        value={Math.round(activeStyle.gradAngle ?? 45)}
                        onChange={(e) => applyStyle({ gradAngle: Number(e.target.value) || 0 })}
                      />
                      <input
                        type="number"
                        className="input-num"
                        style={{ width: 56 }}
                        min={0}
                        max={360}
                        value={Math.round(activeStyle.gradAngle ?? 45)}
                        onChange={(e) =>
                          applyStyle({ gradAngle: ((Number(e.target.value) || 0) % 360 + 360) % 360 })
                        }
                      />
                    </div>
                  </div>
                  <div style={{ display: "flex", gap: 4, marginBottom: 7, justifyContent: "flex-end" }}>
                    {[0, 45, 90, 135, 180].map((deg) => (
                      <button
                        key={deg}
                        type="button"
                        className={`chip-btn ${Math.round(activeStyle.gradAngle ?? 45) === deg ? "active" : ""}`}
                        style={{
                          padding: "1px 6px",
                          fontSize: 10.5,
                          fontFamily: "inherit",
                          borderColor:
                            Math.round(activeStyle.gradAngle ?? 45) === deg ? "#38bdf8" : undefined,
                        }}
                        onClick={() => applyStyle({ gradAngle: deg })}
                      >
                        {deg}°
                      </button>
                    ))}
                  </div>
                </>
              )}

              {/* Gradient Center (X, Y) & Span/Radius */}
              <div className="field-grid" style={{ marginBottom: 6 }}>
                <label className="field-label">
                  色の中心 X (%)
                  <input
                    type="number"
                    className="input-num"
                    step={5}
                    min={-50}
                    max={150}
                    value={Math.round((activeStyle.gradCenterX ?? 0.5) * 100)}
                    onChange={(e) =>
                      applyStyle({ gradCenterX: (Number(e.target.value) || 0) / 100 })
                    }
                  />
                </label>
                <label className="field-label">
                  色の中心 Y (%)
                  <input
                    type="number"
                    className="input-num"
                    step={5}
                    min={-50}
                    max={150}
                    value={Math.round((activeStyle.gradCenterY ?? 0.5) * 100)}
                    onChange={(e) =>
                      applyStyle({ gradCenterY: (Number(e.target.value) || 0) / 100 })
                    }
                  />
                </label>
                <label className="field-label">
                  {activeStyle.fillKind === "radial" ? "半径 (%)" : "広がり (%)"}
                  <input
                    type="number"
                    className="input-num"
                    step={5}
                    min={5}
                    max={200}
                    value={Math.round((activeStyle.gradRadius ?? 0.5) * 100)}
                    onChange={(e) =>
                      applyStyle({ gradRadius: Math.max(0.05, (Number(e.target.value) || 50) / 100) })
                    }
                  />
                </label>
                <div style={{ display: "flex", alignItems: "flex-end" }}>
                  <button
                    type="button"
                    className="btn"
                    style={{ width: "100%", justifyContent: "center", padding: "4px 6px", fontSize: 11 }}
                    onClick={() =>
                      applyStyle({
                        gradCenterX: 0.5,
                        gradCenterY: 0.5,
                        gradFocalX: 0.5,
                        gradFocalY: 0.5,
                        gradRadius: 0.5,
                      })
                    }
                  >
                    位置リセット
                  </button>
                </div>
              </div>

              {/* Radial Focal Highlight Position */}
              {activeStyle.fillKind === "radial" && (
                <div className="field-grid" style={{ marginBottom: 6 }}>
                  <label className="field-label">
                    光点(焦点) X (%)
                    <input
                      type="number"
                      className="input-num"
                      step={5}
                      min={-50}
                      max={150}
                      value={Math.round((activeStyle.gradFocalX ?? 0.5) * 100)}
                      onChange={(e) =>
                        applyStyle({ gradFocalX: (Number(e.target.value) || 0) / 100 })
                      }
                    />
                  </label>
                  <label className="field-label">
                    光点(焦点) Y (%)
                    <input
                      type="number"
                      className="input-num"
                      step={5}
                      min={-50}
                      max={150}
                      value={Math.round((activeStyle.gradFocalY ?? 0.5) * 100)}
                      onChange={(e) =>
                        applyStyle({ gradFocalY: (Number(e.target.value) || 0) / 100 })
                      }
                    />
                  </label>
                </div>
              )}

              {/* Multi-Stop Color Editor */}
              <div className="field-row" style={{ marginTop: 4, marginBottom: 5 }}>
                <span className="field-label" style={{ fontWeight: 600 }}>
                  色ストップ ({activeStops.length}色)
                </span>
                <div style={{ display: "flex", gap: 4 }}>
                  <button
                    type="button"
                    className="btn"
                    style={{ padding: "2px 6px", fontSize: 10.5 }}
                    title="最大の隙間に中間色を追加（上のバークリックでも追加可能）"
                    onClick={() => {
                      let bestGap = -1;
                      let insertOffset = 0.5;
                      for (let i = 0; i < activeStops.length - 1; i++) {
                        const gap = activeStops[i + 1].offset - activeStops[i].offset;
                        if (gap > bestGap) {
                          bestGap = gap;
                          insertOffset = (activeStops[i].offset + activeStops[i + 1].offset) * 0.5;
                        }
                      }
                      const sampled = sampleStopsAt(activeStops, insertOffset);
                      const next = [...activeStops, { offset: insertOffset, ...sampled }].sort(
                        (a, b) => a.offset - b.offset
                      );
                      commitStops(next);
                      const newIdx = next.findIndex((s) => Math.abs(s.offset - insertOffset) < 1e-4);
                      if (newIdx >= 0) setActiveStopIdx(newIdx);
                    }}
                  >
                    ＋ 色追加
                  </button>
                  <button
                    type="button"
                    className="btn"
                    style={{ padding: "2px 6px", fontSize: 10.5 }}
                    title="色の並び順を反転"
                    onClick={() => {
                      const rev = activeStops
                        .map((s) => ({ ...s, offset: Math.round((1 - s.offset) * 1000) / 1000 }))
                        .sort((a, b) => a.offset - b.offset);
                      commitStops(rev);
                    }}
                  >
                    ⇄ 反転
                  </button>
                </div>
              </div>

              <div className="grad-stop-list">
                {activeStops.map((st, idx) => (
                  <div
                    key={idx}
                    className={`grad-stop-row ${activeStopIdx === idx ? "active" : ""}`}
                    onClick={() => setActiveStopIdx(idx)}
                  >
                    <input
                      type="color"
                      className="color-swatch"
                      style={{ width: 24, height: 22, flexShrink: 0 }}
                      value={st.color}
                      onChange={(e) => {
                        const next = activeStops.map((s, i) =>
                          i === idx ? { ...s, color: e.target.value } : s
                        );
                        commitStops(next);
                      }}
                    />
                    <span style={{ fontSize: 10.5, color: "#94a3b8" }}>位置</span>
                    <input
                      type="number"
                      className="input-num"
                      style={{ width: 52, padding: "2px 4px" }}
                      min={0}
                      max={100}
                      value={Math.round(st.offset * 100)}
                      onChange={(e) => {
                        const val = Math.max(0, Math.min(100, Number(e.target.value) || 0)) / 100;
                        const next = activeStops.map((s, i) =>
                          i === idx ? { ...s, offset: val } : s
                        );
                        commitStops(next);
                      }}
                    />
                    <span style={{ fontSize: 10.5, color: "#94a3b8" }}>% α</span>
                    <input
                      type="number"
                      className="input-num"
                      style={{ width: 48, padding: "2px 4px" }}
                      min={0}
                      max={100}
                      step={5}
                      title="この色の不透明度 (%)"
                      value={Math.round(st.opacity * 100)}
                      onChange={(e) => {
                        const op = Math.max(0, Math.min(100, Number(e.target.value) || 0)) / 100;
                        const next = activeStops.map((s, i) =>
                          i === idx ? { ...s, opacity: op } : s
                        );
                        commitStops(next);
                      }}
                    />
                    <button
                      type="button"
                      className="icon-mini-btn"
                      disabled={activeStops.length <= 2}
                      style={{ opacity: activeStops.length <= 2 ? 0.3 : 1 }}
                      title="この色を削除"
                      onClick={(e) => {
                        e.stopPropagation();
                        if (activeStops.length <= 2) return;
                        const next = activeStops.filter((_, i) => i !== idx);
                        commitStops(next);
                        setActiveStopIdx(Math.min(activeStopIdx, next.length - 1));
                      }}
                    >
                      ×
                    </button>
                  </div>
                ))}
              </div>
              <div style={{ fontSize: 10.5, color: "#94a3b8", lineHeight: 1.4 }}>
                選択中の図形上にある ◎中心 / ●角度・半径 / ◆光点 ハンドルを直接ドラッグしても操作できます。
              </div>
            </div>
          )}

          {activeStyle.fillKind === "hatch" && (
            <div className="field-grid" style={{ marginBottom: 8 }}>
              <label className="field-label">
                斜線角 (°)
                <input
                  type="number"
                  className="input-num"
                  value={activeStyle.hatchAngle}
                  onChange={(e) => applyStyle({ hatchAngle: Number(e.target.value) || 45 })}
                />
              </label>
              <label className="field-label">
                間隔 (px)
                <input
                  type="number"
                  className="input-num"
                  min={4}
                  max={40}
                  value={activeStyle.hatchSpacing}
                  onChange={(e) => applyStyle({ hatchSpacing: Number(e.target.value) || 8 })}
                />
              </label>
            </div>
          )}

          <div className="field-row">
            <label className="field-label" style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <input
                type="checkbox"
                checked={activeStyle.strokeEnabled}
                onChange={(e) => applyStyle({ strokeEnabled: e.target.checked })}
              />
              線を描画
            </label>
            <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <input
                type="color"
                className="color-swatch"
                value={activeStyle.strokeColor}
                onChange={(e) => applyStyle({ strokeColor: e.target.value })}
              />
              <input
                type="number"
                step="0.2"
                min={0.4}
                max={24}
                className="input-num"
                style={{ width: 62 }}
                value={activeStyle.strokeWidth}
                onChange={(e) => applyStyle({ strokeWidth: Number(e.target.value) || 1.5 })}
              />
            </div>
          </div>

          <div className="field-row">
            <span className="field-label">線種</span>
            <select
              className="select-compact"
              value={activeStyle.dash}
              onChange={(e) => applyStyle({ dash: e.target.value as DashKind })}
            >
              <option value="solid">実線 ───</option>
              <option value="dashed">破線 ─ ─</option>
              <option value="dotted">点線 ・・・</option>
              <option value="dashdot">一点鎖線 ─・─</option>
            </select>
          </div>

          {supportsStrokeDeco && (
            <>
              <div className="field-row">
                <span
                  className="field-label"
                  title="円弧やベジェ曲線・直線に沿って光子波線・ばね・グルーオンらせんを生成します"
                >
                  曲線装飾 ★
                </span>
                <select
                  className="select-compact"
                  value={activeStyle.decoKind ?? "none"}
                  onChange={(e) => {
                    const nextDeco = e.target.value as StrokeDecoKind;
                    if (
                      nextDeco !== "none" &&
                      primary?.kind === "arc" &&
                      primary.arcMode !== "open"
                    ) {
                      onUpdateNode(primary.id, { arcMode: "open" }, false);
                    }
                    applyStyle({ decoKind: nextDeco });
                  }}
                >
                  <option value="none">なし (通常の線)</option>
                  <option value="wave">光子波線 (Sine Wave)</option>
                  <option value="spring">機械ばね (Spring)</option>
                  <option value="gluon">グルーオンらせん (Gluon)</option>
                </select>
              </div>
              {activeStyle.decoKind && activeStyle.decoKind !== "none" && (
                <div className="field-grid" style={{ marginBottom: 6 }}>
                  <label className="field-label">
                    {activeStyle.decoKind === "wave" ? "波数 (λ)" : "巻数"}
                    <input
                      type="number"
                      step={activeStyle.decoKind === "wave" ? 0.5 : 1}
                      min={1}
                      max={64}
                      className="input-num"
                      value={activeStyle.decoCount ?? 6}
                      onChange={(e) =>
                        applyStyle({ decoCount: Math.max(1, Number(e.target.value) || 6) })
                      }
                    />
                  </label>
                  <label className="field-label">
                    振幅 (px)
                    <input
                      type="number"
                      min={2}
                      max={60}
                      className="input-num"
                      value={Math.round(activeStyle.decoAmplitude ?? 9)}
                      onChange={(e) =>
                        applyStyle({ decoAmplitude: Math.max(2, Number(e.target.value) || 9) })
                      }
                    />
                  </label>
                </div>
              )}
            </>
          )}

          <div className="field-row">
            <span className="field-label">始点マーカー</span>
            <select
              className="select-compact"
              value={activeStyle.arrowStart}
              onChange={(e) => applyStyle({ arrowStart: e.target.value as ArrowKind })}
            >
              {ARROW_OPTIONS.map((o) => (
                <option key={o.value} value={o.value}>{o.label}</option>
              ))}
            </select>
          </div>

          <div className="field-row">
            <span className="field-label" title="ファインマン図のフェルミオン伝播線や複素積分路の向き矢印に便利">
              中間マーカー ★
            </span>
            <select
              className="select-compact"
              value={activeStyle.arrowMid}
              onChange={(e) => applyStyle({ arrowMid: e.target.value as ArrowKind })}
            >
              {ARROW_OPTIONS.map((o) => (
                <option key={o.value} value={o.value}>{o.label}</option>
              ))}
            </select>
          </div>

          <div className="field-row">
            <span className="field-label">終点マーカー</span>
            <select
              className="select-compact"
              value={activeStyle.arrowEnd}
              onChange={(e) => applyStyle({ arrowEnd: e.target.value as ArrowKind })}
            >
              {ARROW_OPTIONS.map((o) => (
                <option key={o.value} value={o.value}>{o.label}</option>
              ))}
            </select>
          </div>

          <div className="field-row">
            <span className="field-label">不透明度</span>
            <input
              type="range"
              min={0.1}
              max={1}
              step={0.05}
              value={activeStyle.opacity}
              onChange={(e) => applyStyle({ opacity: Number(e.target.value) })}
            />
          </div>
        </div>
      )}

      {/* Document, Paper Size, Auto-Crop & LaTeX Macro Preamble */}
      {selectedNodes.length === 0 && (
        <div className="panel-section">
          <div className="section-title">
            <span>キャンバス & 論文サイズ</span>
            <div className="unit-tabs" title="表示・入力単位を切替">
              {(["mm", "pt", "px"] as DisplayUnit[]).map((u) => (
                <button
                  key={u}
                  type="button"
                  className={`unit-tab ${displayUnit === u ? "active" : ""}`}
                  onClick={() => onChangeDisplayUnit(u)}
                >
                  {u}
                </button>
              ))}
            </div>
          </div>

          <div className="field-row">
            <span className="field-label">サイズプリセット</span>
            <select
              className="select-compact"
              style={{ maxWidth: 185 }}
              value=""
              onChange={(e) => {
                const preset = PAPER_PRESETS.find((p) => p.id === e.target.value);
                if (!preset) return;
                onApplyCanvasPreset(
                  Math.round(preset.widthMm * PX_PER_MM * 100) / 100,
                  Math.round(preset.heightMm * PX_PER_MM * 100) / 100,
                  preset.label
                );
              }}
            >
              <option value="" disabled>
                論文 / Beamer...
              </option>
              {PAPER_PRESETS.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.label}
                </option>
              ))}
            </select>
          </div>

          <div className="field-grid" style={{ marginBottom: 6 }}>
            <label className="field-label">
              幅 ({displayUnit})
              <input
                type="number"
                step={displayUnit === "px" ? 1 : 0.5}
                className="input-num"
                value={pxToUnit(scene.doc.width, displayUnit)}
                onChange={(e) => {
                  const v = Number(e.target.value);
                  if (Number.isFinite(v) && v > 0) {
                    onUpdateDoc({ width: unitToPx(v, displayUnit) });
                  }
                }}
              />
            </label>
            <label className="field-label">
              高さ ({displayUnit})
              <input
                type="number"
                step={displayUnit === "px" ? 1 : 0.5}
                className="input-num"
                value={pxToUnit(scene.doc.height, displayUnit)}
                onChange={(e) => {
                  const v = Number(e.target.value);
                  if (Number.isFinite(v) && v > 0) {
                    onUpdateDoc({ height: unitToPx(v, displayUnit) });
                  }
                }}
              />
            </label>
          </div>
          <div style={{ fontSize: 10.5, color: "#94a3b8", marginBottom: 8 }}>
            物理サイズ: {(scene.doc.width / PX_PER_MM).toFixed(1)} ×{" "}
            {(scene.doc.height / PX_PER_MM).toFixed(1)} mm（
            {Math.round(scene.doc.width / PX_PER_PT)} ×{" "}
            {Math.round(scene.doc.height / PX_PER_PT)} pt）
          </div>

          <div className="field-row">
            <span className="field-label">背景</span>
            <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <label
                className="field-label"
                style={{ display: "flex", alignItems: "center", gap: 4, fontSize: 11 }}
              >
                <input
                  type="checkbox"
                  checked={scene.doc.background === "transparent"}
                  onChange={(e) =>
                    onUpdateDoc({
                      background: e.target.checked ? "transparent" : "#ffffff",
                    })
                  }
                />
                透過
              </label>
              <input
                type="color"
                className="color-swatch"
                disabled={scene.doc.background === "transparent"}
                value={
                  scene.doc.background.startsWith("#") ? scene.doc.background : "#ffffff"
                }
                onChange={(e) => onUpdateDoc({ background: e.target.value })}
              />
            </div>
          </div>

          <div className="field-row">
            <span className="field-label">グリッド間隔 (px)</span>
            <input
              type="number"
              className="input-num"
              style={{ width: 76 }}
              min={5}
              max={100}
              value={scene.doc.gridSize}
              onChange={(e) => onUpdateDoc({ gridSize: Number(e.target.value) || 20 })}
            />
          </div>

          {/* Auto-crop / Fit-to-content settings */}
          <div
            style={{
              marginTop: 8,
              paddingTop: 8,
              borderTop: "1px solid rgba(51, 65, 85, 0.7)",
            }}
          >
            <div className="field-row">
              <label
                className="field-label"
                style={{ display: "flex", alignItems: "center", gap: 5 }}
                title="PDF / アウトラインSVG 書き出し時に図形サイズ＋余白へ自動で切り抜きます"
              >
                <input
                  type="checkbox"
                  checked={exportPrefs.autoCrop}
                  onChange={(e) => onChangeExportPrefs({ autoCrop: e.target.checked })}
                />
                書き出し時に自動クロップ
              </label>
              <div style={{ display: "flex", alignItems: "center", gap: 4 }}>
                <span style={{ fontSize: 11, color: "#94a3b8" }}>余白</span>
                <input
                  type="number"
                  className="input-num"
                  style={{ width: 52 }}
                  min={0}
                  max={60}
                  step={1}
                  value={exportPrefs.cropMarginPt}
                  onChange={(e) =>
                    onChangeExportPrefs({
                      cropMarginPt: Math.max(0, Number(e.target.value) || 0),
                    })
                  }
                />
                <span style={{ fontSize: 11, color: "#94a3b8" }}>pt</span>
              </div>
            </div>
            <button
              className="btn"
              style={{ width: "100%", justifyContent: "center", marginTop: 2 }}
              title={`現在の図形に合わせてキャンバスサイズを自動トリミングします（${MOD_KEY}Z で戻せます）`}
              onClick={() => onFitCanvasToContent(exportPrefs.cropMarginPt * PX_PER_PT)}
            >
              ✂ 図形に合わせてキャンバスをトリミング
            </button>
          </div>

          {/* Document-wide LaTeX Math & Roman Font Switcher */}
          <div
            style={{
              marginTop: 10,
              paddingTop: 8,
              borderTop: "1px solid rgba(51, 65, 85, 0.7)",
            }}
          >
            <div className="field-row" style={{ marginBottom: 4 }}>
              <span className="field-label">LaTeX 数式フォント（図全体）</span>
            </div>
            <div style={{ display: "flex", gap: 4 }}>
              <button
                type="button"
                className={`btn ${(scene.doc.mathFont ?? "cm") === "cm" ? "active" : ""}`}
                style={{ flex: 1, justifyContent: "center", fontSize: 11 }}
                title="標準 LaTeX Computer Modern 系（NewCM Math + Latin Modern Roman）"
                onClick={() => onUpdateDoc({ mathFont: "cm" })}
              >
                Computer Modern
              </button>
              <button
                type="button"
                className={`btn ${scene.doc.mathFont === "times" ? "active" : ""}`}
                style={{ flex: 1, justifyContent: "center", fontSize: 11 }}
                title="Times 系（TeX Gyre Termes Math + TeX Gyre Termes / newtx 相当）"
                onClick={() => onUpdateDoc({ mathFont: "times" })}
              >
                Times (Termes)
              </button>
            </div>
            <div style={{ fontSize: 10.5, color: "#94a3b8", marginTop: 4, lineHeight: 1.4 }}>
              {scene.doc.mathFont === "times"
                ? "使用中: TeX Gyre Termes Math + Termes（APS / newtx 論文向け）"
                : "使用中: New Computer Modern Math + Latin Modern Roman"}
            </div>
          </div>

          {/* Japanese Vector Outline Font (Desktop OS auto-detect / custom override & Web IndexedDB) */}
          <div
            style={{
              marginTop: 10,
              paddingTop: 8,
              borderTop: "1px solid rgba(51, 65, 85, 0.7)",
            }}
          >
            <div className="field-row" style={{ marginBottom: 4 }}>
              <span className="field-label">日本語アウトライン用フォント</span>
              <span
                style={{
                  fontSize: 10.5,
                  color: cjkFontStatus.hasCjk ? "#4ade80" : "#fbbf24",
                }}
              >
                {cjkFontStatus.hasCjk ? "✓ 有効" : "未設定"}
              </span>
            </div>
            <div style={{ fontSize: 10.5, color: "#94a3b8", marginBottom: 5, lineHeight: 1.4 }}>
              {cjkFontStatus.hasCjk ? (
                <>
                  使用中: <strong style={{ color: "#e2e8f0" }}>{cjkFontStatus.cjkName ?? "CJK Font"}</strong>
                  {isTauriDesktop()
                    ? cjkFontStatus.isCustom
                      ? "（カスタム指定）"
                      : "（OS 自動検出）"
                    : "（IndexedDB 保存済）"}
                </>
              ) : (
                "手元の .ttf / .otf / .ttc 日本語フォントを 1 度読み込むと、Web 版でも日本語を 100% ベクターパス化した PDF / SVG を書き出せます。"
              )}
            </div>
            <div style={{ display: "flex", gap: 4 }}>
              <button
                type="button"
                className="btn"
                style={{ flex: 1, justifyContent: "center", fontSize: 11 }}
                title="OpenType (.otf) / TrueType (.ttf / .ttc) 日本語フォントを選択"
                onClick={onPickCjkFont}
              >
                {cjkFontStatus.hasCjk ? "フォント変更..." : "日本語フォント読込..."}
              </button>
              {cjkFontStatus.isCustom && (
                <button
                  type="button"
                  className="btn"
                  style={{ fontSize: 11, padding: "4px 8px" }}
                  title={isTauriDesktop() ? "OS 標準フォントの自動検出に戻す" : "保存済みフォントを解除"}
                  onClick={onResetCjkFont}
                >
                  {isTauriDesktop() ? "自動に戻す" : "解除"}
                </button>
              )}
            </div>
          </div>

          <div
            style={{
              marginTop: 10,
              paddingTop: 8,
              borderTop: "1px solid rgba(51, 65, 85, 0.7)",
            }}
          >
            <div
              className="field-row"
              style={{ marginBottom: 4 }}
            >
              <span className="field-label">
                LaTeX マクロ (<code>\newcommand</code>)
              </span>
              <div style={{ display: "flex", gap: 4 }}>
                {savedDefaultPreamble !== null &&
                  savedDefaultPreamble !== scene.doc.latexPreamble && (
                    <button
                      type="button"
                      className="btn"
                      style={{ padding: "2px 6px", fontSize: 10.5 }}
                      title="保存済みの規定マクロをこの図へ適用"
                      onClick={() => onUpdateDoc({ latexPreamble: savedDefaultPreamble })}
                    >
                      規定を適用
                    </button>
                  )}
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "2px 6px", fontSize: 10.5 }}
                  title="現在のプリアンブルを新規作成時の規定値として保存"
                  onClick={() => onSaveDefaultPreamble(scene.doc.latexPreamble)}
                >
                  ★ 規定保存
                </button>
              </div>
            </div>
            <textarea
              className="math-textarea"
              style={{ minHeight: 68, fontSize: 11.5 }}
              value={scene.doc.latexPreamble}
              placeholder="\newcommand{\Hilb}{\mathcal{H}}"
              onChange={(e) => onUpdateDoc({ latexPreamble: e.target.value })}
            />
            <div style={{ fontSize: 10.5, color: "#94a3b8", marginTop: 4 }}>
              標準搭載: <code>\dd</code>, <code>\dv</code>, <code>\pdv</code>, <code>\ket</code>,{" "}
              <code>\bra</code>, <code>\braket</code>, <code>\comm</code>, <code>\vb</code>
            </div>
          </div>
        </div>
      )}

      {/* My Parts (Saved Custom Components) */}
      {(myParts.length > 0 || selectedNodes.length === 0) && (
        <div className="panel-section">
          <div className="section-title">
            <span>★ マイパーツ ({myParts.length})</span>
            <div style={{ display: "flex", gap: 4 }}>
              {myParts.length > 0 && (
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "1px 6px", fontSize: 10.5 }}
                  title="マイパーツ一覧を JSON ファイルとして書き出し（他端末や Web/デスクトップ間で共有可能）"
                  onClick={onExportMyParts}
                >
                  書き出し
                </button>
              )}
              <button
                type="button"
                className="btn"
                style={{ padding: "1px 6px", fontSize: 10.5 }}
                title="JSON ファイルからマイパーツを読み込み・結合"
                onClick={onImportMyParts}
              >
                読込
              </button>
            </div>
          </div>
          {myParts.length === 0 ? (
            <div style={{ fontSize: 11, color: "#94a3b8", lineHeight: 1.45 }}>
              よく使う頂点・座標軸・記号を選択し、「★ マイパーツ登録」から保存すると 1
              クリックで再利用できます。
            </div>
          ) : (
            <div className="object-list" style={{ maxHeight: 140 }}>
              {myParts.map((part) => (
                <div
                  key={part.id}
                  className="object-item"
                  style={{ cursor: "default" }}
                >
                  <span
                    style={{
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                      display: "flex",
                      alignItems: "center",
                      gap: 5,
                    }}
                    title={`${part.name} (${part.nodes.length}部品)`}
                  >
                    <span style={{ color: "#f59e0b", fontSize: 11 }}>★</span>
                    <span
                      style={{
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {part.name}
                    </span>
                    <span style={{ fontSize: 10.5, color: "#94a3b8" }}>
                      ({part.nodes.length})
                    </span>
                  </span>
                  <span style={{ display: "flex", gap: 4, flexShrink: 0 }}>
                    <button
                      type="button"
                      className="btn"
                      style={{ padding: "1px 7px", fontSize: 11 }}
                      title="キャンバス中央に挿入"
                      onClick={() => onInsertMyPart(part)}
                    >
                      ＋挿入
                    </button>
                    <button
                      type="button"
                      className="icon-mini-btn"
                      title="マイパーツから削除"
                      onClick={() => onDeleteMyPart(part.id)}
                    >
                      ×
                    </button>
                  </span>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Scene Object Tree (grouped hierarchy) */}
      <div className="panel-section" style={{ flex: 1 }}>
        <div className="section-title">
          <span>オブジェクト階層 ({scene.nodes.length})</span>
        </div>
        <div className="object-list">
          {buildTreeRows(scene.nodes).map((row) => {
            if (row.kind === "group") {
              const memberIds = row.members.map((m) => m.id);
              const allSel =
                memberIds.length > 0 && memberIds.every((id) => scene.selectedIds.includes(id));
              const someSel = memberIds.some((id) => scene.selectedIds.includes(id));
              const isActive = scene.activeGroupId === row.groupId;
              const isOpen =
                expandedGroups[row.groupId] ?? (isActive || (someSel && !allSel));
              const allVisible = row.members.every((m) => m.visible);
              const allLocked = row.members.every((m) => m.locked);
              const gname =
                scene.groupNames[String(row.groupId)] ?? `グループ ${row.groupId}`;

              return (
                <React.Fragment key={`grp-${row.groupId}`}>
                  <div
                    className={`object-item object-group-header ${allSel ? "selected" : ""} ${isActive ? "active-group" : ""}`}
                    onClick={(e) => {
                      if (e.shiftKey) {
                        const next = allSel
                          ? scene.selectedIds.filter((i) => !memberIds.includes(i))
                          : [
                              ...scene.selectedIds,
                              ...memberIds.filter((i) => !scene.selectedIds.includes(i)),
                            ];
                        onSelectIds(next);
                      } else {
                        onSelectIds(memberIds);
                      }
                    }}
                    onDoubleClick={() => onEnterGroup(row.groupId)}
                  >
                    <span
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: 5,
                        overflow: "hidden",
                        opacity: allVisible ? 1 : 0.45,
                      }}
                    >
                      <button
                        className="icon-mini-btn"
                        style={{ padding: "0 2px" }}
                        onClick={(e) => {
                          e.stopPropagation();
                          setExpandedGroups((prev) => ({
                            ...prev,
                            [row.groupId]: !isOpen,
                          }));
                        }}
                      >
                        {isOpen ? "▾" : "▸"}
                      </button>
                      <span style={{ color: "#a78bfa", fontSize: 11 }}>▣</span>
                      <span
                        style={{
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                        }}
                      >
                        {gname} ({row.members.length})
                      </span>
                    </span>
                    <span
                      style={{ display: "flex", gap: 2 }}
                      onClick={(e) => e.stopPropagation()}
                    >
                      <button
                        className="icon-mini-btn"
                        title={allVisible ? "グループを非表示" : "グループを表示"}
                        onClick={() =>
                          onSetGroupProps(row.groupId, { visible: !allVisible })
                        }
                      >
                        {allVisible ? "👁" : "─"}
                      </button>
                      <button
                        className="icon-mini-btn"
                        title={allLocked ? "グループのロック解除" : "グループをロック"}
                        onClick={() =>
                          onSetGroupProps(row.groupId, { locked: !allLocked })
                        }
                      >
                        {allLocked ? "🔒" : "·"}
                      </button>
                    </span>
                  </div>
                  {isOpen &&
                    row.members.map((node) => {
                      const isSel = scene.selectedIds.includes(node.id);
                      return (
                        <div
                          key={node.id}
                          className={`object-item in-group ${isSel ? "selected" : ""}`}
                          onClick={(e) => {
                            if (e.shiftKey) {
                              const next = isSel
                                ? scene.selectedIds.filter((i) => i !== node.id)
                                : [...scene.selectedIds, node.id];
                              onSelectIds(next);
                            } else {
                              onSelectIds([node.id]);
                            }
                          }}
                        >
                          <span
                            style={{
                              overflow: "hidden",
                              textOverflow: "ellipsis",
                              whiteSpace: "nowrap",
                              opacity: node.visible ? 1 : 0.45,
                            }}
                          >
                            {node.name}
                          </span>
                          <span
                            style={{ display: "flex", gap: 2 }}
                            onClick={(e) => e.stopPropagation()}
                          >
                            <button
                              className="icon-mini-btn"
                              title={node.visible ? "非表示にする" : "表示する"}
                              onClick={() =>
                                onUpdateNode(node.id, { visible: !node.visible }, true)
                              }
                            >
                              {node.visible ? "👁" : "─"}
                            </button>
                            <button
                              className="icon-mini-btn"
                              title={node.locked ? "ロック解除" : "ロック"}
                              onClick={() =>
                                onUpdateNode(node.id, { locked: !node.locked }, true)
                              }
                            >
                              {node.locked ? "🔒" : "·"}
                            </button>
                          </span>
                        </div>
                      );
                    })}
                </React.Fragment>
              );
            }

            const node = row.node;
            const isSel = scene.selectedIds.includes(node.id);
            return (
              <div
                key={node.id}
                className={`object-item ${isSel ? "selected" : ""}`}
                onClick={(e) => {
                  if (e.shiftKey) {
                    const next = isSel
                      ? scene.selectedIds.filter((i) => i !== node.id)
                      : [...scene.selectedIds, node.id];
                    onSelectIds(next);
                  } else {
                    onSelectIds([node.id]);
                  }
                }}
              >
                <span
                  style={{
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                    opacity: node.visible ? 1 : 0.45,
                  }}
                >
                  {node.name}
                </span>
                <span style={{ display: "flex", gap: 2 }} onClick={(e) => e.stopPropagation()}>
                  <button
                    className="icon-mini-btn"
                    title={node.visible ? "非表示にする" : "表示する"}
                    onClick={() => onUpdateNode(node.id, { visible: !node.visible }, true)}
                  >
                    {node.visible ? "👁" : "─"}
                  </button>
                  <button
                    className="icon-mini-btn"
                    title={node.locked ? "ロック解除" : "ロック"}
                    onClick={() => onUpdateNode(node.id, { locked: !node.locked }, true)}
                  >
                    {node.locked ? "🔒" : "·"}
                  </button>
                </span>
              </div>
            );
          })}
        </div>
      </div>
    </aside>
  );
};

type TreeRow =
  | { kind: "node"; node: SceneNode }
  | { kind: "group"; groupId: number; members: SceneNode[] };

function buildTreeRows(nodes: SceneNode[]): TreeRow[] {
  const reversed = [...nodes].reverse();
  const seenGroups = new Set<number>();
  const rows: TreeRow[] = [];

  for (const node of reversed) {
    const topGroup = node.groupPath[0];
    if (topGroup !== undefined) {
      if (seenGroups.has(topGroup)) continue;
      seenGroups.add(topGroup);
      const members = reversed.filter((n) => n.groupPath[0] === topGroup);
      rows.push({ kind: "group", groupId: topGroup, members });
    } else {
      rows.push({ kind: "node", node });
    }
  }
  return rows;
}
