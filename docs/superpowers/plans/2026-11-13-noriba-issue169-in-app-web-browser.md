# Issue #169: In-App Web Browser Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** ビューアの場所に、ターミナルごとの WebView で http / https のページを開くブラウザを足す (`noriba-cli view open <URL>`、ターミナル / Markdown / PDF のリンク、起動し直したときの復元)。ログイン済みのクラウドサービスを扱う場所として、spec §4 の守りを全部満たす。

**Architecture:** spec の案 2。OS に依存しない `noriba-gui::browser` (`BrowserHub` / `PaneFront` / `link_route`) と、OS ごとの `platform/{windows,macos}/browser/` を新しく作り、文書ビューアとは WebView・保存先・管理部分を分ける。共通の部品 (DComp の visual、位置、キーの振り分け、フォーカスの判断、`ensure_com`、macOS のコンテナへの載せ方) は、ふるまいを変えずに `webview_common/` へ取り出してから使う。URL の検査は `noriba-viewer::web::WebUrl` (WHATWG `url` + `psl`) 1 つに集める。

**Tech Stack:** Rust 1.98.1 (edition 2024)、`url` 2.x / `psl` 2.x (新規)、`webview2-com` 0.39.1 (WebView2、DirectComposition の visual hosting)、`objc2-web-kit` 0.3.2 (WKWebView、macOS 14+)、`noriba-gallery` (Direct2D / Metal)、serde / toml。

**Spec:** [`docs/superpowers/specs/2026-11-13-noriba-issue169-in-app-web-browser-design.md`](../specs/2026-11-13-noriba-issue169-in-app-web-browser-design.md) (決定 D1〜D13、§4 監査の基準、§4.1 決まりの変更、§5 設計、§6 検証)。Spike: [`../spikes/2026-11-13-in-app-web-browser-spike.md`](../spikes/2026-11-13-in-app-web-browser-spike.md) (コードは `spike/issue-169-webview-browser`、`0f312369` / `a9ea5538` / `aa1f363c`。参考に読むだけで、merge しない)。

**Security Review:** Required (Areas: WebView2 / WKWebView で外部のウェブページを開くこと、IPC の新しい要求、ターミナル・Markdown・PDF のリンク、ログイン情報の保存先、ダウンロードとアップロード、ダイアログ、フォーカス)。

- Gate 2 のレビュー (と各タスクのセキュリティ観点のレビュー) には、spec §4 の表の 20 行 (通信口、文書ビューアの資源、移動できる URL、OS のアプリの呼び出し、開く URL の確認、リンクの確認、フォーカス、ダイアログ、右クリックのメニュー・ドラッグ、URL の表示、ログイン情報の保存先、ダウンロード、アップロード、権限・証明書・認証、秘密の情報、ほかの表示への漏れ、リモート端末の表示、IPC、WebView2 の版) を、そのまま監査の基準として渡す。
- 各タスクの Review Focus には、そのタスクが受け持つ §4 の行を `§4[<行の見出し>]` の形で書く。Task 18 で、全行がどのテストで証明されたかを表にして PR に貼る。

## Global Constraints

- 対象: Windows 10 22H2 / 11 (`x86_64-pc-windows-msvc`) と macOS Apple Silicon (`aarch64-apple-darwin`、`LSMinimumSystemVersion` 14.0 = `xtask/src/bundle/plist.rs:58`)。
- コミットは英語 1 行の Conventional Commits で、末尾に ` (#169)` を付ける (例: `feat(viewer): add WebUrl parser (#169)`)。ソースのコメントは英語。PR の本文とコメントも英語。
- ソースファイルは ~1,000 行まで (#77)。超えそうなファイルには足さず、各タスクの Files にある新しいファイルへ置く。特に足さないもの: `app/viewer.rs` (759)、`widget_tree/build.rs` (663)、`platform/macos/viewer/mod.rs` (619)、`platform/windows/mod.rs` (1,640)、`app/modal_ops.rs` (1,000)、`noriba-config/src/settings.rs` (1,019)、`noriba-viewer/src/protocol.rs` (984)、`noriba-viewer/src/link.rs` (965)。
- コミットの前に `cargo check-win` と `cargo check-mac` を、警告 0 で通す (`-D warnings`)。`#[allow(dead_code)]` で黙らせない。enum の variant を cfg で分けない。
- テストは閉じた環境で動かす: 本物のブラウザの保存先 (`%LOCALAPPDATA%\noriba\browser*`、`~/Library/WebKit/<name>/WebsiteDataStore/<release/debug UUID>`)、`workspace.toml` / `settings.toml`、OS の「ダウンロード」フォルダには触らない。ネットワークは `127.0.0.1` のテスト用サーバーだけ。保存先は一時フォルダ / テスト専用 UUID (終わったら `removeDataStoreForIdentifier`)。
- 洋一郎さんが動かしている `noriba.exe` には触らない (LNK1104 のときに止めるのは、テストのプロセス名に一致するものだけ)。
- macOS のコンパイルと実行は mac のターミナルで行う (`noriba-cli msg send` で mac ロールに頼む)。Windows ホストからは `cargo check-mac` の型検査まで。
- 1 つのタスクが終わるたびに: コミット → `git fetch` と取り込み → push → レビューの判定を PR のコメントに書く。force-push はしない。

## Review Focus

spec が求めているのに、どのタスクのテストにも自然には入らず、使う人を最もかみそうな入力 (上ほど起きやすい)。各行のテストは、担当のタスクに足してある。

1. **見た目の似た国際化ドメイン** (`https://аpple.com/` のキリル文字): ヘッダーの URL 表示とリンクの確認の画面で、punycode (`xn--pple-43d.com`) が本当のドメインとして出る。→ Task 2 `display_shows_idn_hosts_as_punycode`、Task 9 のギャラリー見本。
2. **ダイアログやダウンロードの確認を出したままターミナルを閉じる**: 確認の画面が閉じ、WebView 側の deferral / completion handler は自動の答え (捨てる / OK / false / null) で終わる。WebView は確認の答えを待ったまま残らない。→ Task 10 `closing_a_terminal_drops_its_browser_modals`、Task 13 / 15 の OS テスト。
3. **手で書き換えた `workspace.toml`** (`url = "javascript:alert(1)"`、3,000 文字、`front = "sideways"`): ブラウザの枠は作らず、ターミナルはふつうに復元される (`front` は `file` に戻る)。→ Task 4 `unknown_front_falls_back_to_file`、Task 5 `restore_drops_a_url_that_no_longer_parses`。
4. **後ろのターミナルへの `OpenUrl`** (エージェントが別のターミナルの ID で開く): フォーカスもアクティブなターミナルも変わらず、WebView も作らず、そのターミナルの前の枠が Web になる。表示したときに初めて作って読み込む。→ Task 10 `open_url_for_a_background_terminal_creates_nothing_until_shown`。
5. **改行・制御文字・bidi 文字・1 万文字のページタイトル**: ヘッダーにも `view status` の出力にも、取り除いて 200 文字までに切ったものだけが出る。→ Task 2 `clean_title_strips_controls_and_caps_length`、Task 10 `view_status_of_a_web_front_cleans_the_title`。

---

## Phase 0: 計測と Draft PR

### Task 1: spec §6.1 の計測と Draft PR

**Files:**
- Modify: `docs/superpowers/specs/2026-11-13-noriba-issue169-in-app-web-browser-design.md` (§5.7 に「計測結果」の小節を足す)
- 使い捨て (コミットしない / spike ブランチだけ): `spike/issue-169-measure` ブランチの計測ハーネス

**Interfaces:**
- Produces: spec §5.7「計測結果 (2026-11-xx)」。Task 12〜15 はここの結論を読む。特に「macOS の閉じた WKWebView のメモリが戻るか」→ Task 14 の寿命の作り (A: 放す / B: 使い回す)。

- [x] **Step 1: 計測用の spike ブランチを別の worktree に作る**

```powershell
git fetch origin
git worktree add ..\noriba-measure169 -b spike/issue-169-measure origin/spike/issue-169-webview-browser
```

Expected: worktree ができる。ここでのコードは計測のためだけで、feature ブランチには入れない。

- [x] **Step 2: Windows — 同じ環境の 2 つ目以降の WebView のメモリ**
  - `crates/noriba-gui/examples/measure_browser_env.rs` (spike ブランチだけ) を書く: 一時フォルダ (`tempfile::tempdir()`) を data dir にして `CreateCoreWebView2EnvironmentWithOptions` を 1 回、隠した HWND に `CreateCoreWebView2CompositionController` を 1〜4 個作る。各 WebView は、`127.0.0.1:<port>` の別々のポートで出すテスト用ページ (別サイト扱い = 別の renderer) を開く。
  - `ICoreWebView2Environment8::GetProcessInfos` で WebView2 のプロセスを列挙し、`K32GetProcessMemoryInfo` の `PrivateUsage` を合計する。1 つ目、2 つ目、3 つ目、4 つ目の増分を MB で出す。
  - 実行: `cargo run -p noriba-gui --example measure_browser_env`。洋一郎さんの `noriba.exe` とは別プロセス、別の data dir。

- [x] **Step 3: Windows — visual hosting でのファイル選択画面と `LaunchingExternalUriScheme` の標準の動き**
  - spike のビルド (`0f312369` の状態) を、`NORIBA_NO_SINGLE_INSTANCE=1`、`NORIBA_SPIKE_BROWSER=1`、`NORIBA_SPIKE_DIR=<一時フォルダ>`、`NORIBA_SPIKE_CONFIG_DIR=<一時フォルダ>`、`NORIBA_SPIKE_URL=http://127.0.0.1:8169/measure.html` で起動する (ふだんの設定にも保存先にも触れない)。
  - `measure.html` に `<input type=file>`、`<a href="mailto:a@example.com">`、`<a href="ms-settings:">` を置く。
  - 洋一郎さんに頼む: ファイル選択を押して OS の画面が出るか / 出た画面でファイルを選べるか。2 つのリンクを押して、WebView2 が何をするか (確認の画面が出る / そのまま OS のアプリが起動する / 何も起きない)。

- [x] **Step 4: macOS — WKWebView を閉じたときのメモリの戻り方** (mac ロールに `noriba-cli msg send` で依頼)
  - `crates/noriba-gui/tests/macos_events/measure.rs` (spike ブランチだけ) に main-thread テストを書く: テスト専用の UUID (`Uuid::new_v4()`) の `dataStoreForIdentifier:` で WKWebView を作り、`127.0.0.1` のページを読み込む → `_webProcessIdentifier` (KVC、計測だけで使う非公開の値) の pid の `proc_pid_rusage(RUSAGE_INFO_V4).ri_phys_footprint` とハーネス自身の footprint を記録 → `removeFromSuperview` して放す → 5 秒待って、その pid が残っているかと footprint を記録。これを 5 回繰り返す。最後に `removeDataStoreForIdentifier:completionHandler:` で消す。
  - 比べるために、同じ 5 回を「放さずに `about:blank` にして使い回す」でも測る。

- [x] **Step 5: 結果を spec §5.7 に書き足す (feature ブランチで)**
  - §5.7 の末尾に「**計測結果 (2026-11-xx)**」の表を足す: Windows の 1〜4 個目の増分 (MB)、ファイル選択画面 (出た / 出ない)、`LaunchingExternalUriScheme` の標準の動き、macOS の 5 回の footprint と pid の残り方、使い回しとの比較。
  - 結論を 1 行ずつ書く: macOS のブラウザの寿命を「A: 閉じたら放す」か「B: `about:blank` にして次のブラウザに使い回す」か (spec §5.7 macOS の片付けの条件どおり)。Windows のファイル選択画面が出なかった場合は、Task 12 に入る前に洋一郎さんに判断を仰ぐ (spec §7「spec を直してから進める」)。
  - 計測のあとで worktree を片付ける: `git worktree remove ..\noriba-measure169`。spike ブランチは push しない (洋一郎さんの指示があれば別)。

- [x] **Step 6: コミット、push、Draft PR**

```powershell
git add docs/superpowers/specs/2026-11-13-noriba-issue169-in-app-web-browser-design.md docs/superpowers/plans/2026-11-13-noriba-issue169-in-app-web-browser.md
git commit -m "docs(spec): record in-app browser measurements in section 5.7 (#169)"
git fetch origin; git merge --ff-only origin/feature/issue-169-in-app-web-browser
git push origin feature/issue-169-in-app-web-browser
gh pr create --draft --base main --title "Viewer: in-app web browser for local server preview and web browsing" --body "Closes #169.`n`nAdds a per-terminal web browser to the viewer area (noriba-cli view open <URL>, terminal / Markdown / PDF links, restore), isolated from the document viewer, with the security criteria of spec section 4.`n`nSpec: docs/superpowers/specs/2026-11-13-noriba-issue169-in-app-web-browser-design.md`nPlan: docs/superpowers/plans/2026-11-13-noriba-issue169-in-app-web-browser.md"
```

Expected: Draft PR の番号が出る。以後のタスクの `<PR>` はこの番号。

**Review Focus:**
- 計測が本物の保存先・設定・ダウンロードフォルダに触れていないか (一時フォルダ、テスト UUID、`NORIBA_SPIKE_CONFIG_DIR`)。
- 結論が spec §5.7 の分岐 (macOS 寿命 A/B) を 1 つに決めているか。Task 14 はここを読む。

---

## Phase 1: OS に依存しない crate

### Task 2: `noriba-viewer::web::WebUrl` (パース、表示用の分割、保存用、ログ用、タイトルの整え)

**Files:**
- Modify: `Cargo.toml` (`[workspace.dependencies]` に `url = "2.5"`、`psl = "2"`)
- Modify: `crates/noriba-viewer/Cargo.toml` (`url = { workspace = true }`、`psl = { workspace = true }`)
- Modify: `crates/noriba-viewer/src/lib.rs` (`pub mod web;`)
- Create: `crates/noriba-viewer/src/web/mod.rs` (`WebUrl`、`WebUrlError`、`Scheme`、`clean_title`)
- Create: `crates/noriba-viewer/src/web/display.rs` (`UrlDisplay`、eTLD+1 の分割)
- Create: `crates/noriba-viewer/src/web/tests.rs`
- Modify: `crates/noriba-gui/src/viewer/url.rs:34-50` (`validate_link_url` を `WebUrl::parse` + 頭の長さの上限に)

**Interfaces:**
- Consumes: `noriba_viewer::link::has_hidden_format_char(&str) -> bool` (`link.rs`、今の `validate_link_url` が使っているもの)。
- Produces:

```rust
pub const MAX_URL_CHARS: usize = 2048;
pub const MAX_TITLE_CHARS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme { Http, Https }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebUrlError { Empty, TooLong, HiddenCharacter, NotHttp, Invalid, UserInfo, NoHost }

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct WebUrl { /* url::Url, normalized */ }

impl WebUrl {
    pub fn parse(input: &str) -> Result<WebUrl, WebUrlError>;
    pub fn as_str(&self) -> &str;          // WHATWG serialization (after trailing-dot removal)
    pub fn scheme(&self) -> Scheme;
    pub fn host(&self) -> &str;            // ASCII (punycode), no trailing dot, IPv4 canonical, IPv6 in []
    pub fn origin(&self) -> String;        // "https://host[:port]"
    pub fn persisted(&self) -> String;     // origin + path (no query, no fragment)
    pub fn redacted(&self) -> String;      // "https://host" (no port, path, query, fragment)
    pub fn display(&self) -> UrlDisplay;
}
impl std::fmt::Debug for WebUrl;           // "WebUrl(<persisted>[?…][#…])", never the query text

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlDisplay {
    pub scheme: String,       // "https://"
    pub subdomain: String,    // "accounts.google.com.verify-session." (may be empty)
    pub registrable: String,  // "example.net" — never elided
    pub port: String,         // ":3000" or ""
    pub rest: String,         // path + "?query" + "#fragment", bidi / control stripped
}

pub fn clean_title(raw: &str) -> String;   // controls + bidi/format removed, whitespace runs -> ' ', trimmed, <= MAX_TITLE_CHARS chars
```

`noriba-gui::viewer::url::validate_link_url(url: &str) -> Option<String>` は形を変えずに、`WebUrl::parse(url).ok()?.as_str()` を返し、`scheme://host[:port]` の幅が `TARGET_HEAD_CELLS` を超えたら `None` (パーサー 1 つ、関門 2 つ)。

- [x] **Step 1: 依存のライセンスと版を確かめる**

Run: `Cargo.toml` に workspace 依存として書いたあと、`(cargo metadata --format-version 1 | ConvertFrom-Json).packages | Where-Object { $_.name -in 'url','psl','psl-types','idna' } | Select-Object name, version, license`
Expected: すべて `MIT OR Apache-2.0` (もしくは両方を含む)。GPL 系が出たら止めて洋一郎さんに相談。

- [x] **Step 2: 失敗するテストを書く (`web/tests.rs`)**

```rust
#[test]
fn parse_accepts_http_and_https_and_normalizes() {
    assert_eq!(WebUrl::parse("HTTPS://Example.COM./a").unwrap().as_str(), "https://example.com/a");
    assert_eq!(WebUrl::parse("http://0x7f.1:3000/").unwrap().host(), "127.0.0.1");
    assert_eq!(WebUrl::parse("http://localhost:3000").unwrap().as_str(), "http://localhost:3000/");
    assert_eq!(WebUrl::parse("https://bücher.example/").unwrap().host(), "xn--bcher-kva.example");
    assert_eq!(WebUrl::parse("http://[::1]:8080/x").unwrap().host(), "[::1]");
}

#[test]
fn parse_refuses_everything_spec_section_4_lists() {
    use WebUrlError::*;
    let long = format!("https://a.example/{}", "a".repeat(2048));
    for (bad, why) in [
        ("", Empty), ("file:///etc/passwd", NotHttp), ("javascript:alert(1)", NotHttp),
        ("ftp://a.example/", NotHttp), ("about:blank", NotHttp), ("data:text/html,x", NotHttp),
        ("https://user:pw@a.example/", UserInfo), ("https://@a.example/", UserInfo),
        ("https://a.example/\u{202E}gpj.exe", HiddenCharacter), ("https://a\u{200B}.example/", HiddenCharacter),
        ("https://a.example/\u{7}", HiddenCharacter), (long.as_str(), TooLong), ("https://", Invalid),
    ] {
        assert_eq!(WebUrl::parse(bad), Err(why), "{bad:?}");
    }
}

#[test]
fn persisted_and_redacted_drop_query_and_fragment() {
    let u = WebUrl::parse("https://docs.google.com:8443/d/abc/edit?usp=sharing&token=s3cret#heading=h.1").unwrap();
    assert_eq!(u.persisted(), "https://docs.google.com:8443/d/abc/edit");
    assert_eq!(u.redacted(), "https://docs.google.com");
    let dbg = format!("{u:?}");
    assert!(!dbg.contains("s3cret") && !dbg.contains("heading"), "{dbg}");
}

#[test]
fn display_never_elides_the_registrable_domain() {
    let d = WebUrl::parse("https://accounts.google.com.verify-session.example.net/verify/x?q=1").unwrap().display();
    assert_eq!((d.subdomain.as_str(), d.registrable.as_str()), ("accounts.google.com.verify-session.", "example.net"));
    assert_eq!(d.rest, "/verify/x?q=1");
    for (url, whole) in [("https://x.github.io/", "x.github.io"), ("http://192.168.0.5:8080/", "192.168.0.5"),
                         ("http://localhost:3000/", "localhost"), ("http://devbox/", "devbox"), ("http://[::1]/", "[::1]"),
                         ("https://github.io/", "github.io")] {
        let d = WebUrl::parse(url).unwrap().display();
        assert_eq!((d.subdomain.as_str(), d.registrable.as_str()), ("", whole), "{url}");
    }
}

#[test]
fn display_shows_idn_hosts_as_punycode() {
    let d = WebUrl::parse("https://аpple.com/").unwrap().display(); // Cyrillic a
    assert_eq!(d.registrable, "xn--pple-43d.com");
}

#[test]
fn clean_title_strips_controls_and_caps_length() {
    assert_eq!(clean_title("a\nb\t\u{202E}c\u{0}  d "), "a b c d");
    assert_eq!(clean_title(&"x".repeat(10_000)).chars().count(), MAX_TITLE_CHARS);
}
```

`noriba-gui/src/viewer/url.rs` の `link_urls_refuse_userinfo_hidden_characters_and_hidden_hosts` に、`http://0x7f.1/` → `Some("http://127.0.0.1/")` と、`https://ja.wikipedia.org/wiki/東京` → `Some("https://ja.wikipedia.org/wiki/%E6%9D%B1%E4%BA%AC")` を足す (今の「そのまま返す」期待値を、パーサーの直列化に合わせて直す。Spec questions Q2)。

- [x] **Step 3: 失敗を確かめる**

Run: `cargo test -p noriba-viewer web::` / `cargo test -p noriba-gui --lib viewer::url`
Expected: FAIL (`web` が無い / 期待値が違う)。

- [x] **Step 4: 実装する**
  - `parse` の順番: 空 → `chars().count() > MAX_URL_CHARS` → 制御文字か `has_hidden_format_char` → `url::Url::parse` → スキームが http / https 以外 → `username()` が空でないか `password()` がある、または入力の authority に `@` がある → host が無い → host の末尾の点を取り除いて `set_host` し直す。
  - `display`: `psl::domain_str(host)` で eTLD+1 を求める。IP アドレス (`url::Host::Ipv4/Ipv6`)、点の無いホスト、`psl` が `None` を返すホスト (ホスト自体が public suffix) はホスト全体。`rest` は path + query + fragment から制御文字と bidi 文字を除く。
  - `Debug` は `persisted()` に、クエリがあれば `?…`、フラグメントがあれば `#…` を足したものだけ。

- [x] **Step 5: 通ることと両 OS の型検査を確かめる**

Run: `cargo test -p noriba-viewer web::` / `cargo test -p noriba-gui --lib viewer::url` / `cargo test -p noriba-gui --lib app::tests::links` / `cargo check-win` / `cargo check-mac`
Expected: PASS、警告 0。

- [x] **Step 6: コミット、push、レビューの判定をコメント**

```powershell
git add Cargo.toml Cargo.lock crates/noriba-viewer crates/noriba-gui/src/viewer/url.rs
git commit -m "feat(viewer): add WebUrl parser with eTLD+1 display split (#169)"
git fetch origin; git merge --ff-only origin/feature/issue-169-in-app-web-browser; git push
gh pr comment <PR> --body "Task 2 review: <APPROVED|CHANGES REQUESTED> - WebUrl parse / display / persisted / redacted; validate_link_url now goes through WebUrl::parse. <notes>"
```

**Review Focus:**
- §4[開く URL の確認]: スキーム、パース後の userinfo、2,048 文字、制御文字と bidi 文字、IDNA、数字だけのホスト、末尾の点。§4[URL の表示]: private の節 (`x.github.io`)、IP、`localhost`、1 語のホスト、punycode、bidi の除去。§4[秘密の情報]: `Debug` がクエリを出さない。
- 波及: `validate_link_url` の呼び出し元 = `crates/noriba-gui/src/app/links.rs:43`。テスト = `src/viewer/url.rs` の tests、`src/app/tests/links.rs` (80〜91 行の URL のテスト)、`tests/link_click_router.rs` (`ModalForm::OpenExternal { target }` を比べる 96 行)。直列化が変わる URL を期待値にしていないか grep で確かめる: `rg -n "https?://" crates/noriba-gui/tests/link_click_router.rs crates/noriba-gui/src/app/tests/links.rs`。

---

### Task 3: IPC (`OpenUrl` / `slot` / `PageMessage::Link` の text・source) とダウンロードのファイル名

**Files:**
- Modify (振る舞いを変えない分割を先に): `crates/noriba-viewer/src/protocol.rs` → テストを `crates/noriba-viewer/src/protocol/tests.rs` へ移す (`#[cfg(test)] mod tests;`)。分割だけで 1 コミット。
- Modify: `crates/noriba-viewer/src/protocol.rs` (`IpcRequest::OpenUrl`、`Slot`、`Close` / `ViewStatus` の `slot`、`PageMessage::Link` の `text` / `source`、`LinkSource`)
- Create: `crates/noriba-viewer/src/web/download.rs` (`sanitize_file_name`、`is_executable`、`EXECUTABLE_EXTENSIONS`、`unique_path`)
- Modify (struct literal の波及): `crates/noriba-gui/src/app/viewer.rs:167`、`crates/noriba-gui/src/app/viewer_nav.rs:55`、`crates/noriba-gui/src/app/messaging.rs:162,273,283`、`crates/noriba-gui/src/bin/noriba-cli/main.rs:125-126`、`crates/noriba-gui/src/viewer/ipc.rs:703`、`crates/noriba-gui/src/app/tests/viewer_badge.rs:116,123`、`crates/noriba-gui/src/app/tests/viewer_nav.rs:624`、`crates/noriba-gui/src/app/tests/viewer_requests.rs:224,235,273`、`crates/noriba-gui/tests/noriba_cli.rs:377`、`crates/noriba-gui/tests/viewer_ipc.rs:41,66`、`crates/noriba-gui/src/app/viewer.rs:504` (`PageMessage::Link { href, .. }`)

**Interfaces:**
- Produces:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Slot { File, Web }

// IpcRequest (op = "openurl")
OpenUrl { terminal: String, url: String },
Close { terminal: String, #[serde(default, skip_serializing_if = "Option::is_none")] slot: Option<Slot> },
ViewStatus { terminal: String, #[serde(default, skip_serializing_if = "Option::is_none")] slot: Option<Slot> },

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkSource { Markdown, Pdf }

// PageMessage
Link { href: String, #[serde(default)] text: Option<String>, #[serde(default)] source: Option<LinkSource> },
```

```rust
// noriba_viewer::web::download
pub const EXECUTABLE_EXTENSIONS: &[&str] = &[
    "exe", "msi", "msix", "msixbundle", "appx", "appxbundle", "bat", "cmd", "com", "ps1", "psm1",
    "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "lnk", "scr", "pif", "cpl", "jar", "reg", "url",
    "app", "pkg", "mpkg", "dmg", "command", "terminal", "tool", "sh", "workflow", "webloc",
];
pub fn sanitize_file_name(suggested: &str) -> String;           // never empty ("download")
pub fn is_executable(sanitized: &str) -> bool;                    // last extension, case-insensitive
pub fn unique_path(dir: &Path, name: &str, exists: impl Fn(&Path) -> bool) -> PathBuf; // "a (1).pdf"
```

- [x] **Step 1: テストを `protocol/tests.rs` へ移す (振る舞いを変えない)**

Run: `cargo test -p noriba-viewer protocol::` → 移す前と同じ件数が PASS。
Commit: `git commit -m "refactor(viewer): move protocol tests into protocol/tests.rs (#169)"`

- [x] **Step 2: 失敗するテストを書く**

```rust
// protocol/tests.rs
#[test]
fn open_url_round_trips_with_op_openurl() {
    let req = IpcRequest::OpenUrl { terminal: "t".into(), url: "https://a.example/".into() };
    let line = encode_request(&req).unwrap();
    assert!(line.contains("\"op\":\"openurl\""), "{line}");
    assert_eq!(decode_request(&line).unwrap(), req);
}

#[test]
fn close_and_status_without_slot_keep_the_old_wire_and_decode_old_lines() {
    let old = r#"{"v":1,"op":"close","terminal":"t"}"#;
    assert_eq!(decode_request(old).unwrap(), IpcRequest::Close { terminal: "t".into(), slot: None });
    let line = encode_request(&IpcRequest::ViewStatus { terminal: "t".into(), slot: None }).unwrap();
    assert!(!line.contains("slot"), "{line}");
    let web = r#"{"v":1,"op":"close","terminal":"t","slot":"web"}"#;
    assert_eq!(decode_request(web).unwrap(), IpcRequest::Close { terminal: "t".into(), slot: Some(Slot::Web) });
}

#[test]
fn link_messages_from_old_pages_have_no_text_and_no_source() {
    assert_eq!(decode_page_message(r#"{"kind":"link","href":"https://a/"}"#).unwrap(),
               PageMessage::Link { href: "https://a/".into(), text: None, source: None });
    assert_eq!(decode_page_message(r#"{"kind":"link","href":"https://a/","text":"https://a/","source":"pdf"}"#).unwrap(),
               PageMessage::Link { href: "https://a/".into(), text: Some("https://a/".into()), source: Some(LinkSource::Pdf) });
}
```

```rust
// web/download.rs tests
#[test]
fn sanitize_strips_separators_dots_controls_bidi_and_reserved_names() {
    for (raw, want) in [
        ("../../etc/passwd", "passwd"), ("..\\..\\a.txt", "a.txt"), (".bashrc", "bashrc"),
        ("a.exe.", "a.exe"), ("a.exe . ", "a.exe"), ("re\u{202E}fdp.exe", "refdp.exe"),
        ("a\u{0}b\u{1f}.pdf", "ab.pdf"), ("CON", "_CON"), ("nul.txt", "_nul.txt"), ("COM1.log", "_COM1.log"),
        ("", "download"), ("...", "download"), ("C:report.pdf", "report.pdf"),
    ] {
        assert_eq!(sanitize_file_name(raw), want, "{raw:?}");
    }
}

#[test]
fn executable_types_are_matched_case_insensitively_after_sanitizing() {
    assert!(is_executable(&sanitize_file_name("Setup.EXE.")));
    assert!(is_executable("tool.Command") && is_executable("x.dmg") && is_executable("y.ps1"));
    assert!(!is_executable("report.pdf") && !is_executable("exe"));
}

#[test]
fn unique_path_appends_a_number_before_the_extension() {
    let taken = |p: &Path| matches!(p.file_name().unwrap().to_str().unwrap(), "a.pdf" | "a (1).pdf");
    assert_eq!(unique_path(Path::new("D"), "a.pdf", taken), Path::new("D").join("a (2).pdf"));
    assert_eq!(unique_path(Path::new("D"), "b", |_| false), Path::new("D").join("b"));
}
```

- [x] **Step 3: 失敗を確かめる** — Run: `cargo test -p noriba-viewer` → FAIL (`OpenUrl` / `Slot` / `download` が無い)。

- [x] **Step 4: 実装し、波及先の struct literal / パターンを直す**
  - `Close { terminal }` / `ViewStatus { terminal }` の literal には `slot: None` を、パターンには `..` を足す (Files の一覧の全行)。
  - `app/viewer.rs:504` は `PageMessage::Link { href, .. } => self.viewer_follow_link(tid, &href)` のまま (経路を変えるのは Task 11)。
  - `IpcRequest::OpenUrl` は、この時点では `answer_ipc_request` の `other => self.answer_messaging_request(other)` に落ちないよう、`dispatch_ipc_request` (`app/messaging.rs:155` 付近) で `IpcStep::Reply(IpcResponse::err("web pages are not supported yet"))` を返す仮の腕を足す (Task 10 で置き換え)。`answer_messaging_request` の網羅 match (`messaging.rs:273` 付近) にも `IpcRequest::OpenUrl { .. } => unreachable!(...)` を足す。
  - `sanitize_file_name`: パスの区切り (`/` `\`) と `:` の最後より後ろだけを残す → 制御文字と `has_hidden_format_char` の文字を除く → 先頭の点を除く → 末尾の点と空白を除く → Windows の予約名 (拡張子の前の部分が `CON` `PRN` `AUX` `NUL` `COM1`〜`COM9` `LPT1`〜`LPT9`、大文字小文字を問わない) なら先頭に `_` → 空なら `download`。両 OS で同じ規則。

- [x] **Step 5: 通ることを確かめる**

Run: `cargo test -p noriba-viewer` / `cargo test -p noriba-gui --test viewer_ipc --test noriba_cli` / `cargo test -p noriba-gui --lib app::tests::viewer_` / `cargo check-win` / `cargo check-mac`
Expected: PASS。

- [x] **Step 6: コミット、push、判定をコメント**

```powershell
git commit -am "feat(viewer): add OpenUrl, slot, link text and download file name rules (#169)"
git fetch origin; git merge --ff-only origin/feature/issue-169-in-app-web-browser; git push
gh pr comment <PR> --body "Task 3 review: <verdict> - IPC OpenUrl / slot / Link text+source are backward compatible; download name sanitizer and executable list. <notes>"
```

**Review Focus:**
- §4[IPC]: 新しい要求も 64 KB / 5 秒 (`reply_secs` は `REPLY_SECS` のまま) に従う。古い `noriba-cli` (slot 無し) と古いページ (text / source 無し) を受け付ける。
- §4[ダウンロード]: 区切り、先頭の点、末尾の点と空白 (`a.exe.`)、予約名、制御文字、RLO、重複の番号、実行できる種類 (大文字小文字)。
- 波及: `rg -n "IpcRequest::(Close|ViewStatus) \{|PageMessage::Link \{" crates` の全行を Files に載せた。`protocol.rs` が 1,000 行を超えないこと (`wc -l`)。

---

### Task 4: `noriba-config` の `[browser]` 設定と `workspace.toml` の `browser` / `front`

**Files:**
- Create: `crates/noriba-config/src/browser.rs` (`BrowserSettings`、`OpenLinksIn`、テスト)
- Modify: `crates/noriba-config/src/lib.rs` (`pub mod browser;`、`pub use browser::{BrowserSettings, OpenLinksIn};`)
- Modify: `crates/noriba-config/src/settings.rs:10-38` (`SettingsState` に `#[serde(default)] pub browser: crate::browser::BrowserSettings` を 1 行だけ足す。テストはこのファイルに足さない)
- Modify: `crates/noriba-config/src/workspace.rs:48-60` (`PersistedTerminalSpec` に `browser` / `front`、`PersistedBrowser`、`PersistedFront`)
- Modify (struct literal の波及): `crates/noriba-config/src/workspace.rs` (2 か所)、`crates/noriba-gui/src/app/boot.rs`、`crates/noriba-gui/src/state/persist.rs:67-75,119,801,853`、`crates/noriba-gui/tests/restore_unavailable_shell.rs`、`SettingsState { ... }` の literal で `..Default::default()` の無いもの (`rg -n "SettingsState \{" crates` で全部見る。`settings.rs:391,433,494,626,637,915,980`、`appearance.rs:289`)

**Interfaces:**
- Produces:

```rust
// noriba_config::browser
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenLinksIn { #[default] Noriba, System }
impl<'de> Deserialize<'de> for OpenLinksIn; // unknown -> Noriba + tracing::warn!

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserSettings { pub open_links_in: OpenLinksIn }

// noriba_config::workspace
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedBrowser { pub url: String }          // WebUrl::persisted(); re-parsed on restore

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PersistedFront { #[default] File, Web }
impl PersistedFront { pub fn is_file(&self) -> bool; }
impl<'de> Deserialize<'de> for PersistedFront;            // unknown -> File + warn

// PersistedTerminalSpec gains:
#[serde(default, skip_serializing_if = "Option::is_none")] pub browser: Option<PersistedBrowser>,
#[serde(default, skip_serializing_if = "PersistedFront::is_file")] pub front: PersistedFront,
```

- [x] **Step 1: 失敗するテストを書く**

```rust
// browser.rs
#[test]
fn browser_section_defaults_to_noriba_and_round_trips() {
    let s: crate::settings::SettingsState = toml::from_str("").unwrap();
    assert_eq!(s.browser.open_links_in, OpenLinksIn::Noriba);
    let s: crate::settings::SettingsState = toml::from_str("[browser]\nopen_links_in = \"system\"\n").unwrap();
    assert_eq!(s.browser.open_links_in, OpenLinksIn::System);
    let back = toml::to_string(&s).unwrap();
    assert!(back.contains("open_links_in = \"system\""), "{back}");
}

#[test]
fn unknown_open_links_in_falls_back_to_noriba_without_failing_the_file() {
    let s: crate::settings::SettingsState =
        toml::from_str("[browser]\nopen_links_in = \"firefox\"\n[sidebar]\nmotion = false\n").unwrap();
    assert_eq!(s.browser.open_links_in, OpenLinksIn::Noriba);
    assert!(!s.sidebar.motion); // the rest of the file still applies
}

// workspace.rs tests
#[test]
fn browser_and_front_are_optional_and_round_trip() {
    let old = /* an existing PersistedTerminalSpec TOML without browser / front */;
    let t: PersistedTerminalSpec = toml::from_str(old).unwrap();
    assert_eq!((t.browser.clone(), t.front), (None, PersistedFront::File));
    let mut t2 = t.clone();
    t2.browser = Some(PersistedBrowser { url: "https://a.example/p".into() });
    t2.front = PersistedFront::Web;
    let s = toml::to_string(&t2).unwrap();
    assert_eq!(toml::from_str::<PersistedTerminalSpec>(&s).unwrap(), t2);
    assert!(!toml::to_string(&t).unwrap().contains("front"), "File is not written");
}

#[test]
fn unknown_front_falls_back_to_file() {
    let t: PersistedTerminalSpec = toml::from_str(/* spec with front = "sideways" */).unwrap();
    assert_eq!(t.front, PersistedFront::File);
}
```

- [x] **Step 2: 失敗を確かめる** — Run: `cargo test -p noriba-config browser` → FAIL。
- [x] **Step 3: 実装し、literal の波及を直す** — lenient な `Deserialize` は `appearance.rs:169-195` の `ThemeConcept` / `ThemeMode` と同じ形 (文字列で受けて、わからない値は既定 + `tracing::warn!`)。新しい literal には `browser: None, front: PersistedFront::File` / `browser: Default::default()`。
- [x] **Step 4: 通ることを確かめる** — Run: `cargo test -p noriba-config` / `cargo test -p noriba-gui --test restore_unavailable_shell --test settings_persistence` / `cargo check-win` / `cargo check-mac` → PASS。`wc -l crates/noriba-config/src/settings.rs` が増えたのは 2 行だけ。
- [x] **Step 5: コミット、push、判定をコメント** — `git commit -am "feat(config): add browser settings and per-terminal browser restore fields (#169)"` → fetch / merge / push → `gh pr comment <PR> --body "Task 4 review: <verdict> ..."`

**Review Focus:**
- §4[秘密の情報]: `PersistedBrowser.url` は `persisted()` の文字列だけを入れる前提 (入れるのは Task 5)。
- 波及: `rg -n "PersistedTerminalSpec \{|SettingsState \{" crates xtask` の全行。`invariants.md` §12 Configuration Parsing (lenient enum) と同じ扱いか。

---

## Phase 2: OS に依存しない GUI の状態

### Task 5: `noriba-gui::browser` の状態 (`BrowserHub` / `BrowserState` / `PaneFront` / 知らせ / ダイアログの制限 / フォーカスの判断 / スキームの判断) と保存・復元・配置

**Files:**
- Create: `crates/noriba-gui/src/browser/mod.rs` (`pub mod` 一覧、`browser_data_dir()`、`BROWSER_STORE_RELEASE` / `BROWSER_STORE_DEBUG`)
- Create: `crates/noriba-gui/src/browser/state.rs` (`BrowserHub`、`BrowserState`、`Security`、`BrowserNotice`、`NoticeAction`)
- Create: `crates/noriba-gui/src/browser/event.rs` (`BrowserEvent`、`BrowserCommand`、`DialogKind`、`DialogAnswer`、`BlockedKind`)
- Create: `crates/noriba-gui/src/browser/pane.rs` (`PaneFront` と前の枠の規則)
- Create: `crates/noriba-gui/src/browser/dialog.rs` (`DialogLimiter`、`dialog_shown`、`auto_answer`)
- Create: `crates/noriba-gui/src/browser/focus.rs` (`browser_got_focus`)
- Create: `crates/noriba-gui/src/browser/scheme_policy.rs` (`navigation_allowed`、`FrameKind`)
- Create: `crates/noriba-gui/src/browser/ua.rs` (`safari_suffix`)
- Create: `crates/noriba-gui/src/browser/surface.rs` (`BrowserSurfaceSpec`)
- Create: `crates/noriba-gui/src/browser/tests.rs`
- Modify: `crates/noriba-gui/src/lib.rs` (`pub mod browser;`)
- Modify: `crates/noriba-gui/src/state/app_state.rs:100` (`pub browser: crate::browser::state::BrowserHub`、`pub pane_front: HashMap<TerminalId, PaneFront>`)、`:310-315` (`forget_terminal_notifications` で `self.browser.forget(tid)` と `pane_front.remove`)
- Create: `crates/noriba-gui/src/state/app_state_pane.rs` (`AppState::effective_front` / `pane_open` / `set_front` / `front_after_close`。`app_state.rs` (814 行) には足さない)
- Modify: `crates/noriba-gui/src/state/persist.rs:67-75,134` (保存と復元)
- Modify: `crates/noriba-gui/src/layout.rs:271-273` (`viewer_open` → `state.pane_open(tid)`)

**Interfaces:**
- Consumes: `WebUrl` (Task 2)、`PersistedBrowser` / `PersistedFront` (Task 4)、`crate::viewer::crash::crash_gives_up` (`viewer/crash.rs:18`)。
- Produces:

```rust
// browser/mod.rs
/// %LOCALAPPDATA%\noriba\browser (release) or browser-debug (debug_assertions).
pub fn browser_data_dir() -> Option<std::path::PathBuf>;
pub const BROWSER_STORE_RELEASE: &str = "97a22c36-f6e6-4622-9442-23ae28891400";
pub const BROWSER_STORE_DEBUG: &str = "c3b313cf-87ac-4488-9b43-dfef401bc36b";
pub fn browser_store_id() -> &'static str; // by cfg!(debug_assertions)

// browser/pane.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaneFront { File, Web }

// browser/state.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security { Https, Http, Other }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeAction { ShowInFolder(std::path::PathBuf), Reload }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserNotice { pub text: String, pub action: Option<NoticeAction>, pub expires_at: std::time::Instant }
pub const NOTICE_SECS: u64 = 4;

#[derive(Debug, Clone, PartialEq)]
pub struct BrowserState {
    pub url: WebUrl, pub title: String, pub can_go_back: bool, pub can_go_forward: bool,
    pub loading: bool, pub security: Security, pub notice: Option<BrowserNotice>,
    pub generation: u64, pub document_seq: u64,
    pub crashed: bool,                     // gave up: body shows "Page crashed" + Reload
    pub reloaded_after_crash_at: Option<std::time::Instant>,
    pub dialogs: DialogLimiter,
}

#[derive(Debug, Default)]
pub struct BrowserHub {
    states: HashMap<TerminalId, BrowserState>,
    next_generation: u64,
    pub platform_error: Option<String>,
    pub focused: bool,                     // the browser page holds keyboard focus
}
impl BrowserHub {
    pub fn get(&self, tid: TerminalId) -> Option<&BrowserState>;
    pub fn get_mut(&mut self, tid: TerminalId) -> Option<&mut BrowserState>;
    pub fn open(&mut self, tid: TerminalId, url: WebUrl) -> u64;   // new generation, resets title / flags
    pub fn close(&mut self, tid: TerminalId) -> bool;
    pub fn forget(&mut self, tid: TerminalId);
    pub fn apply(&mut self, tid: TerminalId, generation: u64, ev: &BrowserEvent, now: Instant) -> bool; // false = stale / unknown
    pub fn push_notice(&mut self, tid: TerminalId, text: String, action: Option<NoticeAction>, now: Instant);
    pub fn persisted(&self, tid: TerminalId) -> Option<noriba_config::workspace::PersistedBrowser>;
    pub fn restore(&mut self, tid: TerminalId, p: &noriba_config::workspace::PersistedBrowser) -> bool;
    pub fn terminals(&self) -> impl Iterator<Item = TerminalId> + '_;
}

// browser/event.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind { Alert, Confirm, Prompt, BeforeUnload }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogAnswer { Ok, Cancel, Text(String), Leave, Stay }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockedKind { ExternalApp, Scheme, Permission, Certificate, Download }

#[derive(Debug, Clone, PartialEq)]
pub enum BrowserEvent {
    Created,
    Unavailable(String),
    NavigationStarting,                                   // bumps document_seq (§5.14)
    Navigated { url: String, can_go_back: bool, can_go_forward: bool, security: Security },
    TitleChanged(String),
    LoadingChanged(bool),
    Blocked { what: BlockedKind },
    DownloadSaved { file_name: String, path: std::path::PathBuf },
    DownloadConfirm { request: u64, file_name: String },
    Dialog { request: u64, kind: DialogKind, domain: String, message: String, default_text: String },
    Crashed,
    BrowserProcessExited,
    Focus(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub enum BrowserCommand {
    Back, Forward, Reload, Stop,
    AnswerDialog { request: u64, answer: DialogAnswer },
    ResolveDownload { request: u64, keep: bool },
    Close,
    ClearData,
}

// browser/dialog.rs
pub const DIALOG_WINDOW: Duration = Duration::from_secs(10);
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DialogLimiter { /* recent: VecDeque<Instant>, muted_seq: Option<u64> */ }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogDisposition { Show { offer_mute: bool }, AutoDismiss }
impl DialogLimiter {
    pub fn on_dialog(&mut self, now: Instant, document_seq: u64) -> DialogDisposition; // 3rd within 10 s -> offer_mute
    pub fn mute(&mut self, document_seq: u64);           // AutoDismiss until document_seq changes
}
pub fn dialog_shown(is_active_terminal: bool, front_is_web: bool, window_minimized: bool) -> bool;
pub fn auto_answer(kind: DialogKind) -> DialogAnswer;    // Alert->Ok, Confirm->Cancel, Prompt->Cancel(null), BeforeUnload->Leave

// browser/focus.rs  (pure; the Windows host maps it onto its GotFocus handling, the macOS host onto becomeFirstResponder)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserGotFocus { Report, Absorb, HandBack }
pub fn browser_got_focus(user_action: bool, move_pending: bool, still_wanted: bool) -> BrowserGotFocus;

// browser/scheme_policy.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind { TopLevel, Frame }
pub fn navigation_allowed(uri: &str, frame: FrameKind) -> bool;

// browser/ua.rs
pub fn safari_suffix(short_version: Option<&str>) -> Option<String>; // Some("27.0.1") -> "Version/27.0 Safari/605.1.15"

// browser/surface.rs
#[derive(Debug, Clone, PartialEq)]
pub struct BrowserSurfaceSpec {
    pub terminal: TerminalId, pub generation: u64, pub url: WebUrl,
    pub body_rect_dip: noriba_render::Rect, pub scale: f32,
    pub visible: bool, pub focus: bool, pub background: (u8, u8, u8),
    pub status_text: Option<String>,    // platform error / crashed text drawn in the body
}

// state/app_state_pane.rs
impl AppState {
    pub fn effective_front(&self, tid: TerminalId) -> Option<PaneFront>; // both -> stored (default File); one -> that one; none -> None
    pub fn pane_open(&self, tid: TerminalId) -> bool;
    pub fn set_front(&mut self, tid: TerminalId, front: PaneFront);
}
```

- [x] **Step 1: 失敗するテストを書く (`browser/tests.rs`)**

```rust
#[test]
fn opening_a_url_bumps_the_generation_and_stale_events_are_dropped() {
    let mut hub = BrowserHub::default();
    let t = tid();
    let g1 = hub.open(t, url("https://a.example/"));
    let g2 = hub.open(t, url("https://b.example/"));
    assert!(g2 > g1);
    let now = Instant::now();
    assert!(!hub.apply(t, g1, &BrowserEvent::TitleChanged("old".into()), now));
    assert!(hub.apply(t, g2, &BrowserEvent::TitleChanged("new".into()), now));
    assert_eq!(hub.get(t).unwrap().title, "new");
}

#[test]
fn navigation_updates_url_and_seq_and_an_unparsable_url_keeps_the_last_one() {
    // Navigated { url: "https://b.example/x?q", .. } -> url == b.example, document_seq +1
    // NavigationStarting -> document_seq +1 (both bump, spec §5.14)
    // Navigated { url: "about:blank", security: Other } -> url unchanged, security == Other (Spec questions Q4)
}

#[test]
fn titles_are_cleaned_when_applied() {
    // TitleChanged("a\nb\u{202E}") -> title == "a b"
}

#[test]
fn a_crash_reloads_once_and_a_quick_second_crash_gives_up() {
    // first Crashed -> crashed == false, reloaded_after_crash_at set (caller sends Reload)
    // second Crashed within CRASH_STABLE -> crashed == true
}

#[test]
fn pane_front_follows_open_and_close() {
    // AppState: open file -> File; open url -> Web; close Web with a file -> File; close the last -> pane_open false
}

#[test]
fn dialog_limiter_offers_mute_on_the_third_within_ten_seconds_and_mute_lasts_until_navigation() {
    let mut l = DialogLimiter::default();
    let t0 = Instant::now();
    assert_eq!(l.on_dialog(t0, 1), DialogDisposition::Show { offer_mute: false });
    assert_eq!(l.on_dialog(t0 + Duration::from_secs(3), 1), DialogDisposition::Show { offer_mute: false });
    assert_eq!(l.on_dialog(t0 + Duration::from_secs(9), 1), DialogDisposition::Show { offer_mute: true });
    assert_eq!(l.on_dialog(t0 + Duration::from_secs(30), 1), DialogDisposition::Show { offer_mute: false });
    l.mute(1);
    assert_eq!(l.on_dialog(t0 + Duration::from_secs(31), 1), DialogDisposition::AutoDismiss);
    assert_eq!(l.on_dialog(t0 + Duration::from_secs(32), 2), DialogDisposition::Show { offer_mute: false });
}

#[test]
fn dialogs_show_only_for_the_visible_front_web_pane() {
    assert!(dialog_shown(true, true, false));
    for (a, w, m) in [(false, true, false), (true, false, false), (true, true, true)] {
        assert!(!dialog_shown(a, w, m));
    }
    assert_eq!(auto_answer(DialogKind::Confirm), DialogAnswer::Cancel);
    assert_eq!(auto_answer(DialogKind::BeforeUnload), DialogAnswer::Leave);
}

#[test]
fn got_focus_without_a_user_action_is_handed_back() {
    use BrowserGotFocus::*;
    assert_eq!(browser_got_focus(true, false, false), Report);   // click into the page
    assert_eq!(browser_got_focus(false, true, true), Absorb);    // our own MoveFocus, still wanted
    assert_eq!(browser_got_focus(false, true, false), HandBack); // late answer
    assert_eq!(browser_got_focus(false, false, true), HandBack); // page script focus()
    assert_eq!(browser_got_focus(false, false, false), HandBack);
}

#[test]
fn scheme_policy_matches_spec_section_4() {
    for ok in ["http://a/", "https://a/", "about:blank", "HTTPS://A/"] { assert!(navigation_allowed(ok, FrameKind::TopLevel), "{ok}"); }
    for bad in ["blob:https://a/1", "data:text/html,x", "file:///c:/", "javascript:1", "edge://settings", "chrome://gpu",
                "mailto:a@b", "ms-settings:", "noriba-viewer://app/", "about:srcdoc", "view-source:https://a/"] {
        assert!(!navigation_allowed(bad, FrameKind::TopLevel), "{bad}");
    }
    for ok in ["about:srcdoc", "blob:https://a/1", "data:text/html,x", "https://a/"] { assert!(navigation_allowed(ok, FrameKind::Frame), "{ok}"); }
    for bad in ["file:///", "javascript:1", "edge://x", "mailto:a"] { assert!(!navigation_allowed(bad, FrameKind::Frame), "{bad}"); }
}

#[test]
fn safari_suffix_uses_major_and_minor_only() {
    assert_eq!(safari_suffix(Some("27.0.1")).as_deref(), Some("Version/27.0 Safari/605.1.15"));
    assert_eq!(safari_suffix(Some("18")).as_deref(), Some("Version/18.0 Safari/605.1.15"));
    assert_eq!(safari_suffix(Some("x")), None);
    assert_eq!(safari_suffix(None), None);
}

#[test]
fn data_dirs_and_store_ids_differ_between_release_and_debug() {
    assert_ne!(BROWSER_STORE_RELEASE, BROWSER_STORE_DEBUG);
    let d = browser_data_dir().unwrap();
    assert_eq!(d.file_name().unwrap(), if cfg!(debug_assertions) { "browser-debug" } else { "browser" });
    assert_ne!(d, crate::viewer::webview_data_dir().unwrap());
}
```

`state/persist.rs` のテスト (同じファイルの tests の末尾、または `state/persist_browser_tests.rs` を新しく作る):

```rust
#[test]
fn browser_url_and_front_are_saved_without_query_and_restored() {
    // AppState with a terminal; state.browser.open(tid, "https://a.example/p?token=x#f"); set_front(tid, Web)
    // persisted spec: browser.url == "https://a.example/p", front == Web
    // restore into a fresh AppState: browser.get(tid).url == "https://a.example/p", effective_front == Web
}

#[test]
fn restore_drops_a_url_that_no_longer_parses() {
    // PersistedBrowser { url: "javascript:alert(1)" } and one 3,000 chars long, front = Web
    // -> browser.get(tid) is None, effective_front == None (no file) or File (with a file)
}
```

- [x] **Step 2: 失敗を確かめる** — Run: `cargo test -p noriba-gui --lib browser:: state::persist` → FAIL。
- [x] **Step 3: 実装する**
  - `BrowserHub::apply`: `generation` が今のより小さい、または知らないターミナルなら `false`。`Navigated` は `WebUrl::parse` が通ったときだけ `url` を変える。`NavigationStarting` と `Navigated` で `document_seq += 1`。`TitleChanged` は `clean_title`。`Crashed` は `crash_gives_up(reloaded_after_crash_at, now)` で `crashed` か、再読み込みの時刻を記録。`Created` / `Unavailable` / `Focus` は App 側で扱う (hub は `true` を返すだけ)。
  - `browser_got_focus`: `user_action` が真なら `Report`。偽なら `on_got_focus` (`platform/windows/viewer/host.rs:358`) と同じ `move_pending` / `still_wanted` の判断で、`(false, false, _)` は `HandBack`。
  - `navigation_allowed`: スキームを小文字にして、一番外側は `http` / `https` / `about:blank` (完全一致) だけ。iframe はそれに `about:srcdoc` / `blob:` / `data:` を足す。
  - `persist.rs`: `persisted_terminal` に `browser: state.browser.persisted(t.id)`、`front: PersistedFront::Web` (= `state.effective_front(t.id) == Some(PaneFront::Web)`)。`persisted_project` の引数を `&ViewerHub` から `&AppState` (または `(&ViewerHub, &BrowserHub, &HashMap<..>)`) に広げる。復元 (134 行付近) で `state.browser.restore(..)` と `set_front`。
  - `layout.rs:271`: `viewer_open` を `state.active_terminal.is_some_and(|t| state.pane_open(t))` に。
- [x] **Step 4: 通ることを確かめる** — Run: `cargo test -p noriba-gui --lib browser:: state::` / `cargo test -p noriba-gui --test layout_tree --test restore_repair` / `cargo check-win` / `cargo check-mac` → PASS。
- [x] **Step 5: コミット、push、判定をコメント** — `git commit -m "feat(gui): add OS-neutral browser state, pane front and restore (#169)"` → fetch / merge / push → `gh pr comment <PR> --body "Task 5 review: <verdict> ..."`

**Review Focus:**
- §4[移動できる URL] の判断表 (`navigation_allowed`)、§4[ダイアログ] の回数の制限と表示の条件、§4[フォーカス] の一回限りの印 (`browser_got_focus`)、§4[ログイン情報の保存先] のリリース / デバッグの分け方、§4[秘密の情報] の保存 (クエリとフラグメントを保存しない)。
- 波及: `layout.rs:271` の変更で、ファイルの無いターミナルにもビューアの場所が出る。`tests/layout_tree.rs` / `tests/hide_previews.rs` が `state.viewer` だけを前提にしていないか grep (`rg -n "viewer.open\(|ViewerSplitter" crates/noriba-gui/tests`)。`invariants.md` §7「Viewer State Location」と同じく `TerminalSpec` に置いていないか。

---

### Task 6: リンクの行き先の判断 (`link_route`) と OSC 8 の見えている文字

**Files:**
- Modify: `crates/noriba-terminal/src/terminal/links.rs:28-33` (`LinkHit` に `pub shown: Option<String>`)、`:288` (`shown: None`)、`:291-322` (`osc8_hit` で `lo..=hi` のセルの文字を集める)
- Modify: `crates/noriba-terminal/src/terminal/tests/links.rs` (テスト追加)
- Modify: `crates/noriba-gui/src/app/input/links.rs:195` (`test_set_link_hover` の literal に `shown: None`)
- Create: `crates/noriba-gui/src/browser/link_route.rs`

**Interfaces:**
- Consumes: `WebUrl` (Task 2)、`OpenLinksIn` (Task 4)。
- Produces:

```rust
// noriba_terminal::LinkHit
pub struct LinkHit { pub target: LinkTarget, pub spans: Vec<(u16, u16, u16)>, pub shown: Option<String> } // shown: OSC 8 visible text; None for scanned text

// noriba_gui::browser::link_route
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkOrigin {
    TerminalText,                         // the URL text the scanner found: always "same"
    Osc8 { shown: String },
    Markdown { text: Option<String> },    // None: image-only link or an old page
    Pdf,                                  // always "different"
    OldPage,                              // PageMessage::Link without source
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRoute { Browser { confirm: bool }, System }  // System always goes through OpenExternal
pub fn shown_matches(shown: &str, url: &WebUrl) -> bool;  // WebUrl::parse(shown.trim()) == url
pub fn link_route(origin: &LinkOrigin, url: &WebUrl, shift: bool, open_links_in: OpenLinksIn) -> LinkRoute;
```

- [x] **Step 1: 失敗するテストを書く**

```rust
// noriba-terminal tests/links.rs
#[test]
fn an_osc8_hit_carries_its_visible_text_and_a_scanned_url_does_not() {
    // feed "\x1b]8;;http://127.0.0.1:9/x\x1b\\docs\x1b]8;;\x1b\\ and https://a.example/"
    // link_at on "docs" -> shown == Some("docs"); on the plain URL -> shown == None
}

// browser/link_route.rs tests: the full table (spec §6.2)
#[test]
fn route_table() {
    let u = url("http://127.0.0.1:8080/admin");
    let n = OpenLinksIn::Noriba; let s = OpenLinksIn::System;
    use LinkRoute::*;
    assert_eq!(link_route(&LinkOrigin::TerminalText, &u, false, n), Browser { confirm: false });
    assert_eq!(link_route(&LinkOrigin::TerminalText, &u, true, n), System);
    assert_eq!(link_route(&LinkOrigin::TerminalText, &u, false, s), System);
    assert_eq!(link_route(&LinkOrigin::TerminalText, &u, true, s), Browser { confirm: false });
    // display != target, loopback target: still confirmed (D10 / N2)
    assert_eq!(link_route(&LinkOrigin::Osc8 { shown: "docs".into() }, &u, false, n), Browser { confirm: true });
    assert_eq!(link_route(&LinkOrigin::Markdown { text: Some("https://example.com/".into()) }, &u, false, n), Browser { confirm: true });
    // display == target after normalization: no confirmation
    assert_eq!(link_route(&LinkOrigin::Osc8 { shown: "HTTP://127.0.0.1:8080/admin".into() }, &u, false, n), Browser { confirm: false });
    assert_eq!(link_route(&LinkOrigin::Markdown { text: Some(" http://127.0.0.1:8080/admin ".into()) }, &u, false, n), Browser { confirm: false });
    // always "different"
    assert_eq!(link_route(&LinkOrigin::Pdf, &u, false, n), Browser { confirm: true });
    assert_eq!(link_route(&LinkOrigin::Markdown { text: None }, &u, false, n), Browser { confirm: true });
    assert_eq!(link_route(&LinkOrigin::OldPage, &u, false, n), Browser { confirm: true });
    // Shift sends every origin to the OS browser (which always confirms)
    assert_eq!(link_route(&LinkOrigin::Pdf, &u, true, n), System);
}
```

- [x] **Step 2: 失敗を確かめる** — Run: `cargo test -p noriba-terminal links` / `cargo test -p noriba-gui --lib browser::link_route` → FAIL。
- [x] **Step 3: 実装する** — `osc8_hit` は `cells[lo..=hi]` の各セルの `text` (クラスタ) か `ch` を順に連結 (幅 2 の続きのセルは飛ばす)。`link_route`: 行き先 = `(open_links_in == Noriba) != shift` なら Browser、それ以外 System。Browser のときの confirm = 「同じ」でないこと (TerminalText は同じ、Osc8 / Markdown は `shown_matches`、Pdf / `text: None` / OldPage は違う)。
- [x] **Step 4: 通ることを確かめる** — Run: `cargo test -p noriba-terminal` / `cargo test -p noriba-gui --lib browser:: app::tests::links_hover` / `cargo check-win` / `cargo check-mac` → PASS。
- [x] **Step 5: コミット、push、判定をコメント** — `git commit -am "feat(gui): add link_route decision and OSC 8 visible text (#169)"` → fetch / merge / push → `gh pr comment <PR> ...`

**Review Focus:**
- §4[リンクの確認 (§14)]: OSC 8 と Markdown で表示と行き先が違うときは、行き先が `127.0.0.1` でも確認が出る。`text` / `source` が無いときは「違う」。
- 波及: `rg -n "LinkHit \{" crates` (terminal の `links.rs:288,319`、gui の `input/links.rs:195`)。`noriba-terminal` は spec §5.1 の表に無い crate (Spec questions Q1)。`invariants.md` §14「OSC 8 stays out of `WireCell`」は変えない (`shown` はミラーに載せない)。

---

## Phase 3: 共通部品の取り出し (ふるまいを変えない)

### Task 7: Windows の `webview_common/` を取り出す

**Files:**
- Create: `crates/noriba-gui/src/platform/windows/webview_common/mod.rs` (`ensure_com`、`COM_INITIALIZED`、`release_com`)
- Create: `crates/noriba-gui/src/platform/windows/webview_common/visual.rs` (`attach` の visual の部分 = `hook_visual` / `unhook_visual`、`set_bounds` の位置と角丸のクリップ、`set_background`、`set_visible`)
- Create: `crates/noriba-gui/src/platform/windows/webview_common/input.rs` (`input.rs` の `kind_and_data` / `send` / `accelerator_decision` / `Accelerator`)
- Create: `crates/noriba-gui/src/platform/windows/webview_common/focus.rs` (`GotFocus`、`on_got_focus`、そのテスト)
- Modify: `crates/noriba-gui/src/platform/windows/viewer/webview.rs:107-175,450-512` (共通部品を呼ぶだけに)
- Modify: `crates/noriba-gui/src/platform/windows/viewer/input.rs:42-190` (移した関数を `use` するだけに。テストも一緒に移す)
- Modify: `crates/noriba-gui/src/platform/windows/viewer/host.rs:340-385` (`GotFocus` / `on_got_focus` を移す)
- Modify: `crates/noriba-gui/src/platform/windows/viewer/mod.rs:455-467` (`ensure_com` を移す)、`:358-380` (`shutdown_all` は `webview_common::release_com()` を呼ぶ)
- Modify: `crates/noriba-gui/src/platform/windows/mod.rs` (`mod webview_common;`)

**Interfaces:**
- Produces (シグネチャは今のものをそのまま移す):

```rust
pub(in crate::platform::windows) fn ensure_com() -> Result<(), String>;
pub(in crate::platform::windows) fn release_com();   // CoUninitialize once if ensure_com succeeded
pub(in crate::platform::windows) fn hook_visual(hwnd: HWND, composition: &ICoreWebView2CompositionController,
    controller: &ICoreWebView2Controller, dcomp: &noriba_render::d2d::Composition) -> Result<IDCompositionVisual, String>;
pub(in crate::platform::windows) fn unhook_visual(composition: &ICoreWebView2CompositionController, visual: &IDCompositionVisual, dcomp: &noriba_render::d2d::Composition);
pub(in crate::platform::windows) fn set_bounds(controller: &ICoreWebView2Controller, visual: &IDCompositionVisual, dcomp: &noriba_render::d2d::Composition, px: (i32, i32, i32, i32), scale: f32);
pub(in crate::platform::windows) fn set_background(controller: &ICoreWebView2Controller, rgb: (u8, u8, u8));
pub(in crate::platform::windows) fn set_visible(controller: &ICoreWebView2Controller, visible: bool);
pub(in crate::platform::windows) fn send_mouse(composition: &ICoreWebView2CompositionController, ev: &ViewerMouse, origin_px: (i32, i32)) -> Result<(), String>;
pub(in crate::platform::windows) enum Accelerator<E> { Take(E), Tell(E), Leave }
pub(in crate::platform::windows) fn accelerator_decision(kind: COREWEBVIEW2_KEY_EVENT_KIND, vk: u32, mods: u32, scheme: ShortcutScheme) -> Accelerator<KeyFromPage>;
pub(in crate::platform::windows) enum GotFocus { Report, Absorb, HandBack }
pub(in crate::platform::windows) fn on_got_focus(move_pending: bool, still_wanted: bool) -> GotFocus;
```

`Accelerator` を `ViewerEvent` から切り離すため、`KeyFromPage { KeyDown { vk, mods, sys }, KeyUp { vk } }` を共通にし、ビューアは `ViewerEvent::KeyDown` / `KeyUp` に包み直す。

- [x] **Step 1: 移す前のテストの数を記録する**

Run: `cargo test -p noriba-gui --lib platform::windows 2>&1 | Select-String "test result"` と `cargo test -p noriba-gui --test viewer_webview_windows --test viewer_exit_windows -- --include-ignored`
Expected: 全部 PASS。件数をメモする。

- [x] **Step 2: 関数を移し、ビューアは呼ぶだけにする** — 本体はコピーではなく移動。`attach` の `abandon` の順番 (`SetRootVisualTarget(None)` → `RemoveVisual` → `Commit` → `Close`) と `test_seams::take_attach_failure` の位置を変えない。
- [x] **Step 3: 同じテストが同じ件数で通ることを確かめる**

Run: Step 1 と同じコマンド + `cargo test -p noriba-gui --test viewer_code_windows --test viewer_image_windows --test viewer_pdf_windows --test viewer_nav_windows --test viewer_hold_windows` + `cargo check-win` + `cargo check-mac`
Expected: 件数も結果も Step 1 と同じ (移したテストはパスが変わるだけ)。

- [x] **Step 4: コミット、push、判定をコメント** — `git commit -am "refactor(windows): extract shared WebView2 parts into webview_common (#169)"` → fetch / merge / push → `gh pr comment <PR> --body "Task 7 review: <verdict> - behaviour-neutral; same viewer test counts before/after: <n>."`

**Review Focus:**
- ふるまいを変えない: `invariants.md` §7「Windows WebView2 Hosting」「WebView Creation & Lifetime」(COM は viewer host だけ、の文言は Task 16 で直す。コードはこの時点で同じ動き)。
- 波及: `rg -n "on_got_focus|accelerator_decision|ensure_com|input::send" crates/noriba-gui` の全行。`tests/viewer_webview_windows.rs` のフォーカス系テスト (`page_focus_and_key_events_reach_the_app_and_router`)。

---

### Task 8: macOS の `webview_common/` を取り出す

**Files:**
- Create: `crates/noriba-gui/src/platform/macos/webview_common/mod.rs` (`place_in_container`、`set_bottom_corners`、`responder_in`、`focus_view`)
- Modify: `crates/noriba-gui/src/platform/macos/viewer/mod.rs:328-357,371-470` (`create_page` の載せ方と角丸、`focus_view`、`responder_in_page` を共通部品に)
- Modify: `crates/noriba-gui/src/platform/macos/mod.rs` (`mod webview_common;`)

**Interfaces:**
- Produces:

```rust
pub(crate) fn place_in_container(container: &ContainerView, terminal: &TerminalView, view: &NSView) -> Result<(), String>; // addSubview above terminal, hidden, layer + bottom corners
pub(crate) fn responder_in(view: &NSView, responder: &NSResponder) -> bool;
pub(crate) fn focus_view(container: &ContainerView, view: &NSView) -> bool;
```

メニューの Copy / Paste を first responder に送る部品 (`webview_common/edit.rs`) は、呼び出し元ができる Task 15 で作る (呼び出し元の無い関数を `#[allow(dead_code)]` で残さない)。

- [x] **Step 1: 移す前の macOS テストを mac で記録する** (mac ロールに依頼) — Run: `cargo test -p noriba-gui --test macos_events -- viewer` と `cargo test -p noriba-gui --test viewer_exit_macos` → 件数をメモ。
- [x] **Step 2: 部品を移し、ビューアは呼ぶだけにする** — `create_page` の順番 (setHidden → addSubview → wantsLayer → cornerRadius / maskedCorners → load_shell) を変えない。
- [x] **Step 3: 同じテストが同じ件数で通ることを mac で確かめる** — Step 1 と同じ + `cargo test -p noriba-gui --test macos_events -- viewer_code viewer_image viewer_nav viewer_pdf` + Windows から `cargo check-mac` / `cargo check-win`。
- [x] **Step 4: コミット、push、判定をコメント** — `git commit -am "refactor(macos): extract shared WKWebView parts into webview_common (#169)"` → fetch / merge / push → `gh pr comment <PR> ...`

**Review Focus:**
- ふるまいを変えない: `invariants.md` §6「Borrow Invariants」(AppKit 呼び出しの間に `RefCell<App>` / `ViewerHost` を借りない)、§7「macOS Navigation Limits」。
- 波及: `rg -n "responder_in_page|focus_view|setMaskedCorners" crates/noriba-gui/src/platform/macos` の全行。`tests/macos_events/viewer.rs` の「コンテナの中、ターミナルの上、下の 2 角だけ丸い」のテスト。

---

## Phase 4: ギャラリーと見た目の確認

### Task 9: ギャラリー — ブラウザのヘッダー、切り替え、リンクの確認、ダイアログ、ダウンロードの確認、「ブラウザのデータを消す」 (洋一郎さんの確認ゲート)

**Files:**
- Create: `crates/noriba-gallery/src/widgets/browser_header.rs` (`BrowserHeader`、`HeaderUrl`、`PaneFace`、URL の省略)
- Modify: `crates/noriba-gallery/src/widgets/mod.rs` (`pub mod browser_header; pub use browser_header::*;`)
- Modify: `crates/noriba-gallery/src/widgets/viewer_container.rs:66-135` (`with_pane_switch(Option<PaneFace>)` と、その segment の rect。800 行台なので、描画の本体は `browser_header.rs` の共通関数 `draw_pane_switch` を呼ぶだけにする)
- Modify: `crates/noriba-gallery/src/target_wrap.rs:55-80` (`OpenTarget::NoribaBrowser`、title / intro)
- Create: `crates/noriba-gallery/src/viewer/browser_section.rs` (見本の節)
- Modify: `crates/noriba-gallery/src/viewer/widget_sections.rs` (節を呼ぶ)、`crates/noriba-gallery/src/viewer/modal_sections/mod.rs:252-300` (確認の見本の行)、`crates/noriba-gallery/src/viewer/modal_sections/tests.rs:6` (ページの高さの期待値)、`crates/noriba-gallery/tests/target_wrap_fit.rs` (新しい intro の幅)

**Interfaces:**
- Produces:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneFace { File, Web }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderUrl { pub scheme: String, pub subdomain: String, pub registrable: String, pub port: String, pub rest: String }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderSecurity { Secure, NotSecure, Other }

pub struct BrowserHeader { /* rect, url, security, can_back, can_forward, loading, pane_switch: Option<PaneFace>, status_text: Option<String>, notice_action: Option<String> */ }
impl BrowserHeader {
    pub const NOT_SECURE_LABEL: &'static str = "Not secure";
    pub fn new(rect: Rect, url: HeaderUrl) -> Self;
    pub fn with_nav(self, can_back: bool, can_forward: bool) -> Self;
    pub fn with_loading(self, loading: bool) -> Self;
    pub fn with_security(self, s: HeaderSecurity) -> Self;
    pub fn with_pane_switch(self, face: Option<PaneFace>) -> Self;
    pub fn with_status(self, text: Option<String>, action: Option<String>) -> Self;
    pub fn back_button(&self) -> IconButton; pub fn forward_button(&self) -> IconButton;
    pub fn reload_button(&self) -> IconButton;        // stop glyph while loading
    pub fn url_rect(&self, m: &dyn TextMeasure) -> Rect;
    pub fn pane_segments(&self, m: &dyn TextMeasure) -> Option<[Rect; 2]>;
    pub fn open_external_button(&self) -> IconButton; pub fn close_button(&self) -> IconButton;
    pub fn notice_action_rect(&self, m: &dyn TextMeasure) -> Option<Rect>;
    pub fn body_rect(&self) -> Rect;                   // same geometry as ViewerContainer::body_rect
    pub fn draw(&self, canvas: &mut dyn Canvas, m: &dyn TextMeasure, palette: &Palette, glow: &ElevationShadow);
}

/// The URL as drawn in `width`: registrable + port never elided; subdomain
/// elided from the left ("…session."), rest from the right ("/verify/…").
pub fn fit_header_url(url: &HeaderUrl, width: f32, measure: &dyn Fn(&str) -> f32) -> FittedUrl;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FittedUrl { pub dim_head: String, pub strong: String, pub dim_tail: String }

// target_wrap.rs
pub enum OpenTarget { Url, Folder, File, NoribaBrowser }
// open_title(NoribaBrowser) = "Open this link in noriba?"; open_intro(NoribaBrowser, _) = "noriba's browser will open a page on:"
```

ヘッダーの文言 (英語、spec §5.4): 状態の文字 = 知らせ (`Saved report.pdf` + action `Show in folder`、`Blocked a link to another app`、`Page crashed` + action `Reload`、`Copied`)。鍵の印は単色の glyph (`invariants.md` §10「no colour emoji in any status draw path」に合わせ、絵文字ではなく線の描画か単色の記号)。

- [x] **Step 1: 失敗するテストを書く (`browser_header.rs` の tests)**

```rust
#[test]
fn the_registrable_domain_is_never_elided() {
    let m = |s: &str| s.chars().count() as f32 * 7.0;
    let u = HeaderUrl { scheme: "https://".into(), subdomain: "accounts.google.com.verify-session.".into(),
        registrable: "example.net".into(), port: String::new(), rest: "/verify/abcdef/ghijkl".into() };
    for width in [60.0, 120.0, 200.0, 400.0] {
        let f = fit_header_url(&u, width, &m);
        assert_eq!(f.strong, "example.net", "width {width}");
    }
    let f = fit_header_url(&u, 260.0, &m);
    assert!(f.dim_head.starts_with('…') && f.dim_head.ends_with("session."), "{f:?}");
    assert!(f.dim_tail.starts_with("/verify/") && f.dim_tail.ends_with('…'), "{f:?}");
}

#[test]
fn the_pane_switch_shows_only_when_both_panes_exist_and_every_control_fits_at_narrow_widths() {
    // BrowserHeader::new(rect(0,0,320,44), u).with_pane_switch(None).pane_segments(m) == None
    // with Some(PaneFace::Web) -> Some([_, _]) with non-zero widths at 480 DIP;
    // at 320 DIP: back / forward / reload / close keep their rects; the URL shrinks first
}

#[test]
fn open_targets_for_noriba_browser_have_their_own_texts() {
    assert_eq!(crate::target_wrap::open_title(OpenTarget::NoribaBrowser), "Open this link in noriba?");
    assert_ne!(crate::target_wrap::open_intro(OpenTarget::NoribaBrowser, false), crate::target_wrap::open_intro(OpenTarget::Url, false));
}
```

- [x] **Step 2: 失敗を確かめる** — Run: `cargo test -p noriba-gallery browser_header target_wrap` → FAIL。
- [x] **Step 3: 部品と見本を作る** — 見本の節 (`browser_section.rs`) に spec §6.4 の全部の状態を並べる: 読み込み中 (止めるの形)、戻れない / 進めない、`http://localhost:3000` (Not secure)、長い URL と偽装を狙った長いサブドメイン (`accounts.google.com.verify-session.example.net`)、punycode (`xn--pple-43d.com`)、知らせ 3 種 (Saved + Show in folder / Blocked / Page crashed + Reload)、📄 / 🌐 の切り替え (ファイルのヘッダー側とウェブのヘッダー側の両方)、本文の「Update the WebView2 Runtime」の表示。modals の節に: リンクの確認 2 種 (noriba のブラウザへ = 新しい `NoribaBrowser`、OS のブラウザへ = 今の `Url`)、ダイアログ (alert / confirm / prompt、題名「docs.google.com says」、「Stop dialogs from this page」付き)、ダウンロードの確認 (`Save` / `Discard`、`setup.exe`)、「Clear browser data?」の確認。
- [x] **Step 4: テストと見た目を確かめる**

Run: `cargo test -p noriba-gallery` / `cargo run -p noriba-gallery` (Windows) / mac で `cargo run -p noriba-gallery` / `cargo check-win` / `cargo check-mac`
Expected: テストは PASS。ギャラリーに新しい節が出る。

- [x] **Step 5: 洋一郎さんの確認ゲート** — スクリーンショット (Windows と macOS、Light と Dark) を PR のコメントに貼り、洋一郎さんに見てもらう。**承認の返事が来るまで、次の手順にも Task 10 以降にも進まない** (`~/.claude/CLAUDE.md`「User Interaction」)。直すところがあれば Step 3 に戻る。
- [x] **Step 6: pixel の基準画像** — `invariants.md` §15 / process.md §5 どおり、今の baseline のコピー + 新しい場面で比べてから `cargo xtask qa bless` (ギャラリーのページ `widgets` / `modals` の高さが変わるため、全タイルを見比べる)。
- [x] **Step 7: コミット、push、判定をコメント** — `git add crates/noriba-gallery; git commit -m "feat(gallery): add browser header, pane switch and browser confirmations (#169)"` → fetch / merge / push → `gh pr comment <PR> --body "Task 9 review: <verdict> - approved by the maintainer on <date> (screenshots above)."`

**Review Focus:**
- §4[URL の表示]: 本当のドメインを省略しない、左右からの省略、punycode、鍵は https で証明書のエラーが無いときだけ (`HeaderSecurity::Secure`)。
- 波及: `modal_sections/tests.rs:6` のページの高さ、`tests/target_wrap_fit.rs` (新しい intro の行の幅)、`tests/no_emoji_in_status_paths.rs` (状態の描画に色付きの絵文字を使わない)。`viewer_container.rs` が 1,000 行を超えないこと。

---

## Phase 5: App への組み込み (OS に依存しない部分)

### Task 10: App — `OpenUrl` の答え、前の枠の切り替え、ブラウザのヘッダー、操作、知らせ、イベント、フォーカス、復元、Window の API

**Files:**
- Create: `crates/noriba-gui/src/app/browser/mod.rs` (`App` の `open_url_in_browser`、`close_browser`、`on_browser_event`、`browser_surface`、`browser_focusable`、`dispatch_browser_action`)
- Create: `crates/noriba-gui/src/app/browser/ipc.rs` (`OpenUrl` と、`slot` 付きの `Close` / `ViewStatus`、ウェブが前のときの `goto` / `find` / `outline` の断り)
- Create: `crates/noriba-gui/src/app/browser/modals.rs` (ダイアログとダウンロードの確認のモーダルの答え)
- Modify: `crates/noriba-gui/src/app/mod.rs` (`mod browser;`、`browser_declared: Option<TerminalId>`、`browser_data_dir`)
- Modify: `crates/noriba-gui/src/app/messaging.rs:155-163` (Task 3 の仮の腕を `IpcStep::Reply(self.answer_browser_ipc(req))` に)
- Modify: `crates/noriba-gui/src/app/viewer.rs:150-200` (`Close` は `slot` を見て `close_pane(tid, slot)` へ。`open_viewer` で `set_front(tid, File)`)
- Modify: `crates/noriba-gui/src/app/viewer_nav.rs:48-75` (`answer_view_request` の入口で、`slot` と前の枠を見る)
- Modify: `crates/noriba-gui/src/app/viewer.rs:396-455` (`viewer_focusable` / `grid_window_focused` / `viewer_has_focus` が、前の枠が File のときだけ文書ビューアを見る。ブラウザのフォーカスでもカーソルを中抜きに)
- Modify: `crates/noriba-gui/src/app/viewer.rs:705` (`viewer_surface` は前の枠が File のときだけ)
- Modify: `crates/noriba-gui/src/app/render.rs:60-80,540-560` (`WidgetNode::BrowserContainer` を見る、`set_browser_surface` の宣言、`drop_browser_focus_if_hidden`)、`:390-396` (Phase A に `sync_browser_events` を足す)
- Create: `crates/noriba-gui/src/widget_tree/build/browser.rs` (`browser_header_view`)
- Modify: `crates/noriba-gui/src/widget_tree/build.rs:34-80,195-210` (`mod browser;`、前の枠で `ViewerContainer` か `BrowserContainer` を出す。`ViewerHeaderView.pane_switch`)
- Modify: `crates/noriba-gui/src/widget_tree/node.rs:160-172` (`ViewerHeaderView.pane_switch: Option<PaneFront>`、`BrowserHeaderView`、`WidgetNode::BrowserContainer`)
- Create: `crates/noriba-gui/src/widget_tree/draw/browser.rs` (`draw_browser_container`)
- Modify: `crates/noriba-gui/src/widget_tree/draw/mod.rs:177` (腕を足す)、`crates/noriba-gui/src/widget_tree/draw/viewer.rs` (`PaneSwitch` の hit)、`crates/noriba-gui/src/widget_tree/draw/tests.rs:113`
- Modify: `crates/noriba-gui/src/widget_id.rs:48-55` (`BrowserBack(TerminalId)`、`BrowserForward`、`BrowserReloadStop`、`BrowserUrl`、`BrowserOpenExternal`、`BrowserClose`、`BrowserBody`、`BrowserNoticeAction`、`PaneSwitch(TerminalId, PaneFront)`)
- Modify: `crates/noriba-gui/src/dispatch.rs:51-57,200-215` (同じ名前の `WidgetAction` と対応)
- Modify: `crates/noriba-gui/src/app/input/mouse.rs:92-108` (`viewer_split` が `BrowserContainer` も見る)
- Modify: `crates/noriba-gui/src/app/input/router.rs:285` (`BrowserBody` のマウスを `InputHost::forward_browser_mouse` に)
- Modify: `crates/noriba-gui/src/state/modal/mod.rs:73-110,339,364,579,659,687,707,762` (`ModalForm::OpenInBrowser { tid, url: String }`、`BrowserDialog { tid, generation, request, kind, domain, message, input: String, offer_mute: bool }`、`BrowserDownload { tid, generation, request, file_name }`、`ClearBrowserData`)
- Create: `crates/noriba-gui/src/state/modal/browser.rs` (コンストラクタ、文言、高さ)
- Modify: `crates/noriba-gui/src/app/modal_ops.rs:498,634` (確定の腕。1,000 行ちょうどなので、本体は `app/browser/modals.rs` の関数を 1 行で呼ぶだけ。超えるなら `modal_ops.rs` の確定の腕を `app/modal_confirm.rs` へ振る舞いを変えずに移すコミットを先に入れる)
- Create (Windows): `crates/noriba-gui/src/platform/windows/browser/mod.rs` (この時点では `impl Window { set_browser_surface, browser_command, configure_browser }` と、テスト用の記録 `browser_slots` だけ。WebView は作らない)
- Create (macOS): `crates/noriba-gui/src/platform/macos/browser/mod.rs` (同じ API。headless ではテスト用に記録するだけ)
  - macOS の `Window` は `platform/macos/window.rs` (971 行) にあり、兄弟の `browser` からは private なフィールドに届かない。`window.rs` には `set_browser_surface` / `browser_command` / テスト用の 2 つを、`browser::` の関数へ 1 行で委ねるメソッドとしてだけ足す (合わせて 20 行以内。超えるなら `window.rs` の既存の viewer の委譲を `window/viewer_api.rs` へ振る舞いを変えずに移すコミットを先に入れる)
- Modify: `crates/noriba-gui/src/window.rs` (再 export)
- Test: `crates/noriba-gui/src/app/tests/browser_ipc.rs`、`browser_pane.rs`、`browser_events.rs`、`browser_focus.rs`、`browser_modals.rs` (新規、`app/tests/mod.rs` に登録)

**Interfaces:**
- Consumes: Task 2〜6 の全部。`tid_of` (`app/viewer.rs:19`)、`App::push_modal`、`AppState::push_notice` の形 (#213)。
- Produces:

```rust
impl App {
    pub fn open_url_in_browser(&mut self, tid: TerminalId, url: WebUrl);       // never moves focus or the active terminal
    pub fn close_pane(&mut self, tid: TerminalId, slot: Option<Slot>) -> bool; // None = the front pane
    pub fn on_browser_event(&mut self, tid: TerminalId, generation: u64, ev: BrowserEvent);
    pub fn browser_surface(&self) -> Option<BrowserSurfaceSpec>;               // active terminal, front == Web
    pub(crate) fn browser_focusable(&self) -> bool;
    pub(crate) fn sync_browser_events(&mut self);                              // Phase A: expire notices
    pub(super) fn answer_browser_ipc(&mut self, req: IpcRequest) -> IpcResponse;
    #[cfg(target_os = "windows")] pub(crate) fn enable_browser_webview(&mut self, data_dir: PathBuf);
    #[cfg(target_os = "windows")] #[doc(hidden)] pub fn test_enable_browser_webview(&mut self, data_dir: &Path);
}
impl Window {
    pub fn set_browser_surface(&self, spec: Option<BrowserSurfaceSpec>);
    pub fn browser_command(&self, tid: TerminalId, cmd: BrowserCommand);       // queued, applied outside any App borrow
    #[doc(hidden)] pub fn test_browser_surface(&self) -> Option<BrowserSurfaceSpec>;
    #[doc(hidden)] pub fn test_browser_commands(&self) -> Vec<(TerminalId, BrowserCommand)>;
}
pub const WEB_NO_PLACE: &str = "not available for a web page (the web pane is in front)";
```

`view status` のウェブの形: `format!("{} (Web, \"{}\")", state.url.persisted(), clean_title(&state.title))`。

- [x] **Step 1: 失敗するテストを書く** (`App::new_test_app()` で、両 OS で動く)

```rust
// browser_ipc.rs
#[test]
fn open_url_shows_the_web_pane_without_moving_focus() {
    // app with 2 terminals, active = a, viewer focus false
    // handle_ipc_request(OpenUrl { terminal: a, url: "http://127.0.0.1:9/x" }) -> ok
    // state.browser.get(a).url == "http://127.0.0.1:9/x"; effective_front(a) == Web
    // window focus calls unchanged, state.browser.focused == false
}
#[test] fn open_url_refuses_unknown_terminals_and_bad_urls() { /* "unknown terminal"; "javascript:..." -> err naming WebUrlError */ }
#[test]
fn open_url_for_a_background_terminal_creates_nothing_until_shown() {
    // OpenUrl for b while a is active -> active stays a; test_browser_surface() is None after a frame
    // activate b, render -> test_browser_surface().unwrap().url == the URL, generation matches
}
#[test]
fn close_and_status_follow_the_front_pane_and_the_slot() {
    // file + web open, front Web: ViewStatus{slot:None} -> "http://127.0.0.1:9/x (Web, \"T\")"
    // ViewStatus{slot:Some(File)} -> the file status; Close{slot:Some(File)} -> web stays, front Web
    // Close{slot:None} -> web closed, pane closed
}
#[test]
fn goto_find_outline_refuse_while_the_web_pane_is_in_front() { /* each -> err(WEB_NO_PLACE) */ }
#[test]
fn view_status_of_a_web_front_cleans_the_title() { /* TitleChanged("a\nb\u{202E}") -> status ends with (Web, "a b") */ }

// browser_pane.rs
#[test]
fn the_header_shows_the_switch_only_with_both_panes_and_the_switch_changes_the_front() {
    // only web -> BrowserContainer, view.pane_switch == None
    // + file -> pane_switch == Some(Web); dispatch PaneSwitch(tid, File) -> ViewerContainer, pane_switch Some(File)
    // test_browser_surface() visible false after switching to File; viewer_surface() Some
}
#[test]
fn header_actions_send_commands_and_copy_the_url() {
    // BrowserBack -> test_browser_commands() == [(tid, Back)]; BrowserReloadStop while loading -> Stop
    // BrowserUrl -> clipboard == state.url.as_str(), header status "Copied"
    // BrowserOpenExternal -> ModalForm::OpenExternal { kind: Url, target: url.as_str() }
    // BrowserClose -> close_pane(tid, Some(Web))
}

// browser_events.rs
#[test]
fn events_update_the_header_and_stale_generations_are_dropped() { /* Navigated / TitleChanged / LoadingChanged */ }
#[test]
fn blocked_and_download_events_become_header_notices_that_expire() {
    // Blocked { ExternalApp } -> status "Blocked a link to another app"
    // DownloadSaved { file_name: "re\u{202E}port.pdf", path } -> "Saved report.pdf" + action Show in folder (bidi stripped)
    // after NOTICE_SECS -> gone (sync_browser_events with a later now)
}
#[test]
fn a_crash_sends_one_reload_and_a_second_quick_crash_shows_page_crashed() { /* commands == [Reload]; then status "Page crashed", action Reload */ }

// browser_focus.rs
#[test]
fn platform_focus_counts_only_while_the_web_pane_is_shown() { /* Focus(true) while front File -> browser.focused false */ }
#[test]
fn a_focused_page_hollows_the_cursor_and_the_focus_shortcut_toggles_it() { /* grid_window_focused false; ToggleViewerFocus -> surface.focus true/false */ }

// browser_modals.rs
#[test]
fn a_dialog_is_shown_only_for_the_visible_front_page_and_hidden_ones_are_answered_at_once() {
    // Dialog for the active, front-Web terminal -> ModalForm::BrowserDialog { domain: "docs.google.com", .. }
    // Dialog for a background terminal -> no modal; commands == [(b, AnswerDialog { answer: Cancel })] for Confirm
    // minimized window -> auto answer as well
}
#[test]
fn the_third_dialog_within_ten_seconds_offers_mute_and_mute_dismisses_until_navigation() { /* offer_mute true; confirm with mute -> next Dialog auto-answered; NavigationStarting -> shown again */ }
#[test]
fn closing_a_terminal_drops_its_browser_modals() {
    // BrowserDialog + BrowserDownload modals for tid; close_terminal(tid)
    // -> modals gone; commands include AnswerDialog(auto) and ResolveDownload { keep: false }, then Close
}
#[test]
fn an_executable_download_asks_save_or_discard() { /* DownloadConfirm -> BrowserDownload modal; Discard -> ResolveDownload { keep: false } */ }
```

- [x] **Step 2: 失敗を確かめる** — Run: `cargo test -p noriba-gui --lib app::tests::browser_` → FAIL。
- [x] **Step 3: 実装する**
  - `open_url_in_browser`: `state.browser.open` → `set_front(tid, Web)` → `mark_dirty` / `invalidate`。フォーカス、`active_terminal`、窓の前面は触らない (`invariants.md` §7 Viewer Focus Policy と同じく `browser_focusable()` の間だけ渡す)。
  - `browser_surface`: アクティブなターミナルで前が Web のときだけ。`visible` は Phase B で `BrowserContainer` を描いたとき (`render.rs` の `tree_shows_viewer` と同じ形で `tree_shows_browser`)。`focus` は `state.browser.focused && browser_focusable()`。`status_text` は `platform_error` か `crashed` の「Page crashed」。
  - 文書ビューアとブラウザの宣言は毎フレーム両方出す (前でない側は `None` / `visible: false`)。
  - ダイアログ: `dialog_shown(active, front_is_web, window_state.is_minimized())` が偽なら、すぐに `browser_command(tid, AnswerDialog { answer: auto_answer(kind) })`。真なら `DialogLimiter::on_dialog` の結果でモーダル (`AutoDismiss` は同じく自動の答え)。
  - ターミナルを閉じる経路 (`close_terminal` → `forget_terminal_notifications`) で、そのターミナルのブラウザのモーダルを閉じて自動の答え / `keep: false` を送り、最後に `BrowserCommand::Close`。
  - `ModalForm::OpenInBrowser` の確定 → `open_url_in_browser`。`BrowserDialog` の確定 / 取り消し → `AnswerDialog`。`ClearBrowserData` の確定 → `browser_command` の `ClearData` (Task 11 でボタンから出す)。
- [x] **Step 4: 通ることを確かめる**

Run: `cargo test -p noriba-gui --lib app::tests::` / `cargo test -p noriba-gui --test hit_test --test dispatch_matrix --test layout_tree --test state_semantics --test hide_previews --test input_router --test widget_tree_draw_smoke --test pixel_snapshots` / `cargo check-win` / `cargo check-mac`
Expected: PASS。`pixel_snapshots` はブラウザの場面を足すまで今の場面が変わらない。

- [x] **Step 5: コミット、push、判定をコメント** — `git commit -m "feat(gui): wire the browser pane into App, header, IPC and modals (#169)"` → fetch / merge / push → `gh pr comment <PR> ...`

**Review Focus:**
- §4[フォーカス] (`OpenUrl` でフォーカスを動かさない)、§4[ダイアログ] (表示の条件、自動の答え、10 秒 3 回、閉じる前に終わらせる)、§4[IPC] (`OpenUrl` の `terminal` は存在するローカルのターミナルだけ、プロジェクトの限定は足さない)、§4[ほかの表示への漏れ] (タイトルと URL はヘッダーだけ: `BrowserHeaderView` 以外にタイトルを渡していないか `rg -n "browser.*title" crates/noriba-gui/src` で確かめる)。
- 波及 (grep で全部見た行): `WidgetNode::ViewerContainer` (`app/input/mouse.rs:99`、`app/render.rs:66,75`、`app/viewer.rs:71,85`、`widget_tree/draw/mod.rs:177`、`widget_tree/draw/tests.rs:113`)、`WidgetId::ViewerBody` (`app/input/router.rs:285`、`dispatch.rs:215`、`tests/hide_previews.rs:144`、`app/tests/viewer_header.rs:53,86`、`viewer_mouse.rs:62`、`viewer_surface.rs:32`)、`ViewerHeaderView {` (`widget_tree/build.rs:47`)、`ModalForm` の網羅 match (Files の行)、`tests/dispatch_matrix.rs` (新しい `WidgetId` の行を足す)。`invariants.md` §5「Native Modal Declaration」(ネイティブのモーダルの間は WebView を隠す)。

---

### Task 11: リンクの経路 (ターミナル / Markdown / PDF)、ログの伏せ字、ほかの表示への漏れ、「ブラウザのデータを消す」ボタン

**Files:**
- Modify: `crates/noriba-gui/src/app/links.rs:36-67,164-174` (`activate_link_hit(tid, hit, shift)`、`link_route` の結果で `OpenInBrowser` のモーダル / 直接開く / `OpenExternal`)
- Modify: `crates/noriba-gui/src/app/input/links.rs:62-82` (`try_take_click` が Shift を渡す)
- Modify: `crates/noriba-gui/src/app/viewer.rs:456-460,504,566-575` (`PageMessage::Link { href, text, source }` → 新しい `viewer_follow_web_link`、`%json` のログをやめる)
- Create: `crates/noriba-gui/src/app/browser/links.rs` (`route_web_link(tid, url, origin, shift)`)
- Modify: `crates/noriba-viewer/assets/viewer.js:343-359` (`post({ kind: 'link', href, text, source: 'markdown' })`)
- Modify: `crates/noriba-viewer/assets/pdf-view.js:142-155` (外部リンクの注釈のクリックで `post({ kind: 'link', href, source: 'pdf' })`。`externalLinkEnabled: false` のまま、注釈の `<a>` のクリックを拾う)
- Modify: `crates/noriba-gui/src/platform/windows/mod.rs:778-805`、`crates/noriba-gui/src/platform/macos/window.rs:768-800` (`open_url` のログを `WebUrl::parse(url).map(|u| u.redacted())` に。`%url` を出さない)
- Modify: `crates/noriba-gui/src/platform/macos/viewer/delegates.rs:110` (同じく伏せる)
- Modify: `crates/noriba-gui/src/state/modal/terminal_settings/mod.rs` と `tabs.rs` (Terminal タブの末尾に「Browser」の行と `Clear browser data` ボタン。Spec questions Q5)
- Test: `crates/noriba-gui/src/app/tests/links.rs`、`app/tests/viewer_messages.rs`、`app/tests/browser_links.rs` (新規)、`app/tests/browser_redaction.rs` (新規)、`tests/link_click_router.rs`、`tests/modal_terminal_settings.rs`

**Interfaces:**
- Consumes: `link_route` / `LinkOrigin` (Task 6)、`open_url_in_browser` (Task 10)、`ModalForm::OpenInBrowser` / `ClearBrowserData` (Task 10)。
- Produces:

```rust
impl App {
    pub(in crate::app) fn activate_link_hit(&mut self, tid: TerminalId, hit: LinkHit, shift: bool);
    pub(in crate::app) fn activate_link(&mut self, tid: TerminalId, target: LinkTarget); // = activate_link_hit with shown None, shift false (tests keep it)
    pub(in crate::app) fn route_web_link(&mut self, tid: TerminalId, url: WebUrl, origin: LinkOrigin, shift: bool);
}
```

viewer.js の `text`: `a.textContent` の前後の空白を除き、空白の連続を 1 つにして、2,048 文字で切る。空なら `text` を送らない (= `None`、画像だけのリンク)。

- [x] **Step 1: 失敗するテストを書く**

```rust
// browser_links.rs
#[test]
fn a_scanned_terminal_url_opens_in_noriba_without_confirmation() { /* activate_link(Url) -> browser open, no modal */ }
#[test]
fn an_osc8_link_whose_text_differs_asks_with_the_host_even_for_loopback() {
    // activate_link_hit(LinkHit { target: Url("http://127.0.0.1:8080/admin"), shown: Some("docs") }, false)
    // -> ModalForm::OpenInBrowser { url == "http://127.0.0.1:8080/admin" }, browser not opened yet; confirm -> opened
}
#[test]
fn shift_click_and_system_setting_go_through_the_os_confirmation() { /* -> ModalForm::OpenExternal { kind: Url } */ }
#[test]
fn markdown_links_use_text_and_source_and_old_pages_are_treated_as_different() {
    // on_viewer_message(link href == text, source markdown) -> opened, no modal
    // href != text -> OpenInBrowser modal; {href} only -> OpenInBrowser modal; source pdf -> modal
    // "https://user@a.example/" -> nothing (validate_link_url refuses userinfo)
}

// browser_redaction.rs
#[test]
fn logs_never_carry_query_or_path() {
    // capture tracing with a test subscriber (tracing-subscriber is not a dependency: use a tiny
    // tracing::Subscriber impl in the test) while on_viewer_message gets a malformed json with a URL
    // and open_url refuses "https://a.example/p?token=s3cret"; assert no captured field contains "s3cret" or "/p"
}
#[test]
fn page_title_and_url_never_reach_sidebar_window_title_tray_or_notifications() {
    // TitleChanged("SECRET-TITLE"), Navigated to https://secret.example/
    // -> build_widget_tree: only BrowserContainer's view contains them (scan TerminalRow names, PreviewCard titles,
    //    StatusItemView, window title from App::window_title(), os_notify FrameInput)
}
```

`app/tests/links.rs:80-91` と `app/tests/viewer_messages.rs` の `links_open_https_in_the_browser_and_md_in_the_viewer_and_nothing_else`、`tests/link_click_router.rs:96` は、既定 (`open_links_in = noriba`) の新しい動きに直す: URL の文字は noriba のブラウザに確認なしで開き、OS のブラウザの確認は `settings.browser.open_links_in = System` にしたテストで確かめる。

`tests/modal_terminal_settings.rs` (Windows 全体ゲート) に `clear_browser_data_asks_then_sends_clear_data` を足す (macOS の同等は Task 15 の `macos_events`)。

- [x] **Step 2: 失敗を確かめる** — Run: `cargo test -p noriba-gui --lib app::tests::browser_links app::tests::browser_redaction app::tests::links app::tests::viewer_messages` → FAIL。
- [x] **Step 3: 実装する**
  - `activate_link_hit`: `LinkTarget::Url(raw)` → `validate_link_url(&raw)` (Task 2) → `WebUrl::parse` → origin = `hit.shown` があれば `Osc8 { shown }`、無ければ `TerminalText`。`LinkTarget::Path` は今のまま。
  - `route_web_link`: `link_route(&origin, &url, shift, self.settings.browser.open_links_in)` → `Browser { confirm: false }` は `open_url_in_browser`、`confirm: true` は `push_modal(Modal::open_in_browser(tid, url.as_str()))` (同じ確認が一番上なら足さない、`push_open_external` と同じ)、`System` は `push_open_external(ExternalKind::Url, url.as_str())`。
  - `viewer_follow_link`: http(s) は `validate_link_url` → `route_web_link(tid, url, origin, false)` (origin は `source`: Markdown → `Markdown { text }`、Pdf → `Pdf`、None → `OldPage`)。今の「確認なしで `open_url`」はやめる。相対リンクは今のまま。
  - ログ: `on_viewer_message` の `tracing::debug!(%json, ..)` は `len = json.len()` だけに。`open_url` の 3 か所と `delegates.rs:110` は `redacted()` (パースできなければ `"<invalid url>"`)。
- [x] **Step 4: 通ることを確かめる**

Run: `cargo test -p noriba-gui --lib app::tests::` / `cargo test -p noriba-gui --test link_click_router --test modal_terminal_settings --test pixel_snapshots` / `cargo test -p noriba-viewer` / `cargo check-win` / `cargo check-mac`
Expected: PASS。

- [x] **Step 5: 複数行の貼り付けの確認 (spec §5.13、直さない)** — `crates/noriba-gui/src/app/input/dnd.rs:58-63` (`send_as_paste`) は、bracketed paste が無効なら貼り付けをそのまま送る (改行ごとに実行される) ことを確かめた。PR のコメントにこの結果を書き、Backlog の Issue の下書き (英語) を洋一郎さんに見せる。起票は承認のあと (process.md §4)。
- [x] **Step 6: コミット、push、判定をコメント** — `git commit -m "feat(gui): route terminal, Markdown and PDF links through link_route and redact URL logs (#169)"` → fetch / merge / push → `gh pr comment <PR> ...`

**Review Focus:**
- §4[リンクの確認 (§14)]、§4[開く URL の確認] (Markdown の href も `validate_link_url` を通る)、§4[秘密の情報] (ログは scheme と host だけ)、§4[ほかの表示への漏れ]。
- 波及: `rg -n "activate_link\(|viewer_follow_link|open_url\(" crates/noriba-gui` の全行。`tests/macos_events/viewer.rs` の `view026_a_link_opens_through_the_side_effect_and_a_scroll_is_remembered` は既定で noriba のブラウザへ行くようになるので Task 15 で直す (ここで `settings.browser.open_links_in = System` を立てて今の期待を保つ形にしてもよい。どちらにしたかを PR に書く)。`docs/qa/viewer.toml` の VIEW の行 (423 行目「links (http / https to the browser ...)」、635 行目) は Task 17 で直す。

---

### Task 11b: 設定の「Web Browser」タブ (2026-11-14 洋一郎さんの決定、Task 14 のあと)

**Files:**
- Modify: `crates/noriba-gallery/src/viewer/modal_sections/` (設定のモックアップに 4 つ目のタブ「Web Browser」を足し、「Open links in」(noriba / System の切り替え) と「Clear browser data」のボタンを置く。Terminal タブの「Browser」の行は消す)
- Modify: `crates/noriba-gui/src/state/modal/terminal_settings/tabs.rs`、`mod.rs`、`input.rs` (タブ `WebBrowser` を足し、`Clear browser data` のボタンとフォーカス・キー操作を移す。Terminal タブの行と、そのぶんの高さ 600 → 660 を元に戻せるなら戻す)
- Modify: `crates/noriba-gui/tests/modal_terminal_settings_browser.rs`、`settings_tabs.rs`、`modal_terminal_settings.rs`、`mouse_clipboard_router.rs` (タブの数と巡回の順、フォーカスの順)
- QA: `docs/qa/*.toml` の参照を直す (link gate)

- [ ] **Step 1: 失敗するテストを書く** — タブが 4 つ (`Terminal`、`Appearance`、`Notifications`、`Web Browser`) で巡回する。「Web Browser」タブのボタンで「Clear browser data?」の確認が出て、確定でウィンドウ単位の消去の要求が記録される (ターミナルが無くても)。「Open links in」の切り替えが Save で `settings.browser.open_links_in` に入り、Cancel では変わらず、再読み込みで保たれる (既存の設定の項目と同じ扱い。テストは一時の設定フォルダ)。Terminal タブに「Browser」の行が無い。
- [ ] **Step 2: 失敗を確かめる**
- [ ] **Step 3: ギャラリーを先に直し、洋一郎さんの見た目の確認を受ける** (`cargo run -p noriba-gallery` の画面の画像)
- [ ] **Step 4: アプリを実装する**
- [ ] **Step 5: 通ることを確かめる** — `cargo test -p noriba-gui -p noriba-gallery`、`--test pixel_snapshots` (見た目が変わる場面は洋一郎さんの確認のあとで bless)、`cargo check-win`、`cargo check-mac`、`cargo xtask qa lint`
- [ ] **Step 6: コミット** — `feat(gui): move Clear browser data to a Web Browser settings tab (#169)`

---

### Task 12: CLI — `noriba-cli view open <URL>`、`--web` / `--file`、状態の表示

**Files:**
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args.rs:14-32,295-330,391-460` (`Cli::Close { slot }`、`Cli::ViewStatus { slot }`、`--web` / `--file` の解析。`Cli::Open` はそのまま)
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs:85-130` (`Cli::Open` の `path` が `http://` / `https://` で始まれば `WebUrl::parse` して `IpcRequest::OpenUrl`。`resolve_path` は通さない。`at` があれば使い方のエラー)
- Modify: `crates/noriba-gui/src/bin/noriba-cli/usage.rs` (使い方の文)
- Test: `crates/noriba-gui/src/bin/noriba-cli/args/tests.rs`、`crates/noriba-gui/tests/noriba_cli.rs`

**Interfaces:**
- Consumes: `IpcRequest::OpenUrl` / `Slot` (Task 3)、`WebUrl::parse` (Task 2)。
- Produces: `Cli::Close { slot: Option<Slot> }`、`Cli::ViewStatus { slot: Option<Slot> }`。`--web` と `--file` を両方付けたら使い方のエラー。トップレベルの `noriba-cli open <URL>` / `close` も同じ扱い (`parse_args` の `[Some("open"), _]` は `Cli::Open` なので、main.rs の変換で自然にそうなる)。

- [x] **Step 1: 失敗するテストを書く**

```rust
// args/tests.rs
#[test] fn view_close_and_status_take_web_or_file() {
    assert_eq!(parse(&["view", "close", "--web"]), Ok(Cli::Close { slot: Some(Slot::Web) }));
    assert_eq!(parse(&["view", "status", "--file"]), Ok(Cli::ViewStatus { slot: Some(Slot::File) }));
    assert_eq!(parse(&["view", "close"]), Ok(Cli::Close { slot: None }));
    assert!(parse(&["view", "close", "--web", "--file"]).is_err());
}
// tests/noriba_cli.rs (request building, no GUI)
#[test] fn view_open_with_a_url_sends_open_url_without_resolving_a_path() { /* request == OpenUrl { url: "https://a.example/x" } */ }
#[test] fn view_open_refuses_a_bad_url_locally() { /* "https://user@a.example/" -> exit code 2, message names userinfo; nothing sent */ }
#[test] fn view_open_url_with_at_is_a_usage_error() {}
#[test] fn a_relative_path_named_like_http_is_still_a_file() { /* "http-notes.md" -> Open { path } */ }
```

- [x] **Step 2: 失敗を確かめる** — Run: `cargo test -p noriba-gui --bin noriba-cli` / `cargo test -p noriba-gui --test noriba_cli` → FAIL。
- [x] **Step 3: 実装する** — URL かどうかは、`path` の文字列が大文字小文字を区別せずに `http://` か `https://` で始まるかだけで決める (spec §5.3)。`invariants.md` §7「`noriba-cli` Tool Invariants」(`parse_args` が先、閉じた stdout で panic しない) を守る。
- [x] **Step 4: 通ることを確かめる** — Run: Step 2 + `cargo test -p noriba-gui --test noriba_cli_terminal --test viewer_ipc` / `cargo check-win` / `cargo check-mac` → PASS。
- [x] **Step 5: コミット、push、判定をコメント** — `git commit -am "feat(cli): open URLs and target the web or file pane in noriba-cli view (#169)"` → fetch / merge / push → `gh pr comment <PR> ...`

**Review Focus:**
- §4[開く URL の確認] (CLI の入り口も `WebUrl::parse`)、§4[IPC]。
- 波及: `rg -n "Cli::(Close|ViewStatus)" crates/noriba-gui/src/bin` の全行 (`main.rs:90-95,125-126`)。`skills/noriba-viewer/SKILL.md` は Task 16 で同じリリースの中で直す (process.md §5)。

---

## Phase 6: Windows のブラウザ

### Task 13: Windows — 環境、ターミナルごとの WebView、守りに要るインターフェース、設定、移動の検査、表示の更新、フォーカス、片付け

**Files:**
- Modify: `crates/noriba-gui/src/platform/windows/browser/mod.rs` (Task 10 の記録だけの API に、本物のホストを足す: thread-local の `BrowserHost` per hwnd、Inbox、`WM_NORIBA_BROWSER`、`flush` / `flush_all`、`shutdown_all`)
- Create: `crates/noriba-gui/src/platform/windows/browser/host.rs` (`BrowserHost`: 環境 1 つ、`HashMap<TerminalId, BrowserView>`、宣言とコマンドの適用)
- Create: `crates/noriba-gui/src/platform/windows/browser/environment.rs` (保存先ごとに 1 回、いつも同じオプション)
- Create: `crates/noriba-gui/src/platform/windows/browser/view.rs` (`BrowserView`: `webview_common` でつなぐ、`require_interfaces`、`configure`、イベントの登録と解除)
- Create: `crates/noriba-gui/src/platform/windows/browser/events.rs` (移動 / 表示 / フォーカス / プロセスのハンドラー。コールバックは積んで post するだけ)
- Create: `crates/noriba-gui/src/platform/windows/browser/test_seams.rs` (`fail_interface(hwnd, name)`、`phase(hwnd, tid)`、`eval(hwnd, tid, js)`、`download_dir_override`)
- Modify: `crates/noriba-gui/src/platform/windows/timer.rs:49-62` (`pub const WM_NORIBA_BROWSER: u32 = WM_APP + 8;`)
- Modify: `crates/noriba-gui/src/platform/windows/dispatcher.rs:156,352` (`DispatchOp::Browser(TerminalId, u64, BrowserEvent)` と、その腕)
- Modify: `crates/noriba-gui/src/platform/windows/wnd_proc.rs` (`WM_NORIBA_BROWSER` の腕)、`crates/noriba-gui/src/platform/windows/mod.rs:243` 付近 (`WindowHandler::on_browser_event` の既定)、`crates/noriba-gui/src/platform/windows/runner.rs:296` 付近 (`on_browser_event` → `App::on_browser_event`、`KeyDown` / `KeyUp` は router へ)
- Modify: `crates/noriba-gui/src/platform/windows/mod.rs:1637` (`pub use browser::shutdown_all as shutdown_browsers;`、`shutdown_webviews`)
- Modify: `crates/noriba-gui/src/main_windows.rs:294` (`noriba_gui::window::shutdown_webviews()` = browsers → viewers → `release_com`)
- Modify: `crates/noriba-gui/src/app/boot.rs` (Windows で `enable_browser_webview(browser_data_dir())`。テストの App は呼ばない)
- Create: `crates/noriba-gui/tests/support/http_fixture.rs` (127.0.0.1:0 の小さな HTTP サーバー: 経路の表、リダイレクト、`Content-Disposition`、ヘッダーの指定)
- Create: `crates/noriba-gui/tests/support/browser_fixture.rs` (`App::new_test_app` + `test_enable_browser_webview(tempdir)` + `open_url` + `until`)
- Create: `crates/noriba-gui/tests/browser_windows.rs` (`#![cfg(target_os = "windows")]`)
- Modify: `crates/noriba-gui/tests/viewer_exit_windows.rs` (ブラウザを作ってから終わる子プロセスの役 `browser-clean` を足す)

**Interfaces:**
- Consumes: `webview_common` (Task 7)、`BrowserSurfaceSpec` / `BrowserCommand` / `BrowserEvent` / `navigation_allowed` / `browser_got_focus` (Task 5)、`Window::set_browser_surface` / `browser_command` (Task 10)。
- Produces:

```rust
pub(crate) const REQUIRED: &[&str] = &["ICoreWebView2_4", "ICoreWebView2_5", "ICoreWebView2_10", "ICoreWebView2_11",
    "ICoreWebView2_13/Profile2", "ICoreWebView2_14", "ICoreWebView2_18", "ICoreWebView2_25", "ICoreWebView2_27",
    "ICoreWebView2Settings3", "ICoreWebView2Settings4", "ICoreWebView2Settings5", "ICoreWebView2Settings6",
    "ICoreWebView2Settings8", "ICoreWebView2Controller4"];
pub const UPDATE_RUNTIME: &str = "Update the WebView2 Runtime to use the browser";
pub fn shutdown_all();                                   // close every controller (pending dialogs / downloads answered first)
#[doc(hidden)] impl Window { pub fn test_browser_phase(&self, tid: TerminalId) -> &'static str;
    pub fn test_browser_eval(&self, tid: TerminalId, js: &str) -> u64; pub fn test_browser_eval_result(&self, id: u64) -> Option<String>;
    pub fn test_browser_fail_interface(&self, name: &'static str); pub fn test_set_download_dir(&self, dir: &Path); }
```

登録するイベント (spec §5.7 の表どおり): `NavigationStarting` (一番外側とリダイレクト: `navigation_allowed(uri, TopLevel)`、だめなら `SetCancel(true)` + `Blocked { Scheme }`、通れば `NavigationStarting` イベント)、`FrameNavigationStarting` (`Frame`)、`LaunchingExternalUriScheme` (必ず `SetCancel(true)` + `Blocked { ExternalApp }`)、`NewWindowRequested` (`SetHandled(true)`、URI が `navigation_allowed(TopLevel)` なら同じ WebView で `Navigate`)、`SourceChanged` / `HistoryChanged` (`Navigated`、`CanGoBack` / `CanGoForward`、security は `https` かつ証明書のエラー無し → Https)、`DocumentTitleChanged`、`ContentLoading` / `NavigationCompleted` (`LoadingChanged`)、`ServerCertificateErrorDetected` (`COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL`、security を Other に)、`CursorChanged`、`AcceleratorKeyPressed` (`webview_common::accelerator_decision`)、`GotFocus` / `LostFocus` (`browser_got_focus`)、`ProcessFailed`。**登録しない**: `WebMessageReceived`、`WebResourceRequested`。設定: `SetAreHostObjectsAllowed(false)`、`SetAreDevToolsEnabled(cfg!(debug_assertions))`、`SetAreBrowserAcceleratorKeysEnabled(false)`、`SetIsStatusBarEnabled(false)`、`SetIsSwipeNavigationEnabled(false)`、`SetIsPinchZoomEnabled(false)`、`SetIsZoomControlEnabled(false)`、`SetIsGeneralAutofillEnabled(false)`、`SetIsPasswordAutosaveEnabled(false)`、`SetAllowExternalDrop(false)`、`SetIsReputationCheckingRequired(true)`、`SetAreDefaultScriptDialogsEnabled(false)`、`SetAreDefaultContextMenusEnabled(true)`。

- [x] **Step 1: 失敗するテストを書く (`tests/browser_windows.rs`)** — 全部 `127.0.0.1` のテスト用サーバーと一時フォルダで。

```rust
#[test] fn a_page_opens_navigates_and_reports_url_title_and_history() {}
#[test] fn target_blank_and_window_open_open_in_the_same_webview() {}
#[test] fn file_and_custom_schemes_are_cancelled_at_top_level_redirect_and_iframe() {
    // top-level link to file:///C:/, 302 to noriba-viewer://app/, iframe src=file:, nested iframe src=edge://settings
    // -> URL unchanged, Blocked { Scheme } notices, the iframe stays about:blank-like (checked by eval)
}
#[test] fn external_app_schemes_never_launch() { /* mailto:, ms-settings:, search-ms: -> Blocked { ExternalApp }; test window records no ShellExecute */ }
#[test] fn the_page_has_no_channel_to_noriba() {
    // eval: chrome.webview.postMessage("x"); chrome.webview.hostObjects -> undefined / throws
    // App sees no viewer message and no browser event other than the usual ones
}
#[test] fn viewer_resources_are_not_reachable_from_the_browser() { /* fetch("https://noriba.viewer/index.html") rejects */ }
#[test] fn open_url_and_page_focus_calls_do_not_move_focus() {
    // OpenUrl while the terminal has focus; page runs setTimeout(() => document.body.focus(), 100) and window.focus()
    // -> App.browser.focused stays false, Win32 focus stays on the main window (GetFocus)
}
#[test] fn a_click_into_the_page_gives_it_focus_once() { /* forward a mouse press through the router -> Focus(true) */ }
#[test] fn debug_and_release_use_different_data_folders() { /* browser_data_dir() != viewer::webview_data_dir(); tests use the temp dir given */ }
#[test] fn a_missing_required_interface_creates_no_browser_and_shows_the_update_text() {
    // test_browser_fail_interface("ICoreWebView2_18") -> phase "failed", platform_error == UPDATE_RUNTIME, no controller left
}
#[test] fn closing_the_terminal_closes_its_webview_and_shutdown_leaves_none() {}
```

`tests/viewer_exit_windows.rs` に `exit_after_browser_shutdown_leaves_no_crash_report` (子の役 `browser-clean`: ブラウザの WebView を作って `127.0.0.1` のページを開いてから `shutdown_webviews()` → `main` から戻る) を足し、`main()` の表に登録する。

- [x] **Step 2: 失敗を確かめる** — Run: `cargo test -p noriba-gui --test browser_windows` → FAIL (WebView を作らない)。
- [x] **Step 3: 実装する**
  - WebView2 Runtime が無ければ (`WebView::runtime_available()` と同じ確かめ方)、今のビューアと同じ `RUNTIME_MISSING` の文言で `Unavailable` (spec §5.10)。
  - 生成: 最初の「見える宣言」で `ensure_com` → 環境が無ければ `create_environment(data_dir)` (`webview_common` の作法、オプションはいつも同じ: 既定の `CoreWebView2EnvironmentOptions`、追加の起動引数なし) → ターミナルごとに `CreateCoreWebView2CompositionController` → `hook_visual` → `require_interfaces` (1 つでも `cast` に失敗したら、`unhook_visual` + `Close()` して `Unavailable(UPDATE_RUNTIME)`、ほかのターミナルにも作らない) → `configure` → `Navigate(spec.url)` → `Created`。
  - 宣言の `generation` が controller の持つ値より大きければ `Navigate(spec.url)` し直す。表示するのは宣言のターミナルの 1 つだけ (`set_visible`)。ほかは隠す。
  - コールバックは `Internal` を積んで `WM_NORIBA_BROWSER` を post するだけ (`invariants.md` §7「callbacks only queue and post」)。App への知らせは `DispatchOp::Browser` で、ディスパッチの深さ 0 のとき。
  - フォーカス: ページへ渡したマウスの押し下げ (router の `forward_browser_mouse`) で `user_action = true`、`MoveFocus` は `move_pending`。`GotFocus` は `browser_got_focus` で、`HandBack` ならメインの窓に `SetFocus`。
  - `ProcessFailed`: `RENDER_PROCESS_EXITED` / `RENDER_PROCESS_UNRESPONSIVE` は `Crashed` (App が Reload を返す)。`BROWSER_PROCESS_EXITED` は全部の controller を捨て、環境も捨てて `BrowserProcessExited` (次に開いたときに作り直す)。
  - 片付け: `Close` コマンドと `shutdown_all` は、待っている deferral (Task 14) を自動の答えで終えてから、トークンを外して `Close()`。
- [x] **Step 4: 通ることを確かめる**

Run: `cargo test -p noriba-gui --test browser_windows` / `cargo test -p noriba-gui --test viewer_exit_windows -- --include-ignored` / `cargo test -p noriba-gui --test viewer_webview_windows --test win_runner_e2e` / `cargo check-win` / `cargo check-mac`
Expected: PASS。テストの保存先は一時フォルダだけ (`%LOCALAPPDATA%\noriba\browser*` が作られていないことを `dir` で確かめる)。

- [x] **Step 5: コミット、push、判定をコメント** — `git commit -m "feat(windows): host per-terminal browser WebViews with fail-closed interface checks (#169)"` → fetch / merge / push → `gh pr comment <PR> ...`

**Review Focus:**
- §4[ページから noriba への通信口]、§4[文書ビューアの資源]、§4[移動できる URL] (リダイレクト、iframe、入れ子の iframe)、§4[OS のアプリの呼び出し]、§4[フォーカス]、§4[ログイン情報の保存先]、§4[WebView2 の版]、§4[リモート端末の表示] (ミラーには何も足していない)。
- 波及: `DispatchOp` (`dispatcher.rs:156`) を足すときは、`architecture.md` §7 の「`DispatchOp` と `dispatch<H>` を一緒に」。`WindowHandler` を実装しているテスト (`platform/windows/viewer/mod.rs:504-530` のテスト用ハンドラー、`tests/wnd_proc_translation.rs`、`tests/win_runner_*.rs`) に既定の実装で足りるか。`invariants.md` §7「WebView Creation & Lifetime」(App を借りている間に作らない / 動かさない / 閉じない)。

---

### Task 14: Windows — ダウンロード、アップロード、ダイアログ、右クリックのメニュー、権限・証明書・認証、ブラウザのデータを消す

**Files:**
- Create: `crates/noriba-gui/src/platform/windows/browser/downloads.rs` (`DownloadStarting`、`SaveAsUIShowing`、deferral の表)
- Create: `crates/noriba-gui/src/platform/windows/browser/dialogs.rs` (`ScriptDialogOpening`、deferral の表)
- Create: `crates/noriba-gui/src/platform/windows/browser/context_menu.rs` (`ContextMenuRequested`、`menu_item_allowed`)
- Create: `crates/noriba-gui/src/platform/windows/browser/guards.rs` (`PermissionRequested`、`ScreenCaptureStarting`、`ClientCertificateRequested`、`BasicAuthenticationRequested`)
- Modify: `crates/noriba-gui/src/platform/windows/browser/host.rs` (`AnswerDialog` / `ResolveDownload` / `ClearData` / 「Show in folder」)
- Modify: `crates/noriba-gui/src/app/browser/mod.rs` (`NoticeAction::ShowInFolder` → `Window::show_in_folder(path)`)
- Modify: `crates/noriba-gui/tests/browser_windows.rs`

**Interfaces:**
- Produces:

```rust
pub(super) const ALLOWED_MENU_ITEMS: &[&str] = &["cut", "copy", "paste", "selectAll", "copyLinkLocation", "copyImage", "back", "forward", "reload"];
pub(super) fn menu_item_allowed(name: &str) -> bool;   // pure; separators collapsed by the caller
impl Window { pub fn show_in_folder(&self, path: &Path); } // SHOpenFolderAndSelectItems (never opens the file)
```

- [x] **Step 1: 失敗するテストを書く**

```rust
// context_menu.rs unit test
#[test] fn only_the_spec_items_survive() {
    for ok in ALLOWED_MENU_ITEMS { assert!(menu_item_allowed(ok)); }
    for bad in ["saveAs", "print", "openLinkInNewWindow", "saveLinkAs", "saveImageAs", "inspectElement", "createQrCode", "share", "emoji"] {
        assert!(!menu_item_allowed(bad), "{bad}");
    }
}
// tests/browser_windows.rs
#[test] fn a_download_is_saved_with_a_sanitized_name_inside_the_download_folder_only() {
    // test_set_download_dir(tmp); server sends Content-Disposition: attachment; filename="..\\..\\evil\u{202E}fdp.txt"
    // -> file at tmp/"evilfdp.txt", nothing outside tmp, DownloadSaved notice, not opened (no ShellExecute record)
}
#[test] fn a_duplicate_download_gets_a_number() {}
#[test] fn an_executable_download_asks_and_discard_leaves_nothing() { /* setup.exe -> DownloadConfirm; ResolveDownload{keep:false} -> tmp empty */ }
#[test] fn an_executable_download_kept_has_mark_of_the_web() { /* keep:true -> <file>:Zone.Identifier ADS exists with ZoneId=3 */ }
#[test] fn save_as_ui_is_cancelled() {}
#[test] fn hidden_page_dialogs_are_answered_automatically_and_visible_ones_wait_for_the_app() {
    // page in a background terminal calls confirm() -> returns false at once (eval result)
    // visible page alert() -> Dialog event with domain "127.0.0.1"; AnswerDialog Ok -> script continues
}
#[test] fn the_context_menu_has_only_the_allowed_items() { /* ContextMenuRequested through a test seam that records the kept names */ }
#[test] fn permission_requests_are_denied() { /* navigator.geolocation / Notification.requestPermission / getUserMedia -> denied */ }
#[test] fn screen_capture_is_cancelled() { /* getDisplayMedia rejects */ }
#[test] fn basic_auth_is_cancelled() { /* server answers 401 WWW-Authenticate: Basic -> no prompt, page shows 401 */ }
#[test] fn a_file_dropped_on_the_page_is_not_delivered() { /* SetAllowExternalDrop(false) read back through ICoreWebView2Controller4::AllowExternalDrop == false */ }
#[test] fn clear_data_empties_the_profile() { /* set a cookie on 127.0.0.1; ClearData; reload -> document.cookie == "" */ }
```

- [x] **Step 2: 失敗を確かめる** — Run: `cargo test -p noriba-gui --test browser_windows` → 新しいテストが FAIL。
- [x] **Step 3: 実装する**
  - `DownloadStarting`: `SetHandled(true)` (既定のダウンロード画面を隠す) → 名前 = `sanitize_file_name(ResultFilePath のファイル名)` → `unique_path(download_dir, ..)` を `SetResultFilePath` (保存先はダウンロードフォルダ。テストは上書きのフォルダ。サーバーの名前をそのまま使わない) → `is_executable` なら `GetDeferral` を表に入れて `DownloadConfirm { request }` (答えが `keep: false` なら `SetCancel(true)`、どちらでも `Complete()`)。終わったら (`StateChanged` → `COMPLETED`) `DownloadSaved`。MOTW と SmartScreen は WebView2 に任せる (`IsReputationCheckingRequired = true`)。
  - `ScriptDialogOpening`: `GetDeferral` を表に入れて `Dialog { request, kind, domain: WebUrl::parse(uri).host(), message, default_text }`。答え: Ok → `Accept()`、Text → `SetResultText` + `Accept()`、Leave → `Accept()`、Cancel / Stay → 何もせず、どれも最後に `Complete()`。
  - `ContextMenuRequested`: `GetMenuItems` から `menu_item_allowed` でないものを外し、連続する区切りと端の区切りを外す。
  - `PermissionRequested`: 種類を問わず `COREWEBVIEW2_PERMISSION_STATE_DENY` + `SetHandled(true)`。`ScreenCaptureStarting`: `SetCancel(true)`。`ClientCertificateRequested` / `BasicAuthenticationRequested`: `SetCancel(true)`。
  - `ClearData`: controller があれば、その `Profile2::ClearBrowsingDataAll`。1 つも無く、環境も作っていなければ data dir を消す (環境があるときは消さない)。
- [x] **Step 4: 通ることを確かめる** — Run: `cargo test -p noriba-gui --test browser_windows` / `cargo check-win` / `cargo check-mac` → PASS。
- [x] **Step 5: コミット、push、判定をコメント** — `git commit -m "feat(windows): handle browser downloads, dialogs, context menu and permission guards (#169)"` → fetch / merge / push → `gh pr comment <PR> ...`

**Review Focus:**
- §4[ダウンロード]、§4[アップロード] (`<input type=file>` は OS の画面だけ。Task 1 の計測結果どおりか)、§4[ダイアログ]、§4[右クリックのメニュー・ドラッグ]、§4[権限・証明書・認証]、§4[ログイン情報の保存先] (データを消す)。
- 波及: deferral を持ったまま `Close` / `shutdown_all` / `BrowserProcessExited` に来たときに、全部 `Complete()` しているか (Task 13 の片付けの順番)。`Window::show_in_folder` は `invariants.md` §3「Win32 Platform Boundary」どおり `Window` のメソッドで、`app/**` に Win32 を書かない。

---

## Phase 7: macOS のブラウザ (mac のターミナルで実装・実行)

### Task 15: macOS — 保存先、名乗り、WKWebView のサブクラス、移動・認証・ダウンロード・UI の delegate、quarantine、KVO、フォーカス、メニュー経路、寿命

**Files:**
- Modify: `crates/noriba-gui/src/platform/macos/browser/mod.rs` (Task 10 の記録だけの API に、本物のホストを足す: `apply_browser` の main-queue の 1 ターン、`HashMap<TerminalId, BrowserPage>`、コマンドの適用、`shutdown`)
- Create: `crates/noriba-gui/src/platform/macos/browser/config.rs` (`WKWebViewConfiguration`: `dataStoreForIdentifier:` (`browser_store_id()`)、`applicationNameForUserAgent` = `safari_suffix(..)`、`fraudulentWebsiteWarningEnabled`、`inspectable` はデバッグだけ、script message handler とスキームハンドラーは登録しない)
- Create: `crates/noriba-gui/src/platform/macos/browser/web_view.rs` (`NoribaBrowserView` = WKWebView のサブクラス: `willOpenMenu:withEvent:` で項目を絞る、`mouseDown:` で一回限りの印、`becomeFirstResponder` は印か host の focus 要求があるときだけ受ける、`allowsLinkPreview = false`)
- Create: `crates/noriba-gui/src/platform/macos/browser/navigation.rs` (`WKNavigationDelegate`: `decidePolicyForNavigationAction` (一番外側と iframe を `navigation_allowed`)、`decidePolicyForNavigationResponse` (`canShowMIMEType` でなければ `WKNavigationResponsePolicyDownload`)、`navigationAction/Response:didBecomeDownload:`、`didReceiveAuthenticationChallenge`、`webViewWebContentProcessDidTerminate`)
- Create: `crates/noriba-gui/src/platform/macos/browser/download.rs` (`WKDownloadDelegate`: 名前を整える、番号、実行できる種類の確認 (completion handler を表に)、quarantine)
- Create: `crates/noriba-gui/src/platform/macos/browser/ui.rs` (`WKUIDelegate`: `createWebViewWithConfiguration` (同じ view で開いて `nil`)、alert / confirm / text input (completion handler を表に)、`runOpenPanelWithParameters` (`NSOpenPanel`)、`requestMediaCapturePermissionForOrigin` (Deny))
- Create: `crates/noriba-gui/src/platform/macos/browser/kvo.rs` (`URL` / `title` / `canGoBack` / `canGoForward` / `isLoading` / `hasOnlySecureContent` の観察 → `BrowserEvent`)
- Create: `crates/noriba-gui/src/platform/macos/webview_common/edit.rs` (`edit_selector(cmd: MenuCommand) -> Option<Sel>` = Copy → `copy:`、Paste → `paste:`、`send_edit_action(sel: Sel) -> bool` = `NSApplication sendAction:to:nil from:nil`)
- Modify: `crates/noriba-gui/src/platform/macos/menu.rs:54-75` (spike `aa1f363c` と同じ形で、ブラウザのページがフォーカスを持つ間は Copy / Paste を `webview_common::edit::send_edit_action` へ、項目は有効のまま)
- Modify: `crates/noriba-gui/src/platform/macos/event_loop/container_view.rs:50-130` (ブラウザのページがフォーカスを持つ間の Cmd+X / Cmd+A / Cmd+Z / Shift+Cmd+Z を `cut:` / `selectAll:` / `undo:` / `redo:` として first responder に送る。Spec questions Q8)
- Modify: `crates/noriba-gui/src/platform/macos/event_loop/pending.rs:180-200` と `host.rs` (`PendingInput::Browser { tid, generation, event }` → `App::on_browser_event`)
- Modify: `crates/noriba-gui/src/platform/macos/event_loop/app_delegate.rs` (`applicationWillTerminate:` でブラウザも片付ける)
- Modify: `crates/noriba-gui/src/platform/macos/window.rs` (`show_in_folder` = `NSWorkspace activateFileViewerSelectingURLs:`、`set_browser_surface` を main-queue の 1 ターンへ)
- Create: `crates/noriba-gui/tests/macos_events/browser.rs`、Modify: `crates/noriba-gui/tests/macos_events/webview_table.rs` (行を足す)、`tests/macos_events/main.rs` (`mod browser;`)、`tests/macos_events/viewer.rs` (`view026` の期待を Task 11 の決めたとおりに)

**Interfaces:**
- Consumes: `webview_common` (Task 8)、Task 5 / 10 の型と API、Task 1 の寿命の結論。
- Produces:

```rust
pub(crate) const MAC_ALLOWED_MENU_TAGS: &[&str] = &["WKMenuItemIdentifierCut", "WKMenuItemIdentifierCopy", "WKMenuItemIdentifierPaste",
    "WKMenuItemIdentifierSelectAll", "WKMenuItemIdentifierCopyLink", "WKMenuItemIdentifierCopyImage",
    "WKMenuItemIdentifierGoBack", "WKMenuItemIdentifierGoForward", "WKMenuItemIdentifierReload"];
pub(crate) fn mac_menu_item_allowed(identifier: &str) -> bool;
pub(crate) fn owns_edit(cmd: crate::app::MenuCommand) -> bool;   // browser page is first responder && edit_selector(cmd).is_some()
pub(crate) fn take_edit(cmd: crate::app::MenuCommand) -> bool;
#[doc(hidden)] pub fn test_use_data_store(id: uuid::Uuid);       // tests: a fresh UUID, removed after the test
```

(実際に WebKit が出す項目の識別子は、実装の最初に `willOpenMenu` で `NSMenuItem.identifier` を書き出して確かめ、上の一覧を合わせる。「Select All」が無い版なら、一覧から外すだけで足さない。)

寿命: Task 1 の結論が **A** なら、`Close` で `removeFromSuperview` して放す。**B** なら `BrowserPool` (放さずに `about:blank` にして隠し、`websiteDataStore` は同じなので、次のブラウザに使い回す。KVO と delegate のターミナル ID を差し替える) を足す。どちらにしたかを spec §5.7 の結論と PR に書く。

- [x] **Step 1: 失敗するテストを書く (`tests/macos_events/browser.rs`、全部テスト専用 UUID)** — 各テストの最後に `removeDataStoreForIdentifier`。

```rust
pub fn a_page_opens_navigates_and_reports_url_title_and_history(h: &mut MacHarness) {}
pub fn target_blank_and_window_open_open_in_the_same_webview(h: &mut MacHarness) {}
pub fn file_and_custom_schemes_are_cancelled_at_top_level_redirect_and_iframe(h: &mut MacHarness) {}
pub fn external_app_schemes_never_launch(h: &mut MacHarness) { /* side_effects records no OpenUrl / open */ }
pub fn the_page_has_no_message_handlers(h: &mut MacHarness) { /* typeof window.webkit?.messageHandlers?.noriba == "undefined" */ }
pub fn viewer_scheme_is_not_reachable(h: &mut MacHarness) { /* fetch("noriba-viewer://app/index.html") rejects */ }
pub fn open_url_and_page_focus_calls_do_not_take_first_responder(h: &mut MacHarness) {}
pub fn copy_and_paste_menu_items_reach_the_focused_page(h: &mut MacHarness) { /* spike aa1f363c: select text, menu Copy -> pasteboard has it */ }
pub fn hidden_page_dialogs_are_answered_and_visible_ones_become_sheets(h: &mut MacHarness) {}
pub fn an_executable_download_asks_and_discard_leaves_nothing(h: &mut MacHarness) {}
pub fn a_kept_download_is_quarantined_and_named_safely(h: &mut MacHarness) { /* getxattr com.apple.quarantine exists; name sanitized; unique number */ }
pub fn the_context_menu_has_only_the_allowed_items(h: &mut MacHarness) {}
pub fn media_permission_and_basic_auth_are_refused(h: &mut MacHarness) {}
pub fn release_and_debug_store_ids_differ_and_tests_use_their_own(h: &mut MacHarness) {}
pub fn the_user_agent_carries_the_safari_suffix(h: &mut MacHarness) { /* navigator.userAgent ends with "Safari/605.1.15" when Safari is installed */ }
pub fn closing_the_terminal_releases_or_parks_the_webview(h: &mut MacHarness) { /* A: no subview left; B: parked at about:blank */ }
pub fn clear_data_removes_cookies(h: &mut MacHarness) {}
```

- [x] **Step 2: 失敗を確かめる (mac)** — Run: `cargo test -p noriba-gui --test macos_events -- browser::` → FAIL。
- [x] **Step 3: 実装する** — `invariants.md` §6 (AppKit / WebKit の呼び出しの間に `RefCell<App>` もホストも借りない、`define_class!` のセレクターは薄く)、§7 (作る / 動かす / 放すのは App を借りていない main-queue のターンだけ、コールバックは積むだけ) を守る。`didReceiveAuthenticationChallenge`: `NSURLAuthenticationMethodServerTrust` は `PerformDefaultHandling` (証明書のエラーは止まる)、HTTPBasic / HTTPDigest / NTLM / ClientCertificate は `CancelAuthenticationChallenge`。quarantine: 保存後に `NSURLQuarantinePropertiesKey` = `{ LSQuarantineAgentName: "noriba", LSQuarantineType: LSQuarantineTypeWebDownload, LSQuarantineOriginURL: redacted() }`。名乗り: `/Applications/Safari.app` の `NSBundle` の `CFBundleShortVersionString` を `safari_suffix` に。読めなければ足さない。
- [x] **Step 4: 通ることを確かめる (mac)** — Run: `cargo test -p noriba-gui --test macos_events` (全部) / `cargo test -p noriba-gui --test viewer_exit_macos` / Windows から `cargo check-mac` / `cargo check-win` → PASS。`~/Library/WebKit/<name>/WebsiteDataStore/` に release / debug の UUID のフォルダが作られていないこと。
- [x] **Step 5: コミット、push、判定をコメント** — `git commit -m "feat(macos): host per-terminal browser WKWebViews with persistent store and guards (#169)"` → fetch / merge / push → `gh pr comment <PR> ...`

**Review Focus:**
- §4 の全部の行を macOS 側で (Windows の Task 13 / 14 と同じ表)。特に §4[ページから noriba への通信口] (script message handler を登録しない)、§4[ログイン情報の保存先] (固定 UUID 2 つ + テスト UUID、`removeDataStoreForIdentifier`)、§4[ダウンロード] (quarantine、WKDownload は番号を付けない)。
- 波及: `menu.rs` の分岐は `invariants.md` §8「Centralized Input Routing」(ショートカットの表を手で書かない) を崩していないか。`container_view.rs:126` の `asks_router` の前に入れる分岐が `page_owns_key` (副作用なし、`invariants.md` §7 macOS Key Handling) を変えていないか。`tests/macos_events/viewer.rs` の `view026`。

---

## Phase 8: 文書、決まり、QA

### Task 16: 決まり (`invariants.md`)、スキル、README、ガイド

**Files:**
- Modify: `.agents/rules/invariants.md` §7 (COM は viewer host と browser host が同じ `ensure_com` / `shutdown_webviews` で、macOS の「作り直さずに使い回す」は文書ビューアだけ、`Window::open_url` は http / https のまま・ブラウザは使わない)、§8 (「ページはフォーカスを取らない」は文書ビューアだけ)、§14 (noriba のブラウザは「noriba の外に出るもの」に含まない、表示と行き先が違うリンクは noriba のブラウザへ開くときも確認)、新しい「## 18. In-app Browser (#169)」(spec §4 の基準を決まりとして: 通信口なし、保存先、スキーム、外部スキーム、`WebUrl::parse` の 1 つのパーサー、`link_route`、フォーカスの一回限りの印、ダイアログ、メニュー、権限、ダウンロード、ログ、ほかの表示、WebView2 の版、`document_seq`)
- Modify: `.agents/rules/architecture.md` §7 (`DispatchOp` は `platform/windows/dispatcher.rs` にある、と正す。Spec questions Q12)
- Modify: `skills/noriba-viewer/SKILL.md` (`view open <URL>`、`--web` / `--file`、ウェブのときの `status`、`goto` / `find` / `outline` が使えないこと)
- Modify: `README.md` / `README.ja.md` (Features の File viewer の節にブラウザ、Using the file viewer に URL、Settings and data に `[browser] open_links_in` と「Clear browser data」)
- Modify: `docs/guide/en/viewer.md` / `docs/guide/ja/viewer.md` (§2.1 Commands、§2.3 The layout (📄 / 🌐)、§3.3 Links (新しい経路と確認)、新しい節「Web pages」(できること・できないこと、既知の制限 spec §5.13))
- Modify: `docs/architecture.md` (`browser/` モジュールと `platform/*/browser/`)

- [ ] **Step 1: 書く** — `invariants.md` の新しい節は、ほかの節と同じ短い箇条書きで、コードの名前 (`WebUrl::parse`、`navigation_allowed`、`browser_got_focus`、`link_route`、`REQUIRED`) を入れる。
- [ ] **Step 2: スキルの同期の手順を確かめる** — `skills/noriba-viewer/SKILL.md` を変えたので、同じリリースで `~/.dotfiles/claude/skills/noriba-viewer/SKILL.md` にコピーして `diff` で一致を確かめ、dotfiles ではスキルのファイルだけをコミットする (push は洋一郎さんの指示待ち)。
- [ ] **Step 3: 確かめる** — Run: `cargo xtask qa lint` (ドキュメントへの参照) / `git diff --stat`。
- [ ] **Step 4: 代表的な変更の抜粋を洋一郎さんに見せる** (外向きの文書: README とガイド。`~/.claude/CLAUDE.md` Git の決まり)。
- [ ] **Step 5: コミット、push、判定をコメント** — `git commit -m "docs: document the in-app browser in rules, skill, README and guide (#169)"` → fetch / merge / push → `gh pr comment <PR> ...`

**Review Focus:**
- spec §4.1 の 6 行が全部反映されているか (§4 Shortcut Scheme は変えない、D11)。
- 波及: `rg -n "COM is initialised only by the viewer host|created once, then hidden and reused|The page never takes focus|Anything leaving noriba" .agents docs README*` の古い文言が残っていないか。

---

### Task 17: QA マニフェスト (`docs/qa/browser.toml`、`links.toml`、`viewer.toml`)

**Files:**
- Create: `docs/qa/browser.toml` (`area = "browser"`、id `BROWSER-001`〜)
- Modify: `docs/qa/links.toml` (LINK-004 / LINK-007 / LINK-013 の題名を新しい経路に合わせ、OSC 8 と Markdown で表示と行き先が違うときの確認の行を足す)
- Modify: `docs/qa/viewer.toml` (423 行目の Page messages の行、635 行目の macOS のリンクの行を新しい経路に)
- Modify: `.agents/rules/process.md` §Manifest の「27 area manifests」の数

- [ ] **Step 1: 行を書く** — spec §2.1 のゴール 1〜8 と、spec §4 の 20 行のそれぞれに、少なくとも 1 行。`auto` の行は、題名が言うことを、挙げた OS の全部で、挙げたテストが証明していること (process.md「Strict Rule of Proof」)。Windows だけのテスト (`browser_windows.rs`、`modal_terminal_settings.rs` などファイル全体が Windows のもの) は `os = ["windows"]` の行か `tests` に、macOS は `tests_macos` (`noriba-gui[test:macos_events]::browser::...`) に。OS ごとに証明が無い性質は、題名を狭めるか `manual` の行に分ける (`reason` / `recheck` / `paths` / `steps` / `expect` 付き)。`manual` の候補: 本物の Google ログインと Docs の編集 (両 OS)、日本語入力、SmartScreen の警告、`window.print()` の画面 (spec §5.13)。`introduced` は次のリリースの版 (`v0.5.39` を仮に。リリースのときに `noriba-release-gate` が確かめる)。
- [ ] **Step 2: lint** — Run: `cargo xtask qa lint` → exit 0。
- [ ] **Step 3: 速い選択の実行** — Run: `cargo xtask qa run --gates lint,build,test,link` (Windows) → exit 0。
- [ ] **Step 4: コミット、push、判定をコメント** — `git commit -m "test(qa): register in-app browser behaviours and link routing in QA manifests (#169)"` → fetch / merge / push → `gh pr comment <PR> ...`

**Review Focus:**
- §4 の 20 行が全部どこかの行に入っているか (行の見出しと BROWSER の id の対応表を PR のコメントに貼る)。
- 波及: `links.toml` / `viewer.toml` の既存の行が参照するテストの名前を、Task 11 / 15 で変えたもの (`links_open_https_in_the_browser_and_md_in_the_viewer_and_nothing_else`、`view026_...`) に合わせたか。

---

### Task 18: 最後の確かめ

**Files:** (変更は、見つかった問題の直しだけ)

- [ ] **Step 1: Windows の全体** — Run:

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo check-win
cargo check-mac
cargo test --workspace 2>&1 | Select-String "^test result:"
cargo test -p noriba-gui --test viewer_exit_windows -- --include-ignored
cargo xtask qa lint
cargo xtask qa run --gates lint,build,test,link
```

Expected: 全部 exit 0、失敗 0 (集計は `project_noriba_cargo_test_workspace_aggregation` の awk の形)。LNK1104 が出たら、テストのプロセス名に一致するものだけを止める (`noriba.exe` には触らない)。

- [ ] **Step 2: macOS の全体 (mac のターミナルに依頼)** — Run: `cargo test --workspace`、`cargo test -p noriba-gui --test macos_events`、`cargo test -p noriba-gui --test viewer_exit_macos`、`cargo xtask qa run --gates lint,build,test,link`。結果を msg で受け取る。
- [ ] **Step 3: 手元の試運転 (任意、洋一郎さんと)** — `cargo run -p noriba-gui` を `NORIBA_NO_SINGLE_INSTANCE=1` で、`http://localhost:<port>` の開発サーバーと Google Docs を開く。ブラウザの保存先はデバッグ用 (`browser-debug` / debug UUID) なので、ふだんのログイン状態には触れない。
- [ ] **Step 4: §4 の監査の表を PR に貼る** — spec §4 の 20 行 × (Windows のテスト、macOS のテスト、QA の id) の表を `gh pr comment <PR>` で。Gate 1 / Gate 2 (`noriba-release-gate`) はこのプランの外 (リリースの PR で)。
- [ ] **Step 5: コミット (直しがあれば)、push、判定をコメント** — `git commit -m "fix(browser): <what> (#169)"` → fetch / merge / push → `gh pr comment <PR> --body "Task 18 review: <verdict> - workspace tests Windows <n>/0, macOS <n>/0; qa run selective gates exit 0; section 4 audit table above."`

**Review Focus:**
- spec §6 の検証の 6 項目が全部終わっているか。§5.11 のファイルの大きさ: `Get-ChildItem -Recurse crates -Filter *.rs | ForEach-Object { if ((Get-Content $_).Count -gt 1000) { $_.FullName } }` の出力に、このブランチで増えたファイルが無いこと。

---

## Spec questions

実装の前か、該当のタスクの前に洋一郎さんに確かめたいこと。プランは括弧の中の仮の決め方で書いてある。spec を直す必要があれば、spec を先に直す (spec §7)。

1. **`noriba-terminal` も変わる** (spec §5.1 の表に無い): OSC 8 の「表示と行き先が同じか」を比べるには、リンクの見えている文字が要るが、今の `LinkHit` (`noriba-terminal/src/terminal/links.rs:28`) は持っていない。(仮: `LinkHit.shown: Option<String>` を足す。Task 6)
2. **`validate_link_url` の場所と返す文字列**: spec は「`WebUrl::parse` + ホスト名の長さの上限」とするが、今の関数は `noriba-gui/src/viewer/url.rs:34` にあり、入力をそのまま返す。パーサーを 1 つにすると、確認の画面と開く URL は WHATWG の直列化 (`東京` → `%E6%9D%B1%E4%BA%AC`) になる。(仮: 場所はそのまま、返すのは直列化。Task 2)
3. **`BrowserEvent` の足りない知らせ**: spec §5.2 の一覧に、答えを返すための番号 (`DownloadConfirm` / `Dialog` の `request`)、`Created` / `Unavailable` / `NavigationStarting` / `BrowserProcessExited` が無い。(仮: Task 5 の形で足す)
4. **WebUrl で表せない移動先** (`about:blank`、WebView2 / WebKit のエラーのページ): `BrowserState.url: WebUrl` には入らない。(仮: 最後の URL のまま、security = Other)
5. **「ブラウザのデータを消す」ボタンの場所と確認**: spec は「設定画面」とだけ書いている。(仮: Terminal タブの末尾の「Browser」の行。押したら「Clear browser data? You will be signed out of every site.」の確認のあとで消す。ギャラリーで見せる。Task 9 / 11)
6. **ページタイトルの整え方**: spec に規則が無い。タイトルは `view status` の出力 (ターミナルに出る) とヘッダーに出る。(仮: 制御文字と bidi 文字を除き、空白をまとめ、200 文字まで。`clean_title`)
7. **ブラウザにフォーカスがある間の noriba のコピー / 貼り付けの和音** (Windows `Ctrl+Shift+C/V`、macOS はメニュー経路): spec §5.5 は「noriba の和音は取り返す」だが、取り返したあとに何をするかが無い。(仮: Windows は取り返して何もしない (ページの `Ctrl+C/V` はそのままページに届く)。macOS の Copy / Paste のメニューは first responder に送る)
8. **macOS の Cut / Select All / Undo / Redo**: spec §5.5 はメニュー経路で送るとするが、今の Edit メニューには Copy / Paste の項目しか無い (`platform/macos/menu.rs:162-164`)。(仮: メニューの項目は足さず、`ContainerView::performKeyEquivalent:` で `cut:` / `selectAll:` / `undo:` / `redo:` を first responder に送る。Task 15)
9. **`noriba-cli open <URL>` (トップレベルの別名) と `--at`**: spec は `view open` だけを書いている。(仮: 別名も同じく URL として扱い、URL に `--at` を付けたら使い方のエラー。Task 12)
10. **表示中のページの `beforeunload`**: spec §4 は隠れているページの自動の答え (離れる) だけを書いている。(仮: 表示中なら「Leave this page?」の Leave / Stay の確認を出す)
11. **COM の後始末の順番**: spec §4.1 は `ensure_com` を共有するとだけ書いている。今は `viewer::shutdown_all` が `CoUninitialize` も行う (`platform/windows/viewer/mod.rs:358`)。(仮: `shutdown_webviews()` = ブラウザ → 文書ビューア → `release_com` の順。Task 7 / 13)
12. **決まりの文書の誤り**: `architecture.md` §7 は `DispatchOp` が `platform/windows/wnd_proc.rs` にあると書くが、実際は `platform/windows/dispatcher.rs:156`。(仮: Task 16 で正す)
13. **知らせの場所**: spec §5.4 は「#213 の死んだターミナルのヘッダー表示と同じ場所と書き方」とするが、#213 の表示はメインのターミナルのヘッダーで、ブラウザのヘッダーはビューアのカードのヘッダー。(仮: ブラウザのヘッダーの状態の文字の場所に、#213 と同じ書き方 (文字 + 操作のボタン) で出す)
14. **Markdown のリンクの見えている文字の正規化**: spec §5.1 は「正規化して入れる」とだけ書いている。(仮: `textContent` の前後の空白を除き、空白の連続を 1 つに、2,048 文字まで。空なら送らない)
15. **QA の既存の行**: spec §6.5 は `links.toml` だけを挙げるが、`viewer.toml` の 423 行目 (Markdown の http(s) は OS のブラウザへ) と 635 行目 (macOS のリンクは side effect で開く) も、経路が変わるので直す必要がある。(仮: Task 17 で直す)
16. **ファイルの大きさ**: spec §5.11 の 3 ファイルのほかに、`noriba-viewer/src/protocol.rs` (984 行)、`noriba-config/src/settings.rs` (1,019 行、すでに超えている)、`platform/windows/mod.rs` (1,640 行、すでに超えている)、`app/modal_ops.rs` (1,000 行) にも足せない。(仮: テストを分ける / 新しいファイルに置く / 確定の腕を移すコミットを先に入れる。各タスクの Files)
