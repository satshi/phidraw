# PhiDraw アーキテクチャ設計書

**プラグイン不要の軽量 LaTeX 数式混在テキストを備えた、物理・理工系特化クロスプラットフォーム・ベクタードローソフト（macOS / Windows / Linux ネイティブ & Web）**

---

## 1. 確定した設計方針（Design Decisions）

1. **数式エンジン方針: LaTeX 記法特化 & 軽量性最優先**
   - 入力記法は理工系標準の **LaTeX 数式記法（`$ ... $` / `$$ ... $$`）** に一本化する。
   - 重厚な汎用組版コンパイラ全体を抱え込まず、**純 Rust 製の軽量 LaTeX 数式パーサー + OpenType `MATH` テーブル（`ttf-parser` / `skrifa`）ベースの自前レイアウトエンジン** を構築することで、Web 版の WASM バイナリサイズ極小化・瞬時起動・リアルタイム（< 1ms）プレビューを実現する。
2. **ターゲット領域: 物理・理工系作図（論文・講義スライド）に最適化**
   - Inkscape ライクな汎用ベクター編集（ベジェ曲線・ノード編集・ブーリアン演算・スナップ・レイヤー）に加え、物理図版で頻出する **矢印マーカー・角度円弧（$\theta$）・斜線ハッチング（壁/地面/断面）・バネ（コイル）・波線・座標軸** をファーストクラス機能として備える。
3. **動作・保存形態: 完全クライアント完結型（サーバーレス / オフライン動作）**
   - クラウド同期やサーバー通信を一切必要とせず、Web 版（静的配信 + PWA オフライン動作）もネイティブ版（Tauri v2: macOS / Windows / Linux）も 100% ローカルで完結する。
   - ネイティブ保存形式は **「ラウンドトリップ拡張 SVG（`.svg`）」** とし、どのビューアでも崩れないアウトライン `<path>` 描画と、`phi:source` 名前空間属性による数式・パラメトリック図形の完全再編集を両立する。

---

## 2. システム全体構成

```mermaid
flowchart TD
    subgraph UI["共通フロントエンド (apps/web: TypeScript + React + Vite)"]
        Toolbar["ツールバー (選択・図形・ペン・バネ/波線・文字+数式)"]
        CanvasView["高DPI Canvas ビューポート + 操作ギズモオーバーレイ"]
        MathEditor["インライン IME & LaTeX 数式ライブエディタ"]
        Inspector["プロパティインスペクタ (座標・線/矢印・ハッチング・マクロ)"]
    end

    subgraph Platform["PlatformBridge (環境差分吸収)"]
        WebBridge["Web Bridge (File System Access API / LocalStorage / Download)"]
        TauriBridge["Desktop Bridge (Tauri v2 Native File Dialog / FS / Clipboard)"]
    end

    subgraph RustWorkspace["共有 Rust ワークスペース (Native & WASM)"]
        Core["crates/phidraw-core: シーングラフ・Undo/Redo・図形/物理プリミティブ・拡張SVG入出力"]
        Math["crates/phidraw-math: 軽量 LaTeX 数式パーサー・マクロ展開・数式ボックス組版 & ベクターパス生成"]
        Wasm["crates/phidraw-wasm: wasm-bindgen ブリッジ (Web / Tauri WebView 共通)"]
    end

    UI --> Wasm
    Wasm --> Core
    Core --> Math
    UI --> Platform
    TauriBridge --> DesktopApp["apps/desktop: Tauri v2 (macOS / Windows / Linux)"]
```

---

## 3. モジュール分割と責務

### 3.1 `crates/phidraw-math`（軽量 LaTeX 数式 & 混在テキスト組版）
- **セグメンタ**: 文字列（例: `力 $\vec{F} = -k\vec{x}$ の向き`）を通常テキストランとインライン数式（`$...$`）・ディスプレイ数式（`$$...$$`）へ分割。
- **カスタムマクロ展開**: ドキュメント定義マクロ（`\newcommand{\ket}[1]{|#1\rangle}` 等）および物理標準マクロ（`\dd`, `\dv`, `\pdv`, `\vb`, `\ket`, `\bra` 等）をトークン/AST レベルで展開。
- **軽量 LaTeX AST パーサー**:
  - 上付き/下付き（`^`, `_`）、分数（`\frac`, `\dfrac`, `\tfrac`）、根号（`\sqrt[n]{...}`）、アクセント（`\vec`, `\hat`, `\dot`, `\ddot`, `\bar`, `\tilde`, `\overrightarrow`）、大型演算子（`\sum`, `\int`, `\oint`, `\prod`, `\lim`）、伸縮括弧（`\left( ... \right)`）、行列/場合分け（`matrix`, `pmatrix`, `bmatrix`, `cases`, `aligned`）、フォント切替（`\mathrm`, `\mathbf`, `\mathcal`, `\mathbb`, `\boldsymbol`）、ギリシャ文字・物理記号を網羅。
  - **エラー回復**: 入力途中の未閉じ `{` や未完コマンドでもパニックせず、プレースホルダ矩形を返してライブ編集を継続。
- **OpenType MATH / ベクターアウトラインレイアウト**:
  - `ttf-parser` を用いて同梱数式フォント（`Latin Modern Math` 等）のメトリクス・`MATH` テーブル・グリフアウトラインを直接読み取り、`MathBox { width, ascent, descent, glyphs, rules }` および SVG `<path d="...">` データを外部依存ゼロで生成。

### 3.2 `crates/phidraw-core`（シーングラフ・物理プリミティブ・拡張 SVG）
- **シーングラフ**:
  - `Rect`（角丸対応）、`Ellipse` / `Arc`（角度アーク・扇形・弦）、`Line` / `Arrow`（始点・終点矢印マーカー、破線）、`Path`（3次ベジェ曲線・頂点タイプ `Corner`/`Smooth`/`Symmetric`）、`Spring`（バネ：巻数・振幅パラメトリック保持）、`Wave`（正弦波/光子波線：波長・振幅保持）、`RichText`（日本語・欧文＋LaTeX 数式混在）。
  - 塗りスタイル：単色、グラデーション、**斜線ハッチングパターン（壁面・地面・断面用）**。
- **Undo / Redo ヒストリ**: スナップショット／コマンドトランザクション管理。
- **スナップエンジン**: グリッド、図形端点、中心、中点、境界ボックス、テキストベースラインへの精密スナップ。
- **ラウンドトリップ拡張 SVG I/O**:
  - 保存時：`xmlns:phi="https://phidraw.app/ns/1.0"` 名前空間に元の `phi:kind`・パラメトリック属性・`phi:source`（生 LaTeX 混在文字列）を記録しつつ、標準 SVG 要素（`<path>`, `<rect>`, `<pattern>`, `<defs>`）として完全な描画結果を出力。
  - 読込時：`phi:*` 属性があればパラメトリック図形・再編集可能な数式テキストとして復元し、外部製 SVG であれば標準 SVG パス/図形としてインポート。

### 3.3 `crates/phidraw-wasm` & `apps/web` & `apps/desktop`
- **`phidraw-wasm`**: Rust コアを極小サイズの `.wasm` にコンパイルし、TypeScript フロントエンドへ型安全な操作 API と高速描画データを提供。
- **`apps/web`**: Vite + React + TypeScript によるモダンなドロー UI。高 DPI キャンバス、拡大縮小・パン、レイヤーツリー、プロパティインスペクタ、日本語 IME 対応インライン数式エディタ、SVG / PNG / ベクター印刷（PDF）出力。
- **`apps/desktop`**: Tauri v2 による macOS / Windows / Linux ネイティブアプリ。OS ネイティブメニュー、ファイルダイアログ（`.svg` 直接読み書き）、低メモリフットプリントを実現。

---

## 4. 段階的ロードマップ

1. **Phase 1（現在実装対象）**: モノレポ基盤、Rust コア（シーングラフ・Undo/Redo・拡張 SVG 入出力・物理プリミティブ［矩形・円/角度円弧・直線/矢印・ベジェペン・バネ・波線・斜線ハッチング］）、軽量 LaTeX 数式混在レイアウトエンジン、Web UI & Tauri v2 デスクトップ構成。
2. **Phase 2**: 同梱 OpenType MATH フォントの `MATH` グリフアセンブリ完全対応（任意サイズ積分・多段括弧連結）、直接 `krilla` / PDF バイナリ生成、パス・ブーリアン演算（Union / Difference / Intersection）。
3. **Phase 3**: ノードセグメント直接ドラッグ編集の高度化、コネクタ自動追従、物理・回路・光学シンボルライブラリ、ヘッドレス CLI（`phidraw-cli`）。
