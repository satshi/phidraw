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
  - **曲線に沿ったバネ・グルーオン・光子波線**: ばね/波線の曲率ハンドル（◆ドラッグ）および円弧・ベジェ曲線への曲線装飾（光子波線・ばね・グルーオン）、QCD グルーオンループプリセット、角度円弧 $\theta$・斜線ハッチング塗り。
  - **マイパーツ登録**: 選択中のオブジェクトやグループを名前付きカスタムパーツとして保存（macOS Application Support / localStorage 永続化）し、別の図でも 1 クリック挿入。
  - **Inkscape ライクなベクター編集**: 3次ベジェ・ペンツール、頂点＆接線ハンドル編集（曲線ダブルクリック追加・削除・尖らせる/独立角/なめらか/対称/自動滑らか・曲線直接ドラッグ変形・開閉・反転）、多色線形／放射状グラデーション（角度・中心・光点・任意色数・キャンバス直接ハンドル）、ネスト対応グループ化＆グループ隔離編集、オブジェクト基準スナップ、ブーリアン演算（合体・差分・交差）、Undo/Redo。
- **論文・Beamer 直結の PDF / アウトライン SVG 出力 & ヘッドレス CLI (`crates/phidraw-cli`)**
  - 同梱の Latin Modern Math/Roman（OpenType `MATH` テーブル対応）＋ **CFF (`.otf`/`.ttc`) & TrueType (`glyf`/`loca` `.ttf`/`.ttc`) 両対応**の日本語フォントパーサーにより、macOS（ヒラギノ明朝）・Windows（游明朝 / BIZ UD明朝 / MS明朝）・Linux（Noto Serif CJK / IPAex明朝）・Web（任意の日本語フォントを 1 度読み込んで IndexedDB 永続化）のすべてで数式・日本語とも 100% ベクターパス化した物理サイズ（pt/mm）PDF・SVG を書き出し。
  - ネイティブ PDF 出力は多色線形／放射状グラデーション（PDF ShadingType 2/3 + Stitching Function）や半透明（ExtGState）にも完全対応。
  - 自動余白クロップ・論文/Beamer サイズプリセット・背景透過・Finder/Explorer からの `.svg` ドラッグ＆ドロップ・マイパーツの JSON エクスポート／インポートに対応。
  - ラウンドトリップ拡張 SVG 保存（`xmlns:phi="https://phidraw.app/ns/1.0"`）により、`.svg` 原本を開き直せば数式も曲線グルーオンも 100% 再編集可能。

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

> Web 版では右パネルの **「日本語アウトライン用フォント」** から手元の `.ttf` / `.otf` / `.ttc` を 1 度読み込むと IndexedDB に保存され、以後はオフラインでもデスクトップ版と同じ完全アウトライン PDF / SVG を出力できます。

### 3. デスクトップネイティブアプリ（macOS / Windows / Linux）として起動・ビルド

```bash
pnpm run dev:desktop
pnpm run build:mac       # macOS 用 PhiDraw.app のみビルド
pnpm run build:desktop   # 実行中の OS 向けバンドル（.dmg / .msi / .AppImage / .deb）を生成
```

GitHub にプッシュして `v*` タグを打つ（または GitHub Actions の **Multi-OS Build & Release** を手動実行する）と、macOS / Windows / Linux のインストーラ・`phidraw-cli`・Web 版 `dist.zip` が自動生成されます（[release.yml](.github/workflows/release.yml)）。

### 4. ヘッドレス CLI (`phidraw-cli`) と Makefile / latexmk 連携

```bash
pnpm run build:cli
# バイナリ: target/release/phidraw-cli（Latin Modern フォント内蔵の単体実行ファイル）
./target/release/phidraw-cli export fig1.svg -o fig1.pdf
./target/release/phidraw-cli export figs/*.svg --out-dir build/figs --changed
./target/release/phidraw-cli export fig1.svg -f svg --outline --mm -o fig1.outlined.svg
./target/release/phidraw-cli info fig1.svg
```

**`Makefile` 例（`.svg` 編集後に自動で `.pdf` を更新）:**

```makefile
PHIDRAW := /path/to/phidraw/target/release/phidraw-cli
FIG_SVGS := $(wildcard figs/*.svg)
FIG_PDFS := $(FIG_SVGS:.svg=.pdf)

figs/%.pdf: figs/%.svg
	$(PHIDRAW) export $< -o $@ --crop-pt 6

paper.pdf: paper.tex $(FIG_PDFS)
	latexmk -lualatex paper.tex
```

**`.latexmkrc` 例（`\includegraphics{figs/fig1}` を自動変換）:**

```perl
add_cus_dep('svg', 'pdf', 0, 'phidraw_svg2pdf');
sub phidraw_svg2pdf {
    return system('phidraw-cli', 'export', "$_[0].svg", '-o', "$_[0].pdf", '--crop-pt', '6');
}
```
