# noriba 設計書: Antigravity CLI の OSC 7501 ステータス連携環境変数の自動注入 (Issue #114)

- **日付:** 2026-11-04
- **状態:** 洋一郎さん承認待ち (Draft for Review)
- **Issue:** [#114 Windows: automatically set AGY_CLI_OSC7501 env var for Antigravity CLI status support](https://github.com/tablyrocks/noriba/issues/114)
- **前提・関連文書:**
  - OSC 7501 (v0.5.21): [`2026-10-24-noriba-issue112-osc7501-program-status-design.md`](2026-10-24-noriba-issue112-osc7501-program-status-design.md)
  - ファイルビューアとセッション環境変数 (v0.5.0): [`2026-10-06-noriba-v0.5.0-file-viewer-design.md`](2026-10-06-noriba-v0.5.0-file-viewer-design.md) §6.2
  - QA マニフェスト: `docs/qa/viewer.toml` (`VIEW-013`)

---

## 1. 目的と背景

### 1.1 背景
noriba は v0.5.21 (Issue #112) にて Mitchell Hashimoto 氏策定の **OSC 7501 (Program Status Protocol)** をサポートした。これにより、Antigravity CLI (`agy`) や Claude Code (`claude`) などの対話型 AI コーディングエージェントが、思考中 (`working`)、ツール承認待ち (`blocked:permission`)、質問待ち (`blocked:question`)、完了 (`done`)、エラー (`error`) などの状態や詳細メッセージ（`msg=`）をリアルタイムにターミナルへ通知できるようになった。

Claude Code や Antigravity CLI は起動時にターミナルへ機能確認クエリ `ESC ] 7501 ; ? BEL` (`\x1b]7501;?\x07`) を送信し、ターミナルからの応答をもって OSC 7501 を有効化する。
しかし Windows においては以下の問題が存在する:
1. Windows の標準 ConPTY やインボックス `conhost.exe` の動作、あるいはエージェント起動時の初期化タイミングによって、クエリ応答がエージェント側に届かない、あるいはハンドラ初期化前に脱落することがある（`terminal-vt.toml` の `tests_windows` でも触れられている通り、インボックス conhost は OSC 応答をドロップする振る舞いがある）。
2. Antigravity CLI (`agy`) には、この問題に対処するため「OSC 7501 をサポートしているがプローブに応答しないターミナル向け」に、環境変数 **`AGY_CLI_OSC7501=on`** が用意されている。
3. この環境変数が存在すると、`agy` は起動時のプローブ応答成否にかかわらず、初手から確実に OSC 7501 シーケンスを送出する。

### 1.2 現状の課題
現在、洋一郎さんが noriba 上で PowerShell 7 を起動して Antigravity CLI を利用する際、セッションごとに手動で `$env:AGY_CLI_OSC7501="on"` を実行する必要があり、日常の開発作業において大きなストレスとなっている。

noriba は自身が起動するシェルに対して、すでに `NORIBA_TERMINAL_ID` や `NORIBA_IPC`、`PATH` などのセッション環境変数を透過的に注入している（`crates/noriba-gui/src/viewer/session_env.rs`）。noriba 自体が OSC 7501 を完全サポートしているターミナルであるため、この環境変数もセッション起動時に自動注入するのが最も自然かつ堅牢である。

---

## 2. ゴールと非ゴール

### 2.1 ゴール
1. **ゼロコンフィグでの即時有効化**:
   noriba が起動するすべてのシェルセッション（PowerShell 5、PowerShell 7、WSL、LoginShell）において、ユーザーが何も設定しなくても自動的に `AGY_CLI_OSC7501=on` が設定されていること。
2. **WSL との透過的な連携**:
   Windows 上から WSL セッションを起動した場合でも、`WSLENV` 経由で Linux 側の `agy` に `AGY_CLI_OSC7501` が引き継がれること。
3. **ユーザー明示設定の尊重**:
   もし起動前の環境や `spec.env` にすでに `AGY_CLI_OSC7501` が存在している場合（例: 明示的に `off` や特定オプションが設定されている場合）、それを上書きしないこと。
4. **クロスプラットフォーム整合性**:
   Windows だけでなく macOS 環境でも同一のルールが適用され、プラットフォーム間で不整合が生じないこと。

### 2.2 非ゴール
- 任意の環境変数を `noriba.toml` から自由に設定する汎用設定システム（これは別途必要になった段階で検討する）。
- `AGY_CLI_OSC7501_MESSAGES` 等の補助フラグの自動設定（これらは詳細表示を制御するユーザー嗜好フラグであるため、デフォルト値はエージェント側の初期値に委ねる）。

---

## 3. 決定事項

| # | 論点 | 決定内容 | 理由 |
|---|---|---|---|
| **D1** | **注入場所** | `crates/noriba-gui/src/viewer/session_env.rs` の `apply_session_env` | `NORIBA_TERMINAL_ID` や `NORIBA_IPC` と同じ場所で一元管理するのが最もクリーンで保守性が高いため。 |
| **D2** | **注入条件** | `spec.env` にキー `AGY_CLI_OSC7501` がまだ存在しない場合のみ `"on"` を push する | ユーザーや親プロセスが明示的に `off` など別の値を意図して設定していた場合にそれを破壊しないため。 |
| **D3** | **WSLENV への登録** | `is_wsl == true` のとき、`entries` 配列に `"AGY_CLI_OSC7501"` を追加 | Windows 上の noriba から WSL ディストロを立ち上げて `agy` を動かす場合でも、Linux 側で有効化されるようにするため。 |
| **D4** | **対象 OS** | Windows および macOS の両方 | noriba は両 OS で動作し、両 OS とも OSC 7501 をサポートしているため、OS 差異を作らず共通で提供する。 |

---

## 4. 詳細設計

### 4.1 セッション環境構築 (`apply_session_env`) の変更

`crates/noriba-gui/src/viewer/session_env.rs`:

```rust
pub fn apply_session_env(
    spec: &mut PtySpec,
    tid: TerminalId,
    base: &SessionEnvBase,
    is_wsl: bool,
    current_path: Option<&OsStr>,
    current_wslenv: Option<&OsStr>,
) {
    spec.env
        .push(("NORIBA_TERMINAL_ID".into(), tid.into_uuid().to_string()));
    spec.env
        .push(("NORIBA_IPC".into(), base.ipc_endpoint.clone()));

    // Issue #114: noriba natively supports OSC 7501 (Program Status Protocol).
    // Automatically set AGY_CLI_OSC7501=on so Antigravity CLI deterministically
    // emits status updates without waiting for or depending on probe responses.
    if !spec.env.iter().any(|(k, _)| k == "AGY_CLI_OSC7501") {
        spec.env.push(("AGY_CLI_OSC7501".into(), "on".into()));
    }

    if let Some(dir) = &base.exe_dir {
        // ... (PATH handling unchanged) ...
    }

    if is_wsl {
        let cli = base.exe_dir.as_ref().map(|d| d.join("noriba-cli.exe"));
        if let Some(cli) = &cli {
            spec.env
                .push(("NORIBA_CLI".into(), cli.to_string_lossy().into_owned()));
        }
        let mut parts: Vec<String> = current_wslenv
            // ...
            .unwrap_or_default();
        let entries = ["NORIBA_TERMINAL_ID", "NORIBA_IPC", "AGY_CLI_OSC7501"]
            .into_iter()
            .chain(cli.is_some().then_some("NORIBA_CLI/p"));
        for entry in entries {
            let name = entry.split('/').next();
            if !parts.iter().any(|p| p.split('/').next() == name) {
                parts.push(entry.to_string());
            }
        }
        spec.env.push(("WSLENV".into(), parts.join(":")));
    }
}
```

### 4.2 ライフサイクルへの影響
- `first_run_launch`: `apply_for_shell` 経由で付与。
- `pty_spec_for` (セッション復元 / 通常起動): `apply_for_shell` 経由で付与。
- `reconnect_launch_spec` (再接続): `apply_for_shell` 経由で付与。
- 既存のすべてのシェル起動経路ですでに `apply_for_shell` が呼ばれているため、漏れなく全セッションへ適用される。

---

## 5. QA マニフェスト更新とテスト計画

### 5.1 QA マニフェスト (`docs/qa/viewer.toml`)
`VIEW-013` の項目定義に、`AGY_CLI_OSC7501` の自動付与および `WSLENV` への追加を反映する。

### 5.2 自動テスト
1. **単体テスト (`crates/noriba-gui/src/viewer/session_env.rs`)**:
   - `agy_cli_osc7501_is_set_to_on_by_default`: デフォルトで `AGY_CLI_OSC7501=on` が設定されることの検証。
   - `agy_cli_osc7501_preserves_existing_value`: `spec.env` に既に値がある場合、上書きされないことの検証。
   - `wsl_sessions_extend_wslenv_with_agy_cli_osc7501`: `WSLENV` に `"AGY_CLI_OSC7501"` が含まれることの検証。
2. **結合テスト (`crates/noriba-gui/tests/viewer_session_env.rs`)**:
   - `spawned_terminals_get_their_own_id_in_the_env`: `AGY_CLI_OSC7501=on` が含まれていることのアサーションを追加。
   - `reconnect_keeps_the_same_terminal_id`: `AGY_CLI_OSC7501=on` が含まれていることのアサーションを追加。
   - `restored_and_first_run_terminals_get_env`: 復元・初回セッション両方で `AGY_CLI_OSC7501=on` が含まれていることのアサーションを追加。
