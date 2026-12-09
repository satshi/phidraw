import { RichTextLayout, SceneState, SnapGuide } from "../types";

interface WasmExports {
  memory: WebAssembly.Memory;
  phidraw_alloc(len: number): number;
  phidraw_dealloc(ptr: number, cap: number): void;
  phidraw_session_new(): number;
  phidraw_session_free(session: number): void;
  phidraw_dispatch(session: number, reqPtr: number, reqLen: number): number;
  phidraw_response_ptr(session: number): number;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8");

export class PhiDrawWasmClient {
  private exports: WasmExports;
  private sessionPtr: number;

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

  clearGuides(): SceneState {
    return this.dispatch<SceneState>({ cmd: "clear_guides" });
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

  exportSvg(includeMetadata = true): string {
    const r = this.dispatch<{ ok: boolean; svg: string }>({
      cmd: "export_svg",
      includeMetadata,
    });
    return r.svg;
  }

  exportPdfBase64(): string {
    const r = this.dispatch<{ ok: boolean; base64Pdf: string }>({
      cmd: "export_pdf",
    });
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
