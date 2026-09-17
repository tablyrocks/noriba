# noriba 設計 — アプリケーションアイコン設定

**作成日:** 2026-09-17  
**対象バージョン:** v0.3.6 (または v0.3.5 追補)  
**Status:** Draft (洋一郎さんレビュー待ち)  
**Author:** 洋一郎さん (方針決定・画像提供) + Claude / Antigravity (設計起草)  

**関連ドキュメント:**
- 上位 roadmap: [2026-09-16-noriba-roadmap-v2.md](2026-09-16-noriba-roadmap-v2.md)
- 上位 design: [2026-09-05-noriba-design.md](2026-09-05-noriba-design.md)
- 直前フェーズ v0.3.5 spec: [2026-09-17-noriba-v0.3.5-drag-drop-design.md](2026-09-17-noriba-v0.3.5-drag-drop-design.md)

---

## 1. 前提と目的

### 1.1 目的
noriba は Windows ネイティブの高品質ターミナルエミュレータとして開発が進められており、現在 v0.3.5（ファイルドラッグ＆ドロップ対応完了）の段階にある。
これまで実行ファイル（`noriba.exe`）およびウィンドウには明示的なアプリケーションアイコンが設定されておらず、Windows 既定の汎用アプリケーションアイコンが使用されていた。

本設計では、ユーザーから提供されたマスター画像（`C:\Users\yoichiro\Desktop\noriba-1024.png`）を元に、Windows 環境に適合したマルチ解像度アイコン（`.ico`）を生成・配置し、以下を実現する：
1. **Windows エクスプローラー・タスクバーピン留め・Alt-Tab 等** における `noriba.exe` のアイコン表示（PE リソース埋め込み）
2. **ウィンドウ実行時のタイトルバーおよび動作中タスクバーボタン** におけるアイコン表示（Win32 ランタイム設定）

### 1.2 スコープ

**含む:**
- 元画像 `noriba-1024.png` のリポジトリ内への保管（`crates/noriba-gui/assets/noriba-1024.png`）
- マルチ解像度 `.ico` ファイルの生成（16x16, 24x24, 32x32, 48x48, 64x64, 128x128, 256x256）
- `crates/noriba-gui` への Windows リソースコンパイル導入（`winres` クレート + `build.rs`）
- `crates/noriba-gui/src/window.rs` における `WNDCLASSW.hIcon` および `WM_SETICON` (`ICON_BIG`, `ICON_SMALL`) の適用
- 各 DPI スケール（100%, 125%, 150%, 200% 等）での表示品質確保

**含まない:**
- `noriba-gallery` への独自アイコン埋め込み（ギャラリーは内部監査用ツールであり、対象外とする）
- 実行時の動的アプリアイコン変更機能

---

## 2. アーキテクチャと設計方針

### 2.1 アイコン解像度とフォーマット構成

Windows において鮮明なアイコン表示を行うためには、多様な表示コンテキストと DPI スケールに対応したマルチサイズアイコンが必要となる。

| 解像度 | 主な用途・DPI | エンコード |
|---|---|---|
| **16 × 16** | タイトルバー、通知領域、詳細表示（100% DPI） | PNG / 32bpp DIB |
| **24 × 24** | タイトルバー、詳細表示（150% DPI） | PNG / 32bpp DIB |
| **32 × 32** | タスクバー、中アイコン（100% DPI） | PNG / 32bpp DIB |
| **48 × 48** | タスクバー（150% DPI）、大アイコン（100% DPI） | PNG / 32bpp DIB |
| **64 × 64** | タスクバー（200% DPI）、大アイコン（150% DPI） | PNG |
| **128 × 128** | 特大アイコン（100%〜150% DPI） | PNG |
| **256 × 256** | 特大アイコン（200% DPI〜）、高解像度プレビュー | PNG |

Windows Vista 以降、標準の `.ico` コンテナ内に PNG 形式のフレームを直接格納することが正式サポートされている（特に 256x256 は PNG が標準）。高品質な Bicubic リサンプリングを用いて各解像度を生成し、1 つの `noriba.ico` にパッケージングする。

### 2.2 実行ファイルへの埋め込み (`winres` + `build.rs`)

`crates/noriba-gui` は `[[bin]] name = "noriba"` を生成するクレートである。
Windows 向けビルド時に Windows Resource (`.rc`) をコンパイルして実行ファイルに埋め込むため、Rust の標準的な Windows リソース管理クレートである `winres` を採用する。

#### `crates/noriba-gui/Cargo.toml`
```toml
[target.'cfg(windows)'.build-dependencies]
winres = "0.1"
```

#### `crates/noriba-gui/build.rs`
```rust
fn main() {
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/noriba.ico");
        if let Err(e) = res.compile() {
            eprintln!("cargo:warning=Failed to compile Windows resources: {}", e);
        }
    }
}
```

`winres` の既定動作により、`set_icon` で指定されたアイコンはリソース ID `1`（`#1`、Win32 の慣例上のプライマリアイコン / `IDI_APPLICATION` 相当）として埋め込まれる。
これにより、Windows Explorer は追加設定なしで自動的にこのアイコンをアプリケーションのメインアイコンとして認識する。

### 2.3 ウィンドウ生成時のランタイム設定 (`window.rs`)

実行時のウィンドウタイトルバーおよびタスクバーボタングループへの反映は、Win32 ウィンドウクラス登録およびメッセージ送信によって行う。

#### 1. モジュールハンドルの取得とリソース読み込み
`Window::create` 内で `GetModuleHandleW(None)` から自身のモジュールハンドル（`HINSTANCE`）を取得し、埋め込まれたリソース ID `1` を `LoadIconW` でロードする。

```rust
let icon = LoadIconW(Some(hinstance), PCWSTR(1 as *const u16)).ok();
```

#### 2. ウィンドウクラスへの登録 (`WNDCLASSW.hIcon`)
ウィンドウクラス登録時に `wc.hIcon` にロードしたアイコンハンドル（`HICON`）を設定する。

```rust
let wc = WNDCLASSW {
    style: CS_HREDRAW | CS_VREDRAW,
    lpfnWndProc: Some(wnd_proc),
    hInstance: hinstance,
    lpszClassName: class_name,
    hCursor: LoadCursorW(None, IDC_ARROW)
        .map_err(|e| WindowError::Class(e.to_string()))?,
    hIcon: icon.unwrap_or_default(),
    ..Default::default()
};
```

#### 3. 明示的な `WM_SETICON` 送信
Windows 10/11 の DWM (Desktop Window Manager) やタスクバーにおいて、タイトルバー用のスモールアイコンとタスクバー/Alt-Tab 用のビッグアイコンを確実に即時反映させるため、`CreateWindowExW` 直後に `WM_SETICON` を送信する：

```rust
if let Some(hicon) = icon {
    use windows::Win32::UI::WindowsAndMessaging::{ICON_BIG, ICON_SMALL, SendMessageW, WM_SETICON};
    let _ = SendMessageW(
        hwnd,
        WM_SETICON,
        WPARAM(ICON_BIG as usize),
        LPARAM(hicon.0 as isize),
    );
    let _ = SendMessageW(
        hwnd,
        WM_SETICON,
        WPARAM(ICON_SMALL as usize),
        LPARAM(hicon.0 as isize),
    );
}
```

---

## 3. ファイル構成と変更点

| ファイルパス | 変更種別 | 内容 |
|---|---|---|
| `crates/noriba-gui/assets/noriba-1024.png` | 新規 | 提供されたマスター画像の保存 |
| `crates/noriba-gui/assets/noriba.ico` | 新規 | 各解像度（16〜256px）を格納したマルチアイコン |
| `crates/noriba-gui/build.rs` | 新規 | Windows ビルド時に `noriba.ico` をリソース ID 1 として埋め込む |
| `crates/noriba-gui/Cargo.toml` | 変更 | `[target.'cfg(windows)'.build-dependencies]` に `winres = "0.1"` を追加 |
| `crates/noriba-gui/src/window.rs` | 変更 | `Window::create` にてリソースからアイコンを読み込み、`WNDCLASSW` および `WM_SETICON` へ設定 |

---

## 4. 検証項目 (Verification Plan)

### 4.1 静的チェック
- `cargo check --workspace` が警告・エラーなく通過すること。
- `cargo clippy --workspace --all-targets -- -D warnings` がパスすること。
- `cargo test --workspace` で既存のすべてのテストがパスすること。

### 4.2 実行・視覚的確認 (Manual Verification)
- `cargo run -p noriba-gui` でビルド・起動する。
- **ウィンドウタイトルバー:** 左上に noriba アイコンが鮮明に表示されていること。
- **Windows タスクバー:** 起動中のタスクバー項目に noriba アイコンが表示されていること。
- **Alt-Tab スイッチャー:** Alt+Tab のアプリ切り替え画面で noriba アイコンが表示されていること。
- **エクスプローラー:** `target/debug/noriba.exe` をエクスプローラーで表示した際、ファイルアイコンが noriba アイコンになっていること。
