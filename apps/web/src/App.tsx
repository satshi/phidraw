import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  BBox,
  BezierPoint,
  CustomPart,
  DisplayUnit,
  ExportPrefs,
  GradientStop,
  PathNodeEditMode,
  SceneNode,
  SceneState,
  ShapeStyle,
  ToolId,
} from "./types";
import { PhiDrawWasmClient } from "./wasm/phidrawClient";
import {
  ALT_KEY,
  CjkFontStatus,
  MOD_KEY,
  PX_PER_MM,
  PX_PER_PT,
  SHIFT_KEY,
  clearWebCjkFont,
  exportMyPartsJsonFile,
  exportOutlinedSvgFile,
  exportPngFromSvg,
  exportPublicationPdf,
  getCurrentFileName,
  getNativeFontStatus,
  getPlatformLabel,
  importMyPartsJsonFile,
  isTauriDesktop,
  loadDefaultPreamble,
  loadExportPrefs,
  loadMyParts,
  loadPreferredUnit,
  loadWebCjkFont,
  openSvgFile,
  openSvgFromNativePath,
  pickNativeCjkFont,
  pickWebFontFile,
  resetCurrentFileHandle,
  resetNativeCjkFont,
  saveAutosaveSvg,
  saveDefaultPreamble,
  saveExportPrefs,
  saveMyParts,
  savePreferredUnit,
  saveSvgFile,
  saveWebCjkFont,
  syncWindowState,
} from "./platform/platformBridge";
import { FloatingMathEditor } from "./components/FloatingMathEditor";
import { InspectorPanel } from "./components/InspectorPanel";

const DEFAULT_STYLE: ShapeStyle = {
  fillKind: "none",
  fillColor: "#dbeafe",
  fillColor2: "#3b82f6",
  hatchAngle: 45,
  hatchSpacing: 8,
  gradAngle: 45,
  gradCenterX: 0.5,
  gradCenterY: 0.5,
  gradFocalX: 0.5,
  gradFocalY: 0.5,
  gradRadius: 0.5,
  gradStops: [
    { offset: 0, color: "#dbeafe", opacity: 1 },
    { offset: 1, color: "#3b82f6", opacity: 1 },
  ],
  strokeEnabled: true,
  strokeColor: "#0f172a",
  strokeWidth: 2.0,
  dash: "solid",
  arrowStart: "none",
  arrowMid: "none",
  arrowEnd: "none",
  decoKind: "none",
  decoCount: 6,
  decoAmplitude: 9,
  opacity: 1.0,
};

const TOOLS: { id: ToolId; icon: string; label: string; key: string }[] = [
  { id: "select", icon: "↖", label: "選択", key: "V" },
  { id: "node", icon: "⟡", label: "頂点", key: "N" },
  { id: "pen", icon: "✒", label: "ペン", key: "P" },
  { id: "text", icon: "∑", label: "数式文字", key: "T" },
  { id: "line", icon: "╱", label: "線/矢印", key: "L" },
  { id: "rect", icon: "▭", label: "矩形/壁", key: "R" },
  { id: "ellipse", icon: "◯", label: "円/楕円", key: "E" },
  { id: "arc", icon: "⌔", label: "円弧θ", key: "A" },
  { id: "spring", icon: "⌇", label: "ばね", key: "S" },
  { id: "gluon", icon: "➿", label: "コイル", key: "G" },
  { id: "wave", icon: "〰", label: "波/光子", key: "W" },
];

type DragInteraction =
  | {
      kind: "pan";
      startClientX: number;
      startClientY: number;
      origPanX: number;
      origPanY: number;
    }
  | {
      kind: "move";
      startWorldX: number;
      startWorldY: number;
      moved: boolean;
    }
  | {
      kind: "marquee";
      startX: number;
      startY: number;
      currX: number;
      currY: number;
    }
  | {
      kind: "resize";
      isSingle: boolean;
      singleRotationDeg: number;
      handle: string;
      origMinX: number;
      origMinY: number;
      origMaxX: number;
      origMaxY: number;
    }
  | {
      kind: "rotate";
      cx: number;
      cy: number;
      startAngleDeg: number;
      origSingleRotDeg: number | null;
    }
  | {
      kind: "endpoint";
      nodeId: number;
      which: "p1" | "p2";
      anchorX: number;
      anchorY: number;
    }
  | {
      kind: "bend";
      nodeId: number;
      x1: number;
      y1: number;
      x2: number;
      y2: number;
    }
  | {
      kind: "create";
      nodeId: number;
      tool: ToolId;
      startX: number;
      startY: number;
    }
  | {
      kind: "bezier-handle";
      nodeId: number;
      ptIndex: number;
      part: "anchor" | "in" | "out";
      selectedIndices: number[];
      startLocalX: number;
      startLocalY: number;
      origPoints: BezierPoint[];
      bbox: BBox;
      rotationDeg: number;
    }
  | {
      kind: "bezier-segment";
      nodeId: number;
      segIndex: number;
      t: number;
      startLocalX: number;
      startLocalY: number;
      origPoints: BezierPoint[];
      bbox: BBox;
      rotationDeg: number;
      moved: boolean;
    }
  | {
      kind: "gradient-handle";
      nodeId: number;
      part: "center" | "focal" | "start" | "end" | "radius";
      bbox: BBox;
      rotationDeg: number;
      origStyle: ShapeStyle;
      startU: number;
      startV: number;
    }
  | {
      kind: "pen-drag";
      ptIndex: number;
    };

export const App: React.FC = () => {
  const [client, setClient] = useState<PhiDrawWasmClient | null>(null);
  const [scene, setScene] = useState<SceneState | null>(null);
  const [tool, setTool] = useState<ToolId>("select");
  const [defaultStyle, setDefaultStyle] = useState<ShapeStyle>(DEFAULT_STYLE);
  const [view, setView] = useState({ panX: 48, panY: 36, zoom: 1.0 });
  const [cursorWorld, setCursorWorld] = useState({ x: 0, y: 0 });
  const [fileName, setFileName] = useState("untitled.svg");
  const [isDirty, setIsDirty] = useState(false);
  const [isDragHovering, setIsDragHovering] = useState(false);
  const [displayUnit, setDisplayUnit] = useState<DisplayUnit>(() => loadPreferredUnit());
  const [exportPrefs, setExportPrefs] = useState<ExportPrefs>(() => loadExportPrefs());
  const [savedDefaultPreamble, setSavedDefaultPreamble] = useState<string | null>(() =>
    loadDefaultPreamble()
  );
  const [myParts, setMyParts] = useState<CustomPart[]>([]);
  const [cjkFontStatus, setCjkFontStatus] = useState<CjkFontStatus>({
    hasCjk: false,
    cjkName: null,
    isCustom: false,
  });
  const [statusMsg, setStatusMsg] = useState("PhiDraw WASM エンジン準備完了");

  // Active floating RichText+LaTeX editor
  const [editingTextId, setEditingTextId] = useState<number | null>(null);

  // Active cubic Bezier Pen tool draft points
  const [penDraft, setPenDraft] = useState<BezierPoint[]>([]);

  // Selected Bezier vertex indices in Node ("N") editing mode
  const [selectedVertices, setSelectedVertices] = useState<number[]>([]);

  // Marquee selection overlay
  const [marqueeBox, setMarqueeBox] = useState<{
    x1: number;
    y1: number;
    x2: number;
    y2: number;
  } | null>(null);

  // Live rotation readout badge while dragging the canvas rotation handle
  const [rotateBadge, setRotateBadge] = useState<{
    x: number;
    y: number;
    deg: number;
  } | null>(null);

  const stageRef = useRef<HTMLDivElement | null>(null);
  const svgRef = useRef<SVGSVGElement | null>(null);
  const dragRef = useRef<DragInteraction | null>(null);
  const spaceDownRef = useRef(false);
  const clipboardRef = useRef<SceneNode[]>([]);
  const lastNudgeRef = useRef<{ time: number; idsKey: string }>({ time: 0, idsKey: "" });
  const lastSavedSvgRef = useRef<string | null>(null);

  // Initialize WASM engine & load bundled Latin Modern Math/Roman OTF fonts for real metrics/outlines
  useEffect(() => {
    let mounted = true;
    PhiDrawWasmClient.create()
      .then(async (c) => {
        if (!mounted) return;
        const loadedFonts = await c.loadBundledFonts();
        if (!mounted) return;
        let initialScene = c.getScene();
        const defaultPreamble = loadDefaultPreamble();
        if (defaultPreamble !== null) {
          initialScene = c.dispatch({
            cmd: "update_doc",
            latexPreamble: defaultPreamble,
            recordUndo: false,
          });
        }
        lastSavedSvgRef.current = c.exportSvg(true);
        setClient(c);
        setScene(initialScene);
        setIsDirty(false);
        if (loadedFonts > 0) {
          setStatusMsg(`Computer Modern 数式フォント読込完了 (${loadedFonts}書体)`);
        }
        // Load Japanese outline font status: Native OS discovery on Desktop, IndexedDB on Web
        if (isTauriDesktop()) {
          void getNativeFontStatus().then((st) => {
            if (mounted && st) setCjkFontStatus(st);
          });
        } else {
          void loadWebCjkFont().then((savedFont) => {
            if (!mounted || !savedFont) return;
            if (c.loadFont("cjk", savedFont.bytes)) {
              setCjkFontStatus({
                hasCjk: true,
                cjkName: savedFont.name,
                isCustom: true,
              });
            }
          });
        }
      })
      .catch((err) => {
        console.error(err);
        setStatusMsg(`WASM 初期化エラー: ${String(err)}`);
      });
    return () => {
      mounted = false;
    };
  }, []);

  // Lazily load TeX Gyre Termes (Times) math + text OTFs on demand whenever a document uses Times
  useEffect(() => {
    if (!client || scene?.doc.mathFont !== "times" || client.isTimesFontsLoaded()) return;
    let cancelled = false;
    void client.loadTimesFonts().then((n) => {
      if (!cancelled && n > 0) {
        setScene(client.getScene());
        setStatusMsg(`Times (TeX Gyre Termes) 数式フォント読込完了 (${n}書体)`);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [client, scene?.doc.mathFont]);

  // Auto-save snapshot to localStorage & track exact dirty state against last saved snapshot
  useEffect(() => {
    if (!client || !scene) return;
    const timer = setTimeout(() => {
      const svg = client.exportSvg(true);
      saveAutosaveSvg(svg);
      if (lastSavedSvgRef.current !== null) {
        setIsDirty(svg !== lastSavedSvgRef.current);
      }
    }, 300);
    return () => clearTimeout(timer);
  }, [client, scene]);

  // Sync window title & macOS native close-guard dirty state
  useEffect(() => {
    syncWindowState(fileName, isDirty);
  }, [fileName, isDirty]);

  // Load saved My Parts from native Application Support / localStorage
  useEffect(() => {
    let mounted = true;
    void loadMyParts().then((parts) => {
      if (mounted) {
        setMyParts(parts);
      }
    });
    return () => {
      mounted = false;
    };
  }, []);

  // Lazily load TeX Gyre Termes (Times) math + text OTFs on demand whenever a document uses Times
  useEffect(() => {
    if (!client || scene?.doc.mathFont !== "times" || client.isTimesFontsLoaded()) return;
    let cancelled = false;
    void client.loadTimesFonts().then((n) => {
      if (!cancelled && n > 0) {
        setScene(client.getScene());
        setStatusMsg(`Times (TeX Gyre Termes) 数式フォント読込完了 (${n}書体)`);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [client, scene?.doc.mathFont]);

  // Keep selected Bezier vertex indices valid when tool or selection changes
  const activePathNodeId =
    tool === "node" && scene && scene.selectedIds.length === 1
      ? scene.nodes.find((n) => n.id === scene.selectedIds[0] && n.kind === "path")?.id ?? null
      : null;
  const activePathPointCount =
    activePathNodeId !== null && scene
      ? scene.nodes.find((n) => n.id === activePathNodeId)?.points?.length ?? 0
      : 0;

  useEffect(() => {
    setSelectedVertices([]);
  }, [activePathNodeId, tool]);

  useEffect(() => {
    setSelectedVertices((prev) => {
      const next = prev.filter((i) => i >= 0 && i < activePathPointCount);
      return next.length === prev.length ? prev : next;
    });
  }, [activePathPointCount]);

  // Browser tab unload guard when unsaved changes exist
  useEffect(() => {
    const onBeforeUnload = (e: BeforeUnloadEvent) => {
      if (isDirty) {
        e.preventDefault();
        e.returnValue = "";
      }
    };
    window.addEventListener("beforeunload", onBeforeUnload);
    return () => window.removeEventListener("beforeunload", onBeforeUnload);
  }, [isDirty]);

  const clientToWorld = useCallback(
    (clientX: number, clientY: number) => {
      const rect = stageRef.current?.getBoundingClientRect();
      const lx = clientX - (rect?.left ?? 0);
      const ly = clientY - (rect?.top ?? 0);
      return {
        x: (lx - view.panX) / view.zoom,
        y: (ly - view.panY) / view.zoom,
      };
    },
    [view]
  );

  const worldToStage = useCallback(
    (wx: number, wy: number) => ({
      x: wx * view.zoom + view.panX,
      y: wy * view.zoom + view.panY,
    }),
    [view]
  );

  const fitViewport = useCallback(
    (docW?: number, docH?: number) => {
      const rect = stageRef.current?.getBoundingClientRect();
      if (!rect) return;
      const w = docW ?? scene?.doc.width ?? 880;
      const h = docH ?? scene?.doc.height ?? 520;
      const pad = 56;
      const scale = Math.min((rect.width - pad * 2) / w, (rect.height - pad * 2) / h, 1.5);
      const zoom = Math.max(0.2, Math.round(scale * 100) / 100);
      setView({
        zoom,
        panX: Math.round((rect.width - w * zoom) * 0.5),
        panY: Math.round((rect.height - h * zoom) * 0.5),
      });
    },
    [scene?.doc.width, scene?.doc.height]
  );

  const zoomBy = useCallback((factor: number) => {
    const rect = stageRef.current?.getBoundingClientRect();
    const cx = rect ? rect.width * 0.5 : 440;
    const cy = rect ? rect.height * 0.5 : 300;
    setView((prev) => {
      const nextZoom = Math.min(8.0, Math.max(0.15, prev.zoom * factor));
      const wx = (cx - prev.panX) / prev.zoom;
      const wy = (cy - prev.panY) / prev.zoom;
      return {
        zoom: nextZoom,
        panX: cx - wx * nextZoom,
        panY: cy - wy * nextZoom,
      };
    });
  }, []);

  useEffect(() => {
    if (scene) {
      fitViewport(scene.doc.width, scene.doc.height);
    }
    // Fit once on initial load
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [Boolean(scene)]);

  const commitPenDraft = useCallback(
    (closed: boolean) => {
      if (!client) return;
      if (penDraft.length >= 2) {
        const next = client.dispatch({
          cmd: "add_node",
          recordUndo: true,
          select: true,
          node: {
            kind: "path",
            name: closed ? "閉ベジェ曲線" : "ベジェ曲線",
            points: penDraft,
            closed,
            style: defaultStyle,
          },
        });
        setScene(next);
      }
      setPenDraft([]);
    },
    [client, penDraft, defaultStyle]
  );

  const loadImportedSvg = useCallback(
    (name: string, content: string) => {
      if (!client) return;
      const next = client.importSvg(content);
      if (next.ok) {
        lastSavedSvgRef.current = client.exportSvg(true);
        setScene(next);
        setFileName(name);
        setIsDirty(false);
        setEditingTextId(null);
        setStatusMsg(`${name} を読み込みました`);
        fitViewport(next.doc.width, next.doc.height);
      } else {
        setStatusMsg(`${name} の読み込みに失敗しました`);
      }
    },
    [client, fitViewport]
  );

  // Listen for macOS Tauri native Finder drag-and-drop events
  useEffect(() => {
    if (!client) return;
    const onNativeDrag = (ev: Event) => {
      const ce = ev as CustomEvent<boolean>;
      setIsDragHovering(Boolean(ce.detail));
    };
    const onNativeDrop = (ev: Event) => {
      const ce = ev as CustomEvent<string>;
      const path = ce.detail;
      setIsDragHovering(false);
      if (!path) return;
      void openSvgFromNativePath(path).then((res) => {
        if (res) {
          loadImportedSvg(res.name, res.content);
        }
      });
    };
    window.addEventListener("phidraw-native-drag", onNativeDrag);
    window.addEventListener("phidraw-native-drop", onNativeDrop);
    return () => {
      window.removeEventListener("phidraw-native-drag", onNativeDrag);
      window.removeEventListener("phidraw-native-drop", onNativeDrop);
    };
  }, [client, loadImportedSvg]);

  const handleOpenFile = useCallback(async () => {
    if (!client) return;
    const res = await openSvgFile();
    if (!res) return;
    loadImportedSvg(res.name, res.content);
  }, [client, loadImportedSvg]);

  const handleSaveSvg = useCallback(
    async (includeMeta: boolean, saveAs = false) => {
      if (!client) return;
      const svg = client.exportSvg({
        includeMetadata: includeMeta,
        physicalMm: !includeMeta,
      });
      const suggested = includeMeta
        ? fileName
        : fileName.replace(/\.svg$/i, "") + ".plain.svg";
      const savedName = await saveSvgFile(svg, { saveAs, suggestedName: suggested });
      if (savedName) {
        if (includeMeta) {
          setFileName(savedName);
          lastSavedSvgRef.current = svg;
          setIsDirty(false);
        }
        setStatusMsg(
          includeMeta
            ? `${savedName} を保存しました（数式・部品再編集対応 SVG）`
            : `${savedName} をプレーン SVG として書き出しました`
        );
      }
    },
    [client, fileName]
  );

  const handleExportPdf = useCallback(async () => {
    if (!client) return;
    if (scene?.doc.mathFont === "times" && !client.isTimesFontsLoaded()) {
      await client.loadTimesFonts();
    }
    const cropMarginPx = exportPrefs.autoCrop
      ? exportPrefs.cropMarginPt * PX_PER_PT
      : null;
    const roundtripSvg = client.exportSvg(true);
    const saved = await exportPublicationPdf(roundtripSvg, cropMarginPx, () =>
      client.exportPdfBase64({ cropMarginPx, ptPerPx: 0.75 })
    );
    if (saved) {
      setStatusMsg(
        exportPrefs.autoCrop
          ? `${saved} を自動クロップ・アウトラインPDFとして書き出しました（LaTeX 1:1 物理サイズ）`
          : `${saved} をアウトラインPDFとして書き出しました`
      );
    }
  }, [client, exportPrefs, scene?.doc.mathFont]);

  const handleExportOutlinedSvg = useCallback(async () => {
    if (!client) return;
    if (scene?.doc.mathFont === "times" && !client.isTimesFontsLoaded()) {
      await client.loadTimesFonts();
    }
    const cropMarginPx = exportPrefs.autoCrop
      ? exportPrefs.cropMarginPt * PX_PER_PT
      : null;
    const roundtripSvg = client.exportSvg(true);
    const saved = await exportOutlinedSvgFile(roundtripSvg, cropMarginPx, true, () =>
      client.exportSvg({
        includeMetadata: false,
        outlineText: true,
        cropMarginPx,
        physicalMm: true,
      })
    );
    if (saved) {
      setStatusMsg(`${saved} をアウトラインSVG（mm物理寸法）として書き出しました`);
    }
  }, [client, exportPrefs, scene?.doc.mathFont]);

  const handleFitCanvasToContent = useCallback(
    (marginPx: number) => {
      if (!client) return;
      const next = client.fitCanvasToContent(marginPx, false);
      setScene(next);
      fitViewport(next.doc.width, next.doc.height);
      setStatusMsg(
        `図形に合わせてキャンバスを ${(next.doc.width / PX_PER_MM).toFixed(1)} × ${(next.doc.height / PX_PER_MM).toFixed(1)} mm にトリミングしました`
      );
    },
    [client, fitViewport]
  );

  // Global keyboard shortcuts
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.code === "Space") {
        spaceDownRef.current = true;
      }
      const tag = (e.target as HTMLElement)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
        return;
      }
      if (!client || !scene) return;

      const mod = e.metaKey || e.ctrlKey;
      const lower = e.key.toLowerCase();
      if (mod && lower === "z") {
        e.preventDefault();
        setScene(e.shiftKey ? client.redo() : client.undo());
        return;
      }
      if (mod && lower === "y") {
        e.preventDefault();
        setScene(client.redo());
        return;
      }
      if (mod && lower === "s") {
        e.preventDefault();
        void handleSaveSvg(true, e.shiftKey);
        return;
      }
      if (mod && lower === "o") {
        e.preventDefault();
        void handleOpenFile();
        return;
      }
      if (mod && lower === "a") {
        e.preventDefault();
        if (tool === "node" && activePathNodeId !== null && activePathPointCount > 0) {
          setSelectedVertices(Array.from({ length: activePathPointCount }, (_, i) => i));
          setStatusMsg(`パスの全頂点 (${activePathPointCount}個) を選択しました`);
          return;
        }
        setScene(client.selectAll());
        setStatusMsg(
          scene.activeGroupId !== null
            ? "グループ内のすべてのオブジェクトを選択しました"
            : "すべてのオブジェクトを選択しました"
        );
        return;
      }
      if (mod && lower === "g") {
        e.preventDefault();
        if (e.shiftKey) {
          setScene(client.ungroupSelected());
          setStatusMsg("グループ化を解除しました");
        } else {
          setScene(client.groupSelected());
          setStatusMsg("選択オブジェクトをグループ化しました");
        }
        return;
      }
      if (mod && e.key === "0") {
        e.preventDefault();
        fitViewport();
        return;
      }
      if (mod && (e.key === "=" || e.key === "+")) {
        e.preventDefault();
        zoomBy(1.25);
        return;
      }
      if (mod && e.key === "-") {
        e.preventDefault();
        zoomBy(0.8);
        return;
      }
      if (mod && lower === "d") {
        e.preventDefault();
        setScene(client.duplicateSelected(18, 18, false));
        return;
      }
      if (mod && lower === "c") {
        const copied = scene.nodes.filter((n) => scene.selectedIds.includes(n.id));
        if (copied.length > 0) {
          e.preventDefault();
          clipboardRef.current = JSON.parse(JSON.stringify(copied)) as SceneNode[];
          setStatusMsg(`${copied.length}件のオブジェクトをコピーしました`);
        }
        return;
      }
      if (mod && lower === "v") {
        if (clipboardRef.current.length > 0) {
          e.preventDefault();
          const cleaned = clipboardRef.current.map((item) => {
            const clone = JSON.parse(JSON.stringify(item)) as Record<string, unknown>;
            delete clone.id;
            delete clone.render;
            return clone;
          });
          const latest = client.pasteNodes(cleaned, 20, 20);
          setScene(latest);
          setStatusMsg(`${latest.selectedIds.length}件のオブジェクトを貼り付けました`);
        }
        return;
      }

      // Arrow-key precision nudging (1px, or 10px with Shift) with Undo coalescing
      if (
        !mod &&
        (e.key === "ArrowUp" ||
          e.key === "ArrowDown" ||
          e.key === "ArrowLeft" ||
          e.key === "ArrowRight")
      ) {
        if (tool === "node" && activePathNodeId !== null && selectedVertices.length > 0) {
          const target = scene.nodes.find((n) => n.id === activePathNodeId);
          if (target?.points && !target.locked) {
            e.preventDefault();
            const step = e.shiftKey ? 10 : 1;
            const dx = e.key === "ArrowLeft" ? -step : e.key === "ArrowRight" ? step : 0;
            const dy = e.key === "ArrowUp" ? -step : e.key === "ArrowDown" ? step : 0;
            const now = Date.now();
            const idsKey = `v:${activePathNodeId}:${selectedVertices.join(",")}`;
            const recordUndo =
              now - lastNudgeRef.current.time > 450 || lastNudgeRef.current.idsKey !== idsKey;
            lastNudgeRef.current = { time: now, idsKey };
            const pts = target.points.map((p, idx) =>
              selectedVertices.includes(idx)
                ? {
                    ...p,
                    x: p.x + dx,
                    y: p.y + dy,
                    inX: p.inX + dx,
                    inY: p.inY + dy,
                    outX: p.outX + dx,
                    outY: p.outY + dy,
                  }
                : p
            );
            setScene(
              client.dispatch({
                cmd: "update_node",
                id: activePathNodeId,
                patch: { points: pts },
                recordUndo,
              })
            );
          }
          return;
        }
        if (scene.selectedIds.length > 0) {
          e.preventDefault();
          const step = e.shiftKey ? 10 : 1;
          const dx = e.key === "ArrowLeft" ? -step : e.key === "ArrowRight" ? step : 0;
          const dy = e.key === "ArrowUp" ? -step : e.key === "ArrowDown" ? step : 0;
          const now = Date.now();
          const idsKey = scene.selectedIds.join(",");
          const recordUndo =
            now - lastNudgeRef.current.time > 450 || lastNudgeRef.current.idsKey !== idsKey;
          lastNudgeRef.current = { time: now, idsKey };
          setScene(
            client.dispatch({
              cmd: "translate_selected",
              dx,
              dy,
              recordUndo,
            })
          );
        }
        return;
      }

      if (e.key === "Escape" || e.key === "Enter") {
        if (tool === "pen" && penDraft.length > 0) {
          e.preventDefault();
          commitPenDraft(false);
          return;
        }
        if (e.key === "Enter" && !mod) {
          const sel = scene.nodes.filter((n) => scene.selectedIds.includes(n.id));
          if (sel.length === 1 && sel[0].kind === "richtext") {
            e.preventDefault();
            setEditingTextId(sel[0].id);
            return;
          }
        }
        if (e.key === "Escape") {
          setEditingTextId(null);
          if (tool === "node" && selectedVertices.length > 0) {
            setSelectedVertices([]);
            return;
          }
          if (tool === "node") {
            setTool("select");
            return;
          }
          if (scene.selectedIds.length > 0) {
            setScene(client.select([]));
          } else if (scene.activeGroupId !== null) {
            setScene(client.exitGroup(false));
            setStatusMsg("グループ編集を終了しました");
          }
        }
        return;
      }

      if (e.key === "Backspace" || e.key === "Delete") {
        if (tool === "node" && activePathNodeId !== null && selectedVertices.length > 0) {
          e.preventDefault();
          const next = client.deletePathNodes(activePathNodeId, selectedVertices);
          setScene(next);
          setSelectedVertices([]);
          setStatusMsg("選択したベジエ頂点を削除しました");
          return;
        }
        if (scene.selectedIds.length > 0) {
          e.preventDefault();
          setScene(client.dispatch({ cmd: "delete_selected" }));
        }
        return;
      }

      if (!mod) {
        const k = e.key.toUpperCase();
        const found = TOOLS.find((t) => t.key === k);
        if (found) {
          if (tool === "pen" && penDraft.length >= 2) {
            commitPenDraft(false);
          }
          setTool(found.id);
        }
      }
    };

    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code === "Space") {
        spaceDownRef.current = false;
      }
    };

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
    };
  }, [
    client,
    scene,
    tool,
    penDraft,
    activePathNodeId,
    activePathPointCount,
    selectedVertices,
    commitPenDraft,
    handleSaveSvg,
    handleOpenFile,
    fitViewport,
    zoomBy,
  ]);

  const handleWheel = (e: React.WheelEvent) => {
    e.preventDefault();
    if (e.ctrlKey || e.metaKey) {
      const rect = stageRef.current?.getBoundingClientRect();
      const mx = e.clientX - (rect?.left ?? 0);
      const my = e.clientY - (rect?.top ?? 0);
      const factor = Math.exp(-e.deltaY * 0.0022);
      setView((prev) => {
        const nextZoom = Math.min(8.0, Math.max(0.15, prev.zoom * factor));
        const wx = (mx - prev.panX) / prev.zoom;
        const wy = (my - prev.panY) / prev.zoom;
        return {
          zoom: nextZoom,
          panX: mx - wx * nextZoom,
          panY: my - wy * nextZoom,
        };
      });
    } else {
      setView((prev) => ({
        ...prev,
        panX: prev.panX - e.deltaX,
        panY: prev.panY - e.deltaY,
      }));
    }
  };

  const selectedNodes = useMemo(
    () => (scene ? scene.nodes.filter((n) => scene.selectedIds.includes(n.id)) : []),
    [scene]
  );
  const singleSelected = selectedNodes.length === 1 ? selectedNodes[0] : null;
  const editingTextNode = useMemo(
    () => scene?.nodes.find((n) => n.id === editingTextId && n.kind === "richtext") ?? null,
    [scene, editingTextId]
  );

  const onStagePointerDown = (e: React.PointerEvent<SVGSVGElement>) => {
    if (!client || !scene) return;
    (e.currentTarget as Element).setPointerCapture(e.pointerId);

    if (e.button === 1 || spaceDownRef.current) {
      dragRef.current = {
        kind: "pan",
        startClientX: e.clientX,
        startClientY: e.clientY,
        origPanX: view.panX,
        origPanY: view.panY,
      };
      return;
    }

    if (e.button !== 0) return;
    setEditingTextId(null);

    const rawW = clientToWorld(e.clientX, e.clientY);

    // Cubic Bezier Pen Tool
    if (tool === "pen") {
      const snapped = client.snapPoint(rawW.x, rawW.y, [], 9 / view.zoom);
      if (penDraft.length >= 3) {
        const first = penDraft[0];
        const distFirst = Math.hypot(snapped.x - first.x, snapped.y - first.y);
        if (distFirst <= 10 / view.zoom) {
          commitPenDraft(true);
          return;
        }
      }
      const pt: BezierPoint = {
        x: snapped.x,
        y: snapped.y,
        inX: snapped.x,
        inY: snapped.y,
        outX: snapped.x,
        outY: snapped.y,
        mode: "symmetric",
      };
      const nextIdx = penDraft.length;
      setPenDraft((prev) => [...prev, pt]);
      dragRef.current = { kind: "pen-drag", ptIndex: nextIdx };
      return;
    }

    // Text + LaTeX Math placement tool
    if (tool === "text") {
      const snapped = client.snapPoint(rawW.x, rawW.y, [], 9 / view.zoom);
      const next = client.dispatch({
        cmd: "add_node",
        recordUndo: true,
        select: true,
        node: {
          kind: "richtext",
          name: "数式ラベル",
          x: snapped.x,
          y: snapped.y,
          source: "$\\phi(x)$",
          fontSize: 19,
          color: defaultStyle.strokeColor,
        },
      });
      client.clearGuides();
      setScene(next);
      const createdId = next.selectedIds[0];
      if (createdId) {
        setEditingTextId(createdId);
      }
      setTool("select");
      return;
    }

    // Shape / Physics Primitive Creation Tools
    if (
      tool === "line" ||
      tool === "rect" ||
      tool === "ellipse" ||
      tool === "arc" ||
      tool === "spring" ||
      tool === "gluon" ||
      tool === "wave"
    ) {
      const snapped = client.snapPoint(rawW.x, rawW.y, [], 9 / view.zoom);
      const sx = snapped.x;
      const sy = snapped.y;

      let nodeSpec: Record<string, unknown>;
      const lineStyle: ShapeStyle =
        tool === "line" &&
        defaultStyle.arrowStart === "none" &&
        defaultStyle.arrowMid === "none" &&
        defaultStyle.arrowEnd === "none"
          ? { ...defaultStyle, arrowEnd: "stealth" }
          : defaultStyle;

      switch (tool) {
        case "rect":
          nodeSpec = { kind: "rect", x: sx, y: sy, w: 2, h: 2, rx: 0, style: defaultStyle };
          break;
        case "ellipse":
          nodeSpec = { kind: "ellipse", cx: sx, cy: sy, rx: 2, ry: 2, style: defaultStyle };
          break;
        case "arc":
          nodeSpec = {
            kind: "arc",
            cx: sx,
            cy: sy,
            r: 24,
            startDeg: -50,
            endDeg: 0,
            arcMode: "open",
            style: defaultStyle,
          };
          break;
        case "spring":
          nodeSpec = {
            kind: "spring",
            name: "Spring",
            x1: sx,
            y1: sy,
            x2: sx + 4,
            y2: sy,
            coils: 7,
            amplitude: 14,
            lead: 14,
            helical: false,
            curve: 0,
            style: defaultStyle,
          };
          break;
        case "gluon":
          nodeSpec = {
            kind: "spring",
            name: "Gluon Coil",
            x1: sx,
            y1: sy,
            x2: sx + 4,
            y2: sy,
            coils: 6,
            amplitude: 13,
            lead: 6,
            helical: true,
            curve: 0,
            style: defaultStyle,
          };
          break;
        case "wave":
          nodeSpec = {
            kind: "wave",
            name: "Wave / Photon",
            x1: sx,
            y1: sy,
            x2: sx + 4,
            y2: sy,
            wavelengths: 4.5,
            amplitude: 10,
            curve: 0,
            style: defaultStyle,
          };
          break;
        default:
          nodeSpec = {
            kind: "line",
            name: "Vector / Line",
            x1: sx,
            y1: sy,
            x2: sx + 2,
            y2: sy,
            style: lineStyle,
          };
          break;
      }

      const next = client.dispatch({
        cmd: "add_node",
        recordUndo: true,
        select: true,
        node: nodeSpec,
      });
      setScene(next);
      const id = next.selectedIds[0];
      if (id) {
        dragRef.current = { kind: "create", nodeId: id, tool, startX: sx, startY: sy };
      }
      return;
    }

    // Select or Node tool: hit test canvas objects
    const hitId = client.hitTest(rawW.x, rawW.y, 7 / view.zoom);
    if (hitId !== null) {
      const hitNode = scene.nodes.find((n) => n.id === hitId);
      const isOutsideActiveGroup =
        scene.activeGroupId !== null &&
        hitNode !== undefined &&
        !hitNode.groupPath.includes(scene.activeGroupId);

      let latestScene = scene;
      if (e.shiftKey && !isOutsideActiveGroup) {
        const unitIds = getSelectionUnitIds(scene, hitId);
        const alreadyAll = unitIds.every((id) => scene.selectedIds.includes(id));
        const nextSel = alreadyAll
          ? scene.selectedIds.filter((i) => !unitIds.includes(i))
          : [...scene.selectedIds, ...unitIds.filter((i) => !scene.selectedIds.includes(i))];
        latestScene = client.select(nextSel);
      } else if (isOutsideActiveGroup || !scene.selectedIds.includes(hitId)) {
        latestScene = client.select([hitId], {
          expandGroups: true,
          exitGroupIfOutside: true,
        });
      }

      if (e.altKey && latestScene.selectedIds.length > 0) {
        // Option/Alt + Drag: duplicate selection in place and drag the copy
        latestScene = client.duplicateSelected(0, 0, true);
        setScene(latestScene);
        setStatusMsg("オブジェクトを複製移動中...");
        dragRef.current = {
          kind: "move",
          startWorldX: rawW.x,
          startWorldY: rawW.y,
          moved: true,
        };
      } else {
        setScene(latestScene);
        dragRef.current = {
          kind: "move",
          startWorldX: rawW.x,
          startWorldY: rawW.y,
          moved: false,
        };
      }
    } else {
      if (!e.shiftKey) {
        if (scene.activeGroupId !== null) {
          const groupBbox = computeGroupBBox(scene, scene.activeGroupId);
          const outsideGroup =
            !groupBbox ||
            rawW.x < groupBbox.minX - 18 / view.zoom ||
            rawW.x > groupBbox.maxX + 18 / view.zoom ||
            rawW.y < groupBbox.minY - 18 / view.zoom ||
            rawW.y > groupBbox.maxY + 18 / view.zoom;
          if (outsideGroup) {
            const exited = client.exitGroup(true);
            setScene(client.select([]));
            if (exited.activeGroupId === null) {
              setStatusMsg("グループ編集を終了しました");
            }
          } else if (scene.selectedIds.length > 0) {
            setScene(client.select([]));
          }
        } else if (scene.selectedIds.length > 0) {
          setScene(client.select([]));
        }
      }
      dragRef.current = {
        kind: "marquee",
        startX: rawW.x,
        startY: rawW.y,
        currX: rawW.x,
        currY: rawW.y,
      };
      setMarqueeBox({ x1: rawW.x, y1: rawW.y, x2: rawW.x, y2: rawW.y });
    }
  };

  const onStagePointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    const rawW = clientToWorld(e.clientX, e.clientY);
    setCursorWorld(rawW);

    const drag = dragRef.current;
    if (!drag || !client || !scene) return;

    if (drag.kind === "pan") {
      setView((prev) => ({
        ...prev,
        panX: drag.origPanX + (e.clientX - drag.startClientX),
        panY: drag.origPanY + (e.clientY - drag.startClientY),
      }));
      return;
    }

    if (drag.kind === "marquee") {
      drag.currX = rawW.x;
      drag.currY = rawW.y;
      setMarqueeBox({
        x1: drag.startX,
        y1: drag.startY,
        x2: rawW.x,
        y2: rawW.y,
      });
      return;
    }

    if (drag.kind === "move") {
      const rawDx = rawW.x - drag.startWorldX;
      const rawDy = rawW.y - drag.startWorldY;
      if (!drag.moved) {
        if (Math.hypot(rawDx, rawDy) < 1.0 / view.zoom) {
          return;
        }
        client.beginTransaction();
        drag.moved = true;
      }
      let lockX = false;
      let lockY = false;
      if (e.shiftKey) {
        if (Math.abs(rawDx) >= Math.abs(rawDy)) {
          lockY = true;
        } else {
          lockX = true;
        }
      }
      setScene(
        client.moveSelectedFromBaseline(
          rawDx,
          rawDy,
          8 / view.zoom,
          lockX,
          lockY,
          false
        )
      );
      return;
    }

    if (drag.kind === "endpoint") {
      let ex = rawW.x;
      let ey = rawW.y;
      if (e.shiftKey) {
        const dx = ex - drag.anchorX;
        const dy = ey - drag.anchorY;
        const dist = Math.hypot(dx, dy);
        const step = Math.PI / 12; // 15 deg increments
        const ang = Math.round(Math.atan2(dy, dx) / step) * step;
        ex = drag.anchorX + dist * Math.cos(ang);
        ey = drag.anchorY + dist * Math.sin(ang);
      } else {
        const snapped = client.snapPoint(rawW.x, rawW.y, [drag.nodeId], 9 / view.zoom);
        ex = snapped.x;
        ey = snapped.y;
      }
      const patch =
        drag.which === "p1" ? { x1: ex, y1: ey } : { x2: ex, y2: ey };
      setScene(
        client.dispatch({
          cmd: "update_node",
          id: drag.nodeId,
          patch,
          recordUndo: false,
        })
      );
      return;
    }

    if (drag.kind === "bend") {
      const mx = (drag.x1 + drag.x2) * 0.5;
      const my = (drag.y1 + drag.y2) * 0.5;
      const dx = drag.x2 - drag.x1;
      const dy = drag.y2 - drag.y1;
      const len = Math.hypot(dx, dy);
      if (len > 1e-3) {
        const nx = -dy / len;
        const ny = dx / len;
        let curve = (rawW.x - mx) * nx + (rawW.y - my) * ny;
        if (!e.altKey && Math.abs(curve) < 5 / view.zoom) {
          curve = 0;
        } else if (e.shiftKey) {
          curve = Math.round(curve / 10) * 10;
        } else {
          curve = Math.round(curve * 10) / 10;
        }
        curve = Math.max(-400, Math.min(400, curve));
        setScene(
          client.dispatch({
            cmd: "update_node",
            id: drag.nodeId,
            patch: { curve },
            recordUndo: false,
          })
        );
      }
      return;
    }

    if (drag.kind === "resize") {
      let px = rawW.x;
      let py = rawW.y;
      const isRotatedSingle = drag.isSingle && Math.abs(drag.singleRotationDeg) > 0.01;
      if (isRotatedSingle) {
        // Project cursor into the node's local unrotated frame
        const ocx = (drag.origMinX + drag.origMaxX) * 0.5;
        const ocy = (drag.origMinY + drag.origMaxY) * 0.5;
        const rad = (-drag.singleRotationDeg * Math.PI) / 180;
        const dx = rawW.x - ocx;
        const dy = rawW.y - ocy;
        px = ocx + dx * Math.cos(rad) - dy * Math.sin(rad);
        py = ocy + dx * Math.sin(rad) + dy * Math.cos(rad);
      } else {
        const snapped = client.snapPoint(rawW.x, rawW.y, scene.selectedIds, 8 / view.zoom);
        px = snapped.x;
        py = snapped.y;
      }

      let minX = drag.origMinX;
      let minY = drag.origMinY;
      let maxX = drag.origMaxX;
      let maxY = drag.origMaxY;
      if (drag.handle.includes("w")) minX = Math.min(px, maxX - 4);
      if (drag.handle.includes("e")) maxX = Math.max(px, minX + 4);
      if (drag.handle.includes("n")) minY = Math.min(py, maxY - 4);
      if (drag.handle.includes("s")) maxY = Math.max(py, minY + 4);

      // Shift on corner handles preserves original aspect ratio
      const isCorner = drag.handle.length === 2;
      if (e.shiftKey && isCorner) {
        const origW = Math.max(2, drag.origMaxX - drag.origMinX);
        const origH = Math.max(2, drag.origMaxY - drag.origMinY);
        const curW = Math.max(4, maxX - minX);
        const curH = Math.max(4, maxY - minY);
        const scale = Math.max(curW / origW, curH / origH);
        const newW = origW * scale;
        const newH = origH * scale;
        if (drag.handle.includes("w")) {
          minX = drag.origMaxX - newW;
        } else {
          maxX = drag.origMinX + newW;
        }
        if (drag.handle.includes("n")) {
          minY = drag.origMaxY - newH;
        } else {
          maxY = drag.origMinY + newH;
        }
      }

      setScene(
        client.scaleSelectedFromBaseline(
          drag.origMinX,
          drag.origMinY,
          drag.origMaxX,
          drag.origMaxY,
          minX,
          minY,
          maxX - minX,
          maxY - minY
        )
      );
      return;
    }

    if (drag.kind === "rotate") {
      const curAngleDeg =
        (Math.atan2(rawW.y - drag.cy, rawW.x - drag.cx) * 180) / Math.PI;
      let deltaDeg = curAngleDeg - drag.startAngleDeg;
      let displayDeg = deltaDeg;
      if (drag.origSingleRotDeg !== null) {
        let finalDeg = drag.origSingleRotDeg + deltaDeg;
        if (e.shiftKey) {
          finalDeg = Math.round(finalDeg / 15) * 15;
          deltaDeg = finalDeg - drag.origSingleRotDeg;
        }
        displayDeg = normalizeAngleDeg(finalDeg);
      } else {
        if (e.shiftKey) {
          deltaDeg = Math.round(deltaDeg / 15) * 15;
        }
        displayDeg = normalizeAngleDeg(deltaDeg);
      }
      setRotateBadge({ x: rawW.x, y: rawW.y, deg: displayDeg });
      setScene(client.rotateSelectedFromBaseline(deltaDeg, drag.cx, drag.cy));
      return;
    }

    if (drag.kind === "create") {
      const snapped = client.snapPoint(rawW.x, rawW.y, [drag.nodeId], 9 / view.zoom);
      let ex = snapped.x;
      let ey = snapped.y;

      if (e.shiftKey) {
        if (
          drag.tool === "line" ||
          drag.tool === "spring" ||
          drag.tool === "gluon" ||
          drag.tool === "wave"
        ) {
          const dx = ex - drag.startX;
          const dy = ey - drag.startY;
          const dist = Math.hypot(dx, dy);
          const step = Math.PI / 12; // 15 deg increments
          const ang = Math.round(Math.atan2(dy, dx) / step) * step;
          ex = drag.startX + dist * Math.cos(ang);
          ey = drag.startY + dist * Math.sin(ang);
        } else if (drag.tool === "rect" || drag.tool === "ellipse") {
          const side = Math.max(Math.abs(ex - drag.startX), Math.abs(ey - drag.startY));
          ex = drag.startX + Math.sign(ex - drag.startX || 1) * side;
          ey = drag.startY + Math.sign(ey - drag.startY || 1) * side;
        }
      }

      let patch: Record<string, unknown> = {};
      switch (drag.tool) {
        case "rect":
          patch = {
            x: Math.min(drag.startX, ex),
            y: Math.min(drag.startY, ey),
            w: Math.max(2, Math.abs(ex - drag.startX)),
            h: Math.max(2, Math.abs(ey - drag.startY)),
          };
          break;
        case "ellipse":
          patch = {
            cx: (drag.startX + ex) * 0.5,
            cy: (drag.startY + ey) * 0.5,
            rx: Math.max(2, Math.abs(ex - drag.startX) * 0.5),
            ry: Math.max(2, Math.abs(ey - drag.startY) * 0.5),
          };
          break;
        case "arc": {
          const r = Math.max(8, Math.hypot(ex - drag.startX, ey - drag.startY));
          const endDeg = (Math.atan2(ey - drag.startY, ex - drag.startX) * 180) / Math.PI;
          patch = { r, startDeg: endDeg - 55, endDeg };
          break;
        }
        default:
          patch = { x2: ex, y2: ey };
          break;
      }

      setScene(
        client.dispatch({
          cmd: "update_node",
          id: drag.nodeId,
          patch,
          recordUndo: false,
        })
      );
      return;
    }

    if (drag.kind === "bezier-handle") {
      const local = worldToNodeLocal(rawW.x, rawW.y, drag.bbox, drag.rotationDeg);
      const pts = drag.origPoints.map((p) => ({ ...p }));
      const pt = pts[drag.ptIndex];
      if (!pt) return;

      if (drag.part === "anchor") {
        let dx = local.x - drag.startLocalX;
        let dy = local.y - drag.startLocalY;
        if (Math.abs(drag.rotationDeg) < 0.01 && !e.altKey) {
          const snapped = client.snapPoint(
            pt.x + dx,
            pt.y + dy,
            [drag.nodeId],
            8 / view.zoom
          );
          dx = snapped.x - pt.x;
          dy = snapped.y - pt.y;
        }
        if (e.shiftKey) {
          if (Math.abs(dx) >= Math.abs(dy)) dy = 0;
          else dx = 0;
        }
        const indices = drag.selectedIndices.includes(drag.ptIndex)
          ? drag.selectedIndices
          : [drag.ptIndex];
        for (const i of indices) {
          const p = pts[i];
          if (!p) continue;
          p.x += dx;
          p.y += dy;
          p.inX += dx;
          p.inY += dy;
          p.outX += dx;
          p.outY += dy;
        }
      } else {
        let hx = local.x;
        let hy = local.y;
        if (e.shiftKey) {
          const ddx = hx - pt.x;
          const ddy = hy - pt.y;
          const dist = Math.hypot(ddx, ddy);
          const step = Math.PI / 12; // 15 deg
          const ang = Math.round(Math.atan2(ddy, ddx) / step) * step;
          hx = pt.x + dist * Math.cos(ang);
          hy = pt.y + dist * Math.sin(ang);
        }
        if (e.altKey) {
          // Inkscape/Illustrator convention: Option/Alt breaks handle symmetry into independent cusp corner
          pt.mode = "corner";
        }
        if (drag.part === "out") {
          pt.outX = hx;
          pt.outY = hy;
          if (pt.mode === "symmetric") {
            pt.inX = 2 * pt.x - hx;
            pt.inY = 2 * pt.y - hy;
          } else if (pt.mode === "smooth") {
            const inLen = Math.hypot(pt.inX - pt.x, pt.inY - pt.y);
            const ang = Math.atan2(pt.y - hy, pt.x - hx);
            pt.inX = pt.x + inLen * Math.cos(ang);
            pt.inY = pt.y + inLen * Math.sin(ang);
          }
        } else {
          pt.inX = hx;
          pt.inY = hy;
          if (pt.mode === "symmetric") {
            pt.outX = 2 * pt.x - hx;
            pt.outY = 2 * pt.y - hy;
          } else if (pt.mode === "smooth") {
            const outLen = Math.hypot(pt.outX - pt.x, pt.outY - pt.y);
            const ang = Math.atan2(pt.y - hy, pt.x - hx);
            pt.outX = pt.x + outLen * Math.cos(ang);
            pt.outY = pt.y + outLen * Math.sin(ang);
          }
        }
      }

      setScene(
        client.dispatch({
          cmd: "update_node",
          id: drag.nodeId,
          patch: { points: pts },
          recordUndo: false,
        })
      );
      return;
    }

    if (drag.kind === "bezier-segment") {
      const local = worldToNodeLocal(rawW.x, rawW.y, drag.bbox, drag.rotationDeg);
      const dx = local.x - drag.startLocalX;
      const dy = local.y - drag.startLocalY;
      if (!drag.moved) {
        if (Math.hypot(dx, dy) < 2.0 / view.zoom) return;
        client.beginTransaction();
        drag.moved = true;
      }
      const pts = drag.origPoints.map((p) => ({ ...p }));
      const n = pts.length;
      const i0 = drag.segIndex;
      const i1 = (drag.segIndex + 1) % n;
      const p0 = pts[i0];
      const p1 = pts[i1];
      if (!p0 || !p1) return;

      const t = Math.max(0.15, Math.min(0.85, drag.t));
      const mt = 1 - t;
      const denom = 3 * mt * t * (mt * mt + t * t);
      const k = denom > 1e-4 ? 1 / denom : 2.667;
      const w0 = mt * k;
      const w1 = t * k;

      p0.outX += dx * w0;
      p0.outY += dy * w0;
      p1.inX += dx * w1;
      p1.inY += dy * w1;

      if (p0.mode === "symmetric") {
        p0.inX = 2 * p0.x - p0.outX;
        p0.inY = 2 * p0.y - p0.outY;
      } else if (p0.mode === "smooth") {
        const len = Math.hypot(p0.inX - p0.x, p0.inY - p0.y);
        const ang = Math.atan2(p0.y - p0.outY, p0.x - p0.outX);
        p0.inX = p0.x + len * Math.cos(ang);
        p0.inY = p0.y + len * Math.sin(ang);
      }
      if (p1.mode === "symmetric") {
        p1.outX = 2 * p1.x - p1.inX;
        p1.outY = 2 * p1.y - p1.inY;
      } else if (p1.mode === "smooth") {
        const len = Math.hypot(p1.outX - p1.x, p1.outY - p1.y);
        const ang = Math.atan2(p1.y - p1.inY, p1.x - p1.inX);
        p1.outX = p1.x + len * Math.cos(ang);
        p1.outY = p1.y + len * Math.sin(ang);
      }

      setScene(
        client.dispatch({
          cmd: "update_node",
          id: drag.nodeId,
          patch: { points: pts },
          recordUndo: false,
        })
      );
      return;
    }

    if (drag.kind === "gradient-handle") {
      const local = worldToNodeLocal(rawW.x, rawW.y, drag.bbox, drag.rotationDeg);
      const bw = Math.max(1, drag.bbox.maxX - drag.bbox.minX);
      const bh = Math.max(1, drag.bbox.maxY - drag.bbox.minY);
      const u = Math.max(-0.5, Math.min(1.5, (local.x - drag.bbox.minX) / bw));
      const v = Math.max(-0.5, Math.min(1.5, (local.y - drag.bbox.minY) / bh));
      const orig = drag.origStyle;
      const patch: Partial<ShapeStyle> = {};

      if (drag.part === "center") {
        const du = u - drag.startU;
        const dv = v - drag.startV;
        patch.gradCenterX =
          Math.round(Math.max(-0.5, Math.min(1.5, orig.gradCenterX + du)) * 1000) / 1000;
        patch.gradCenterY =
          Math.round(Math.max(-0.5, Math.min(1.5, orig.gradCenterY + dv)) * 1000) / 1000;
        if (orig.fillKind === "radial" && !e.altKey) {
          patch.gradFocalX =
            Math.round(Math.max(-0.5, Math.min(1.5, orig.gradFocalX + du)) * 1000) / 1000;
          patch.gradFocalY =
            Math.round(Math.max(-0.5, Math.min(1.5, orig.gradFocalY + dv)) * 1000) / 1000;
        }
      } else if (drag.part === "focal") {
        patch.gradFocalX = Math.round(u * 1000) / 1000;
        patch.gradFocalY = Math.round(v * 1000) / 1000;
      } else if (drag.part === "radius") {
        const dist = Math.hypot(u - orig.gradCenterX, v - orig.gradCenterY);
        patch.gradRadius = Math.round(Math.max(0.05, Math.min(2.0, dist)) * 1000) / 1000;
      } else if (drag.part === "end" || drag.part === "start") {
        const ddx = drag.part === "end" ? u - orig.gradCenterX : orig.gradCenterX - u;
        const ddy = drag.part === "end" ? v - orig.gradCenterY : orig.gradCenterY - v;
        let deg = ((Math.atan2(ddy, ddx) * 180) / Math.PI + 360) % 360;
        if (e.shiftKey) {
          deg = (Math.round(deg / 15) * 15) % 360;
        }
        const radius = Math.max(0.05, Math.min(2.0, Math.hypot(ddx, ddy)));
        patch.gradAngle = Math.round(deg * 10) / 10;
        patch.gradRadius = Math.round(radius * 1000) / 1000;
      }

      setScene(
        client.dispatch({
          cmd: "update_selected_style",
          style: patch,
          recordUndo: false,
        })
      );
      return;
    }

    if (drag.kind === "pen-drag") {
      setPenDraft((prev) => {
        const copy = prev.map((p) => ({ ...p }));
        const pt = copy[drag.ptIndex];
        if (pt) {
          pt.outX = rawW.x;
          pt.outY = rawW.y;
          pt.inX = 2 * pt.x - rawW.x;
          pt.inY = 2 * pt.y - rawW.y;
        }
        return copy;
      });
    }
  };

  const onStagePointerUp = () => {
    const drag = dragRef.current;
    dragRef.current = null;
    if (!client || !drag) return;

    if (drag.kind === "marquee" && marqueeBox) {
      if (
        Math.abs(marqueeBox.x2 - marqueeBox.x1) > 3 ||
        Math.abs(marqueeBox.y2 - marqueeBox.y1) > 3
      ) {
        setScene(
          client.dispatch({
            cmd: "marquee_select",
            ...marqueeBox,
          })
        );
      }
      setMarqueeBox(null);
      return;
    }

    if (drag.kind === "create") {
      setScene(client.clearGuides());
      return;
    }

    if (
      drag.kind === "move" ||
      drag.kind === "endpoint" ||
      drag.kind === "bend" ||
      drag.kind === "resize" ||
      drag.kind === "rotate" ||
      drag.kind === "bezier-handle" ||
      drag.kind === "gradient-handle" ||
      (drag.kind === "bezier-segment" && drag.moved)
    ) {
      setRotateBadge(null);
      setScene(client.endTransaction());
    }
  };

  const onStageDoubleClick = (e: React.MouseEvent<SVGSVGElement>) => {
    if (!client || !scene) return;
    if (tool === "pen" && penDraft.length >= 2) {
      commitPenDraft(false);
      return;
    }
    const rawW = clientToWorld(e.clientX, e.clientY);
    const hitId = client.hitTest(rawW.x, rawW.y, 7 / view.zoom);
    if (hitId !== null) {
      const target = scene.nodes.find((n) => n.id === hitId);
      if (!target) return;
      const depth = getActiveGroupDepth(scene);
      if (target.groupPath.length > depth) {
        const next = client.enterGroup({ nodeId: target.id });
        setScene(next);
        const gname =
          next.activeGroupId !== null
            ? next.groupNames[String(next.activeGroupId)] ?? `グループ ${next.activeGroupId}`
            : "";
        setStatusMsg(`グループ「${gname}」を編集中（Esc または背景クリックで抜ける）`);
        return;
      }
      if (target.kind === "richtext") {
        setEditingTextId(target.id);
      } else if (target.kind === "path") {
        setTool("node");
      }
    } else if (scene.activeGroupId !== null) {
      setScene(client.exitGroup(false));
      setStatusMsg("グループ編集を終了しました");
    }
  };

  if (!scene || !client) {
    return (
      <div
        style={{
          height: "100vh",
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          color: "#94a3b8",
          fontSize: 15,
        }}
      >
        PhiDraw WebAssembly エンジンを起動中...
      </div>
    );
  }

  const editorScreenPos = editingTextNode
    ? worldToStage(
        editingTextNode.x ?? editingTextNode.render.bbox.minX,
        editingTextNode.render.bbox.maxY + 12 / view.zoom
      )
    : null;

  return (
    <div
      className="app-shell"
      onDragOver={(e) => {
        if (e.dataTransfer?.types?.includes("Files")) {
          e.preventDefault();
          setIsDragHovering(true);
        }
      }}
      onDragLeave={(e) => {
        if (e.currentTarget === e.target) {
          setIsDragHovering(false);
        }
      }}
      onDrop={(e) => {
        e.preventDefault();
        setIsDragHovering(false);
        const files = Array.from(e.dataTransfer?.files ?? []);
        const svgFile = files.find(
          (f) => f.name.toLowerCase().endsWith(".svg") || f.type === "image/svg+xml"
        );
        if (svgFile) {
          void svgFile.text().then((txt) => {
            resetCurrentFileHandle(svgFile.name);
            loadImportedSvg(svgFile.name, txt);
          });
        }
      }}
    >
      {isDragHovering && (
        <div className="drop-overlay">
          <div className="drop-overlay-card">SVG ファイルをドロップして開く</div>
        </div>
      )}

      {/* Top Action Bar */}
      <header className="topbar">
        <div className="brand">
          <span className="brand-phi">ϕ</span>
          <span>PhiDraw</span>
        </div>

        <select
          className="select-compact"
          value=""
          onChange={(e) => {
            const val = e.target.value;
            if (!val) return;
            let next = client.loadTemplate(val);
            if (val === "blank" && savedDefaultPreamble !== null) {
              next = client.dispatch({
                cmd: "update_doc",
                latexPreamble: savedDefaultPreamble,
                recordUndo: false,
              });
            }
            lastSavedSvgRef.current = client.exportSvg(true);
            setScene(next);
            resetCurrentFileHandle(`${val}.svg`);
            setFileName(`${val}.svg`);
            setIsDirty(false);
            fitViewport(next.doc.width, next.doc.height);
            setStatusMsg(
              val === "blank" && savedDefaultPreamble !== null
                ? "新規白紙キャンバスを作成しました（規定 LaTeX マクロを適用済み）"
                : `テンプレート「${val}」を読み込みました`
            );
          }}
        >
          <option value="" disabled>
            論文テンプレート...
          </option>
          <option value="feynman">場の量子論: ファインマン図 (QED/QCD)</option>
          <option value="contour">複素解析: ジョルダンの補題と留数積分路</option>
          <option value="oscillator">古典/解析力学: 調和振動子・壁ハッチング</option>
          <option value="commutative">圏論・代数: 可換図式と完全系列</option>
          <option value="blank">新規白紙キャンバス</option>
        </select>

        <select
          className="select-compact"
          value=""
          onChange={(e) => {
            const val = e.target.value;
            if (!val) return;
            if (val.startsWith("custom:")) {
              const partId = val.slice("custom:".length);
              const part = myParts.find((p) => p.id === partId);
              if (part) {
                const next = client.insertCustomComponent(part.name, part.nodes);
                setScene(next);
                setStatusMsg(`マイパーツ「${part.name}」を挿入しました`);
              }
              return;
            }
            const next = client.insertComponent(val);
            setScene(next);
            setStatusMsg(`部品「${val}」をキャンバスに挿入しました`);
          }}
        >
          <option value="" disabled>
            ＋物理・数学パーツ...
          </option>
          <option value="axes_2d">2次元直交座標軸 (x, y)</option>
          <option value="axes_3d">3次元射影座標軸 (x, y, z)</option>
          <option value="light_cone">相対論: ミンコフスキー光円錐</option>
          <option value="feynman_loop">場の量子論: 1ループ自己エネルギー</option>
          <option value="gluon_loop">場の量子論: QCD グルーオンループ (曲線)</option>
          <option value="potential_well">量子力学: 井戸型ポテンシャルと波動関数</option>
          <option value="torus">幾何・位相: 2次元トーラス多様体 T²</option>
          <option value="convex_lens">光学: 凸レンズと光軸</option>
          {myParts.length > 0 && (
            <optgroup label="★ マイパーツ">
              {myParts.map((part) => (
                <option key={part.id} value={`custom:${part.id}`}>
                  ★ {part.name}
                </option>
              ))}
            </optgroup>
          )}
        </select>

        <button className="btn" onClick={() => void handleOpenFile()} title={`SVGを開く (${MOD_KEY}O) — ウィンドウへのD&Dも対応`}>
          開く
        </button>
        <button
          className="btn btn-primary"
          onClick={() => void handleSaveSvg(true, false)}
          title={`数式・部品データを保持したSVGとして保存 (${MOD_KEY}S)`}
        >
          {isDirty && <span className="dirty-dot" title="未保存の変更があります" />}
          保存 (.svg)
        </button>
        <button
          className="btn"
          title="LaTeX \\includegraphics 用：数式（Computer Modern / Times）＋日本語を完全アウトライン化した物理サイズ PDF を保存"
          onClick={() => void handleExportPdf()}
        >
          PDF保存
        </button>
        <button
          className="btn"
          title="数式・日本語をベクターパス化し、物理 mm 寸法で書き出した崩れない SVG"
          onClick={() => void handleExportOutlinedSvg()}
        >
          アウトラインSVG
        </button>
        <button
          className="btn"
          title={`現在の図形＋余白(${exportPrefs.cropMarginPt}pt)に合わせてキャンバスを自動トリミング`}
          onClick={() => handleFitCanvasToContent(exportPrefs.cropMarginPt * PX_PER_PT)}
        >
          ✂ 余白トリム
        </button>
        <button
          className="btn"
          onClick={() => {
            void (async () => {
              if (scene.doc.mathFont === "times" && !client.isTimesFontsLoaded()) {
                await client.loadTimesFonts();
              }
              const cropMarginPx = exportPrefs.autoCrop
                ? exportPrefs.cropMarginPt * PX_PER_PT
                : null;
              const svg = client.exportSvg({
                includeMetadata: false,
                outlineText: true,
                cropMarginPx,
                physicalMm: false,
              });
              const m = svg.match(/viewBox="0 0 ([\d.]+) ([\d.]+)"/);
              const ew = m ? Number(m[1]) || scene.doc.width : scene.doc.width;
              const eh = m ? Number(m[2]) || scene.doc.height : scene.doc.height;
              await exportPngFromSvg(svg, ew, eh, 3);
              setStatusMsg("高解像度 PNG (3x) を書き出しました");
            })();
          }}
        >
          PNG出力
        </button>

        <div className="divider-v" />

        <button
          className="btn"
          disabled={!scene.canUndo}
          onClick={() => setScene(client.undo())}
          title={`元に戻す (${MOD_KEY}Z)`}
        >
          ↶ 戻す
        </button>
        <button
          className="btn"
          disabled={!scene.canRedo}
          onClick={() => setScene(client.redo())}
          title={`やり直す (${MOD_KEY}${SHIFT_KEY}Z)`}
        >
          ↷ やり直し
        </button>
        <button
          className="btn"
          disabled={scene.selectedIds.length === 0}
          onClick={() => setScene(client.dispatch({ cmd: "duplicate_selected" }))}
          title={`複製 (${MOD_KEY}D)`}
        >
          複製
        </button>
        <button
          className="btn"
          disabled={scene.selectedIds.length === 0}
          onClick={() => setScene(client.dispatch({ cmd: "delete_selected" }))}
          title="削除 (Delete)"
        >
          削除
        </button>

        <div className="divider-v" />

        <button
          className={`btn ${scene.doc.showGrid ? "active" : ""}`}
          onClick={() =>
            setScene(
              client.dispatch({
                cmd: "update_doc",
                showGrid: !scene.doc.showGrid,
                recordUndo: false,
              })
            )
          }
        >
          # グリッド
        </button>
        <button
          className={`btn ${scene.doc.snapEnabled ? "active" : ""}`}
          onClick={() =>
            setScene(
              client.dispatch({
                cmd: "update_doc",
                snapEnabled: !scene.doc.snapEnabled,
                recordUndo: false,
              })
            )
          }
        >
          ⊹ スナップ
        </button>

        <select
          className="select-compact"
          style={{ maxWidth: 152 }}
          value={scene.doc.mathFont ?? "cm"}
          title="図全体の LaTeX 数式・本文フォントを一括切替（Computer Modern / Times）"
          onChange={(e) => {
            const nextFont = e.target.value === "times" ? "times" : "cm";
            setScene(
              client.dispatch({
                cmd: "update_doc",
                mathFont: nextFont,
                recordUndo: true,
              })
            );
            setStatusMsg(
              nextFont === "times"
                ? "数式フォントを Times (TeX Gyre Termes) に切り替えました"
                : "数式フォントを Computer Modern (NewCM) に切り替えました"
            );
          }}
        >
          <option value="cm">数式: Computer Modern</option>
          <option value="times">数式: Times (Termes)</option>
        </select>

        <div style={{ marginLeft: "auto", display: "flex", alignItems: "center", gap: 6 }}>
          <button
            className="btn"
            onClick={() =>
              setView((v) => ({ ...v, zoom: Math.max(0.2, Math.round(v.zoom * 80) / 100) }))
            }
          >
            −
          </button>
          <span style={{ fontSize: 12, minWidth: 46, textAlign: "center" }}>
            {Math.round(view.zoom * 100)}%
          </span>
          <button
            className="btn"
            onClick={() =>
              setView((v) => ({ ...v, zoom: Math.min(8, Math.round(v.zoom * 125) / 100) }))
            }
          >
            +
          </button>
          <button className="btn" onClick={() => fitViewport()}>
            全体表示
          </button>
        </div>
      </header>

      {/* Main Editor Body */}
      <div className="workspace-main">
        {/* Left Tool Strip */}
        <nav className="toolstrip">
          {TOOLS.map((t) => (
            <button
              key={t.id}
              className={`tool-btn ${tool === t.id ? "active" : ""}`}
              title={`${t.label} (${t.key})`}
              onClick={() => {
                if (tool === "pen" && penDraft.length >= 2) {
                  commitPenDraft(false);
                }
                setTool(t.id);
              }}
            >
              <span className="tool-key">{t.key}</span>
              <span className="tool-icon">{t.icon}</span>
              <span className="tool-label">{t.label}</span>
            </button>
          ))}
        </nav>

        {/* Center Interactive Vector Canvas */}
        <main className="canvas-stage" ref={stageRef}>
          <svg
            ref={svgRef}
            className="viewport-svg"
            onWheel={handleWheel}
            onPointerDown={onStagePointerDown}
            onPointerMove={onStagePointerMove}
            onPointerUp={onStagePointerUp}
            onDoubleClick={onStageDoubleClick}
          >
            <g transform={`translate(${view.panX}, ${view.panY}) scale(${view.zoom})`}>
              <defs>
                {scene.doc.background === "transparent" && (
                  <pattern
                    id="phi-transparent-checker"
                    width={16}
                    height={16}
                    patternUnits="userSpaceOnUse"
                  >
                    <rect width={16} height={16} fill="#ffffff" />
                    <rect width={8} height={8} fill="#e2e8f0" />
                    <rect x={8} y={8} width={8} height={8} fill="#e2e8f0" />
                  </pattern>
                )}

                {scene.doc.showGrid && (
                  <pattern
                    id="phi-editor-grid"
                    width={scene.doc.gridSize}
                    height={scene.doc.gridSize}
                    patternUnits="userSpaceOnUse"
                  >
                    <path
                      d={`M ${scene.doc.gridSize} 0 L 0 0 0 ${scene.doc.gridSize}`}
                      fill="none"
                      stroke="rgba(148, 163, 184, 0.25)"
                      strokeWidth={1 / view.zoom}
                    />
                  </pattern>
                )}

                {/* Per-node Hatching & Gradient defs */}
                {scene.nodes.map((node) => {
                  if (node.style.fillKind === "hatch") {
                    const sp = Math.max(3, node.style.hatchSpacing);
                    return (
                      <pattern
                        key={`hatch-${node.id}`}
                        id={`live-hatch-${node.id}`}
                        width={sp}
                        height={sp}
                        patternUnits="userSpaceOnUse"
                        patternTransform={`rotate(${node.style.hatchAngle})`}
                      >
                        {node.style.fillColor2 && node.style.fillColor2 !== "transparent" && (
                          <rect width={sp} height={sp} fill={node.style.fillColor2} />
                        )}
                        <line
                          x1={0}
                          y1={0}
                          x2={0}
                          y2={sp}
                          stroke={node.style.fillColor}
                          strokeWidth={1.3}
                        />
                      </pattern>
                    );
                  }
                  if (node.style.fillKind === "gradient") {
                    const stops = getEffectiveGradientStops(node.style);
                    const { x1, y1, x2, y2 } = getLinearGradientCoords(node.style);
                    return (
                      <linearGradient
                        key={`grad-${node.id}`}
                        id={`live-grad-${node.id}`}
                        x1={`${(x1 * 100).toFixed(2)}%`}
                        y1={`${(y1 * 100).toFixed(2)}%`}
                        x2={`${(x2 * 100).toFixed(2)}%`}
                        y2={`${(y2 * 100).toFixed(2)}%`}
                      >
                        {stops.map((st, si) => (
                          <stop
                            key={si}
                            offset={`${(st.offset * 100).toFixed(2)}%`}
                            stopColor={st.color}
                            stopOpacity={st.opacity}
                          />
                        ))}
                      </linearGradient>
                    );
                  }
                  if (node.style.fillKind === "radial") {
                    const stops = getEffectiveGradientStops(node.style);
                    const gcx = (node.style.gradCenterX ?? 0.5) * 100;
                    const gcy = (node.style.gradCenterY ?? 0.5) * 100;
                    const gfx = (node.style.gradFocalX ?? 0.5) * 100;
                    const gfy = (node.style.gradFocalY ?? 0.5) * 100;
                    const gr = Math.max(5, Math.min(200, (node.style.gradRadius ?? 0.5) * 100));
                    return (
                      <radialGradient
                        key={`rgrad-${node.id}`}
                        id={`live-rgrad-${node.id}`}
                        cx={`${gcx.toFixed(2)}%`}
                        cy={`${gcy.toFixed(2)}%`}
                        fx={`${gfx.toFixed(2)}%`}
                        fy={`${gfy.toFixed(2)}%`}
                        r={`${gr.toFixed(2)}%`}
                      >
                        {stops.map((st, si) => (
                          <stop
                            key={si}
                            offset={`${(st.offset * 100).toFixed(2)}%`}
                            stopColor={st.color}
                            stopOpacity={st.opacity}
                          />
                        ))}
                      </radialGradient>
                    );
                  }
                  return null;
                })}
              </defs>

              {/* Paper Artboard Drop Shadow & Background */}
              <rect
                x={4 / view.zoom}
                y={6 / view.zoom}
                width={scene.doc.width}
                height={scene.doc.height}
                fill="rgba(15, 23, 42, 0.24)"
              />
              <rect
                x={0}
                y={0}
                width={scene.doc.width}
                height={scene.doc.height}
                fill={
                  scene.doc.background === "transparent"
                    ? "url(#phi-transparent-checker)"
                    : scene.doc.background
                }
                stroke="#64748b"
                strokeWidth={1 / view.zoom}
              />
              {scene.doc.showGrid && (
                <rect
                  x={0}
                  y={0}
                  width={scene.doc.width}
                  height={scene.doc.height}
                  fill="url(#phi-editor-grid)"
                  pointerEvents="none"
                />
              )}

              {/* Scene Nodes */}
              {scene.nodes.map((node) => {
                if (!node.visible) return null;
                const { render, style } = node;
                const cx = (render.bbox.minX + render.bbox.maxX) * 0.5;
                const cy = (render.bbox.minY + render.bbox.maxY) * 0.5;

                const fillPaint =
                  !render.closed || style.fillKind === "none"
                    ? "none"
                    : style.fillKind === "solid"
                    ? style.fillColor
                    : style.fillKind === "hatch"
                    ? `url(#live-hatch-${node.id})`
                    : style.fillKind === "radial"
                    ? `url(#live-rgrad-${node.id})`
                    : `url(#live-grad-${node.id})`;

                const dashArray =
                  style.dash === "dashed"
                    ? `${style.strokeWidth * 3.8},${style.strokeWidth * 2.4}`
                    : style.dash === "dotted"
                    ? `${style.strokeWidth},${style.strokeWidth * 2.2}`
                    : style.dash === "dashdot"
                    ? `${style.strokeWidth * 4},${style.strokeWidth * 2},${style.strokeWidth},${style.strokeWidth * 2}`
                    : undefined;

                const isDimmedByGroup =
                  scene.activeGroupId !== null &&
                  !node.groupPath.includes(scene.activeGroupId);
                const effOpacity = isDimmedByGroup ? style.opacity * 0.32 : style.opacity;

                return (
                  <g
                    key={node.id}
                    opacity={effOpacity}
                    transform={
                      Math.abs(node.rotationDeg) > 0.01
                        ? `rotate(${node.rotationDeg} ${cx} ${cy})`
                        : undefined
                    }
                  >
                    {render.mainPath && (
                      <path
                        d={render.mainPath}
                        fill={fillPaint}
                        stroke={style.strokeEnabled ? style.strokeColor : "none"}
                        strokeWidth={style.strokeWidth}
                        strokeLinecap="round"
                        strokeLinejoin="round"
                        strokeDasharray={dashArray}
                      />
                    )}

                    {style.strokeEnabled &&
                      render.arrows.map((ar, idx) =>
                        ar.filled ? (
                          <path key={idx} d={ar.d} fill={style.strokeColor} stroke="none" />
                        ) : (
                          <path
                            key={idx}
                            d={ar.d}
                            fill="none"
                            stroke={style.strokeColor}
                            strokeWidth={ar.strokeWidth}
                            strokeLinecap="round"
                            strokeLinejoin="round"
                          />
                        )
                      )}

                    {node.kind === "richtext" && render.textLayout && (
                      <g transform={`translate(${node.x ?? 0}, ${node.y ?? 0})`}>
                        {render.textLayout.glyphs.map((g, gi) => (
                          <text
                            key={gi}
                            x={g.x}
                            y={g.y}
                            fill={g.color ?? node.color ?? "#0f172a"}
                            fontSize={g.fontSize}
                            fontStyle={g.italic ? "italic" : "normal"}
                            fontWeight={g.bold ? 700 : 400}
                            fontFamily={
                              scene.doc.mathFont === "times"
                                ? g.role === "math"
                                  ? "'TeX Gyre Termes', 'TeX Gyre Termes Math', 'STIX Two Math', 'Times New Roman', serif"
                                  : "'TeX Gyre Termes', 'Hiragino Mincho ProN', 'Yu Mincho', 'Noto Serif JP', 'Times New Roman', serif"
                                : g.role === "math"
                                  ? "'Latin Modern Roman', 'NewComputerModern Math', 'Latin Modern Math', 'STIX Two Math', 'Cambria Math', 'Times New Roman', serif"
                                  : "'Latin Modern Roman', 'Hiragino Mincho ProN', 'Yu Mincho', 'Noto Serif JP', 'STIX Two Text', serif"
                            }
                            xmlSpace="preserve"
                          >
                            {g.text}
                          </text>
                        ))}
                        {render.textLayout.paths.map((p, pi) =>
                          p.fill ? (
                            <path
                              key={pi}
                              d={p.d}
                              fill={p.color ?? node.color ?? "#0f172a"}
                              stroke="none"
                            />
                          ) : (
                            <path
                              key={pi}
                              d={p.d}
                              fill="none"
                              stroke={p.color ?? node.color ?? "#0f172a"}
                              strokeWidth={p.strokeWidth}
                              strokeLinecap="round"
                              strokeLinejoin="round"
                            />
                          )
                        )}
                      </g>
                    )}
                  </g>
                );
              })}

              {/* Cubic Bezier Pen Tool Live Preview */}
              {tool === "pen" && penDraft.length > 0 && (
                <g pointerEvents="none">
                  <path
                    d={buildDraftBezierSvg(penDraft, cursorWorld)}
                    fill="none"
                    stroke="#0284c7"
                    strokeWidth={2 / view.zoom}
                  />
                  {penDraft.map((pt, idx) => (
                    <g key={idx}>
                      <line
                        x1={pt.inX}
                        y1={pt.inY}
                        x2={pt.outX}
                        y2={pt.outY}
                        stroke="#38bdf8"
                        strokeWidth={1 / view.zoom}
                      />
                      <rect
                        x={pt.x - 4 / view.zoom}
                        y={pt.y - 4 / view.zoom}
                        width={8 / view.zoom}
                        height={8 / view.zoom}
                        fill={idx === 0 ? "#f43f5e" : "#ffffff"}
                        stroke="#0284c7"
                        strokeWidth={1.5 / view.zoom}
                      />
                    </g>
                  ))}
                </g>
              )}

              {/* Active Isolated Group Boundary */}
              {scene.activeGroupId !== null &&
                (() => {
                  const gb = computeGroupBBox(scene, scene.activeGroupId);
                  if (!gb) return null;
                  const pad = 8 / view.zoom;
                  return (
                    <rect
                      x={gb.minX - pad}
                      y={gb.minY - pad}
                      width={Math.max(1, gb.maxX - gb.minX) + pad * 2}
                      height={Math.max(1, gb.maxY - gb.minY) + pad * 2}
                      fill="none"
                      stroke="#8b5cf6"
                      strokeWidth={1.3 / view.zoom}
                      strokeDasharray={`${6 / view.zoom},${4 / view.zoom}`}
                      pointerEvents="none"
                    />
                  );
                })()}

              {/* Selection Bounding Boxes & Resize / Rotate / Endpoint / Bezier Node Handles */}
              {selectedNodes.length === 1 &&
                (() => {
                  const node = selectedNodes[0];
                  const b = node.render.bbox;
                  const cx = (b.minX + b.maxX) * 0.5;
                  const cy = (b.minY + b.maxY) * 0.5;
                  const pad = 3 / view.zoom;
                  return (
                    <g
                      key={`sel-${node.id}`}
                      transform={
                        Math.abs(node.rotationDeg) > 0.01
                          ? `rotate(${node.rotationDeg} ${cx} ${cy})`
                          : undefined
                      }
                    >
                      <rect
                        x={b.minX - pad}
                        y={b.minY - pad}
                        width={Math.max(1, b.maxX - b.minX) + pad * 2}
                        height={Math.max(1, b.maxY - b.minY) + pad * 2}
                        fill="none"
                        stroke="#0284c7"
                        strokeWidth={1.2 / view.zoom}
                        strokeDasharray={`${4 / view.zoom},${3 / view.zoom}`}
                        pointerEvents="none"
                      />
                    </g>
                  );
                })()}

              {selectedNodes.length >= 2 &&
                (() => {
                  const combined = computeNodesWorldBBox(selectedNodes);
                  if (!combined) return null;
                  const depth = getActiveGroupDepth(scene);
                  const isSingleGroupSel = isSelectionSingleGroup(selectedNodes, depth);
                  const strokeCol = isSingleGroupSel ? "#8b5cf6" : "#0284c7";
                  const pad = 4 / view.zoom;
                  return (
                    <g pointerEvents="none">
                      {selectedNodes.map((node) => {
                        const b = node.render.bbox;
                        const cx = (b.minX + b.maxX) * 0.5;
                        const cy = (b.minY + b.maxY) * 0.5;
                        return (
                          <rect
                            key={`sel-sub-${node.id}`}
                            x={b.minX}
                            y={b.minY}
                            width={Math.max(1, b.maxX - b.minX)}
                            height={Math.max(1, b.maxY - b.minY)}
                            fill="none"
                            stroke={strokeCol}
                            strokeOpacity={0.35}
                            strokeWidth={0.9 / view.zoom}
                            transform={
                              Math.abs(node.rotationDeg) > 0.01
                                ? `rotate(${node.rotationDeg} ${cx} ${cy})`
                                : undefined
                            }
                          />
                        );
                      })}
                      <rect
                        x={combined.minX - pad}
                        y={combined.minY - pad}
                        width={Math.max(1, combined.maxX - combined.minX) + pad * 2}
                        height={Math.max(1, combined.maxY - combined.minY) + pad * 2}
                        fill="none"
                        stroke={strokeCol}
                        strokeWidth={1.4 / view.zoom}
                        strokeDasharray={
                          isSingleGroupSel ? undefined : `${4 / view.zoom},${3 / view.zoom}`
                        }
                      />
                    </g>
                  );
                })()}

              {/* Single or Multi/Group Selection Gizmos (Endpoint / 8-Handle Resize / Rotation Handle) */}
              {tool === "select" &&
                selectedNodes.length > 0 &&
                selectedNodes.some((n) => !n.locked) &&
                (() => {
                  const unlocked = selectedNodes.filter((n) => !n.locked);
                  const isSingle = selectedNodes.length === 1 && unlocked.length === 1;
                  const single = isSingle ? unlocked[0] : null;
                  const gizmoBbox = single
                    ? single.render.bbox
                    : computeNodesWorldBBox(unlocked);
                  if (!gizmoBbox) return null;
                  const depth = getActiveGroupDepth(scene);
                  const accent =
                    !isSingle && isSelectionSingleGroup(selectedNodes, depth)
                      ? "#8b5cf6"
                      : "#0284c7";
                  return (
                    <SelectionGizmos
                      singleNode={single}
                      bbox={gizmoBbox}
                      rotationDeg={single ? single.rotationDeg : 0}
                      accentColor={accent}
                      zoom={view.zoom}
                      onStartEndpoint={(which, e) => {
                        if (!single) return;
                        e.stopPropagation();
                        svgRef.current?.setPointerCapture(e.pointerId);
                        client.beginTransaction();
                        const anchorX = which === "p1" ? single.x2 ?? 0 : single.x1 ?? 0;
                        const anchorY = which === "p1" ? single.y2 ?? 0 : single.y1 ?? 0;
                        dragRef.current = {
                          kind: "endpoint",
                          nodeId: single.id,
                          which,
                          anchorX,
                          anchorY,
                        };
                      }}
                      onStartBend={(e) => {
                        if (!single) return;
                        e.stopPropagation();
                        svgRef.current?.setPointerCapture(e.pointerId);
                        client.beginTransaction();
                        dragRef.current = {
                          kind: "bend",
                          nodeId: single.id,
                          x1: single.x1 ?? 0,
                          y1: single.y1 ?? 0,
                          x2: single.x2 ?? 0,
                          y2: single.y2 ?? 0,
                        };
                      }}
                      onResetBend={(e) => {
                        if (!single) return;
                        e.stopPropagation();
                        setScene(
                          client.dispatch({
                            cmd: "update_node",
                            id: single.id,
                            patch: { curve: 0 },
                            recordUndo: true,
                          })
                        );
                        setStatusMsg("曲率を直線 (0 px) に戻しました");
                      }}
                      onStartResize={(handle, e) => {
                        e.stopPropagation();
                        svgRef.current?.setPointerCapture(e.pointerId);
                        client.beginTransaction();
                        dragRef.current = {
                          kind: "resize",
                          isSingle,
                          singleRotationDeg: single ? single.rotationDeg : 0,
                          handle,
                          origMinX: gizmoBbox.minX,
                          origMinY: gizmoBbox.minY,
                          origMaxX: gizmoBbox.maxX,
                          origMaxY: gizmoBbox.maxY,
                        };
                      }}
                      onStartRotate={(e) => {
                        e.stopPropagation();
                        svgRef.current?.setPointerCapture(e.pointerId);
                        client.beginTransaction();
                        const cx = (gizmoBbox.minX + gizmoBbox.maxX) * 0.5;
                        const cy = (gizmoBbox.minY + gizmoBbox.maxY) * 0.5;
                        const ptr = clientToWorld(e.clientX, e.clientY);
                        const startAngleDeg =
                          (Math.atan2(ptr.y - cy, ptr.x - cx) * 180) / Math.PI;
                        const origSingleRotDeg = single ? single.rotationDeg : null;
                        setRotateBadge({
                          x: ptr.x,
                          y: ptr.y,
                          deg: origSingleRotDeg ?? 0,
                        });
                        dragRef.current = {
                          kind: "rotate",
                          cx,
                          cy,
                          startAngleDeg,
                          origSingleRotDeg,
                        };
                      }}
                    />
                  );
                })()}

              {/* On-Canvas Interactive Gradient Handles (Center / Angle / Focal / Radius) */}
              {tool === "select" &&
                singleSelected &&
                !singleSelected.locked &&
                singleSelected.render.closed &&
                (singleSelected.style.fillKind === "gradient" ||
                  singleSelected.style.fillKind === "radial") &&
                (() => {
                  const node = singleSelected;
                  const b = node.render.bbox;
                  const bw = Math.max(1, b.maxX - b.minX);
                  const bh = Math.max(1, b.maxY - b.minY);
                  const rcx = (b.minX + b.maxX) * 0.5;
                  const rcy = (b.minY + b.maxY) * 0.5;
                  const stops = getEffectiveGradientStops(node.style);
                  const firstCol = stops[0]?.color ?? node.style.fillColor;
                  const lastCol = stops[stops.length - 1]?.color ?? node.style.fillColor2;
                  const startGradDrag = (
                    part: "center" | "focal" | "start" | "end" | "radius",
                    e: React.PointerEvent
                  ) => {
                    e.stopPropagation();
                    svgRef.current?.setPointerCapture(e.pointerId);
                    client.beginTransaction();
                    const ptr = clientToWorld(e.clientX, e.clientY);
                    const loc = worldToNodeLocal(ptr.x, ptr.y, b, node.rotationDeg);
                    dragRef.current = {
                      kind: "gradient-handle",
                      nodeId: node.id,
                      part,
                      bbox: b,
                      rotationDeg: node.rotationDeg,
                      origStyle: { ...node.style },
                      startU: (loc.x - b.minX) / bw,
                      startV: (loc.y - b.minY) / bh,
                    };
                  };

                  const gcx = b.minX + (node.style.gradCenterX ?? 0.5) * bw;
                  const gcy = b.minY + (node.style.gradCenterY ?? 0.5) * bh;
                  const hr = 5.0 / view.zoom;

                  if (node.style.fillKind === "gradient") {
                    const { x1, y1, x2, y2 } = getLinearGradientCoords(node.style);
                    const sx = b.minX + x1 * bw;
                    const sy = b.minY + y1 * bh;
                    const ex = b.minX + x2 * bw;
                    const ey = b.minY + y2 * bh;
                    return (
                      <g
                        transform={
                          Math.abs(node.rotationDeg) > 0.01
                            ? `rotate(${node.rotationDeg} ${rcx} ${rcy})`
                            : undefined
                        }
                      >
                        <line
                          x1={sx}
                          y1={sy}
                          x2={ex}
                          y2={ey}
                          stroke="#0f172a"
                          strokeOpacity={0.65}
                          strokeWidth={2.6 / view.zoom}
                          pointerEvents="none"
                        />
                        <line
                          x1={sx}
                          y1={sy}
                          x2={ex}
                          y2={ey}
                          stroke="#f8fafc"
                          strokeWidth={1.3 / view.zoom}
                          pointerEvents="none"
                        />
                        <circle
                          cx={sx}
                          cy={sy}
                          r={hr}
                          fill={firstCol}
                          stroke="#ffffff"
                          strokeWidth={1.8 / view.zoom}
                          style={{ cursor: "grab" }}
                          onPointerDown={(e) => startGradDrag("start", e)}
                        >
                          <title>ドラッグでグラデーション角度・幅を調整（Shift: 15°刻み）</title>
                        </circle>
                        <circle
                          cx={ex}
                          cy={ey}
                          r={hr}
                          fill={lastCol}
                          stroke="#ffffff"
                          strokeWidth={1.8 / view.zoom}
                          style={{ cursor: "grab" }}
                          onPointerDown={(e) => startGradDrag("end", e)}
                        >
                          <title>ドラッグでグラデーション角度・幅を調整（Shift: 15°刻み）</title>
                        </circle>
                        <circle
                          cx={gcx}
                          cy={gcy}
                          r={hr * 1.15}
                          fill="#ffffff"
                          stroke="#4f46e5"
                          strokeWidth={2.0 / view.zoom}
                          style={{ cursor: "move" }}
                          onPointerDown={(e) => startGradDrag("center", e)}
                          onDoubleClick={(e) => {
                            e.stopPropagation();
                            setScene(
                              client.dispatch({
                                cmd: "update_selected_style",
                                style: { gradCenterX: 0.5, gradCenterY: 0.5 },
                                recordUndo: true,
                              })
                            );
                            setStatusMsg("グラデーション中心を中央 (50%, 50%) に戻しました");
                          }}
                        >
                          <title>ドラッグで色の中心を移動（ダブルクリックで中央に戻す）</title>
                        </circle>
                      </g>
                    );
                  }

                  // Radial gradient handles: center, focal highlight, and radius
                  const gfx = b.minX + (node.style.gradFocalX ?? 0.5) * bw;
                  const gfy = b.minY + (node.style.gradFocalY ?? 0.5) * bh;
                  const grNorm = Math.max(0.05, node.style.gradRadius ?? 0.5);
                  const rx = grNorm * bw;
                  const ry = grNorm * bh;
                  const rHandleX = gcx + rx;
                  const rHandleY = gcy;
                  const dSz = hr * 1.25;
                  return (
                    <g
                      transform={
                        Math.abs(node.rotationDeg) > 0.01
                          ? `rotate(${node.rotationDeg} ${rcx} ${rcy})`
                          : undefined
                      }
                    >
                      <ellipse
                        cx={gcx}
                        cy={gcy}
                        rx={rx}
                        ry={ry}
                        fill="none"
                        stroke="#0f172a"
                        strokeOpacity={0.5}
                        strokeWidth={2.0 / view.zoom}
                        strokeDasharray={`${4 / view.zoom},${3 / view.zoom}`}
                        pointerEvents="none"
                      />
                      <ellipse
                        cx={gcx}
                        cy={gcy}
                        rx={rx}
                        ry={ry}
                        fill="none"
                        stroke="#f8fafc"
                        strokeWidth={1.0 / view.zoom}
                        strokeDasharray={`${4 / view.zoom},${3 / view.zoom}`}
                        pointerEvents="none"
                      />
                      <line
                        x1={gcx}
                        y1={gcy}
                        x2={rHandleX}
                        y2={rHandleY}
                        stroke="#ffffff"
                        strokeWidth={1.3 / view.zoom}
                        pointerEvents="none"
                      />
                      {Math.hypot(gfx - gcx, gfy - gcy) > 1 && (
                        <line
                          x1={gcx}
                          y1={gcy}
                          x2={gfx}
                          y2={gfy}
                          stroke="#f59e0b"
                          strokeWidth={1.2 / view.zoom}
                          strokeDasharray={`${3 / view.zoom},${2 / view.zoom}`}
                          pointerEvents="none"
                        />
                      )}
                      <circle
                        cx={rHandleX}
                        cy={rHandleY}
                        r={hr}
                        fill={lastCol}
                        stroke="#ffffff"
                        strokeWidth={1.8 / view.zoom}
                        style={{ cursor: "ew-resize" }}
                        onPointerDown={(e) => startGradDrag("radius", e)}
                      >
                        <title>ドラッグで放射半径を調整</title>
                      </circle>
                      <circle
                        cx={gcx}
                        cy={gcy}
                        r={hr * 1.15}
                        fill="#ffffff"
                        stroke="#4f46e5"
                        strokeWidth={2.0 / view.zoom}
                        style={{ cursor: "move" }}
                        onPointerDown={(e) => startGradDrag("center", e)}
                        onDoubleClick={(e) => {
                          e.stopPropagation();
                          setScene(
                            client.dispatch({
                              cmd: "update_selected_style",
                              style: {
                                gradCenterX: 0.5,
                                gradCenterY: 0.5,
                                gradFocalX: 0.5,
                                gradFocalY: 0.5,
                              },
                              recordUndo: true,
                            })
                          );
                          setStatusMsg("放射グラデーションの中心を中央に戻しました");
                        }}
                      >
                        <title>ドラッグで中心を移動（{ALT_KEY}併用で中心のみ移動 / ダブルクリックで中央に戻す）</title>
                      </circle>
                      <polygon
                        points={`${gfx},${gfy - dSz} ${gfx + dSz},${gfy} ${gfx},${gfy + dSz} ${gfx - dSz},${gfy}`}
                        fill={firstCol}
                        stroke="#f59e0b"
                        strokeWidth={1.7 / view.zoom}
                        style={{ cursor: "crosshair" }}
                        onPointerDown={(e) => startGradDrag("focal", e)}
                        onDoubleClick={(e) => {
                          e.stopPropagation();
                          setScene(
                            client.dispatch({
                              cmd: "update_selected_style",
                              style: {
                                gradFocalX: node.style.gradCenterX ?? 0.5,
                                gradFocalY: node.style.gradCenterY ?? 0.5,
                              },
                              recordUndo: true,
                            })
                          );
                          setStatusMsg("光点（焦点）を中心へ戻しました");
                        }}
                      >
                        <title>ドラッグで光点（焦点）を移動（ダブルクリックで中心と一致）</title>
                      </polygon>
                    </g>
                  );
                })()}

              {/* Inkscape-style Cubic Bezier Node & Segment Editor (N tool) */}
              {tool === "node" &&
                singleSelected &&
                singleSelected.kind === "path" &&
                singleSelected.points &&
                (() => {
                  const node = singleSelected;
                  const pts = node.points!;
                  const closed = Boolean(node.closed);
                  const segCount = closed ? pts.length : Math.max(0, pts.length - 1);
                  const b = node.render.bbox;
                  const rcx = (b.minX + b.maxX) * 0.5;
                  const rcy = (b.minY + b.maxY) * 0.5;
                  const hs = 4.6 / view.zoom;

                  const showHandlesFor = (idx: number): boolean => {
                    if (selectedVertices.length === 0) return true;
                    if (selectedVertices.includes(idx)) return true;
                    for (const si of selectedVertices) {
                      const prev = si > 0 ? si - 1 : closed ? pts.length - 1 : -1;
                      const next = si + 1 < pts.length ? si + 1 : closed ? 0 : -1;
                      if (idx === prev || idx === next) return true;
                    }
                    return false;
                  };

                  return (
                    <g
                      transform={
                        Math.abs(node.rotationDeg) > 0.01
                          ? `rotate(${node.rotationDeg} ${rcx} ${rcy})`
                          : undefined
                      }
                    >
                      {/* Interactive Bezier Curve Segments (drag to bend, double-click to insert vertex) */}
                      {Array.from({ length: segCount }, (_, segIdx) => {
                        const p0 = pts[segIdx];
                        const p1 = pts[(segIdx + 1) % pts.length];
                        const segD = `M ${p0.x} ${p0.y} C ${p0.outX} ${p0.outY} ${p1.inX} ${p1.inY} ${p1.x} ${p1.y}`;
                        const isSegSelected =
                          selectedVertices.includes(segIdx) &&
                          selectedVertices.includes((segIdx + 1) % pts.length);
                        return (
                          <g key={`seg-${segIdx}`}>
                            <path
                              d={segD}
                              fill="none"
                              stroke={isSegSelected ? "#0284c7" : "#38bdf8"}
                              strokeOpacity={isSegSelected ? 0.9 : 0.45}
                              strokeWidth={(isSegSelected ? 2.6 : 1.4) / view.zoom}
                              pointerEvents="none"
                            />
                            <path
                              d={segD}
                              fill="none"
                              stroke="transparent"
                              strokeWidth={12 / view.zoom}
                              style={{ cursor: "pointer" }}
                              onPointerDown={(e) => {
                                e.stopPropagation();
                                if (e.detail >= 2) return;
                                svgRef.current?.setPointerCapture(e.pointerId);
                                const ptr = clientToWorld(e.clientX, e.clientY);
                                const loc = worldToNodeLocal(ptr.x, ptr.y, b, node.rotationDeg);
                                const bestT = findClosestCubicT(p0, p1, loc.x, loc.y);
                                setSelectedVertices([segIdx, (segIdx + 1) % pts.length]);
                                dragRef.current = {
                                  kind: "bezier-segment",
                                  nodeId: node.id,
                                  segIndex: segIdx,
                                  t: bestT,
                                  startLocalX: loc.x,
                                  startLocalY: loc.y,
                                  origPoints: pts.map((p) => ({ ...p })),
                                  bbox: b,
                                  rotationDeg: node.rotationDeg,
                                  moved: false,
                                };
                              }}
                              onDoubleClick={(e) => {
                                e.stopPropagation();
                                const ptr = clientToWorld(e.clientX, e.clientY);
                                const loc = worldToNodeLocal(ptr.x, ptr.y, b, node.rotationDeg);
                                const bestT = findClosestCubicT(p0, p1, loc.x, loc.y);
                                const res = client.insertPathNode(node.id, segIdx, bestT);
                                setScene(res);
                                if (typeof res.insertedIndex === "number") {
                                  setSelectedVertices([res.insertedIndex]);
                                }
                                setStatusMsg("曲線上に新しい頂点を追加しました");
                              }}
                            >
                              <title>ドラッグで曲線を直接変形 / ダブルクリックで頂点追加</title>
                            </path>
                          </g>
                        );
                      })}

                      {/* Tangent Handles & Vertices */}
                      {pts.map((pt, idx) => {
                        const isSel = selectedVertices.includes(idx);
                        const visibleHandles = showHandlesFor(idx);
                        const hasIn = Math.hypot(pt.inX - pt.x, pt.inY - pt.y) > 0.6;
                        const hasOut = Math.hypot(pt.outX - pt.x, pt.outY - pt.y) > 0.6;

                        const startHandleDrag = (
                          part: "anchor" | "in" | "out",
                          e: React.PointerEvent
                        ) => {
                          e.stopPropagation();
                          svgRef.current?.setPointerCapture(e.pointerId);
                          let nextSel = selectedVertices;
                          if (part === "anchor") {
                            if (e.shiftKey) {
                              nextSel = isSel
                                ? selectedVertices.filter((i) => i !== idx)
                                : [...selectedVertices, idx];
                              setSelectedVertices(nextSel);
                              return;
                            } else if (!isSel) {
                              nextSel = [idx];
                              setSelectedVertices(nextSel);
                            }
                          } else {
                            if (!isSel) {
                              nextSel = [idx];
                              setSelectedVertices(nextSel);
                            }
                          }
                          client.beginTransaction();
                          const ptr = clientToWorld(e.clientX, e.clientY);
                          const loc = worldToNodeLocal(ptr.x, ptr.y, b, node.rotationDeg);
                          dragRef.current = {
                            kind: "bezier-handle",
                            nodeId: node.id,
                            ptIndex: idx,
                            part,
                            selectedIndices: nextSel,
                            startLocalX: loc.x,
                            startLocalY: loc.y,
                            origPoints: pts.map((p) => ({ ...p })),
                            bbox: b,
                            rotationDeg: node.rotationDeg,
                          };
                        };

                        const onVertexDoubleClick = (e: React.MouseEvent) => {
                          e.stopPropagation();
                          const nextMode: PathNodeEditMode =
                            pt.mode === "corner"
                              ? "smooth"
                              : pt.mode === "smooth"
                              ? "symmetric"
                              : "sharp";
                          const next = client.setPathNodeMode(node.id, [idx], nextMode);
                          setScene(next);
                          setSelectedVertices([idx]);
                          const label =
                            nextMode === "smooth"
                              ? "なめらか"
                              : nextMode === "symmetric"
                              ? "対称"
                              : "尖らせる";
                          setStatusMsg(`頂点 #${idx + 1} を「${label}」に変更しました`);
                        };

                        const vFill = isSel ? "#0284c7" : "#ffffff";
                        const vStroke = isSel ? "#ffffff" : "#0284c7";

                        return (
                          <g key={idx}>
                            {visibleHandles && hasIn && (
                              <>
                                <line
                                  x1={pt.x}
                                  y1={pt.y}
                                  x2={pt.inX}
                                  y2={pt.inY}
                                  stroke={isSel ? "#0284c7" : "#38bdf8"}
                                  strokeWidth={1.2 / view.zoom}
                                  pointerEvents="none"
                                />
                                <circle
                                  cx={pt.inX}
                                  cy={pt.inY}
                                  r={hs * 0.78}
                                  fill={isSel ? "#38bdf8" : "#e0f2fe"}
                                  stroke="#0f172a"
                                  strokeWidth={1.1 / view.zoom}
                                  style={{ cursor: "pointer" }}
                                  onPointerDown={(e) => startHandleDrag("in", e)}
                                >
                                  <title>接線ハンドル（{ALT_KEY}ドラッグで独立角 / Shiftで15°刻み）</title>
                                </circle>
                              </>
                            )}
                            {visibleHandles && hasOut && (
                              <>
                                <line
                                  x1={pt.x}
                                  y1={pt.y}
                                  x2={pt.outX}
                                  y2={pt.outY}
                                  stroke={isSel ? "#0284c7" : "#38bdf8"}
                                  strokeWidth={1.2 / view.zoom}
                                  pointerEvents="none"
                                />
                                <circle
                                  cx={pt.outX}
                                  cy={pt.outY}
                                  r={hs * 0.78}
                                  fill={isSel ? "#38bdf8" : "#e0f2fe"}
                                  stroke="#0f172a"
                                  strokeWidth={1.1 / view.zoom}
                                  style={{ cursor: "pointer" }}
                                  onPointerDown={(e) => startHandleDrag("out", e)}
                                >
                                  <title>接線ハンドル（{ALT_KEY}ドラッグで独立角 / Shiftで15°刻み）</title>
                                </circle>
                              </>
                            )}

                            {/* Inkscape-style vertex shapes: Diamond=Corner, Square=Smooth, Circle=Symmetric */}
                            {pt.mode === "corner" ? (
                              <polygon
                                points={`${pt.x},${pt.y - hs * 1.25} ${pt.x + hs * 1.25},${pt.y} ${pt.x},${pt.y + hs * 1.25} ${pt.x - hs * 1.25},${pt.y}`}
                                fill={vFill}
                                stroke={vStroke}
                                strokeWidth={1.6 / view.zoom}
                                style={{ cursor: "move" }}
                                onPointerDown={(e) => startHandleDrag("anchor", e)}
                                onDoubleClick={onVertexDoubleClick}
                              >
                                <title>角頂点 ◇（Shiftクリック複数選択 / ダブルクリックでなめらか化 / Deleteで削除）</title>
                              </polygon>
                            ) : pt.mode === "symmetric" ? (
                              <circle
                                cx={pt.x}
                                cy={pt.y}
                                r={hs * 1.05}
                                fill={vFill}
                                stroke={vStroke}
                                strokeWidth={1.6 / view.zoom}
                                style={{ cursor: "move" }}
                                onPointerDown={(e) => startHandleDrag("anchor", e)}
                                onDoubleClick={onVertexDoubleClick}
                              >
                                <title>対称頂点 ○（Shiftクリック複数選択 / ダブルクリックで尖らせる / Deleteで削除）</title>
                              </circle>
                            ) : (
                              <rect
                                x={pt.x - hs}
                                y={pt.y - hs}
                                width={hs * 2}
                                height={hs * 2}
                                fill={vFill}
                                stroke={vStroke}
                                strokeWidth={1.6 / view.zoom}
                                style={{ cursor: "move" }}
                                onPointerDown={(e) => startHandleDrag("anchor", e)}
                                onDoubleClick={onVertexDoubleClick}
                              >
                                <title>なめらか頂点 □（Shiftクリック複数選択 / ダブルクリックで対称化 / Deleteで削除）</title>
                              </rect>
                            )}
                          </g>
                        );
                      })}
                    </g>
                  );
                })()}

              {/* Smart Snapping Guides */}
              {scene.guides.map((g, gi) =>
                g.kind === "point" ? (
                  <g key={gi} pointerEvents="none">
                    <circle
                      cx={g.x1}
                      cy={g.y1}
                      r={5 / view.zoom}
                      fill="none"
                      stroke="#f43f5e"
                      strokeWidth={1.6 / view.zoom}
                    />
                  </g>
                ) : (
                  <line
                    key={gi}
                    x1={g.x1}
                    y1={g.y1}
                    x2={g.x2}
                    y2={g.y2}
                    stroke="#ec4899"
                    strokeWidth={1.1 / view.zoom}
                    strokeDasharray={`${3 / view.zoom},${3 / view.zoom}`}
                    pointerEvents="none"
                  />
                )
              )}

              {/* Marquee Selection Box */}
              {marqueeBox && (
                <rect
                  x={Math.min(marqueeBox.x1, marqueeBox.x2)}
                  y={Math.min(marqueeBox.y1, marqueeBox.y2)}
                  width={Math.abs(marqueeBox.x2 - marqueeBox.x1)}
                  height={Math.abs(marqueeBox.y2 - marqueeBox.y1)}
                  fill="rgba(56, 189, 248, 0.14)"
                  stroke="#38bdf8"
                  strokeWidth={1 / view.zoom}
                  pointerEvents="none"
                />
              )}

              {/* Live Rotation Angle Badge */}
              {rotateBadge && (
                <g
                  pointerEvents="none"
                  transform={`translate(${rotateBadge.x + 14 / view.zoom}, ${rotateBadge.y - 14 / view.zoom}) scale(${1 / view.zoom})`}
                >
                  <rect
                    x={0}
                    y={-18}
                    width={52}
                    height={22}
                    rx={5}
                    fill="rgba(15, 23, 42, 0.92)"
                    stroke="#38bdf8"
                    strokeWidth={1}
                  />
                  <text
                    x={26}
                    y={-3}
                    textAnchor="middle"
                    fill="#f8fafc"
                    fontSize={11.5}
                    fontFamily="SF Mono, Menlo, monospace"
                  >
                    {Math.round(rotateBadge.deg)}°
                  </text>
                </g>
              )}
            </g>
          </svg>

          {/* Active Group Isolation Banner */}
          {scene.activeGroupId !== null && (
            <div className="group-isolation-banner">
              <span>
                ▣ グループ「
                {scene.groupNames[String(scene.activeGroupId)] ??
                  `グループ ${scene.activeGroupId}`}
                」を編集中
              </span>
              <button
                className="btn btn-primary"
                style={{ padding: "2px 8px", fontSize: 11 }}
                onClick={() => {
                  setScene(client.exitGroup(false));
                  setStatusMsg("グループ編集を終了しました");
                }}
              >
                抜ける (Esc)
              </button>
            </div>
          )}

          {/* Inkscape-style Floating Bezier Node Editing Toolbar (N tool) */}
          {tool === "node" && singleSelected && singleSelected.kind === "path" && !singleSelected.locked && (
            <div className="node-toolbar">
              <div className="node-toolbar-row">
                <button
                  className="btn btn-primary"
                  title="選択セグメントの中点に頂点を追加（曲線ダブルクリックでも追加可能）"
                  onClick={() => {
                    const res = client.insertPathNodesMidpoints(
                      singleSelected.id,
                      selectedVertices
                    );
                    setScene(res);
                    if (res.insertedIndices && res.insertedIndices.length > 0) {
                      setSelectedVertices(res.insertedIndices);
                    }
                    setStatusMsg("セグメント中点に頂点を追加しました");
                  }}
                >
                  ＋ 頂点追加
                </button>
                <button
                  className="btn"
                  disabled={
                    selectedVertices.length === 0 || (singleSelected.points?.length ?? 0) <= 2
                  }
                  title="選択した頂点を削除 (Delete / Backspace)"
                  onClick={() => {
                    setScene(client.deletePathNodes(singleSelected.id, selectedVertices));
                    setSelectedVertices([]);
                    setStatusMsg("選択した頂点を削除しました");
                  }}
                >
                  − 頂点削除
                </button>

                <div className="divider-v" />

                <button
                  className="btn"
                  title="選択頂点のハンドルを折りたたんで鋭く尖らせる"
                  onClick={() => {
                    setScene(client.setPathNodeMode(singleSelected.id, selectedVertices, "sharp"));
                    setStatusMsg("頂点を尖らせました");
                  }}
                >
                  ◇ 尖らせる
                </button>
                <button
                  className="btn"
                  title="左右の接線ハンドルを独立して動かせる角頂点（カスプ）にする"
                  onClick={() => {
                    setScene(client.setPathNodeMode(singleSelected.id, selectedVertices, "corner"));
                    setStatusMsg("角頂点（独立ハンドル）にしました");
                  }}
                >
                  ⟐ 独立角
                </button>
                <button
                  className="btn"
                  title="左右の接線を一直線に揃えてなめらかにする"
                  onClick={() => {
                    setScene(client.setPathNodeMode(singleSelected.id, selectedVertices, "smooth"));
                    setStatusMsg("頂点をなめらかにしました");
                  }}
                >
                  □ なめらか
                </button>
                <button
                  className="btn"
                  title="左右の接線を一直線かつ同じ長さに揃える（対称）"
                  onClick={() => {
                    setScene(
                      client.setPathNodeMode(singleSelected.id, selectedVertices, "symmetric")
                    );
                    setStatusMsg("頂点を対称にしました");
                  }}
                >
                  ○ 対称
                </button>
                <button
                  className="btn"
                  title="隣接頂点から自動で滑らかな接線を再計算（自動スムーズ）"
                  onClick={() => {
                    setScene(client.setPathNodeMode(singleSelected.id, selectedVertices, "auto"));
                    setStatusMsg("自動スムーズを適用しました");
                  }}
                >
                  ✦ 自動滑らか
                </button>

                <div className="divider-v" />

                <button
                  className="btn"
                  title="選択セグメントを直線にする"
                  onClick={() => {
                    setScene(client.convertPathSegments(singleSelected.id, selectedVertices, false));
                    setStatusMsg("セグメントを直線にしました");
                  }}
                >
                  ╱ 直線化
                </button>
                <button
                  className="btn"
                  title="選択セグメントをベジエ曲線にする"
                  onClick={() => {
                    setScene(client.convertPathSegments(singleSelected.id, selectedVertices, true));
                    setStatusMsg("セグメントを曲線にしました");
                  }}
                >
                  ∿ 曲線化
                </button>
                <button
                  className="btn"
                  title="パスを閉じる / 開く"
                  onClick={() => {
                    setScene(client.togglePathClosed(singleSelected.id));
                    setStatusMsg(singleSelected.closed ? "パスを開きました" : "パスを閉じました");
                  }}
                >
                  {singleSelected.closed ? "⬡ 開く" : "⬡ 閉じる"}
                </button>
                <button
                  className="btn"
                  title="パスの向き（矢印・装飾の進行方向）を反転"
                  onClick={() => {
                    setScene(client.reversePath(singleSelected.id));
                    setSelectedVertices([]);
                    setStatusMsg("パスの向きを反転しました");
                  }}
                >
                  ⇄ 反転
                </button>
              </div>
              <div className="node-toolbar-hint">
                {selectedVertices.length > 0
                  ? `選択頂点: ${selectedVertices.length}個 — `
                  : "全頂点が対象 — "}
                曲線ダブルクリック: 頂点追加 / 曲線ドラッグ: 直接変形 / {ALT_KEY}ハンドル: 独立角 / Del: 頂点削除
              </div>
            </div>
          )}

          {tool === "node" &&
            singleSelected &&
            singleSelected.kind !== "path" &&
            singleSelected.kind !== "richtext" &&
            !singleSelected.locked && (
              <div className="node-toolbar">
                <div className="node-toolbar-row">
                  <span style={{ fontSize: 12, color: "#e2e8f0" }}>
                    この図形（{singleSelected.kind}）をベジエパスに変換すると頂点編集できます
                  </span>
                  <button
                    className="btn btn-primary"
                    onClick={() => {
                      setScene(client.dispatch({ cmd: "convert_to_path" }));
                      setStatusMsg("ベジエパスに変換しました（頂点編集可能）");
                    }}
                  >
                    パスへ変換
                  </button>
                </div>
              </div>
            )}

          {/* Live Japanese IME + LaTeX Floating Math Overlay */}
          {editingTextNode && editorScreenPos && (
            <FloatingMathEditor
              left={editorScreenPos.x}
              top={editorScreenPos.y}
              source={editingTextNode.source ?? ""}
              fontSize={editingTextNode.fontSize ?? 18}
              onChangeSource={(nextSrc) =>
                setScene(
                  client.dispatch({
                    cmd: "update_node",
                    id: editingTextNode.id,
                    patch: { source: nextSrc },
                    recordUndo: false,
                  })
                )
              }
              onChangeFontSize={(size) =>
                setScene(
                  client.dispatch({
                    cmd: "update_node",
                    id: editingTextNode.id,
                    patch: { fontSize: size },
                    recordUndo: true,
                  })
                )
              }
              onClose={() => setEditingTextId(null)}
            />
          )}
        </main>

        {/* Right Property & Layer Inspector */}
        <InspectorPanel
          scene={scene}
          defaultStyle={defaultStyle}
          displayUnit={displayUnit}
          exportPrefs={exportPrefs}
          savedDefaultPreamble={savedDefaultPreamble}
          onChangeDisplayUnit={(unit) => {
            setDisplayUnit(unit);
            savePreferredUnit(unit);
          }}
          onChangeExportPrefs={(patch) => {
            setExportPrefs((prev) => {
              const next = { ...prev, ...patch };
              saveExportPrefs(next);
              return next;
            });
          }}
          onFitCanvasToContent={(marginPx) => handleFitCanvasToContent(marginPx)}
          onApplyCanvasPreset={(widthPx, heightPx, label) => {
            const next = client.dispatch({
              cmd: "update_doc",
              width: widthPx,
              height: heightPx,
              recordUndo: true,
            });
            setScene(next);
            fitViewport(next.doc.width, next.doc.height);
            setStatusMsg(`キャンバスサイズを「${label}」に設定しました`);
          }}
          onSaveDefaultPreamble={(preamble) => {
            saveDefaultPreamble(preamble);
            setSavedDefaultPreamble(preamble);
            setStatusMsg("現在の LaTeX マクロを新規作成時の規定値として保存しました");
          }}
          onUpdateNode={(id, patch, recordUndo = true) =>
            setScene(client.dispatch({ cmd: "update_node", id, patch, recordUndo }))
          }
          onUpdateSelectedStyle={(patch) =>
            setScene(
              client.dispatch({ cmd: "update_selected_style", style: patch, recordUndo: true })
            )
          }
          onUpdateDefaultStyle={(patch) =>
            setDefaultStyle((prev) => ({ ...prev, ...patch }))
          }
          onUpdateDoc={(patch) =>
            setScene(client.dispatch({ cmd: "update_doc", ...patch, recordUndo: true }))
          }
          onSelectIds={(ids) => setScene(client.select(ids))}
          onGroup={() => {
            setScene(client.groupSelected());
            setStatusMsg("選択オブジェクトをグループ化しました");
          }}
          onUngroup={() => {
            setScene(client.ungroupSelected());
            setStatusMsg("グループ化を解除しました");
          }}
          onEnterGroup={(groupId) => {
            const next = client.enterGroup({ groupId });
            setScene(next);
            const gname = next.groupNames[String(groupId)] ?? `グループ ${groupId}`;
            setStatusMsg(`グループ「${gname}」を編集中`);
          }}
          onExitGroup={() => {
            setScene(client.exitGroup(false));
            setStatusMsg("グループ編集を終了しました");
          }}
          onSetGroupProps={(groupId, patch) =>
            setScene(client.setGroupProps(groupId, patch))
          }
          onReorder={(dir) => setScene(client.dispatch({ cmd: "reorder_selected", dir }))}
          onAlign={(mode) => setScene(client.dispatch({ cmd: "align_selected", mode }))}
          onConvertToPath={() => {
            setScene(client.dispatch({ cmd: "convert_to_path" }));
            setTool("node");
          }}
          onEnterNodeTool={() => setTool("node")}
          onPathAction={(action) => {
            if (!singleSelected || singleSelected.kind !== "path") return;
            const id = singleSelected.id;
            if (action.kind === "insert_midpoints") {
              const res = client.insertPathNodesMidpoints(id, selectedVertices);
              setScene(res);
              if (res.insertedIndices?.length) setSelectedVertices(res.insertedIndices);
              setStatusMsg("セグメント中点に頂点を追加しました");
            } else if (action.kind === "delete_nodes") {
              setScene(client.deletePathNodes(id, selectedVertices));
              setSelectedVertices([]);
              setStatusMsg("選択した頂点を削除しました");
            } else if (action.kind === "set_mode") {
              setScene(client.setPathNodeMode(id, selectedVertices, action.mode));
              setStatusMsg(`頂点モードを「${action.mode}」へ変更しました`);
            } else if (action.kind === "convert_segments") {
              setScene(client.convertPathSegments(id, selectedVertices, action.toCurve));
              setStatusMsg(
                action.toCurve ? "セグメントを曲線にしました" : "セグメントを直線にしました"
              );
            } else if (action.kind === "toggle_closed") {
              setScene(client.togglePathClosed(id));
              setStatusMsg(singleSelected.closed ? "パスを開きました" : "パスを閉じました");
            } else if (action.kind === "reverse") {
              setScene(client.reversePath(id));
              setSelectedVertices([]);
              setStatusMsg("パスの向きを反転しました");
            }
          }}
          selectedVertexCount={selectedVertices.length}
          isNodeToolActive={tool === "node"}
          onBooleanOp={(op) => setScene(client.dispatch({ cmd: "boolean_op", op }))}
          onEditRichText={(node) => setEditingTextId(node.id)}
          myParts={myParts}
          onSaveMyPart={(name) => {
            const payloadNodes = selectedNodes.map(({ render: _r, ...rest }) => rest);
            if (payloadNodes.length === 0) return;
            const part: CustomPart = {
              id: `part-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
              name,
              nodes: payloadNodes,
              createdAt: Date.now(),
            };
            const nextParts = [part, ...myParts];
            setMyParts(nextParts);
            void saveMyParts(nextParts);
            setStatusMsg(`「${name}」をマイパーツに保存しました (${payloadNodes.length}部品)`);
          }}
          onInsertMyPart={(part) => {
            const next = client.insertCustomComponent(part.name, part.nodes);
            setScene(next);
            setStatusMsg(`マイパーツ「${part.name}」をキャンバスに挿入しました`);
          }}
          onDeleteMyPart={(id) => {
            const target = myParts.find((p) => p.id === id);
            const nextParts = myParts.filter((p) => p.id !== id);
            setMyParts(nextParts);
            void saveMyParts(nextParts);
            if (target) {
              setStatusMsg(`マイパーツ「${target.name}」を削除しました`);
            }
          }}
          onExportMyParts={() => {
            void exportMyPartsJsonFile(myParts).then((ok) => {
              if (ok) {
                setStatusMsg(`マイパーツ ${myParts.length}件を JSON として書き出しました`);
              }
            });
          }}
          onImportMyParts={() => {
            void importMyPartsJsonFile().then((imported) => {
              if (!imported || imported.length === 0) return;
              const existingIds = new Set(myParts.map((p) => p.id));
              const merged = [
                ...imported.filter((p) => !existingIds.has(p.id)),
                ...myParts,
              ];
              setMyParts(merged);
              void saveMyParts(merged);
              setStatusMsg(
                `マイパーツを読み込みました（追加 ${merged.length - myParts.length}件 / 合計 ${merged.length}件）`
              );
            });
          }}
          cjkFontStatus={cjkFontStatus}
          onPickCjkFont={() => {
            if (isTauriDesktop()) {
              void pickNativeCjkFont()
                .then((st) => {
                  if (st) {
                    setCjkFontStatus(st);
                    setStatusMsg(`日本語アウトライン用フォント「${st.cjkName}」を読み込みました`);
                  }
                })
                .catch((err) => {
                  setStatusMsg(`フォント読込エラー: ${String(err)}`);
                });
            } else {
              void pickWebFontFile().then(async (picked) => {
                if (!picked) return;
                if (client.loadFont("cjk", picked.bytes)) {
                  await saveWebCjkFont(picked.name, picked.bytes);
                  setCjkFontStatus({
                    hasCjk: true,
                    cjkName: picked.name,
                    isCustom: true,
                  });
                  setStatusMsg(
                    `日本語フォント「${picked.name}」を読み込み、ブラウザへ永続保存しました`
                  );
                } else {
                  setStatusMsg(
                    "このフォントファイルは解析できませんでした（.otf / .ttf / .ttc に対応）"
                  );
                }
              });
            }
          }}
          onResetCjkFont={() => {
            if (isTauriDesktop()) {
              void resetNativeCjkFont().then((st) => {
                if (st) {
                  setCjkFontStatus(st);
                  setStatusMsg("日本語フォントを OS 標準の自動検出に戻しました");
                }
              });
            } else {
              client.clearCjkFont();
              void clearWebCjkFont();
              setCjkFontStatus({ hasCjk: false, cjkName: null, isCustom: false });
              setStatusMsg("保存済みの日本語フォントを解除しました");
            }
          }}
        />
      </div>

      {/* Bottom Status Bar */}
      <footer className="statusbar">
        <span>
          {statusMsg} — ファイル:{" "}
          <strong>
            {isDirty ? "● " : ""}
            {getCurrentFileName() || fileName}
          </strong>{" "}
          ({getPlatformLabel()})
        </span>
        <span>
          キャンバス: {(scene.doc.width / PX_PER_MM).toFixed(1)}×
          {(scene.doc.height / PX_PER_MM).toFixed(1)} mm (
          {Math.round(scene.doc.width / PX_PER_PT)}×
          {Math.round(scene.doc.height / PX_PER_PT)} pt) | X:{" "}
          {Math.round(cursorWorld.x)}, Y: {Math.round(cursorWorld.y)} | 矢印:微調整 / {MOD_KEY}G:グループ /{" "}
          {ALT_KEY}ドラッグ:複製
        </span>
      </footer>
    </div>
  );
};

interface SelectionGizmosProps {
  singleNode: SceneNode | null;
  bbox: BBox;
  rotationDeg: number;
  accentColor: string;
  zoom: number;
  onStartEndpoint: (which: "p1" | "p2", e: React.PointerEvent) => void;
  onStartBend: (e: React.PointerEvent) => void;
  onResetBend: (e: React.MouseEvent) => void;
  onStartResize: (handle: string, e: React.PointerEvent) => void;
  onStartRotate: (e: React.PointerEvent) => void;
}

const SelectionGizmos: React.FC<SelectionGizmosProps> = ({
  singleNode,
  bbox,
  rotationDeg,
  accentColor,
  zoom,
  onStartEndpoint,
  onStartBend,
  onResetBend,
  onStartResize,
  onStartRotate,
}) => {
  const hs = 4.4 / zoom;

  if (
    singleNode &&
    Math.abs(singleNode.rotationDeg) < 0.01 &&
    (singleNode.kind === "line" ||
      singleNode.kind === "spring" ||
      singleNode.kind === "wave")
  ) {
    const x1 = singleNode.x1 ?? 0;
    const y1 = singleNode.y1 ?? 0;
    const x2 = singleNode.x2 ?? 0;
    const y2 = singleNode.y2 ?? 0;
    const supportsBend = singleNode.kind === "spring" || singleNode.kind === "wave";
    const curve = singleNode.curve ?? 0;
    const dx = x2 - x1;
    const dy = y2 - y1;
    const len = Math.hypot(dx, dy);
    const midX = (x1 + x2) * 0.5;
    const midY = (y1 + y2) * 0.5;
    const nx = len > 1e-3 ? -dy / len : 0;
    const ny = len > 1e-3 ? dx / len : -1;
    const bendX = midX + nx * curve;
    const bendY = midY + ny * curve;
    const dSz = hs * 1.25;

    return (
      <g>
        {supportsBend && len > 6 && (
          <>
            {Math.abs(curve) > 0.5 && (
              <line
                x1={midX}
                y1={midY}
                x2={bendX}
                y2={bendY}
                stroke="#f59e0b"
                strokeWidth={1.1 / zoom}
                strokeDasharray={`${3 / zoom},${2.5 / zoom}`}
                pointerEvents="none"
              />
            )}
            <polygon
              points={`${bendX},${bendY - dSz} ${bendX + dSz},${bendY} ${bendX},${bendY + dSz} ${bendX - dSz},${bendY}`}
              fill="#fef3c7"
              stroke="#d97706"
              strokeWidth={1.5 / zoom}
              style={{ cursor: "grab" }}
              onPointerDown={onStartBend}
              onDoubleClick={onResetBend}
            >
              <title>ドラッグで曲げる（Shift: 10px刻み / ダブルクリック: 直線に戻す）</title>
            </polygon>
          </>
        )}
        <circle
          cx={x1}
          cy={y1}
          r={hs * 1.15}
          fill="#ffffff"
          stroke={accentColor}
          strokeWidth={1.6 / zoom}
          style={{ cursor: "crosshair" }}
          onPointerDown={(e) => onStartEndpoint("p1", e)}
        />
        <circle
          cx={x2}
          cy={y2}
          r={hs * 1.15}
          fill="#ffffff"
          stroke={accentColor}
          strokeWidth={1.6 / zoom}
          style={{ cursor: "crosshair" }}
          onPointerDown={(e) => onStartEndpoint("p2", e)}
        />
      </g>
    );
  }

  const mx = (bbox.minX + bbox.maxX) * 0.5;
  const my = (bbox.minY + bbox.maxY) * 0.5;
  const rotStem = 22 / zoom;
  const rotY = bbox.minY - rotStem;
  const handles: { id: string; x: number; y: number; cursor: string }[] = [
    { id: "nw", x: bbox.minX, y: bbox.minY, cursor: "nwse-resize" },
    { id: "n", x: mx, y: bbox.minY, cursor: "ns-resize" },
    { id: "ne", x: bbox.maxX, y: bbox.minY, cursor: "nesw-resize" },
    { id: "e", x: bbox.maxX, y: my, cursor: "ew-resize" },
    { id: "se", x: bbox.maxX, y: bbox.maxY, cursor: "nwse-resize" },
    { id: "s", x: mx, y: bbox.maxY, cursor: "ns-resize" },
    { id: "sw", x: bbox.minX, y: bbox.maxY, cursor: "nesw-resize" },
    { id: "w", x: bbox.minX, y: my, cursor: "ew-resize" },
  ];

  return (
    <g
      transform={
        Math.abs(rotationDeg) > 0.01 ? `rotate(${rotationDeg} ${mx} ${my})` : undefined
      }
    >
      {/* Top-center rotation handle (lollipop stem + circular grabber) */}
      <line
        x1={mx}
        y1={bbox.minY}
        x2={mx}
        y2={rotY}
        stroke={accentColor}
        strokeWidth={1.3 / zoom}
        pointerEvents="none"
      />
      <circle
        cx={mx}
        cy={rotY}
        r={5.2 / zoom}
        fill="#ffffff"
        stroke={accentColor}
        strokeWidth={1.6 / zoom}
        style={{ cursor: "grab" }}
        onPointerDown={onStartRotate}
      >
        <title>ドラッグで回転（Shift で 15° 刻み）</title>
      </circle>

      {handles.map((h) => (
        <rect
          key={h.id}
          x={h.x - hs}
          y={h.y - hs}
          width={hs * 2}
          height={hs * 2}
          fill="#ffffff"
          stroke={accentColor}
          strokeWidth={1.4 / zoom}
          style={{ cursor: h.cursor }}
          onPointerDown={(e) => onStartResize(h.id, e)}
        />
      ))}
    </g>
  );
};

function getActiveGroupDepth(scene: SceneState): number {
  if (scene.activeGroupId === null) return 0;
  for (const n of scene.nodes) {
    const idx = n.groupPath.indexOf(scene.activeGroupId);
    if (idx !== -1) return idx + 1;
  }
  return 0;
}

function getSelectionUnitIds(scene: SceneState, nodeId: number): number[] {
  const depth = getActiveGroupDepth(scene);
  const target = scene.nodes.find((n) => n.id === nodeId);
  if (!target) return [nodeId];
  const gid = target.groupPath[depth];
  if (gid === undefined) return [nodeId];
  return scene.nodes
    .filter((n) => n.visible && !n.locked && n.groupPath[depth] === gid)
    .map((n) => n.id);
}

function isSelectionSingleGroup(nodes: SceneNode[], depth: number): boolean {
  if (nodes.length < 2) return false;
  const gid = nodes[0].groupPath[depth];
  if (gid === undefined) return false;
  return nodes.every((n) => n.groupPath[depth] === gid);
}

function computeNodesWorldBBox(nodes: SceneNode[]): BBox | null {
  if (nodes.length === 0) return null;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const n of nodes) {
    const wb = n.render.worldBbox ?? n.render.bbox;
    minX = Math.min(minX, wb.minX);
    minY = Math.min(minY, wb.minY);
    maxX = Math.max(maxX, wb.maxX);
    maxY = Math.max(maxY, wb.maxY);
  }
  return { minX, minY, maxX, maxY };
}

function computeGroupBBox(scene: SceneState, groupId: number): BBox | null {
  const members = scene.nodes.filter(
    (n) => n.visible && n.groupPath.includes(groupId)
  );
  return computeNodesWorldBBox(members);
}

function normalizeAngleDeg(deg: number): number {
  let a = deg % 360;
  if (a > 180) a -= 360;
  else if (a <= -180) a += 360;
  return Math.abs(a) < 1e-3 ? 0 : a;
}

function buildDraftBezierSvg(pts: BezierPoint[], cursor: { x: number; y: number }): string {
  if (pts.length === 0) return "";
  let d = `M ${pts[0].x} ${pts[0].y}`;
  for (let i = 0; i < pts.length - 1; i++) {
    const p0 = pts[i];
    const p1 = pts[i + 1];
    d += ` C ${p0.outX} ${p0.outY} ${p1.inX} ${p1.inY} ${p1.x} ${p1.y}`;
  }
  const last = pts[pts.length - 1];
  d += ` C ${last.outX} ${last.outY} ${cursor.x} ${cursor.y} ${cursor.x} ${cursor.y}`;
  return d;
}

function worldToNodeLocal(
  wx: number,
  wy: number,
  bbox: BBox,
  rotationDeg: number
): { x: number; y: number } {
  if (Math.abs(rotationDeg) < 0.01) return { x: wx, y: wy };
  const cx = (bbox.minX + bbox.maxX) * 0.5;
  const cy = (bbox.minY + bbox.maxY) * 0.5;
  const rad = (-rotationDeg * Math.PI) / 180;
  const dx = wx - cx;
  const dy = wy - cy;
  return {
    x: cx + dx * Math.cos(rad) - dy * Math.sin(rad),
    y: cy + dx * Math.sin(rad) + dy * Math.cos(rad),
  };
}

function findClosestCubicT(
  p0: BezierPoint,
  p1: BezierPoint,
  qx: number,
  qy: number
): number {
  const evalPt = (t: number) => {
    const mt = 1 - t;
    return {
      x:
        mt * mt * mt * p0.x +
        3 * mt * mt * t * p0.outX +
        3 * mt * t * t * p1.inX +
        t * t * t * p1.x,
      y:
        mt * mt * mt * p0.y +
        3 * mt * mt * t * p0.outY +
        3 * mt * t * t * p1.inY +
        t * t * t * p1.y,
    };
  };
  let bestT = 0.5;
  let bestDistSq = Infinity;
  const steps = 48;
  for (let i = 1; i < steps; i++) {
    const t = i / steps;
    const pt = evalPt(t);
    const d2 = (pt.x - qx) * (pt.x - qx) + (pt.y - qy) * (pt.y - qy);
    if (d2 < bestDistSq) {
      bestDistSq = d2;
      bestT = t;
    }
  }
  let span = 1 / steps;
  for (let iter = 0; iter < 5; iter++) {
    const candA = Math.max(0.02, bestT - span * 0.5);
    const candB = Math.min(0.98, bestT + span * 0.5);
    const pa = evalPt(candA);
    const pb = evalPt(candB);
    const da = (pa.x - qx) * (pa.x - qx) + (pa.y - qy) * (pa.y - qy);
    const db = (pb.x - qx) * (pb.x - qx) + (pb.y - qy) * (pb.y - qy);
    if (da < bestDistSq) {
      bestDistSq = da;
      bestT = candA;
    }
    if (db < bestDistSq) {
      bestDistSq = db;
      bestT = candB;
    }
    span *= 0.5;
  }
  return Math.max(0.02, Math.min(0.98, bestT));
}

function getEffectiveGradientStops(style: ShapeStyle): GradientStop[] {
  if (style.gradStops && style.gradStops.length >= 2) {
    return [...style.gradStops].sort((a, b) => a.offset - b.offset);
  }
  return [
    { offset: 0, color: style.fillColor || "#dbeafe", opacity: 1 },
    { offset: 1, color: style.fillColor2 || "#3b82f6", opacity: 1 },
  ];
}

function getLinearGradientCoords(style: ShapeStyle): {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
} {
  const rad = ((style.gradAngle ?? 45) * Math.PI) / 180;
  const cx = style.gradCenterX ?? 0.5;
  const cy = style.gradCenterY ?? 0.5;
  const r = Math.max(0.05, Math.min(2.0, style.gradRadius ?? 0.5));
  const dx = Math.cos(rad) * r;
  const dy = Math.sin(rad) * r;
  return { x1: cx - dx, y1: cy - dy, x2: cx + dx, y2: cy + dy };
}
