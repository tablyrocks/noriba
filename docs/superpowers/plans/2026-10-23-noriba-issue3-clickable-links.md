# クリックできるファイルパス / URL (Issue #3) 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 画面の文字 (と OSC 8) のファイルパス / URL を Ctrl+クリック (macOS は Cmd+クリック) で開く。ビューアで開けるものはビューアへ (`path:行` なら行へ)、ビューアの外に出るものは毎回確認してから OS で開き、開かないものはトーストで知らせる。

**Architecture:** `noriba-terminal` が OSC 8 をセルに持たせ、`Terminal::link_at(row, col)` で「その位置のリンク」(論理行を連結した文字列から検出、OSC 8 優先) を返す。`noriba-viewer` の純粋な `link` モジュールがパスの解決・バックグラウンドの存在確認 (`probe`)・振り分け (`classify`) を持つ。`noriba-gui` は `InputRouter` から新しいファイル `app/input/links.rs` に分岐し、ホバー (下線 + 手のカーソル) とクリック (確認モーダル / ビューア / トースト) を扱う。

**Tech Stack:** Rust 1.98.1 (edition 2024)、既存の `windows` 0.62.2 (`Win32_System_Registry` は有効済み)、`objc2` / `NSWorkspace`、taffy widget tree、gallery の toast widget。新しい crate 依存は入れない (正規表現 crate も使わず手書きの走査)。

**Spec:** `docs/superpowers/specs/2026-10-23-noriba-issue3-clickable-links-design.md` (以下「spec」)。

## Global Constraints

- ブランチは `feature/issue3-clickable-links`。リリース番号は **v0.5.19** (2026-10-23 洋一郎さんが確定): Task 1 の最初の commit で `noriba-gui` / `noriba-messaging` / `noriba-viewer` の `Cargo.toml` の `version` を `0.5.19` に上げる。
- 操作: Windows = `MOD_CTRL` + 左、macOS = `MOD_CMD` + 左 (`ShortcutScheme` で選ぶ)。修飾キーなしのクリック / ドラッグは変えない。
- ビューアの外に出るもの (URL、画像、フォルダ、許可リストのファイル) は**必ず確認モーダル**を通す。開かないもの (不在、バンドル、許可リスト外) はモーダルを出さずトーストだけ。
- 許可リスト (大小文字無視): `docx xlsx pptx odt ods odp rtf zip mp3 m4a aac wav flac ogg mp4 m4v mov webm mkv avi`。増やさない (spec 7 章: 増やすには洋一郎さんの承認)。
- URL は `crate::viewer::url::validate_web_url` を通るもの (http / https) だけ。OSC 8 は http / https / `file://` だけ。
- UI 文言は英語 (v0.5.18 方針)。トースト: `File not found: {path}` / `This file type is not opened: {path}`。モーダル: 下の Task 6 の表のとおり。
- リモート端末 (`App::active_is_remote()`) ではリンクを検出しない。
- 新しいコードは新しいファイルへ。`app/input/router.rs` (1,040 行)、`app/modal_ops.rs` (1,221 行)、`platform/windows/mod.rs` (1,586 行)、`platform/macos/window.rs` (994 行)、`state/app_state.rs` (991 行)、`noriba-render/src/grid/mod.rs` (975 行) には**呼び出しの数行だけ**を足す (#77)。
- 各タスクの終わりに `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check-mac`、`cargo check-win` が clean。`#[allow(dead_code)]` で黙らせない。色は `Palette` (UI) か painter の端末色だけ。テストの seam は `#[doc(hidden)]` で inert。
- UI スレッドでファイルシステムを読まない (存在 / ディレクトリ / NUL の確認は全部 `probe` スレッド、#69)。
- コミットメッセージは英語 1 行、末尾に `(#3)`。push はしない。

## Review Focus

1. **macOS の Claude Code (マウスを使うモード) で、存在するパスを Cmd+クリック**: ホバーで存在が確認されてから下線が出て、クリックはビューアで開き、Claude Code には何も届かない (spec 9 章の実機確認で必ず通る経路) → Task 8 `tracking_mode_click_on_a_confirmed_path_opens_and_sends_nothing_to_the_pty`。
2. **同じ画面で `v1.2` や存在しない `foo.bar` を Ctrl+クリック**: リンクにならず、クリックはいつもどおりアプリへ届く → Task 8 `tracking_mode_click_on_an_unconfirmed_path_goes_to_the_pty`。
3. **右端で折り返された長いパス / URL**: 2 行目をクリックしても 1 つのリンクとして開き、下線は両方の行に出る → Task 2 `a_link_split_by_a_soft_wrap_is_one_link` と Task 8 `hover_underlines_both_rows_of_a_wrapped_link`。
4. **確認中に端末を閉じる / プロジェクトを消す / probe の結果が遅れて届く**: モーダルは開かず、ビューアも開かない (結果は捨てる) → Task 7 `a_probe_result_for_a_closed_terminal_is_dropped`。
5. **`.app` (macOS) や `.exe` / `.ps1` / `.docm`**: `.app` と `.exe` / `.docm` は開かずトースト、`.ps1` はビューアで中身を見るだけ → Task 3 `classify_*` の各テスト。

---

## Phase 1: 純粋な部品

### Task 1: OSC 8 をセルに持たせる (`noriba-terminal`)

**Files:**
- Modify: 3 つの `Cargo.toml` (`version = "0.5.19"`)、`Cargo.lock`
- Modify: `crates/noriba-terminal/src/cell.rs` (`Cell.link`)、`terminal/mod.rs` (`current_link`)、`terminal/print.rs` (印字で継承)、`terminal/vt/osc.rs` (OSC 8)、`parser.rs` (OSC の長さ上限)
- Modify: `Cell { .. }` の struct literal を持つ箇所 (`print.rs:152,165,276,284`、`crates/noriba-messaging/src/mirror/rows.rs:102`、`crates/noriba-render/tests/*.rs`、`crates/noriba-terminal/tests/cursor_span.rs`, `csi_ech.rs`)。`rows.rs` は `link` を**送らない** (`WireCell` は変えない、リモートではリンクを開かないため)
- Test: `crates/noriba-terminal/src/terminal/tests/osc.rs`、`parser.rs` の `mod tests`

**Interfaces:**
- Produces:
  ```rust
  // cell.rs
  pub struct Cell { pub ch: char, pub text: Option<Arc<str>>, pub fg: Color, pub bg: Color, pub attrs: Attributes,
                    pub link: Option<Arc<str>> }   // OSC 8 の URI。Default / erase_cell は None
  // parser.rs
  pub const OSC_BUFFER_CAP: usize = 65_536;   // 超えた OSC は丸ごと捨てる (終端まで読み飛ばす)
  // terminal/vt/osc.rs
  pub const OSC8_URI_CAP: usize = 4096;       // 超えた URI は「リンクなし」と同じ
  ```
- OSC 8 の規則: `ESC ] 8 ; <params> ; <uri> ST`。`<uri>` は `params[2..]` を `;` で連結し直す (`notify::join_payload`)。空 = リンク終わり。http / https / `file` 以外のスキームと上限超えは `current_link = None`。SGR 0 / `?1049` / DECSC / DECRC は `current_link` を変えない。REP (`repeat_last_printed`) は継承する。`erase_cell` / `erase_row` / resize の埋め / `Cell::default()` は `None`。

- [ ] **Step 1: 版を 0.5.19 に上げ、`cargo build -p noriba-gui` で `Cargo.lock` を更新** — Commit: `chore: bump the version to 0.5.19 at the start of the branch (#3)`
- [ ] **Step 2: テストを書く**

```rust
#[test] fn osc8_links_the_cells_printed_until_it_is_closed()   // feed "\x1b]8;;https://a.example/x\x1b\\ab\x1b]8;;\x1b\\c" → cell(0).link == cell(1).link == Some("https://a.example/x"), cell(2).link == None
#[test] fn osc8_uri_with_semicolons_is_rejoined()              // "\x1b]8;id=1;https://a.example/?q=1;2\x07X" → link == "https://a.example/?q=1;2"
#[test] fn osc8_ignores_other_schemes_and_oversized_uris()     // "javascript:alert(1)" → None; "https://" + "a"*4100 → None
#[test] fn osc8_file_uri_is_kept()                             // "file:///C:/w/a.md" → Some("file:///C:/w/a.md")
#[test] fn sgr_reset_does_not_end_a_link()                     // link open, "\x1b[0m" , print → still linked
#[test] fn erased_cells_have_no_link()                         // link open, print "ab", "\x1b[1K" (EL 1) → cell(0).link == None
#[test] fn wide_glyph_continuation_cell_carries_the_link()     // link open, print "日" → cell(0).link == cell(1).link
// parser.rs
#[test] fn osc_longer_than_the_cap_is_dropped_and_parsing_recovers() // "\x1b]0;" + "a"*70_000 + "\x07" then "\x1b]0;ok\x07" → title == "ok"
```

- [ ] **Step 3: 失敗を確認** — `cargo test -p noriba-terminal osc` → コンパイルエラー / FAIL
- [ ] **Step 4: 実装する** (`handle_osc` で `kind == b"8"` を `value` の guard より前に処理。`current_link: Option<Arc<str>>` を `current_attrs` の隣に)
- [ ] **Step 5: 通す** — `cargo test --workspace` → PASS (struct literal の修正込み)
- [ ] **Step 6: Commit** — `feat(terminal): keep OSC 8 hyperlinks on cells and cap OSC length (#3)`

### Task 2: その位置のリンクを見つける `Terminal::link_at` (`noriba-terminal`)

**Files:**
- Create: `crates/noriba-terminal/src/terminal/links.rs` (検出の本体)、`crates/noriba-terminal/src/terminal/tests/links.rs`
- Modify: `terminal/mod.rs` (`mod links;`、`pub use`)、`terminal/tests/mod.rs`

**Interfaces:**
- Consumes: Task 1 の `Cell.link`。既存の private `line_top` / `line_bottom` (`ops.rs:400,412`)、`extract_row_slice` (`ops.rs:554`) の考え方。
- Produces:
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum LinkTarget {
      Url(String),                                        // http / https
      Path { text: String, line: Option<u32> },           // text は書かれたまま (相対 / 絶対 / file:// を剥がしたもの)
  }
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct LinkHit {
      pub target: LinkTarget,
      pub spans: Vec<(u16, u16, u16)>,   // (screen_row, start_col, end_col_inclusive)。画面外の部分は含めない
  }
  impl Terminal {
      /// 画面上 (screen_row, col) のリンク。OSC 8 のセルならその URI の連続範囲、なければ論理行 (wrapped で連結) の文字列から検出。
      pub fn link_at(&self, screen_row: u16, col: u16) -> Option<LinkHit>;
  }
  /// 文字列だけの検出 (テストしやすい核)。返すのは (char 単位の start..end, target)。
  pub(crate) fn find_links(line: &str) -> Vec<(std::ops::Range<usize>, LinkTarget)>;
  ```
- 検出の規則 (spec 6 章 5、8 章):
  - トークンの区切り: 空白と `( ) [ ] { } < > " ' `` `。ただし URL の中の `( )` は対応が取れていれば残す。
  - 末尾の `. , ; : ! ?` と対応の取れない閉じ括弧は外す。
  - URL: `http://` / `https://` で始まるトークン。
  - パス: `/` か `\` を含む、または最後の要素が `名前.拡張子` (拡張子は英字で始まる 1〜10 文字の英数字)。`C:\` / `C:/` / `\\server\` / `~/` / `/mnt/c/` の形を含む。
  - 行番号: 末尾の `:N`、`:N:M`、`:N-M` を外して `line = Some(N)` (N ≥ 1)。ドライブレターの `C:` は行番号と見なさない。
  - OSC 8 の `file://` URI → `Path { text: <percent-decode したパス (Windows は先頭の / を外す)>, line: None }`。

- [ ] **Step 1: テストを書く**

```rust
#[test] fn finds_claude_code_tool_paths()          // "● Update(crates/noriba-gui/src/app/mod.rs)" → Path{text:"crates/noriba-gui/src/app/mod.rs", line:None}; "Write(docs/x.md)" も同様
#[test] fn finds_a_path_with_a_line_number()       // "see crates/foo.rs:42." → line Some(42); "a.rs:42:7" → 42; "a.rs:12-20" → 12
#[test] fn drive_letters_are_not_line_numbers()    // "C:\\w\\a.md" → Path{text:"C:\\w\\a.md", line:None}; "C:\\w\\a.md:3" → line Some(3)
#[test] fn finds_urls_and_trims_punctuation()      // "(see https://a.example/x)." → Url("https://a.example/x"); "https://en.wikipedia.org/wiki/Rust_(language)" は括弧ごと
#[test] fn plain_words_are_not_links()             // "hello world", "v1.2", "3.14" → none ("v1.2" は拡張子が数字で始まるので不可)
#[test] fn a_link_split_by_a_soft_wrap_is_one_link() // 10 列の端末に "xx https://a.example/long/path" → 2 行目の col 0 でも同じ Url、spans が 2 行
#[test] fn a_hard_newline_ends_a_link()            // "docs/a\r\nb.md" → 1 行目の "docs/a" と 2 行目の "b.md" は別物
#[test] fn osc8_cells_win_over_text_detection()    // OSC 8 "https://x.example" で "click here" を印字 → link_at は Url("https://x.example")、spans は "click here" の範囲
#[test] fn wide_glyphs_map_back_to_columns()       // "日本 docs/a.md" → クリック col 5 で Path、spans の start_col == 5
#[test] fn link_at_on_blank_returns_none()
```

- [ ] **Step 2: 失敗を確認** — `cargo test -p noriba-terminal links` → コンパイルエラー
- [ ] **Step 3: 実装する** (論理行を `line_top`..=`line_bottom` で集め、char ごとに (abs_row, col) の対応表を作り、`find_links` の範囲を spans に戻す。続きのセルは表に入れない)
- [ ] **Step 4: 通す** — `cargo test -p noriba-terminal` → PASS
- [ ] **Step 5: Commit** — `feat(terminal): find the path or URL under a cell, joining soft-wrapped rows (#3)`

### Task 3: パスの解決・存在確認・振り分け (`noriba-viewer`)

**Files:**
- Create: `crates/noriba-viewer/src/link.rs`
- Modify: `crates/noriba-viewer/src/lib.rs` (`pub mod link;`)
- Test: `link.rs` の `mod tests` (一時ディレクトリを使う。`tempfile` が dev-dependency になければ `std::env::temp_dir()` + 一意の名前で作って片付ける)

**Interfaces:**
- Consumes: `resolve::absolutize` / `wsl_to_windows` (`resolve.rs:111,129`)、`resolve::document_kind`、`code::looks_binary` (`code.rs:194`)。
- Produces:
  ```rust
  pub const OPEN_ALLOWLIST: &[&str] = &["docx","xlsx","pptx","odt","ods","odp","rtf","zip",
      "mp3","m4a","aac","wav","flac","ogg","mp4","m4v","mov","webm","mkv","avi"];
  /// 書かれたパスを絶対パスに。相対で cwd なし → None。WSL の端末は distro がなければ None。
  pub fn resolve_link_path(text: &str, cwd: Option<&str>, wsl_distro: Option<&str>, is_wsl: bool) -> Option<PathBuf>;
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum Probe { Missing, Dir { package: bool }, File { binary: bool } }
  /// ブロッキング。probe スレッドからだけ呼ぶ。is_package は macOS のバンドル判定 (他 OS は常に false を渡す)。
  pub fn probe(path: &Path, is_package: fn(&Path) -> bool) -> Probe;
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum ExternalKind { Url, Folder, Image, File }
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum RefuseReason { NotFound, Unsupported }
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum LinkAction {
      Viewer { path: PathBuf, line: Option<u32> },
      Confirm { kind: ExternalKind, target: String },   // target = URL か表示用フルパス
      Refuse { reason: RefuseReason, shown: String },
  }
  /// spec 6 章 1 の判定順 (1〜8) そのまま。
  pub fn classify(path: &Path, probe: &Probe, line: Option<u32>) -> LinkAction;
  ```

- [ ] **Step 1: テストを書く**

```rust
#[test] fn resolves_relative_paths_against_the_cwd()      // ("docs/a.md", Some("C:\\w"), None, false) → C:\w\docs\a.md (Windows) / "/w/docs/a.md" (unix)
#[test] fn relative_path_without_a_cwd_is_not_resolved() // → None
#[test] fn wsl_paths_need_a_distro()                      // ("/home/u/a.md", Some("/home/u"), None, true) → None; Some("Ubuntu") → \\wsl.localhost\Ubuntu\home\u\a.md
#[test] fn classify_missing_is_refused_not_found()
#[test] fn classify_package_dir_is_refused()              // Dir{package:true} → Refuse Unsupported
#[test] fn classify_plain_dir_asks_to_open_a_folder()     // Dir{package:false} → Confirm Folder
#[test] fn classify_markdown_and_pdf_go_to_the_viewer()   // a.md / a.pdf (File{binary:false} / File{binary:true}) → Viewer, line を引き継ぐ
#[test] fn classify_image_asks_to_open()                  // a.png → Confirm Image
#[test] fn classify_text_source_goes_to_the_viewer()      // a.ps1 / a.sh / a.rs File{binary:false} → Viewer
#[test] fn classify_allowlisted_binary_asks_to_open()     // a.DOCX / a.zip File{binary:true} → Confirm File
#[test] fn classify_other_binaries_are_refused()          // a.exe / a.docm / a.dmg / a.iso / a.webloc / 拡張子なし File{binary:true} → Refuse Unsupported
#[test] fn probe_reports_missing_dir_and_binary()         // 実ファイル: 無い / ディレクトリ / "abc" / b"\0\x01" をそれぞれ
```

- [ ] **Step 2: 失敗を確認** — `cargo test -p noriba-viewer link` → コンパイルエラー
- [ ] **Step 3: 実装する** (`probe` は先頭 8 KiB だけ読む。`Refuse` の `shown` は表示用のフルパス)
- [ ] **Step 4: 通す** — `cargo test -p noriba-viewer` → PASS
- [ ] **Step 5: Commit** — `feat(viewer): resolve, probe and classify clicked paths with an open allowlist (#3)`

## Phase 2: GUI の部品

### Task 4: OS で開く `Window::open_path` と WSL の既定ディストリ

**Files:**
- Create: `crates/noriba-gui/src/platform/windows/open_path.rs` (`ShellExecuteW("open", path)` + テスト用の記録)、`crates/noriba-gui/src/platform/windows/wsl_registry.rs` (`RegGetValueW`)、`crates/noriba-gui/src/platform/macos/open_path.rs` (`NSURL::from_file_path` / ディレクトリは `from_directory_path` + `openURL`、`SideEffect::OpenPath(PathBuf)` で記録、`is_package` = `NSWorkspace isFilePackageAtPath:`)
- Modify: `platform/windows/mod.rs` / `platform/macos/window.rs` (`mod` と委譲メソッドの数行)、`platform/macos/side_effects.rs` (`OpenPath` variant)
- Test: `platform/windows/tests.rs`、macOS は `side_effects` の記録を読む in-crate テスト

**Interfaces:**
- Produces:
  ```rust
  impl Window {
      /// 既定アプリ / エクスプローラー / Finder で開く。Best effort (失敗は warn ログ)。テスト窓は記録だけ。
      pub fn open_path(&self, path: &Path);
      #[doc(hidden)] pub fn test_opened_paths(&self) -> Vec<PathBuf>;
      /// HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss の DefaultDistribution (GUID) → その下の DistributionName。macOS は None。
      pub fn wsl_default_distribution(&self) -> Option<String>;
  }
  /// probe に渡すバンドル判定。Windows / 他は常に false。
  pub fn platform_is_package(path: &Path) -> bool;   // crate::platform に置く
  ```
- テスト窓 (`create_test*` / headless) は `ShellExecuteW` / `openURL` を呼ばない (既存の `test_folders` / `test_urls` と同じ仕組み)。`wsl_default_distribution` もテスト窓ではレジストリを読まず `None` を返す (CLAUDE.md: テスト窓はレジストリに触らない)。テストで値が要るときは `#[doc(hidden)] fn test_set_wsl_default_distribution(&self, Option<String>)` で与える。

- [ ] **Step 1: テストを書く**

```rust
#[test] fn open_path_on_a_test_window_records_and_never_launches()   // Windows: create_test → open_path("C:\\w\\a.docx") → test_opened_paths() == [that]
#[test] fn macos_open_path_records_a_side_effect()                  // headless → open_path → side_effects::take_for_test() に OpenPath(that)
#[test] fn wsl_default_distribution_parses_the_lxss_values()        // 読み出しを純粋関数 parse_lxss(default_guid, |guid| name) に分けて、GUID → 名前、欠落 → None を検証 (実レジストリは読まない)
```

- [ ] **Step 2: 失敗を確認** — `cargo test -p noriba-gui open_path` → コンパイルエラー
- [ ] **Step 3: 実装する**
- [ ] **Step 4: 通す** — 同コマンド + `cargo check-mac` / `cargo check-win` → PASS / clean
- [ ] **Step 5: Commit** — `feat(gui): open a path with the OS and read the default WSL distribution (#3)`

### Task 5: 1 行のお知らせトースト

**Files:**
- Modify: `crates/noriba-gui/src/state/app_state.rs` (`ToastItem::Notice` と `push_toast` の dedup 腕、`forget_terminal_notifications` の腕: 数行)
- Modify: `crates/noriba-gallery/src/widgets/toast.rs` (`ToastData::Notice`、`ToastNotification::new_notice`、描画の分岐)
- Modify: `crates/noriba-gui/src/widget_tree/build.rs:215` (対応付け)、`widget_id.rs` (`NoticeToastDismissButton { id: u64 }`)、`dispatch.rs`、`app/modal_ops.rs` の dismiss 処理 (数行)
- Modify: `crates/noriba-gui/tests/pixel_snapshots.rs` の `scene_toasts` に Notice を 1 枚 (baseline は Task 10 で bless)
- Test: `state/app_state.rs` の `mod tests`、`tests/hit_test.rs` 相当の toast テスト (Windows 全体 gate のファイルなら `tests_macos` に別のテストを)

**Interfaces:**
- Produces:
  ```rust
  pub enum ToastItem { /* 既存 */ Notice { id: u64, text: String } }
  impl AppState { pub fn push_notice(&mut self, text: String); }   // id は単調増加。同じ text が出ていれば足さない
  ```
- 自動では消えない (既存のトーストと同じく ✕ で閉じる。最大 3 枚で古いものから落ちる既存の規則のまま)。

- [ ] **Step 1: テストを書く**

```rust
#[test] fn push_notice_dedupes_the_same_text()
#[test] fn notice_toast_is_dismissed_by_its_button()   // hit test で NoticeToastDismissButton → dispatch → 消える
#[test] fn notices_share_the_three_toast_cap()
```

- [ ] **Step 2: 失敗を確認** → コンパイルエラー
- [ ] **Step 3: 実装する**
- [ ] **Step 4: 通す** — `cargo test -p noriba-gui toast` / `cargo test -p noriba-gallery` → PASS
- [ ] **Step 5: Commit** — `feat(gui): one-line notice toasts (#3)`

### Task 6: 確認モーダル `ModalForm::OpenExternal`

**Files:**
- Create: `crates/noriba-gui/src/state/modal/open_external.rs` (コンストラクタ、`title` / `body_lines` / `desired_size` の本体)
- Modify: `state/modal/mod.rs` (variant と各 `match` の腕: `kind_name` :87、`focusable_count` :316 = 2、`focused_widget_id` :328、`desired_size` :604、`title` :629、`build_form_view` :396 に専用の腕 = Open を Primary の見た目に)
- Modify: `app/modal_ops.rs` (`confirm_top_modal` :495 の腕に追加、`commit_destructive_action` :606 に腕: `close_top_modal_confirm_with(move |app| …)` で URL は `open_url`、他は `open_path`)
- Test: `state/modal/tests.rs`、`tests/modal_input_routing.rs`、`tests/macos_events/modal.rs` (Enter = Cancel)、`tests/pixel_snapshots.rs` に `scene_open_external` (baseline は Task 10)

**Interfaces:**
- Consumes: Task 3 の `ExternalKind`、Task 4 の `Window::open_path`。
- Produces:
  ```rust
  ModalForm::OpenExternal { kind: ExternalKind, target: String }
  impl Modal { pub fn open_external(kind: ExternalKind, target: String) -> Self; }
  ```
- 文言 (英語、固定):

  | kind | title | 1 行目 | ボタン |
  |---|---|---|---|
  | Url | `Open this link?` | `Your default browser will open:` | `Cancel` / `Open` |
  | Folder | `Open this folder?` | `File Explorer will open:` (macOS: `Finder will open:`) | 同上 |
  | Image / File | `Open this file?` | `Your default app will open:` | 同上 |

- `target` は 2 行目以降に**全文**を 56 文字ごとに折って最大 6 行。超えたら先頭 3 行 + `…` + 末尾 2 行 (先頭と末尾を必ず見せる)。`desired_size` の高さは行数で伸ばす (About :613 の計算に倣う)。
- 初期フォーカスは既存の `_ => ModalSecondaryButton` (= Cancel) のまま。Enter は Cancel、Esc も Cancel。

- [ ] **Step 1: テストを書く**

```rust
#[test] fn open_external_starts_on_cancel_and_enter_cancels()          // push → Enter → モーダルが閉じ、test_opened_urls / paths が空
#[test] fn open_external_open_button_opens_the_url()                   // Tab で Open → Enter → test_opened_urls() == ["https://a.example/x"]
#[test] fn open_external_open_button_opens_the_path()                  // Folder → test_opened_paths() == [path]
#[test] fn long_targets_wrap_and_keep_head_and_tail()                  // 400 文字の URL → body に先頭 56 文字と末尾が両方ある、行数 ≤ 8
#[test] fn open_external_titles_and_lines_per_kind()                   // 上の表 (macOS は Finder)
```

- [ ] **Step 2: 失敗を確認** → コンパイルエラー
- [ ] **Step 3: 実装する**
- [ ] **Step 4: 通す** — `cargo test -p noriba-gui modal` → PASS、macOS は `cargo test -p noriba-gui --test macos_events` を Mac で (Task 10 でまとめて)
- [ ] **Step 5: Commit** — `feat(gui): confirmation modal before opening anything outside the viewer (#3)`

## Phase 3: つなぐ

### Task 7: クリックの流れ (`App::activate_link` と probe ジョブ)

**Files:**
- Create: `crates/noriba-gui/src/app/links.rs` (`activate_link`、probe ジョブ、Phase A の `sync_link_probes`、WSL ディストリの記録)
- Modify: `app/mod.rs` (`mod links;`、フィールド 2 つ)、`app/render.rs` の Phase A (`sync_viewer_documents` の隣に `self.sync_link_probes();` 1 行)
- Modify: `app/terminal_ops.rs:173,396,428`、`app/lifecycle/boot_spawn.rs:184,267` (`sessions.insert` の直後に `note_wsl_distro(tid, &shell)` 1 行)、端末を閉じる / プロジェクト削除の経路で `wsl_distros.remove(&tid)`
- Test: `crates/noriba-gui/src/app/tests/links.rs` (`App::new_test_app()` + `test_seed_fake_session`)

**Interfaces:**
- Consumes: Task 2 `LinkHit` / `LinkTarget`、Task 3 `resolve_link_path` / `probe` / `classify`、Task 4 `platform_is_package` / `wsl_default_distribution`、Task 5 `push_notice`、Task 6 `Modal::open_external`、既存の `open_viewer(tid, path)` / `open_at(tid, path, Location::Lines{first,last})` (`app/viewer_nav.rs:309`)。
- Produces:
  ```rust
  impl App {
      /// Url → validate_web_url を通れば Confirm Url のモーダル、通らなければ何もしない。Path → 解決できなければ何もしない; できれば probe ジョブを起こす。
      pub(in crate::app) fn activate_link(&mut self, tid: TerminalId, target: LinkTarget);
      /// Phase A: 終わったジョブの結果を classify して実行。tid が消えた / ジョブが古い結果は捨てる。
      pub(in crate::app) fn sync_link_probes(&mut self);
      pub(in crate::app) fn note_wsl_distro(&mut self, tid: TerminalId, shell: &ShellChoice); // Wsl{Some(d)} → d、Wsl{None} → window().wsl_default_distribution()、他 → 記録しない
      #[doc(hidden)] pub fn test_wait_link_probes(&mut self);   // ジョブが全部終わるまで待って sync する (テスト用)
  }
  struct LinkProbeJob { tid: TerminalId, line: Option<u32>, path: PathBuf, rx: Receiver<Probe> }
  ```
- probe ジョブは `messaging/startup.rs:26` の型 (thread → `tx.send` → `wake()`) をまねる。`WakeFn` は `self.wake_fn.clone().unwrap_or_else(|| self.window().make_wake_fn())`。
- `classify` の結果: `Viewer` → `line` があれば `open_at` (Lines{first: n, last: n})、なければ `open_viewer`。`Confirm` → `push_modal(Modal::open_external(..))`。`Refuse NotFound` → `push_notice(format!("File not found: {shown}"))`、`Unsupported` → `push_notice(format!("This file type is not opened: {shown}"))`。

- [ ] **Step 1: テストを書く**

```rust
#[test] fn clicking_a_markdown_path_opens_the_viewer_at_its_line()  // 一時ディレクトリに a.md、cwd を OSC 7 で設定、activate_link(Path{"a.md", Some(3)}) → test_wait_link_probes → viewer の文書が a.md、jump が 3 行目
#[test] fn clicking_a_url_asks_first()                              // activate_link(Url) → top modal が OpenExternal{Url}、test_opened_urls() は空
#[test] fn clicking_a_missing_path_shows_a_notice()                 // → toasts に Notice "File not found: …"
#[test] fn clicking_an_exe_shows_unsupported_and_opens_nothing()    // a.exe (NUL を含む) → Notice "This file type is not opened: …"、モーダルなし
#[test] fn a_probe_result_for_a_closed_terminal_is_dropped()        // activate → close_terminal(tid) → wait → モーダル / ビューア / トーストなし
#[test] fn wsl_distro_is_recorded_from_the_shell_choice()           // note_wsl_distro(tid, Wsl{Some("Ubuntu")}) → resolve で \\wsl.localhost\Ubuntu\…
```

- [ ] **Step 2: 失敗を確認** → コンパイルエラー
- [ ] **Step 3: 実装する**
- [ ] **Step 4: 通す** — `cargo test -p noriba-gui links` → PASS
- [ ] **Step 5: Commit** — `feat(gui): resolve, probe and act on a clicked link off the UI thread (#3)`

### Task 8: Ctrl / Cmd+クリックとホバー (`InputRouter`)

**Files:**
- Create: `crates/noriba-gui/src/app/input/links.rs` (ホバー状態、存在確認キャッシュ、クリックの横取り)
- Modify: `app/input/router.rs` (数行: `on_mouse_down` の `MainTerminalBody` 確定後・`app.dispatch(action)` の前 (:705-706) に `if links::try_take_click(..) { return; }`、`on_mouse_move` で `links::on_hover(..)`、新しい入口 `on_modifiers_changed`、カーソルの選択 :826-830)
- Modify: `router.rs:91` `CursorShape::Hand`、`platform/windows/runner.rs:59-70` (`IDC_HAND`)、`platform/macos/event_loop/input_host.rs:36-48` (`NSCursor::pointingHandCursor()`)
- Modify: Windows: `wnd_proc.rs` の `WM_KEYDOWN` / `WM_KEYUP` で `VK_CONTROL` のとき `on_modifiers_changed` も呼ぶ (`Runner` 経由、repeat でも可)。macOS: `handle_flags_changed` (`event_loop/view.rs:504`) が押下も送るように `PendingInput::ModifiersChanged(u32)` を `event_loop/pending.rs` に足し `MacHost::apply` (`host.rs:111`) で適用 (既存の `KeyUp(VK_CONTROL / VK_LWIN)` はそのまま)
- Test: `crates/noriba-gui/tests/link_click_router.rs` (`mouse_clipboard_router.rs` の fixture をまねる。Windows gate しない)、`app/tests/links_hover.rs` (`Rec` host で cursor を記録)、`tests/macos_events/` に flagsChanged の押下のテストと MEV 行

**Interfaces:**
- Consumes: Task 2 `Terminal::link_at`、Task 7 `activate_link`、既存の `App::pixel_to_cell` (`render.rs:922`)、`Terminal::mouse_tracking()` (`noriba-terminal/src/terminal/mod.rs:539`)、`App::active_is_remote()`。
- Produces:
  ```rust
  impl InputRouter {
      pub fn on_modifiers_changed(&mut self, app: &mut App, host: &mut impl InputHost, mods: u32);
  }
  impl App {
      /// 今のポインタ位置 (物理 px) のリンク。active がリモート / セッションなし / 位置が grid の外なら None。
      /// マウスを使うモード中は、パスは exists キャッシュが true のときだけ返す (spec 6 章 4)。
      pub(in crate::app) fn link_under_pointer(&mut self, x: i32, y: i32) -> Option<LinkHit>;
      pub(in crate::app) fn link_hover(&self) -> Option<&LinkHit>;   // 描画が読む
  }
  ```
- 規則:
  - ホバー: 主修飾キー (Win `MOD_CTRL` / mac `MOD_CMD`) が押されていて `link_under_pointer` が Some → `link_hover = Some(hit)`、`set_cursor(Hand)`。どちらかが外れたら `None` と Arrow。変わったときだけ `window().invalidate()`。
  - 存在確認キャッシュ: マウスを使うモード中にホバーしたパスは、解決したパスで `HashMap<PathBuf, bool>` を引き、なければ Task 7 と同じ probe スレッドで確認 (結果が来たら invalidate、`Missing` 以外を true)。キャッシュは 3 秒で古いとみなし再確認、端末が切り替わったら捨てる。
  - クリック: 左 + 主修飾キー + `link_under_pointer` が Some → `activate_link`、`pressed_route[0] = None`、`dragging = false`、新しいフラグ `link_pressed = true` で解放も PTY に送らない。それ以外は今までどおり (リンクでない Ctrl+クリックはマウスを使うアプリへ)。
  - Ctrl+クリックで選択を始めない / 今の選択を変えない。

- [ ] **Step 1: テストを書く**

```rust
// link_click_router.rs (Windows / mac の両 scheme で)
#[test] fn ctrl_click_on_a_url_asks_and_does_not_select()                       // feed "see https://a.example/x" → Ctrl+click → OpenExternal{Url}、selection None
#[test] fn plain_click_on_a_url_does_nothing_new()                              // 修飾なし → モーダルなし、今までどおり
#[test] fn tracking_mode_click_on_a_confirmed_path_opens_and_sends_nothing_to_the_pty() // 実ファイル a.md、"\x1b[?1000h\x1b[?1006h"、ホバー → wait → Cmd/Ctrl+click → wait → viewer に a.md、outgoing() が空 (押下も解放も)
#[test] fn tracking_mode_click_on_an_unconfirmed_path_goes_to_the_pty()        // "v1.2 foo.bar" (存在しない) → Ctrl+click → outgoing() に SGR の押下と解放、モーダルなし
#[test] fn tracking_mode_ctrl_click_off_a_link_still_reaches_the_app()
#[test] fn remote_terminal_links_are_ignored()
// links_hover.rs
#[test] fn holding_the_modifier_over_a_link_shows_the_hand_and_underline()      // move with MOD_CTRL → cursor Hand、link_hover().spans
#[test] fn pressing_the_modifier_without_moving_updates_the_hover()             // move (mods 0) → on_modifiers_changed(MOD_CTRL) → Hand; (0) → Arrow
#[test] fn hover_underlines_both_rows_of_a_wrapped_link()
// macos_events
fn cmd_press_alone_reports_modifiers_changed()                                  // flagsChanged で Cmd 押下 → PendingInput::ModifiersChanged(MOD_CMD)
```

- [ ] **Step 2: 失敗を確認** — `cargo test -p noriba-gui --test link_click_router` → コンパイルエラー
- [ ] **Step 3: 実装する**
- [ ] **Step 4: 通す** — `cargo test -p noriba-gui link` → PASS
- [ ] **Step 5: Commit** — `feat(gui): Ctrl/Cmd+click and hover on terminal links (#3)`

### Task 9: 下線を描く

**Files:**
- Create: `crates/noriba-render/src/grid/link_underline.rs` (`paint_composition_overlay` (`grid/composition.rs:279`) と同じ太さの計算)
- Modify: `noriba-render/src/grid/mod.rs` (`GridPainter::paint` に引数 1 つ、グリフの後・カーソルの前に呼ぶ 1 行)、`widget_tree/draw/mod.rs:92` (`GridDrawContext` にフィールド)、`widget_tree/draw/main_terminal.rs:98` (`paint_active_grid` で `app.link_hover()` の spans を渡す)
- Test: `noriba-render/src/grid/` の painter テスト (記録 canvas)、`tests/pixel_snapshots.rs` に `scene_link_hover` (baseline は Task 10)

**Interfaces:**
- Produces:
  ```rust
  // GridPainter::paint(.., selection_spans, composition, link_underline: &[(u16, u16, u16)])
  ```
- 色はその行の先頭セルの前景色 (端末テーマの色)、太さ `(cell_h * 0.08).clamp(1.0, 2.0)`、セルの下端に沿う。

- [ ] **Step 1: テストを書く**

```rust
#[test] fn link_underline_fills_one_rect_per_span_at_the_cell_bottom()   // spans [(0,2,5),(1,0,3)] → fill_rect 2 回、top == 行の下端 - thickness、幅 == 列数 × cell_w
#[test] fn no_link_underline_draws_nothing_extra()
```

- [ ] **Step 2: 失敗を確認** → コンパイルエラー
- [ ] **Step 3: 実装する**
- [ ] **Step 4: 通す** — `cargo test -p noriba-render grid` → PASS
- [ ] **Step 5: Commit** — `feat(render): underline the hovered terminal link (#3)`

## Phase 4: 仕上げ

### Task 10: QA manifest、pixel baseline、文書

**Files:**
- Create: `docs/qa/links.toml` (`area = "links"`)
- Modify: `CLAUDE.md` (新しい節「Terminal links (#3)」: Global Constraints の不変条件 — 外に出るものは確認モーダル、許可リスト、UI スレッドで fs を読まない、リンクの Ctrl/Cmd+クリックはアプリに渡さない、マウスを使うモード中は存在確認済みのパスだけ、リモートでは無効、OSC 8 は WireCell に載せない。冒頭の版)
- Modify: `docs/history.md` (v0.5.19)、`README.md` / `README.ja.md` (使い方に 1 文)

- [ ] **Step 1: manifest を書く** — `cargo xtask qa lint` が通ること:
  - `LINK-001` auto (windows, macos): "OSC 8 links are kept on printed cells, survive SGR reset, are dropped by erase, and only http / https / file URIs are accepted" → Task 1
  - `LINK-002` auto: "Paths (with :line), Windows drive paths and URLs are found under a cell, across soft wraps but not hard newlines, with OSC 8 taking priority" → Task 2
  - `LINK-003` auto: "Clicked paths are classified in the spec order: missing / bundle / folder / viewer / image / text / allowlisted binary / refused" → Task 3
  - `LINK-004` auto: "Anything leaving the viewer opens only after the confirmation modal; Enter and Esc cancel; the test window records but never launches" → Task 4 / 6 / 7
  - `LINK-005` auto: "Ctrl/Cmd+click on a link is taken by noriba and never sent to a mouse-tracking app; in tracking mode only confirmed paths count; other clicks are unchanged" → Task 8
  - `LINK-006` auto: "Holding Ctrl/Cmd over a link shows a hand cursor and an underline on every row of the link, also when the modifier is pressed without moving" → Task 8 / 9
  - `LINK-007` manual (`reason = "external-app"`, `recheck = "when-touched"`): 両 OS の実機で、Claude Code の `Update(...)` を開く、`path:行` で行へ、URL → 確認 → ブラウザ、画像 / フォルダ / `.docx` → 確認 → 既定アプリ、`.exe` / `.app` → トースト、macOS の Claude Code (マウスを使うモード) でも開ける
  - `LINK-008` manual (`reason = "external-app"`): WSL (既定ディストリの端末) で相対パスと `/home/...` を開く
- [ ] **Step 2: pixel baseline** — Windows で `cargo run -p noriba-gallery --release -- --compare` の手順 (CLAUDE.md: baseline のコピー + 新しい scene で比較してから) → `cargo xtask qa bless`。Mac 側は msg で依頼
- [ ] **Step 3: 文書を書く** (CLAUDE.md は 40k 文字未満を保つ)
- [ ] **Step 4: Commit** — `docs: record clickable links invariants, history, README and QA rows (#3)`

### Task 11: Gate 1 / Gate 2

- [ ] **Step 1:** `df` で C: の空きを確認 (target/ が膨らんでいたら消す前に洋一郎さんに確認)
- [ ] **Step 2:** Windows で `cargo xtask qa run --record 0.5.19` → exit 0 (WebView テストを並行させない)。Mac 側は msg で依頼
- [ ] **Step 3:** `cargo xtask qa merge 0.5.19` / `qa status 0.5.19` → exit 0
- [ ] **Step 4:** Gate 2: ブランチ全体のレビュー (fresh reviewer)
- [ ] **Step 5:** 洋一郎さんの指示があってから PR / merge / tag / push

---

## Self-review のメモ

- spec 2 章 ゴール 1〜5 → Task 2・8 (1)、Task 1・2 (2)、Task 3・7 (3)、Task 6・7 (4)、Task 8・9 (5)。
- spec 4 章 アンチゴール: いきなり開かない → Task 6・7 のテスト、実行させない → Task 3 の許可リスト / バンドル、2 回開かない → Task 8 の PTY に送らないテスト、既存操作を壊さない → Task 8 の修飾なし / リンク外のテスト。
- spec 6 章 1〜10 → 1・2 Task 3・7、2 Task 6、3 Task 3・7 (WSL)、4 Task 8、5 Task 2、6 Task 2、7 Task 1・2・7、8 Task 8 (`on_modifiers_changed`)、9 Task 8、10 Task 8 (`remote_terminal_links_are_ignored`)。
- spec 9 章 の実機確認: Windows / macOS の Claude Code のマウスモードは確認済み (spec に記録)。OSC 8 を Claude Code が出すかは Task 10 の `LINK-007` の実機確認で見る (出なくても文字の検出で目的は果たせる)。
