import React from "react";
import {
  ArcMode,
  ArrowKind,
  DashKind,
  FillKind,
  SceneNode,
  SceneState,
  ShapeStyle,
} from "../types";

interface InspectorPanelProps {
  scene: SceneState;
  defaultStyle: ShapeStyle;
  onUpdateNode: (id: number, patch: Record<string, unknown>, recordUndo?: boolean) => void;
  onUpdateSelectedStyle: (patch: Partial<ShapeStyle>) => void;
  onUpdateDefaultStyle: (patch: Partial<ShapeStyle>) => void;
  onUpdateDoc: (patch: Record<string, unknown>) => void;
  onSelectIds: (ids: number[]) => void;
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
  onUpdateNode,
  onUpdateSelectedStyle,
  onUpdateDefaultStyle,
  onUpdateDoc,
  onSelectIds,
  onReorder,
  onAlign,
  onConvertToPath,
  onBooleanOp,
  onEditRichText,
}) => {
  const selectedNodes = scene.nodes.filter((n) => scene.selectedIds.includes(n.id));
  const primary = selectedNodes.length === 1 ? selectedNodes[0] : null;
  const activeStyle = primary ? primary.style : selectedNodes[0]?.style ?? defaultStyle;

  const applyStyle = (patch: Partial<ShapeStyle>) => {
    if (selectedNodes.length > 0) {
      onUpdateSelectedStyle(patch);
    } else {
      onUpdateDefaultStyle(patch);
    }
  };

  return (
    <aside className="inspector">
      {/* Multi-selection Align & Boolean tools */}
      {selectedNodes.length > 0 && (
        <div className="panel-section">
          <div className="section-title">
            <span>配置・パス操作 ({selectedNodes.length}件選択)</span>
          </div>
          <div style={{ display: "flex", flexWrap: "wrap", gap: 4, marginBottom: 6 }}>
            <button className="btn" title="最前面へ" onClick={() => onReorder("front")}>
              最前面
            </button>
            <button className="btn" title="最背面へ" onClick={() => onReorder("back")}>
              最背面
            </button>
            {primary && primary.kind !== "richtext" && primary.kind !== "path" && (
              <button className="btn" onClick={onConvertToPath}>
                パスへ変換
              </button>
            )}
          </div>

          {selectedNodes.length >= 2 && (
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

      {/* Document & LaTeX Macro Preamble when no single item dominates */}
      {selectedNodes.length === 0 && (
        <div className="panel-section">
          <div className="section-title">
            <span>キャンバス & LaTeX マクロ設定</span>
          </div>
          <div className="field-grid" style={{ marginBottom: 8 }}>
            <label className="field-label">
              幅 (px)
              <input
                type="number"
                className="input-num"
                value={scene.doc.width}
                onChange={(e) => onUpdateDoc({ width: Number(e.target.value) || 800 })}
              />
            </label>
            <label className="field-label">
              高さ (px)
              <input
                type="number"
                className="input-num"
                value={scene.doc.height}
                onChange={(e) => onUpdateDoc({ height: Number(e.target.value) || 500 })}
              />
            </label>
          </div>

          <div className="field-row">
            <span className="field-label">背景色</span>
            <input
              type="color"
              className="color-swatch"
              value={scene.doc.background}
              onChange={(e) => onUpdateDoc({ background: e.target.value })}
            />
          </div>

          <div className="field-row">
            <span className="field-label">グリッド間隔</span>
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

          <div style={{ marginTop: 8 }}>
            <div className="field-label" style={{ marginBottom: 4 }}>
              カスタム LaTeX マクロ (<code>\newcommand</code>)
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

      {/* Scene Object Tree */}
      <div className="panel-section" style={{ flex: 1 }}>
        <div className="section-title">
          <span>オブジェクト階層 ({scene.nodes.length})</span>
        </div>
        <div className="object-list">
          {[...scene.nodes].reverse().map((node) => {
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
