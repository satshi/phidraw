// Unified Platform Bridge for Web Browser (PWA / Static Web) and Tauri v2 Native Desktop (macOS / Windows / Linux)
import { CustomPart, DisplayUnit, ExportPrefs } from "../types";

export const PX_PER_PT = 96 / 72; // 1.3333...
export const PX_PER_MM = 96 / 25.4; // 3.7795275...

declare global {
  interface Window {
    __TAURI_INTERNALS__?: {
      invoke: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
    };
    showOpenFilePicker?: (opts?: unknown) => Promise<FileSystemFileHandle[]>;
    showSaveFilePicker?: (opts?: unknown) => Promise<FileSystemFileHandle>;
  }
}

export function isTauriDesktop(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

export function isMacPlatform(): boolean {
  if (typeof navigator === "undefined") return false;
  const plat = (navigator.platform || navigator.userAgent || "").toLowerCase();
  return plat.includes("mac");
}

export function getPlatformLabel(): string {
  if (!isTauriDesktop()) return "Web Client";
  const plat = (typeof navigator !== "undefined" ? navigator.platform || navigator.userAgent : "").toLowerCase();
  if (plat.includes("mac")) return "macOS Native";
  if (plat.includes("win")) return "Windows Native";
  if (plat.includes("linux") || plat.includes("x11")) return "Linux Native";
  return "Desktop Native";
}

export const MOD_KEY = isMacPlatform() ? "⌘" : "Ctrl+";
export const ALT_KEY = isMacPlatform() ? "⌥" : "Alt+";
export const SHIFT_KEY = isMacPlatform() ? "⇧" : "Shift+";

export interface CjkFontStatus {
  hasCjk: boolean;
  cjkName: string | null;
  isCustom: boolean;
}

let activeWebFileHandle: FileSystemFileHandle | null = null;
let activeDesktopPath: string | null = null;
let currentFileName = "diagram.svg";

export function getCurrentFileName(): string {
  return currentFileName;
}

export function resetCurrentFileHandle(name = "diagram.svg"): void {
  activeWebFileHandle = null;
  activeDesktopPath = null;
  currentFileName = name;
}

export async function openSvgFile(): Promise<{ name: string; content: string } | null> {
  if (isTauriDesktop() && window.__TAURI_INTERNALS__) {
    try {
      const res = await window.__TAURI_INTERNALS__.invoke<{
        path: string;
        name: string;
        content: string;
      } | null>("open_svg_file");
      if (res) {
        activeDesktopPath = res.path;
        currentFileName = res.name;
        return { name: res.name, content: res.content };
      }
      return null;
    } catch {
      // Fallback to browser file input below
    }
  }

  if (typeof window.showOpenFilePicker === "function") {
    try {
      const [handle] = await window.showOpenFilePicker({
        types: [
          {
            description: "SVG Vector Diagram",
            accept: { "image/svg+xml": [".svg"] },
          },
        ],
        multiple: false,
      });
      if (handle) {
        const file = await handle.getFile();
        const content = await file.text();
        activeWebFileHandle = handle;
        currentFileName = file.name;
        return { name: file.name, content };
      }
    } catch {
      return null;
    }
  }

  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".svg,image/svg+xml";
    input.onchange = async () => {
      const file = input.files?.[0];
      if (!file) {
        resolve(null);
        return;
      }
      const content = await file.text();
      currentFileName = file.name;
      resolve({ name: file.name, content });
    };
    input.click();
  });
}

export async function openSvgFromNativePath(
  path: string
): Promise<{ name: string; content: string } | null> {
  if (!isTauriDesktop() || !window.__TAURI_INTERNALS__) return null;
  try {
    const res = await window.__TAURI_INTERNALS__.invoke<{
      path: string;
      name: string;
      content: string;
    }>("read_svg_path", { path });
    if (res) {
      activeDesktopPath = res.path;
      currentFileName = res.name;
      return { name: res.name, content: res.content };
    }
  } catch {
    // ignore read failure
  }
  return null;
}

export async function saveSvgFile(
  svgContent: string,
  options: { saveAs?: boolean; suggestedName?: string } = {}
): Promise<string | null> {
  const suggested = options.suggestedName || currentFileName || "diagram.svg";

  if (isTauriDesktop() && window.__TAURI_INTERNALS__) {
    try {
      const targetPath = options.saveAs ? null : activeDesktopPath;
      const saved = await window.__TAURI_INTERNALS__.invoke<{
        path: string;
        name: string;
      } | null>("save_svg_file", {
        content: svgContent,
        path: targetPath,
        suggestedName: suggested,
      });
      if (saved) {
        activeDesktopPath = saved.path;
        currentFileName = saved.name;
        return saved.name;
      }
      return null;
    } catch {
      // Fallback to browser download below
    }
  }

  if (typeof window.showSaveFilePicker === "function") {
    try {
      let handle = options.saveAs ? null : activeWebFileHandle;
      if (!handle) {
        handle = await window.showSaveFilePicker({
          suggestedName: suggested,
          types: [
            {
              description: "PhiDraw SVG Diagram",
              accept: { "image/svg+xml": [".svg"] },
            },
          ],
        });
      }
      const writable = await handle.createWritable();
      await writable.write(svgContent);
      await writable.close();
      activeWebFileHandle = handle;
      currentFileName = handle.name;
      return handle.name;
    } catch {
      return null;
    }
  }

  triggerBlobDownload(
    new Blob([svgContent], { type: "image/svg+xml;charset=utf-8" }),
    suggested
  );
  currentFileName = suggested;
  return suggested;
}

export async function exportPngFromSvg(
  svgContent: string,
  width: number,
  height: number,
  scale = 3
): Promise<void> {
  const svgBlob = new Blob([svgContent], { type: "image/svg+xml;charset=utf-8" });
  const url = URL.createObjectURL(svgBlob);
  try {
    const img = new Image();
    await new Promise<void>((resolve, reject) => {
      img.onload = () => resolve();
      img.onerror = () => reject(new Error("SVG rasterize load failed"));
      img.src = url;
    });
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(width * scale);
    canvas.height = Math.round(height * scale);
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.scale(scale, scale);
    ctx.drawImage(img, 0, 0, width, height);

    const baseName = currentFileName.replace(/\.svg$/i, "") + ".png";
    if (isTauriDesktop() && window.__TAURI_INTERNALS__) {
      const dataUrl = canvas.toDataURL("image/png");
      const base64 = dataUrl.replace(/^data:image\/png;base64,/, "");
      try {
        await window.__TAURI_INTERNALS__.invoke("save_png_file", {
          base64Png: base64,
          suggestedName: baseName,
        });
        return;
      } catch {
        // Fallback to download
      }
    }

    const pngBlob = await new Promise<Blob | null>((res) => canvas.toBlob(res, "image/png"));
    if (pngBlob) {
      triggerBlobDownload(pngBlob, baseName);
    }
  } finally {
    URL.revokeObjectURL(url);
  }
}

export async function saveDirectPdfFile(base64Pdf: string): Promise<void> {
  const pdfName = (currentFileName || "diagram.svg").replace(/\.svg$/i, "") + ".pdf";
  if (isTauriDesktop() && window.__TAURI_INTERNALS__) {
    try {
      await window.__TAURI_INTERNALS__.invoke("save_pdf_file", {
        base64Pdf,
        suggestedName: pdfName,
      });
      return;
    } catch {
      // Fallback to browser download
    }
  }
  const binary = atob(base64Pdf);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    bytes[i] = binary.charCodeAt(i);
  }
  triggerBlobDownload(new Blob([bytes], { type: "application/pdf" }), pdfName);
}

export async function exportPublicationPdf(
  roundtripSvg: string,
  cropMarginPx: number | null,
  fallbackBase64Pdf: () => string
): Promise<string | null> {
  const pdfName = (currentFileName || "diagram.svg").replace(/\.svg$/i, "") + ".pdf";
  if (isTauriDesktop() && window.__TAURI_INTERNALS__) {
    try {
      const saved = await window.__TAURI_INTERNALS__.invoke<string | null>(
        "export_native_pdf",
        {
          roundtripSvg,
          cropMarginPx,
          ptPerPx: 0.75,
          suggestedName: pdfName,
        }
      );
      return saved;
    } catch {
      // Fallback to WASM PDF below
    }
  }
  await saveDirectPdfFile(fallbackBase64Pdf());
  return pdfName;
}

export async function exportOutlinedSvgFile(
  roundtripSvg: string,
  cropMarginPx: number | null,
  physicalMm: boolean,
  fallbackOutlinedSvg: () => string
): Promise<string | null> {
  const outName =
    (currentFileName || "diagram.svg").replace(/\.svg$/i, "") + ".outlined.svg";
  if (isTauriDesktop() && window.__TAURI_INTERNALS__) {
    try {
      const saved = await window.__TAURI_INTERNALS__.invoke<string | null>(
        "export_native_outlined_svg",
        {
          roundtripSvg,
          cropMarginPx,
          physicalMm,
          suggestedName: outName,
        }
      );
      return saved;
    } catch {
      // Fallback to WASM SVG below
    }
  }
  return saveSvgFile(fallbackOutlinedSvg(), { saveAs: true, suggestedName: outName });
}

export function syncWindowState(fileName: string, dirty: boolean): void {
  const title = `${dirty ? "● " : ""}${fileName} — PhiDraw`;
  document.title = title;
  if (isTauriDesktop() && window.__TAURI_INTERNALS__) {
    void window.__TAURI_INTERNALS__
      .invoke("set_window_state", { title, dirty })
      .catch(() => {});
  }
}

export function exportVectorPdfPrint(svgContent: string, width: number, height: number): void {
  const iframe = document.createElement("iframe");
  iframe.style.position = "fixed";
  iframe.style.right = "0";
  iframe.style.bottom = "0";
  iframe.style.width = "0";
  iframe.style.height = "0";
  iframe.style.border = "0";
  document.body.appendChild(iframe);

  const doc = iframe.contentWindow?.document;
  if (!doc) {
    document.body.removeChild(iframe);
    return;
  }

  doc.open();
  doc.write(`<!doctype html>
<html>
<head>
  <title>${currentFileName.replace(/\.svg$/i, "")}</title>
  <style>
    @page { size: ${width}px ${height}px; margin: 0; }
    html, body { margin: 0; padding: 0; width: ${width}px; height: ${height}px; overflow: hidden; }
    svg { display: block; width: ${width}px; height: ${height}px; }
  </style>
</head>
<body>${svgContent}</body>
</html>`);
  doc.close();

  setTimeout(() => {
    iframe.contentWindow?.focus();
    iframe.contentWindow?.print();
    setTimeout(() => {
      if (iframe.parentNode) {
        iframe.parentNode.removeChild(iframe);
      }
    }, 1500);
  }, 150);
}

function triggerBlobDownload(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

const AUTOSAVE_KEY = "phidraw.autosave.v1";
const DEFAULT_PREAMBLE_KEY = "phidraw.defaultPreamble.v1";
const UNIT_KEY = "phidraw.unit.v1";
const EXPORT_PREFS_KEY = "phidraw.exportPrefs.v1";
const MY_PARTS_KEY = "phidraw.myParts.v1";

export function saveAutosaveSvg(svg: string): void {
  try {
    localStorage.setItem(AUTOSAVE_KEY, svg);
  } catch {
    // ignore storage quota errors
  }
}

export function loadAutosaveSvg(): string | null {
  try {
    return localStorage.getItem(AUTOSAVE_KEY);
  } catch {
    return null;
  }
}

export function saveDefaultPreamble(preamble: string): void {
  try {
    localStorage.setItem(DEFAULT_PREAMBLE_KEY, preamble);
  } catch {
    // ignore
  }
}

export function loadDefaultPreamble(): string | null {
  try {
    return localStorage.getItem(DEFAULT_PREAMBLE_KEY);
  } catch {
    return null;
  }
}

export function savePreferredUnit(unit: DisplayUnit): void {
  try {
    localStorage.setItem(UNIT_KEY, unit);
  } catch {
    // ignore
  }
}

export function loadPreferredUnit(): DisplayUnit {
  try {
    const v = localStorage.getItem(UNIT_KEY);
    if (v === "mm" || v === "pt" || v === "px") return v;
  } catch {
    // ignore
  }
  return "mm";
}

export function saveExportPrefs(prefs: ExportPrefs): void {
  try {
    localStorage.setItem(EXPORT_PREFS_KEY, JSON.stringify(prefs));
  } catch {
    // ignore
  }
}

export function loadExportPrefs(): ExportPrefs {
  try {
    const raw = localStorage.getItem(EXPORT_PREFS_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<ExportPrefs>;
      return {
        autoCrop: typeof parsed.autoCrop === "boolean" ? parsed.autoCrop : true,
        cropMarginPt:
          typeof parsed.cropMarginPt === "number" && Number.isFinite(parsed.cropMarginPt)
            ? Math.max(0, Math.min(80, parsed.cropMarginPt))
            : 6,
      };
    }
  } catch {
    // ignore
  }
  return { autoCrop: true, cropMarginPt: 6 };
}

function parseCustomPartsJson(raw: string | null): CustomPart[] {
  if (!raw) return [];
  try {
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (item): item is CustomPart =>
        Boolean(item) &&
        typeof item === "object" &&
        typeof (item as CustomPart).id === "string" &&
        typeof (item as CustomPart).name === "string" &&
        Array.isArray((item as CustomPart).nodes)
    );
  } catch {
    return [];
  }
}

export async function loadMyParts(): Promise<CustomPart[]> {
  let localParts: CustomPart[] = [];
  try {
    localParts = parseCustomPartsJson(localStorage.getItem(MY_PARTS_KEY));
  } catch {
    localParts = [];
  }

  if (isTauriDesktop() && window.__TAURI_INTERNALS__) {
    try {
      const raw = await window.__TAURI_INTERNALS__.invoke<string>("load_my_parts");
      const nativeParts = parseCustomPartsJson(raw);
      if (nativeParts.length > 0) {
        try {
          localStorage.setItem(MY_PARTS_KEY, JSON.stringify(nativeParts));
        } catch {
          // ignore
        }
        return nativeParts;
      }
      if (localParts.length > 0) {
        await saveMyParts(localParts);
        return localParts;
      }
      return [];
    } catch {
      // Fallback to localStorage below
    }
  }

  return localParts;
}

export async function saveMyParts(parts: CustomPart[]): Promise<void> {
  const json = JSON.stringify(parts);
  try {
    localStorage.setItem(MY_PARTS_KEY, json);
  } catch {
    // ignore storage quota errors
  }

  if (isTauriDesktop() && window.__TAURI_INTERNALS__) {
    try {
      await window.__TAURI_INTERNALS__.invoke("save_my_parts", { json });
    } catch {
      // ignore
    }
  }
}

export async function exportMyPartsJsonFile(parts: CustomPart[]): Promise<boolean> {
  const json = JSON.stringify(parts, null, 2);
  const fileName = "phidraw-my-parts.json";
  if (typeof window.showSaveFilePicker === "function") {
    try {
      const handle = await window.showSaveFilePicker({
        suggestedName: fileName,
        types: [
          {
            description: "PhiDraw My Parts JSON",
            accept: { "application/json": [".json"] },
          },
        ],
      });
      const writable = await handle.createWritable();
      await writable.write(json);
      await writable.close();
      return true;
    } catch {
      return false;
    }
  }
  triggerBlobDownload(new Blob([json], { type: "application/json;charset=utf-8" }), fileName);
  return true;
}

export async function importMyPartsJsonFile(): Promise<CustomPart[] | null> {
  if (typeof window.showOpenFilePicker === "function") {
    try {
      const [handle] = await window.showOpenFilePicker({
        types: [
          {
            description: "PhiDraw My Parts JSON",
            accept: { "application/json": [".json"] },
          },
        ],
        multiple: false,
      });
      if (!handle) return null;
      const file = await handle.getFile();
      return parseCustomPartsJson(await file.text());
    } catch {
      return null;
    }
  }
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".json,application/json";
    input.onchange = async () => {
      const file = input.files?.[0];
      if (!file) {
        resolve(null);
        return;
      }
      resolve(parseCustomPartsJson(await file.text()));
    };
    input.click();
  });
}

// Native Desktop CJK Font Management (macOS / Windows / Linux)
export async function getNativeFontStatus(): Promise<CjkFontStatus | null> {
  if (!isTauriDesktop() || !window.__TAURI_INTERNALS__) return null;
  try {
    return await window.__TAURI_INTERNALS__.invoke<CjkFontStatus>("get_native_font_status");
  } catch {
    return null;
  }
}

export async function pickNativeCjkFont(): Promise<CjkFontStatus | null> {
  if (!isTauriDesktop() || !window.__TAURI_INTERNALS__) return null;
  return await window.__TAURI_INTERNALS__.invoke<CjkFontStatus | null>("pick_native_cjk_font");
}

export async function resetNativeCjkFont(): Promise<CjkFontStatus | null> {
  if (!isTauriDesktop() || !window.__TAURI_INTERNALS__) return null;
  try {
    return await window.__TAURI_INTERNALS__.invoke<CjkFontStatus>("reset_native_cjk_font");
  } catch {
    return null;
  }
}

// Web IndexedDB CJK Font Persistence (handles multi-MB .ttf / .otf / .ttc offline)
const FONT_IDB_NAME = "phidraw_assets_v1";
const FONT_IDB_STORE = "fonts";
const FONT_IDB_KEY = "cjk_primary";

function openFontDb(): Promise<IDBDatabase | null> {
  if (typeof indexedDB === "undefined") return Promise.resolve(null);
  return new Promise((resolve) => {
    try {
      const req = indexedDB.open(FONT_IDB_NAME, 1);
      req.onupgradeneeded = () => {
        const db = req.result;
        if (!db.objectStoreNames.contains(FONT_IDB_STORE)) {
          db.createObjectStore(FONT_IDB_STORE);
        }
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

export async function saveWebCjkFont(name: string, bytes: Uint8Array): Promise<void> {
  const db = await openFontDb();
  if (!db) return;
  await new Promise<void>((resolve) => {
    try {
      const tx = db.transaction(FONT_IDB_STORE, "readwrite");
      tx.objectStore(FONT_IDB_STORE).put({ name, bytes }, FONT_IDB_KEY);
      tx.oncomplete = () => resolve();
      tx.onerror = () => resolve();
    } catch {
      resolve();
    }
  });
}

export async function loadWebCjkFont(): Promise<{ name: string; bytes: Uint8Array } | null> {
  const db = await openFontDb();
  if (!db) return null;
  return new Promise((resolve) => {
    try {
      const tx = db.transaction(FONT_IDB_STORE, "readonly");
      const req = tx.objectStore(FONT_IDB_STORE).get(FONT_IDB_KEY);
      req.onsuccess = () => {
        const val = req.result as { name?: string; bytes?: Uint8Array | ArrayBuffer } | undefined;
        if (val && typeof val.name === "string" && val.bytes) {
          const u8 =
            val.bytes instanceof Uint8Array ? val.bytes : new Uint8Array(val.bytes);
          if (u8.byteLength > 0) {
            resolve({ name: val.name, bytes: u8 });
            return;
          }
        }
        resolve(null);
      };
      req.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

export async function clearWebCjkFont(): Promise<void> {
  const db = await openFontDb();
  if (!db) return;
  await new Promise<void>((resolve) => {
    try {
      const tx = db.transaction(FONT_IDB_STORE, "readwrite");
      tx.objectStore(FONT_IDB_STORE).delete(FONT_IDB_KEY);
      tx.oncomplete = () => resolve();
      tx.onerror = () => resolve();
    } catch {
      resolve();
    }
  });
}

export async function pickWebFontFile(): Promise<{ name: string; bytes: Uint8Array } | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".otf,.ttf,.ttc,font/otf,font/ttf";
    input.onchange = async () => {
      const file = input.files?.[0];
      if (!file) {
        resolve(null);
        return;
      }
      const buf = await file.arrayBuffer();
      resolve({ name: file.name, bytes: new Uint8Array(buf) });
    };
    input.click();
  });
}
