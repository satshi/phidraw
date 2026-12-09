# PhiDraw (ϕ)

**理論物理・数学の論文・講義図版に特化した、プラグイン不要の LaTeX 数式混在ベクタードローソフト**  
macOS / Windows / Linux ネイティブ（Tauri v2）および Web ブラウザ（完全クライアント完結型 WebAssembly）で動作します。

---

## 主な特徴

- **プラグイン・外部 TeX 不要の軽量 LaTeX 数式組版 (`crates/phidraw-math`)**
  - 日本語テキストとインライン数式 `$...$`・独立式 `$$...$$` を1つのラベル内でシームレスに混在（ベースライン自動整列）。
  - 外部依存ゼロの純 Rust 実装（WASM 全体で約 305 KB・組版レイテンシ 1 ms 未満）。
  - 物理標準マクロ（`\dd`, `\dv`, `\pdv`, `\ket`, `\bra`, `\braket`, `\comm`, `\vb` 等）およびドキュメントごとのカスタム `\newcommand` 定義に対応。
- **理論物理・数学の作図プリミティブ (`crates/phidraw-core`)**
  - **中間矢印（Mid-Arrow）**: ファインマン図のフェルミオン伝播線や複素積分路 $\oint_\Gamma$ の向き矢印をワンクリック配置。
  - **バネ / グルーオン曲線・光子波線・角度円弧 $\theta$・斜線ハッチング塗り**（壁面・断面）。
  - **Inkscape ライクなベクター編集**: 3次ベジェ・ペンツール、頂点＆接線ハンドル編集、スマートスナップ、ブーリアン演算（合体・差分・交差）、Undo/Redo。
- **ラウンドトリップ拡張 SVG 保存 (`.svg`)**
  - 標準 SVG 1.1 として保存されるためブラウザ・Keynote・LaTeX 等どこでもそのまま表示でき、同時に `xmlns:phi="https://phidraw.app/ns/1.0"` 属性により PhiDraw で開き直すと数式もバネも 100% 再編集可能です。

---

## 開発・ビルド手順

### 1. Rust 単体テスト & WASM エンジンのビルド

```bash
cargo test
pnpm run build:wasm
```

### 2. Web アプリとして起動・本番ビルド

```bash
pnpm install
pnpm run dev:web      # http://localhost:1420
pnpm run build:web    # apps/web/dist に静的ファイルを出力（サーバー不要で配信可能）
```

### 3. デスクトップネイティブアプリ（macOS / Windows / Linux）として起動・ビルド

```bash
pnpm run dev:desktop
pnpm run build:desktop
```
