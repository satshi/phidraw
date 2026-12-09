// Unified Platform Bridge for Web Browser (PWA / Static Web) and Tauri v2 Native Desktop (macOS / Windows / Linux)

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
