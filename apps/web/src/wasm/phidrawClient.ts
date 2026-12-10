import { PathNodeEditMode, RichTextLayout, SceneState, SnapGuide } from "../types";

interface WasmExports {
  memory: WebAssembly.Memory;
  phidraw_alloc(len: number): number;
  phidraw_dealloc(ptr: number, cap: number): void;
  phidraw_session_new(): number;
  phidraw_session_free(session: number): void;
  phidraw_dispatch(session: number, reqPtr: number, reqLen: number): number;
  phidraw_response_ptr(session: number): number;
  phidraw_load_font?(
    session: number,
    slotPtr: number,
    slotLen: number,
    dataPtr: number,
    dataLen: number
  ): number;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8");

export class PhiDrawWasmClient {
  private exports: WasmExports;
  private sessionPtr: number;
  private timesFontsLoaded = false;
  private timesFontsPromise: Promise<number> | null = null;

  private constructor(exports: WasmExports) {
    this.exports = exports;
    this.sessionPtr = exports.phidraw_session_new();
  }

  static async create(wasmUrl = "/phidraw_wasm.wasm"): Promise<PhiDrawWasmClient> {
    let instance: WebAssembly.Instance;
    if ("instantiateStreaming" in WebAssembly) {
      try {
        const res = await WebAssembly.instantiateStreaming(fetch(wasmUrl), {});
        instance = res.instance;
      } catch {
        const buf = await (await fetch(wasmUrl)).arrayBuffer();
        const res = await WebAssembly.instantiate(buf, {});
        instance = res.instance;
      }
    } else {
      const buf = await (await fetch(wasmUrl)).arrayBuffer();
      const res = await WebAssembly.instantiate(buf, {});
      instance = res.instance;
    }
    return new PhiDrawWasmClient(instance.exports as unknown as WasmExports);
  }

  loadFont(slot: string, bytes: Uint8Array): boolean {
    if (!this.exports.phidraw_load_font) return false;
    if (bytes.byteLength === 0 && slot !== "cjk") return false;
    const slotBytes = encoder.encode(slot);
    const slotPtr = this.exports.phidraw_alloc(slotBytes.byteLength);
    const dataPtr = bytes.byteLength > 0 ? this.exports.phidraw_alloc(bytes.byteLength) : 0;
    try {
      new Uint8Array(this.exports.memory.buffer, slotPtr, slotBytes.byteLength).set(slotBytes);
      if (bytes.byteLength > 0) {
        new Uint8Array(this.exports.memory.buffer, dataPtr, bytes.byteLength).set(bytes);
      }
      return (
        this.exports.phidraw_load_font(
          this.sessionPtr,
          slotPtr,
          slotBytes.byteLength,
          dataPtr,
          bytes.byteLength
        ) === 1
      );
    } finally {
      this.exports.phidraw_dealloc(slotPtr, slotBytes.byteLength);
      if (bytes.byteLength > 0) {
        this.exports.phidraw_dealloc(dataPtr, bytes.byteLength);
      }
    }
  }

  clearCjkFont(): void {
    this.loadFont("cjk", new Uint8Array(0));
  }

  async loadBundledFonts(): Promise<number> {
    const entries: [string, string][] = [
      ["math", "/fonts/NewCMMath-Regular.otf"],
      ["roman_regular", "/fonts/lmroman10-regular.otf"],
      ["roman_italic", "/fonts/lmroman10-italic.otf"],
      ["roman_bold", "/fonts/lmroman10-bold.otf"],
      ["roman_bold_italic", "/fonts/lmroman10-bolditalic.otf"],
    ];
    let loaded = 0;
    await Promise.all(
      entries.map(async ([slot, url]) => {
        try {
          const res = await fetch(url);
          if (!res.ok) return;
          const buf = await res.arrayBuffer();
          if (this.loadFont(slot, new Uint8Array(buf))) {
            loaded += 1;
          }
        } catch {
          // Ignore missing optional fonts
        }
      })
    );
    return loaded;
  }

  isTimesFontsLoaded(): boolean {
    return this.timesFontsLoaded;
  }

  /** Lazily fetches & parses TeX Gyre Termes (Times) math + text OTFs only when needed. */
  async loadTimesFonts(): Promise<number> {
    if (this.timesFontsLoaded) return 5;
    if (this.timesFontsPromise) return this.timesFontsPromise;
    const entries: [string, string][] = [
      ["times_math", "/fonts/texgyretermes-math.otf"],
      ["times_regular", "/fonts/texgyretermes-regular.otf"],
      ["times_italic", "/fonts/texgyretermes-italic.otf"],
      ["times_bold", "/fonts/texgyretermes-bold.otf"],
      ["times_bold_italic", "/fonts/texgyretermes-bolditalic.otf"],
    ];
    this.timesFontsPromise = (async () => {
      let loaded = 0;
      await Promise.all(
        entries.map(async ([slot, url]) => {
          try {
            const res = await fetch(url);
            if (!res.ok) return;
            const buf = await res.arrayBuffer();
            if (this.loadFont(slot, new Uint8Array(buf))) {
              loaded += 1;
            }
          } catch {
            // Ignore missing optional fonts
          }
        })
      );
      if (loaded > 0) {
        this.timesFontsLoaded = true;
      }
      this.timesFontsPromise = null;
      return loaded;
    })();
    return this.timesFontsPromise;
  }

  dispatch<T = SceneState>(payload: Record<string, unknown>): T {
    const jsonBytes = encoder.encode(JSON.stringify(payload));
    const reqLen = jsonBytes.byteLength;
    const reqPtr = this.exports.phidraw_alloc(reqLen);
    try {
      const memIn = new Uint8Array(this.exports.memory.buffer, reqPtr, reqLen);
      memIn.set(jsonBytes);
      const respLen = this.exports.phidraw_dispatch(this.sessionPtr, reqPtr, reqLen);
      const respPtr = this.exports.phidraw_response_ptr(this.sessionPtr);
      const respBytes = new Uint8Array(this.exports.memory.buffer, respPtr, respLen);
      const text = decoder.decode(respBytes);
      return JSON.parse(text) as T;
    } finally {
      this.exports.phidraw_dealloc(reqPtr, reqLen);
    }
  }

  getScene(): SceneState {
    return this.dispatch<SceneState>({ cmd: "get_scene" });
  }

  beginTransaction(): void {
    this.dispatch<{ ok: boolean }>({ cmd: "begin_transaction" });
  }

  endTransaction(): SceneState {
    return this.dispatch<SceneState>({ cmd: "end_transaction" });
  }

  clearGuides(): SceneState {
    return this.dispatch<SceneState>({ cmd: "clear_guides" });
  }

  select(
    ids: number[],
    opts: { expandGroups?: boolean; exitGroupIfOutside?: boolean } = {}
  ): SceneState {
    return this.dispatch<SceneState>({
      cmd: "select",
      ids,
      ...(opts.expandGroups ? { expandGroups: true } : {}),
      ...(opts.exitGroupIfOutside ? { exitGroupIfOutside: true } : {}),
    });
  }

  selectAll(): SceneState {
    return this.dispatch<SceneState>({ cmd: "select_all" });
  }

  groupSelected(name?: string): SceneState {
    return this.dispatch<SceneState>({
      cmd: "group_selected",
      ...(name ? { name } : {}),
    });
  }

  ungroupSelected(): SceneState {
    return this.dispatch<SceneState>({ cmd: "ungroup_selected" });
  }

  enterGroup(target: { nodeId?: number; groupId?: number }): SceneState {
    return this.dispatch<SceneState>({
      cmd: "enter_group",
      ...(target.nodeId !== undefined ? { nodeId: target.nodeId } : {}),
      ...(target.groupId !== undefined ? { groupId: target.groupId } : {}),
    });
  }

  exitGroup(toTop = false): SceneState {
    return this.dispatch<SceneState>({ cmd: "exit_group", toTop });
  }

  setGroupProps(
    groupId: number,
    patch: { name?: string; visible?: boolean; locked?: boolean }
  ): SceneState {
    return this.dispatch<SceneState>({
      cmd: "set_group_props",
      groupId,
      ...patch,
    });
  }

  moveSelectedFromBaseline(
    rawDx: number,
    rawDy: number,
    threshold = 8,
    lockX = false,
    lockY = false,
    disableSnap = false
  ): SceneState {
    return this.dispatch<SceneState>({
      cmd: "move_selected_from_baseline",
      rawDx,
      rawDy,
      threshold,
      lockX,
      lockY,
      disableSnap,
    });
  }

  scaleSelectedFromBaseline(
    origMinX: number,
    origMinY: number,
    origMaxX: number,
    origMaxY: number,
    x: number,
    y: number,
    w: number,
    h: number
  ): SceneState {
    return this.dispatch<SceneState>({
      cmd: "scale_selected_from_baseline",
      origMinX,
      origMinY,
      origMaxX,
      origMaxY,
      x,
      y,
      w,
      h,
    });
  }

  rotateSelectedFromBaseline(deltaDeg: number, cx: number, cy: number): SceneState {
    return this.dispatch<SceneState>({
      cmd: "rotate_selected_from_baseline",
      deltaDeg,
      cx,
      cy,
    });
  }

  duplicateSelected(
    offsetX = 18,
    offsetY = 18,
    beginTransform = false
  ): SceneState {
    return this.dispatch<SceneState>({
      cmd: "duplicate_selected",
      offsetX,
      offsetY,
      beginTransform,
    });
  }

  pasteNodes(nodes: Record<string, unknown>[], offsetX = 20, offsetY = 20): SceneState {
    return this.dispatch<SceneState>({
      cmd: "paste_nodes",
      nodes,
      offsetX,
      offsetY,
    });
  }

  undo(): SceneState {
    return this.dispatch<SceneState>({ cmd: "undo" });
  }

  redo(): SceneState {
    return this.dispatch<SceneState>({ cmd: "redo" });
  }

  loadTemplate(name: string): SceneState {
    return this.dispatch<SceneState>({ cmd: "load_template", name });
  }

  hitTest(x: number, y: number, tolerance = 6): number | null {
    const r = this.dispatch<{ ok: boolean; hitId: number | null }>({
      cmd: "hit_test",
      x,
      y,
      tolerance,
    });
    return r.hitId;
  }

  snapPoint(
    x: number,
    y: number,
    excludeIds: number[] = [],
    threshold = 9
  ): { x: number; y: number; guides: SnapGuide[] } {
    return this.dispatch<{ ok: boolean; x: number; y: number; guides: SnapGuide[] }>({
      cmd: "snap_point",
      x,
      y,
      excludeIds,
      threshold,
    });
  }

  fitCanvasToContent(marginPx = 12, selectedOnly = false): SceneState {
    return this.dispatch<SceneState>({
      cmd: "fit_canvas_to_content",
      marginPx,
      selectedOnly,
    });
  }

  exportSvg(
    includeMetadataOrOpts:
      | boolean
      | {
          includeMetadata?: boolean;
          outlineText?: boolean;
          cropMarginPx?: number | null;
          physicalMm?: boolean;
        } = true
  ): string {
    const opts =
      typeof includeMetadataOrOpts === "boolean"
        ? { includeMetadata: includeMetadataOrOpts }
        : includeMetadataOrOpts;
    const payload: Record<string, unknown> = {
      cmd: "export_svg",
      includeMetadata: opts.includeMetadata ?? true,
      outlineText: opts.outlineText ?? false,
      physicalMm: opts.physicalMm ?? false,
    };
    if (opts.cropMarginPx !== undefined && opts.cropMarginPx !== null) {
      payload.cropMarginPx = opts.cropMarginPx;
    }
    const r = this.dispatch<{ ok: boolean; svg: string }>(payload);
    return r.svg;
  }

  exportPdfBase64(
    opts: { cropMarginPx?: number | null; ptPerPx?: number } = {}
  ): string {
    const payload: Record<string, unknown> = {
      cmd: "export_pdf",
      ptPerPx: opts.ptPerPx ?? 0.75,
    };
    if (opts.cropMarginPx !== undefined && opts.cropMarginPx !== null) {
      payload.cropMarginPx = opts.cropMarginPx;
    }
    const r = this.dispatch<{ ok: boolean; base64Pdf: string }>(payload);
    return r.base64Pdf;
  }

  insertComponent(preset: string, cx?: number, cy?: number): SceneState {
    return this.dispatch<SceneState>({
      cmd: "insert_component",
      preset,
      ...(cx !== undefined ? { cx } : {}),
      ...(cy !== undefined ? { cy } : {}),
    });
  }

  insertCustomComponent(
    name: string,
    nodes: Record<string, unknown>[],
    cx?: number,
    cy?: number
  ): SceneState {
    return this.dispatch<SceneState>({
      cmd: "insert_custom_component",
      name,
      nodes,
      ...(cx !== undefined ? { cx } : {}),
      ...(cy !== undefined ? { cy } : {}),
    });
  }

  insertPathNode(
    id: number,
    segIndex: number,
    t = 0.5
  ): SceneState & { insertedIndex?: number } {
    return this.dispatch<SceneState & { insertedIndex?: number }>({
      cmd: "insert_path_node",
      id,
      segIndex,
      t,
    });
  }

  insertPathNodesMidpoints(
    id: number,
    indices: number[]
  ): SceneState & { insertedIndices?: number[] } {
    return this.dispatch<SceneState & { insertedIndices?: number[] }>({
      cmd: "insert_path_nodes_midpoints",
      id,
      indices,
    });
  }

  deletePathNodes(id: number, indices: number[]): SceneState {
    return this.dispatch<SceneState>({
      cmd: "delete_path_nodes",
      id,
      indices,
    });
  }

  setPathNodeMode(
    id: number,
    indices: number[],
    mode: PathNodeEditMode
  ): SceneState {
    return this.dispatch<SceneState>({
      cmd: "set_path_node_mode",
      id,
      indices,
      mode,
    });
  }

  convertPathSegments(
    id: number,
    indices: number[],
    toCurve: boolean
  ): SceneState {
    return this.dispatch<SceneState>({
      cmd: "convert_path_segments",
      id,
      indices,
      toCurve,
    });
  }

  togglePathClosed(id: number): SceneState {
    return this.dispatch<SceneState>({
      cmd: "toggle_path_closed",
      id,
    });
  }

  reversePath(id: number): SceneState {
    return this.dispatch<SceneState>({
      cmd: "reverse_path",
      id,
    });
  }

  importSvg(svg: string): SceneState {
    return this.dispatch<SceneState>({ cmd: "import_svg", svg });
  }

  previewMath(source: string, fontSize = 18): RichTextLayout {
    const r = this.dispatch<{ ok: boolean; layout: RichTextLayout }>({
      cmd: "preview_math",
      source,
      fontSize,
    });
    return r.layout;
  }
}
