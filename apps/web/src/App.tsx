import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  BBox,
  BezierPoint,
  DisplayUnit,
  ExportPrefs,
  SceneNode,
  SceneState,
  ShapeStyle,
  ToolId,
} from "./types";
import { PhiDrawWasmClient } from "./wasm/phidrawClient";
import {
  PX_PER_MM,
  PX_PER_PT,
  exportOutlinedSvgFile,
  exportPngFromSvg,
  exportPublicationPdf,
  getCurrentFileName,
  isTauriDesktop,
  loadAutosaveSvg,
  loadDefaultPreamble,
  loadExportPrefs,
  loadPreferredUnit,
  openSvgFile,
  openSvgFromNativePath,
  resetCurrentFileHandle,
  saveAutosaveSvg,
  saveDefaultPreamble,
  saveExportPrefs,
  savePreferredUnit,
  saveSvgFile,
  syncWindowState,
} from "./platform/platformBridge";
import { FloatingMathEditor } from "./components/FloatingMathEditor";
import { InspectorPanel } from "./components/InspectorPanel";

const DEFAULT_STYLE: ShapeStyle = {
  fillKind: "none",
  fillColor: "#dbeafe",
  fillColor2: "#93c5fd",
  hatchAngle: 45,
  hatchSpacing: 8,
  strokeEnabled: true,
  strokeColor: "#0f172a",
  strokeWidth: 2.0,
  dash: "solid",
  arrowStart: "none",
  arrowMid: "none",
  arrowEnd: "none",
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
  const [fileName, setFileName] = useState("feynman_diagram.svg");
  const [isDirty, setIsDirty] = useState(false);
  const [isDragHovering, setIsDragHovering] = useState(false);
  const [displayUnit, setDisplayUnit] = useState<DisplayUnit>(() => loadPreferredUnit());
  const [exportPrefs, setExportPrefs] = useState<ExportPrefs>(() => loadExportPrefs());
  const [savedDefaultPreamble, setSavedDefaultPreamble] = useState<string | null>(() =>
    loadDefaultPreamble()
  );
  const [statusMsg, setStatusMsg] = useState("PhiDraw WASM エンジン準備完了");

  // Active floating RichText+LaTeX editor
  const [editingTextId, setEditingTextId] = useState<number | null>(null);

  // Active cubic Bezier Pen tool draft points
  const [penDraft, setPenDraft] = useState<BezierPoint[]>([]);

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
        const saved = loadAutosaveSvg();
        let initialScene: SceneState;
        if (saved && saved.includes("xmlns:phi=")) {
          initialScene = c.importSvg(saved);
          if (!initialScene.ok || initialScene.nodes.length === 0) {
            initialScene = c.getScene();
          }
        } else {
          initialScene = c.getScene();
        }
        lastSavedSvgRef.current = c.exportSvg(true);
        setClient(c);
        setScene(initialScene);
        setIsDirty(false);
        if (loadedFonts > 0) {
          setStatusMsg(`Latin Modern 数式フォント読込完了 (${loadedFonts}書体)`);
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
  }, [client, exportPrefs]);

  const handleExportOutlinedSvg = useCallback(async () => {
    if (!client) return;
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
  }, [client, exportPrefs]);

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
      const target = scene.nodes.find((n) => n.id === drag.nodeId);
      if (!target || !target.points) return;
      const pts = target.points.map((p) => ({ ...p }));
      const pt = pts[drag.ptIndex];
      if (!pt) return;

      if (drag.part === "anchor") {
        const snapped = client.snapPoint(rawW.x, rawW.y, [drag.nodeId], 8 / view.zoom);
        const dx = snapped.x - pt.x;
        const dy = snapped.y - pt.y;
        pt.x = snapped.x;
        pt.y = snapped.y;
        pt.inX += dx;
        pt.inY += dy;
        pt.outX += dx;
        pt.outY += dy;
      } else if (drag.part === "out") {
        pt.outX = rawW.x;
        pt.outY = rawW.y;
        if (pt.mode === "symmetric") {
          pt.inX = 2 * pt.x - rawW.x;
          pt.inY = 2 * pt.y - rawW.y;
        } else if (pt.mode === "smooth") {
          const inLen = Math.hypot(pt.inX - pt.x, pt.inY - pt.y);
          const ang = Math.atan2(pt.y - rawW.y, pt.x - rawW.x);
          pt.inX = pt.x + inLen * Math.cos(ang);
          pt.inY = pt.y + inLen * Math.sin(ang);
        }
      } else {
        pt.inX = rawW.x;
        pt.inY = rawW.y;
        if (pt.mode === "symmetric") {
          pt.outX = 2 * pt.x - rawW.x;
          pt.outY = 2 * pt.y - rawW.y;
        } else if (pt.mode === "smooth") {
          const outLen = Math.hypot(pt.outX - pt.x, pt.outY - pt.y);
          const ang = Math.atan2(pt.y - rawW.y, pt.x - rawW.x);
          pt.outX = pt.x + outLen * Math.cos(ang);
          pt.outY = pt.y + outLen * Math.sin(ang);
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
      drag.kind === "resize" ||
      drag.kind === "rotate" ||
      drag.kind === "bezier-handle"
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
            const preset = e.target.value;
            if (!preset) return;
            const next = client.insertComponent(preset);
            setScene(next);
            setStatusMsg(`部品「${preset}」をキャンバスに挿入しました`);
          }}
        >
          <option value="" disabled>
            ＋物理・数学パーツ...
          </option>
          <option value="axes_2d">2次元直交座標軸 (x, y)</option>
          <option value="axes_3d">3次元射影座標軸 (x, y, z)</option>
          <option value="light_cone">相対論: ミンコフスキー光円錐</option>
          <option value="feynman_loop">場の量子論: 1ループ自己エネルギー</option>
          <option value="potential_well">量子力学: 井戸型ポテンシャルと波動関数</option>
          <option value="torus">幾何・位相: 2次元トーラス多様体 T²</option>
          <option value="convex_lens">光学: 凸レンズと光軸</option>
        </select>

        <button className="btn" onClick={() => void handleOpenFile()} title="SVGを開く (Cmd/Ctrl+O) — ウィンドウへのD&Dも対応">
          開く
        </button>
        <button
          className="btn btn-primary"
          onClick={() => void handleSaveSvg(true, false)}
          title="数式・部品データを保持したSVGとして保存 (Cmd/Ctrl+S)"
        >
          {isDirty && <span className="dirty-dot" title="未保存の変更があります" />}
          保存 (.svg)
        </button>
        <button
          className="btn"
          title="LaTeX \\includegraphics 用：Latin Modern 数式＋日本語を完全アウトライン化した物理サイズ PDF を保存"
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
            void exportPngFromSvg(svg, ew, eh, 3);
            setStatusMsg("高解像度 PNG (3x) を書き出しました");
          }}
        >
          PNG出力
        </button>

        <div className="divider-v" />

        <button
          className="btn"
          disabled={!scene.canUndo}
          onClick={() => setScene(client.undo())}
          title="元に戻す (Cmd/Ctrl+Z)"
        >
          ↶ 戻す
        </button>
        <button
          className="btn"
          disabled={!scene.canRedo}
          onClick={() => setScene(client.redo())}
          title="やり直す (Cmd/Ctrl+Shift+Z)"
        >
          ↷ やり直し
        </button>
        <button
          className="btn"
          disabled={scene.selectedIds.length === 0}
          onClick={() => setScene(client.dispatch({ cmd: "duplicate_selected" }))}
          title="複製 (Cmd/Ctrl+D)"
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
                    return (
                      <linearGradient
                        key={`grad-${node.id}`}
                        id={`live-grad-${node.id}`}
                        x1="0%"
                        y1="0%"
                        x2="100%"
                        y2="100%"
                      >
                        <stop offset="0%" stopColor={node.style.fillColor} />
                        <stop offset="100%" stopColor={node.style.fillColor2} />
                      </linearGradient>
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
                              g.role === "math"
                                ? "'Latin Modern Roman', 'Latin Modern Math', 'STIX Two Math', 'Cambria Math', 'Times New Roman', serif"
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

              {/* Cubic Bezier Node Edit Handles (N tool) */}
              {tool === "node" &&
                singleSelected &&
                singleSelected.kind === "path" &&
                singleSelected.points && (
                  <g>
                    {singleSelected.points.map((pt, idx) => {
                      const hs = 4.2 / view.zoom;
                      return (
                        <g key={idx}>
                          <line
                            x1={pt.x}
                            y1={pt.y}
                            x2={pt.inX}
                            y2={pt.inY}
                            stroke="#38bdf8"
                            strokeWidth={1.1 / view.zoom}
                          />
                          <line
                            x1={pt.x}
                            y1={pt.y}
                            x2={pt.outX}
                            y2={pt.outY}
                            stroke="#38bdf8"
                            strokeWidth={1.1 / view.zoom}
                          />
                          <circle
                            cx={pt.inX}
                            cy={pt.inY}
                            r={hs * 0.85}
                            fill="#38bdf8"
                            stroke="#0f172a"
                            strokeWidth={1 / view.zoom}
                            style={{ cursor: "pointer" }}
                            onPointerDown={(e) => {
                              e.stopPropagation();
                              client.beginTransaction();
                              dragRef.current = {
                                kind: "bezier-handle",
                                nodeId: singleSelected.id,
                                ptIndex: idx,
                                part: "in",
                              };
                            }}
                          />
                          <circle
                            cx={pt.outX}
                            cy={pt.outY}
                            r={hs * 0.85}
                            fill="#38bdf8"
                            stroke="#0f172a"
                            strokeWidth={1 / view.zoom}
                            style={{ cursor: "pointer" }}
                            onPointerDown={(e) => {
                              e.stopPropagation();
                              client.beginTransaction();
                              dragRef.current = {
                                kind: "bezier-handle",
                                nodeId: singleSelected.id,
                                ptIndex: idx,
                                part: "out",
                              };
                            }}
                          />
                          <rect
                            x={pt.x - hs}
                            y={pt.y - hs}
                            width={hs * 2}
                            height={hs * 2}
                            fill="#ffffff"
                            stroke="#0284c7"
                            strokeWidth={1.5 / view.zoom}
                            style={{ cursor: "move" }}
                            onPointerDown={(e) => {
                              e.stopPropagation();
                              client.beginTransaction();
                              dragRef.current = {
                                kind: "bezier-handle",
                                nodeId: singleSelected.id,
                                ptIndex: idx,
                                part: "anchor",
                              };
                            }}
                            onDoubleClick={(e) => {
                              e.stopPropagation();
                              const pts = singleSelected.points!.map((p) => ({ ...p }));
                              const target = pts[idx];
                              target.mode =
                                target.mode === "corner"
                                  ? "symmetric"
                                  : target.mode === "symmetric"
                                  ? "smooth"
                                  : "corner";
                              if (target.mode === "corner") {
                                target.inX = target.x;
                                target.inY = target.y;
                                target.outX = target.x;
                                target.outY = target.y;
                              } else if (
                                Math.hypot(target.outX - target.x, target.outY - target.y) < 1
                              ) {
                                target.outX = target.x + 28;
                                target.inX = target.x - 28;
                              }
                              setScene(
                                client.dispatch({
                                  cmd: "update_node",
                                  id: singleSelected.id,
                                  patch: { points: pts },
                                  recordUndo: true,
                                })
                              );
                            }}
                          />
                        </g>
                      );
                    })}
                  </g>
                )}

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
          onBooleanOp={(op) => setScene(client.dispatch({ cmd: "boolean_op", op }))}
          onEditRichText={(node) => setEditingTextId(node.id)}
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
          ({isTauriDesktop() ? "macOS Native" : "Web Client"})
        </span>
        <span>
          キャンバス: {(scene.doc.width / PX_PER_MM).toFixed(1)}×
          {(scene.doc.height / PX_PER_MM).toFixed(1)} mm (
          {Math.round(scene.doc.width / PX_PER_PT)}×
          {Math.round(scene.doc.height / PX_PER_PT)} pt) | X:{" "}
          {Math.round(cursorWorld.x)}, Y: {Math.round(cursorWorld.y)} | 矢印:微調整 / ⌘G:グループ /
          ⌥ドラッグ:複製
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
    return (
      <g>
        <circle
          cx={singleNode.x1 ?? 0}
          cy={singleNode.y1 ?? 0}
          r={hs * 1.15}
          fill="#ffffff"
          stroke={accentColor}
          strokeWidth={1.6 / zoom}
          style={{ cursor: "crosshair" }}
          onPointerDown={(e) => onStartEndpoint("p1", e)}
        />
        <circle
          cx={singleNode.x2 ?? 0}
          cy={singleNode.y2 ?? 0}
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
