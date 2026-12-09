import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  BezierPoint,
  SceneNode,
  SceneState,
  ShapeStyle,
  ToolId,
} from "./types";
import { PhiDrawWasmClient } from "./wasm/phidrawClient";
import {
  exportPngFromSvg,
  exportVectorPdfPrint,
  getCurrentFileName,
  isTauriDesktop,
  loadAutosaveSvg,
  openSvgFile,
  resetCurrentFileHandle,
  saveAutosaveSvg,
  saveDirectPdfFile,
  saveSvgFile,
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
      lastWorldX: number;
      lastWorldY: number;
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
      nodeId: number;
      handle: string;
      origMinX: number;
      origMinY: number;
      origMaxX: number;
      origMaxY: number;
    }
  | {
      kind: "endpoint";
      nodeId: number;
      which: "p1" | "p2";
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

  const stageRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<DragInteraction | null>(null);
  const spaceDownRef = useRef(false);
  const clipboardRef = useRef<SceneNode[]>([]);

  // Initialize WASM engine
  useEffect(() => {
    let mounted = true;
    PhiDrawWasmClient.create()
      .then((c) => {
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
        setClient(c);
        setScene(initialScene);
      })
      .catch((err) => {
        console.error(err);
        setStatusMsg(`WASM 初期化エラー: ${String(err)}`);
      });
    return () => {
      mounted = false;
    };
  }, []);

  // Auto-save snapshot to localStorage when scene nodes change
  useEffect(() => {
    if (!client || !scene) return;
    const timer = setTimeout(() => {
      const svg = client.exportSvg(true);
      saveAutosaveSvg(svg);
    }, 500);
    return () => clearTimeout(timer);
  }, [client, scene]);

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

  const handleOpenFile = useCallback(async () => {
    if (!client) return;
    const res = await openSvgFile();
    if (!res) return;
    const next = client.importSvg(res.content);
    if (next.ok) {
      setScene(next);
      setFileName(res.name);
      setEditingTextId(null);
      setStatusMsg(`${res.name} を読み込みました`);
      fitViewport(next.doc.width, next.doc.height);
    }
  }, [client, fitViewport]);

  const handleSaveSvg = useCallback(
    async (includeMeta: boolean, saveAs = false) => {
      if (!client) return;
      const svg = client.exportSvg(includeMeta);
      const suggested = includeMeta
        ? fileName
        : fileName.replace(/\.svg$/i, "") + ".plain.svg";
      const savedName = await saveSvgFile(svg, { saveAs, suggestedName: suggested });
      if (savedName) {
        if (includeMeta) setFileName(savedName);
        setStatusMsg(
          includeMeta
            ? `${savedName} を保存しました（数式・部品再編集対応 SVG）`
            : `${savedName} をプレーン SVG として書き出しました`
        );
      }
    },
    [client, fileName]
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
      if (mod && e.key.toLowerCase() === "z") {
        e.preventDefault();
        setScene(e.shiftKey ? client.redo() : client.undo());
        return;
      }
      if (mod && e.key.toLowerCase() === "y") {
        e.preventDefault();
        setScene(client.redo());
        return;
      }
      if (mod && e.key.toLowerCase() === "s") {
        e.preventDefault();
        void handleSaveSvg(true, e.shiftKey);
        return;
      }
      if (mod && e.key.toLowerCase() === "o") {
        e.preventDefault();
        void handleOpenFile();
        return;
      }
      if (mod && e.key.toLowerCase() === "d") {
        e.preventDefault();
        setScene(client.dispatch({ cmd: "duplicate_selected" }));
        return;
      }
      if (mod && e.key.toLowerCase() === "c") {
        const copied = scene.nodes.filter((n) => scene.selectedIds.includes(n.id));
        if (copied.length > 0) {
          e.preventDefault();
          clipboardRef.current = JSON.parse(JSON.stringify(copied)) as SceneNode[];
          setStatusMsg(`${copied.length}件のオブジェクトをコピーしました`);
        }
        return;
      }
      if (mod && e.key.toLowerCase() === "v") {
        if (clipboardRef.current.length > 0) {
          e.preventDefault();
          client.beginTransaction();
          const pastedIds: number[] = [];
          let latest = scene;
          for (const item of clipboardRef.current) {
            const clone = JSON.parse(JSON.stringify(item)) as Record<string, unknown>;
            delete clone.id;
            delete clone.render;
            latest = client.dispatch({
              cmd: "add_node",
              recordUndo: false,
              select: true,
              node: clone,
            });
            if (latest.selectedIds[0]) {
              pastedIds.push(latest.selectedIds[0]);
            }
          }
          if (pastedIds.length > 0) {
            client.dispatch({ cmd: "select", ids: pastedIds });
            latest = client.dispatch({
              cmd: "translate_selected",
              dx: 20,
              dy: 20,
              recordUndo: false,
            });
            setScene(latest);
            setStatusMsg(`${pastedIds.length}件のオブジェクトを貼り付けました`);
          }
        }
        return;
      }

      if (e.key === "Escape" || e.key === "Enter") {
        if (tool === "pen" && penDraft.length > 0) {
          e.preventDefault();
          commitPenDraft(false);
          return;
        }
        if (e.key === "Escape") {
          setEditingTextId(null);
          setScene(client.dispatch({ cmd: "select", ids: [] }));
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
  }, [client, scene, tool, penDraft, commitPenDraft, handleSaveSvg, handleOpenFile]);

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
      let nextSel = scene.selectedIds;
      if (e.shiftKey) {
        nextSel = nextSel.includes(hitId)
          ? nextSel.filter((i) => i !== hitId)
          : [...nextSel, hitId];
      } else if (!nextSel.includes(hitId)) {
        nextSel = [hitId];
      }
      const updated = client.dispatch({ cmd: "select", ids: nextSel });
      setScene(updated);
      client.beginTransaction();
      dragRef.current = {
        kind: "move",
        lastWorldX: rawW.x,
        lastWorldY: rawW.y,
        moved: false,
      };
    } else {
      if (!e.shiftKey && scene.selectedIds.length > 0) {
        setScene(client.dispatch({ cmd: "select", ids: [] }));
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
      const snapped = client.snapPoint(
        rawW.x,
        rawW.y,
        scene.selectedIds,
        8 / view.zoom
      );
      const dx = snapped.x - drag.lastWorldX;
      const dy = snapped.y - drag.lastWorldY;
      if (Math.abs(dx) > 0.05 || Math.abs(dy) > 0.05) {
        drag.lastWorldX = snapped.x;
        drag.lastWorldY = snapped.y;
        drag.moved = true;
        setScene(
          client.dispatch({
            cmd: "translate_selected",
            dx,
            dy,
            recordUndo: false,
          })
        );
      }
      return;
    }

    if (drag.kind === "endpoint") {
      const snapped = client.snapPoint(rawW.x, rawW.y, [drag.nodeId], 9 / view.zoom);
      const patch =
        drag.which === "p1"
          ? { x1: snapped.x, y1: snapped.y }
          : { x2: snapped.x, y2: snapped.y };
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
      const snapped = client.snapPoint(rawW.x, rawW.y, [drag.nodeId], 8 / view.zoom);
      let minX = drag.origMinX;
      let minY = drag.origMinY;
      let maxX = drag.origMaxX;
      let maxY = drag.origMaxY;
      if (drag.handle.includes("w")) minX = Math.min(snapped.x, maxX - 4);
      if (drag.handle.includes("e")) maxX = Math.max(snapped.x, minX + 4);
      if (drag.handle.includes("n")) minY = Math.min(snapped.y, maxY - 4);
      if (drag.handle.includes("s")) maxY = Math.max(snapped.y, minY + 4);
      setScene(
        client.dispatch({
          cmd: "scale_node_bbox",
          id: drag.nodeId,
          x: minX,
          y: minY,
          w: maxX - minX,
          h: maxY - minY,
          recordUndo: false,
        })
      );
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
      drag.kind === "bezier-handle"
    ) {
      setScene(client.clearGuides());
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
      if (target?.kind === "richtext") {
        setEditingTextId(target.id);
      } else if (target?.kind === "path") {
        setTool("node");
      }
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
    <div className="app-shell">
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
            const next = client.loadTemplate(val);
            setScene(next);
            resetCurrentFileHandle(`${val}.svg`);
            setFileName(`${val}.svg`);
            setStatusMsg(`テンプレート「${val}」を読み込みました`);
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

        <button className="btn" onClick={() => void handleOpenFile()} title="SVGを開く (Cmd/Ctrl+O)">
          開く
        </button>
        <button
          className="btn btn-primary"
          onClick={() => void handleSaveSvg(true, false)}
          title="数式・部品データを保持したSVGとして保存 (Cmd/Ctrl+S)"
        >
          保存 (.svg)
        </button>
        <button
          className="btn"
          onClick={() => void handleSaveSvg(false, true)}
          title="メタデータなしの純粋なSVGを書き出し"
        >
          プレーンSVG
        </button>
        <button
          className="btn"
          onClick={() => {
            const svg = client.exportSvg(false);
            void exportPngFromSvg(svg, scene.doc.width, scene.doc.height, 3);
            setStatusMsg("高解像度 PNG (3x) を書き出しました");
          }}
        >
          PNG出力
        </button>
        <button
          className="btn"
          title="LaTeX \\includegraphics 用の軽量ベクターPDFを直接書き出し"
          onClick={() => {
            const b64 = client.exportPdfBase64();
            void saveDirectPdfFile(b64);
            setStatusMsg("ベクター PDF (.pdf) を直接書き出しました");
          }}
        >
          PDF保存
        </button>
        <button
          className="btn"
          title="OS印刷エンジン経由で日本語フォント埋め込みベクターPDF出力"
          onClick={() => {
            const svg = client.exportSvg(false);
            exportVectorPdfPrint(svg, scene.doc.width, scene.doc.height);
          }}
        >
          印刷PDF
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
            className="viewport-svg"
            onWheel={handleWheel}
            onPointerDown={onStagePointerDown}
            onPointerMove={onStagePointerMove}
            onPointerUp={onStagePointerUp}
            onDoubleClick={onStageDoubleClick}
          >
            <g transform={`translate(${view.panX}, ${view.panY}) scale(${view.zoom})`}>
              <defs>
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
                fill={scene.doc.background}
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

                return (
                  <g
                    key={node.id}
                    opacity={style.opacity}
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
                                ? "'Latin Modern Math', 'STIX Two Math', 'Cambria Math', 'Times New Roman', serif"
                                : "'Hiragino Mincho ProN', 'Yu Mincho', 'Noto Serif JP', 'STIX Two Text', serif"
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

              {/* Selection Bounding Boxes & Resize / Endpoint / Bezier Node Handles */}
              {selectedNodes.map((node) => {
                const b = node.render.bbox;
                const pad = 3 / view.zoom;
                return (
                  <g key={`sel-${node.id}`}>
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
              })}

              {/* Single Selection Endpoint or 8-Handle Resize Gizmos */}
              {tool === "select" && singleSelected && !singleSelected.locked && (
                <SelectionGizmos
                  node={singleSelected}
                  zoom={view.zoom}
                  onStartEndpoint={(which, e) => {
                    e.stopPropagation();
                    client.beginTransaction();
                    dragRef.current = {
                      kind: "endpoint",
                      nodeId: singleSelected.id,
                      which,
                    };
                  }}
                  onStartResize={(handle, e) => {
                    e.stopPropagation();
                    client.beginTransaction();
                    const b = singleSelected.render.bbox;
                    dragRef.current = {
                      kind: "resize",
                      nodeId: singleSelected.id,
                      handle,
                      origMinX: b.minX,
                      origMinY: b.minY,
                      origMaxX: b.maxX,
                      origMaxY: b.maxY,
                    };
                  }}
                />
              )}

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
            </g>
          </svg>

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
          onSelectIds={(ids) => setScene(client.dispatch({ cmd: "select", ids }))}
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
          {statusMsg} — ファイル: <strong>{getCurrentFileName() || fileName}</strong>{" "}
          ({isTauriDesktop() ? "Desktop Native" : "Web Client Standalone"})
        </span>
        <span>
          X: {Math.round(cursorWorld.x)} px, Y: {Math.round(cursorWorld.y)} px | オブジェクト:{" "}
          {scene.nodes.length} | ダブルクリックで数式再編集 / Space+ドラッグで画面移動
        </span>
      </footer>
    </div>
  );
};

interface SelectionGizmosProps {
  node: SceneNode;
  zoom: number;
  onStartEndpoint: (which: "p1" | "p2", e: React.PointerEvent) => void;
  onStartResize: (handle: string, e: React.PointerEvent) => void;
}

const SelectionGizmos: React.FC<SelectionGizmosProps> = ({
  node,
  zoom,
  onStartEndpoint,
  onStartResize,
}) => {
  const hs = 4.4 / zoom;

  if (node.kind === "line" || node.kind === "spring" || node.kind === "wave") {
    return (
      <g>
        <circle
          cx={node.x1 ?? 0}
          cy={node.y1 ?? 0}
          r={hs * 1.15}
          fill="#ffffff"
          stroke="#0284c7"
          strokeWidth={1.6 / zoom}
          style={{ cursor: "crosshair" }}
          onPointerDown={(e) => onStartEndpoint("p1", e)}
        />
        <circle
          cx={node.x2 ?? 0}
          cy={node.y2 ?? 0}
          r={hs * 1.15}
          fill="#ffffff"
          stroke="#0284c7"
          strokeWidth={1.6 / zoom}
          style={{ cursor: "crosshair" }}
          onPointerDown={(e) => onStartEndpoint("p2", e)}
        />
      </g>
    );
  }

  const b = node.render.bbox;
  const mx = (b.minX + b.maxX) * 0.5;
  const my = (b.minY + b.maxY) * 0.5;
  const handles: { id: string; x: number; y: number; cursor: string }[] = [
    { id: "nw", x: b.minX, y: b.minY, cursor: "nwse-resize" },
    { id: "n", x: mx, y: b.minY, cursor: "ns-resize" },
    { id: "ne", x: b.maxX, y: b.minY, cursor: "nesw-resize" },
    { id: "e", x: b.maxX, y: my, cursor: "ew-resize" },
    { id: "se", x: b.maxX, y: b.maxY, cursor: "nwse-resize" },
    { id: "s", x: mx, y: b.maxY, cursor: "ns-resize" },
    { id: "sw", x: b.minX, y: b.maxY, cursor: "nesw-resize" },
    { id: "w", x: b.minX, y: my, cursor: "ew-resize" },
  ];

  return (
    <g>
      {handles.map((h) => (
        <rect
          key={h.id}
          x={h.x - hs}
          y={h.y - hs}
          width={hs * 2}
          height={hs * 2}
          fill="#ffffff"
          stroke="#0284c7"
          strokeWidth={1.4 / zoom}
          style={{ cursor: h.cursor }}
          onPointerDown={(e) => onStartResize(h.id, e)}
        />
      ))}
    </g>
  );
};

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
