import React, { useState } from "react";
import {
  ArcMode,
  ArrowKind,
  DashKind,
  DisplayUnit,
  ExportPrefs,
  FillKind,
  SceneNode,
  SceneState,
  ShapeStyle,
} from "../types";
import { PX_PER_MM, PX_PER_PT } from "../platform/platformBridge";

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
  onBooleanOp: (op: "union" | "difference" | "intersection") => void;
  onEditRichText: (node: SceneNode) => void;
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
  onBooleanOp,
  onEditRichText,
}) => {
  const [expandedGroups, setExpandedGroups] = useState<Record<number, boolean>>({});
  const selectedNodes = scene.nodes.filter((n) => scene.selectedIds.includes(n.id));
  const primary = selectedNodes.length === 1 ? selectedNodes[0] : null;
  const activeStyle = primary ? primary.style : selectedNodes[0]?.style ?? defaultStyle;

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
              <button className="btn btn-primary" title="グループ化 (Cmd/Ctrl+G)" onClick={onGroup}>
                ▣ グループ化
              </button>
            )}
            {canUngroup && (
              <button className="btn" title="グループ解除 (Cmd/Ctrl+Shift+G)" onClick={onUngroup}>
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
          </div>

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
              </div>
            </>
          )}

          {primary.kind === "wave" && (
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
              onChange={(e) => applyStyle({ fillKind: e.target.value as FillKind })}
            >
              <option value="none">なし (透明)</option>
              <option value="solid">単色塗り</option>
              <option value="hatch">斜線ハッチング (壁・断面)</option>
              <option value="gradient">線形グラデーション</option>
            </select>
          </div>

          {activeStyle.fillKind !== "none" && (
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
                {(activeStyle.fillKind === "gradient" || activeStyle.fillKind === "hatch") && (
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
              title="現在の図形に合わせてキャンバスサイズを自動トリミングします（Cmd+Z で戻せます）"
              onClick={() => onFitCanvasToContent(exportPrefs.cropMarginPt * PX_PER_PT)}
            >
              ✂ 図形に合わせてキャンバスをトリミング
            </button>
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
