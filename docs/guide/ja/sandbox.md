# サンドボックスをかけたエージェントから noriba-cli を使う

noriba のターミナルで、Claude Code、Codex CLI、Antigravity CLI などのコード生成 AI エージェントを動かしている人に向けた説明です (#440、#445、#450)。次のどちらかに当てはまるときに読んでください。

- エージェントが `noriba-cli` を実行して、権限のエラーで失敗した。`noriba-cli: hint:` で始まる行に、この文書の URL が出ていることもあります。
- エージェントにサンドボックスをかけていて、noriba のスキルを入れようとしている。

この文書は、noriba v1.0.0 より後の版を前提にしています。

サンドボックスは、エージェントが実行するコマンドに対して、ファイルの書き込みや通信を制限するしくみです。エージェントのツールがそれぞれ用意しています。noriba の機能ではありません。

## 1. 先に知っておくこと

`noriba-cli` は、エージェントが noriba の機能を使うためのコマンドです。機能には、次の 2 つが含まれます。

- `noriba-cli terminal open` は、新しいターミナルを開いて、任意のコマンドを起動します。noriba 本体はサンドボックスの外で動いているので、起動されたコマンドに**サンドボックスはかかりません**。
- `noriba-cli msg send` は、ほかのターミナルで動くエージェントに指示を送ります。送り先のエージェントがサンドボックスの外で動いていれば、その指示はサンドボックスの外で実行されます。

つまり、サンドボックスをかけたエージェントに `noriba-cli` を使わせることは、そのエージェントに、**サンドボックスの外でコマンドを実行する手段を与えることと同じ**です。noriba には、一部の機能だけを許す設定はありません。

### 1.1 使わないほうがよい場合

サンドボックスをかけている理由が次のどちらかなら、そのエージェントから `noriba-cli` を使わないでください。noriba のスキルも入れないでください。

- エージェントに、期待しない外部との通信をさせたくない。
- エージェントに、期待しないコマンドを実行させたくない。

### 1.2 使う場合に残る保護

リスクを受け入れて `noriba-cli` を使う場合、サンドボックスを有効にしたままでも、防げるのはエージェントのうっかりした失敗だけになります。

- 間違って実行されたコマンド (たとえば、作業フォルダーの外のファイルを消すコマンド) は、引き続きサンドボックスの中で制限されます。
- 悪意のある指示に操られたエージェントは、`noriba-cli terminal open` を使ってサンドボックスの外でコマンドを起動できるので、止められません。悪意のある指示は、エージェントが読み込んだファイルやウェブページの文章に仕込まれることがあります。

## 2. 選べる方法

方法は 3 つあります。どの方法が使えるかは、エージェントと OS によって違います。

| 方法 | 内容 | サンドボックスによる保護 |
| :- | :- | :- |
| サンドボックスなしで動かす | エージェントのサンドボックスを無効にする | 残らない |
| IPC エンドポイントだけを許す | サンドボックスは有効のまま、noriba 本体への接続だけを設定で許す | うっかりした失敗に対してだけ残る |
| `noriba-cli` をサンドボックスの外で実行する | サンドボックスは有効のまま、`noriba-cli` だけを、確認への承認か許可の規則によってサンドボックスの外で実行する | うっかりした失敗に対してだけ残る |

IPC エンドポイントは、noriba 本体が `noriba-cli` からの接続を待ち受けている場所です。macOS では Unix ソケット、Windows では名前付きパイプです。

| エージェント | サンドボックスが `noriba-cli` を止める場合 | サンドボックスなしで動かす | IPC エンドポイントだけを許す | `noriba-cli` をサンドボックスの外で実行する |
| :- | :- | :- | :- | :- |
| Claude Code | macOS と WSL で、利用者がサンドボックスを有効にしたとき。Windows では、サンドボックスが働かない | 使える (既定) | macOS だけ | 使える |
| Codex CLI | macOS と WSL では、何も設定しなくても止まる。Windows のふつうのセッションでは止まらなかった | 使える | macOS だけ (設定が多い) | 使える。規則を保存すれば、確認なしで実行される。承認の方針が `on-request` なら、確認の画面で承認すると実行される |
| Antigravity CLI | macOS、Windows、WSL で、サンドボックスを有効にしたときと auto モードのとき | 使える | 設定がない | 使える |

「noriba-cli をサンドボックスの外で実行する」方法は、エージェントが 1 回目の失敗のあとに「サンドボックスの外でもう一度実行する」ことで成り立ちます。エージェントに「1 回だけ実行して」と頼むと、再実行をしないまま失敗で終わることがあります。Claude Code の「サンドボックスの対象から外す」と、Codex CLI の「規則を保存する」は、`noriba-cli` を最初からサンドボックスの外で実行するので、頼み方に左右されません。

## 3. IPC エンドポイントのあるフォルダーを調べる (macOS)

「IPC エンドポイントだけを許す」方法では、IPC エンドポイントのあるフォルダーを設定に書きます。noriba のターミナルで、次のコマンドを実行してください。

```sh
dirname "$NORIBA_IPC"
```

- 表示されるのは、利用者ごとの一時フォルダーです。`/var/folders/` で始まり、`/T` で終わります。
- ソケットのファイル名は noriba を起動するたびに変わるので、設定にはファイルではなくフォルダーを書きます。
- フォルダーを許すと、同じフォルダーにあるほかのアプリのソケットにも、エージェントのコマンドが接続できるようになります。
- Windows では、このコマンドは `\\.\pipe` と表示します。IPC エンドポイントが名前付きパイプだからです。Windows と WSL では、この方法を使えないので、この節の手順は要りません。

## 4. Claude Code

Claude Code のサンドボックスは、利用者が有効にするまで無効です。無効のままなら、`noriba-cli` はそのまま使えます (「サンドボックスなしで動かす」方法に当たります)。Windows では、Claude Code のサンドボックスは働かないので、対応は要りません。

以下は、macOS でサンドボックスを有効にしている場合の手順です。WSL は [7. WSL で使う場合](#7-wsl-で使う場合) を見てください。設定は、`~/.claude/settings.json` か、プロジェクトの `.claude/settings.local.json` に書きます。

### 4.1 IPC エンドポイントだけを許す

`sandbox.network.allowUnixSockets` に、[3.](#3-ipc-エンドポイントのあるフォルダーを調べる-macos) で調べたフォルダーを書きます。

```json
{
  "sandbox": {
    "enabled": true,
    "network": {
      "allowUnixSockets": ["/var/folders/xx/xxxxxxxx/T"]
    }
  }
}
```

- この設定だけで、`noriba-cli` はサンドボックスの中から noriba に届きます。外部への通信は閉じたままです。
- サンドボックスの外での再実行を禁止する設定 (`sandbox.allowUnsandboxedCommands` を `false`) にしている場合、使える方法は、この方法と、[4.2](#42-noriba-cli-をサンドボックスの外で実行する) の「サンドボックスの対象から外す」です。

### 4.2 noriba-cli をサンドボックスの外で実行する

やり方は 3 つあります。

| やり方 | 設定 | 動き |
| :- | :- | :- |
| 確認のたびに承認する | なし | `noriba-cli` はまずサンドボックスの中で実行されて失敗する。エージェントがサンドボックスの外での再実行を求め、「Bash command · unsandboxed」という見出しの確認が出る。承認するとサンドボックスの外で実行される |
| 許可の規則を足す | `permissions.allow` に `Bash(noriba-cli msg *)` のような規則を書く | 1 回目はサンドボックスの中で失敗し、サンドボックスの外での再実行が確認なしで通る |
| サンドボックスの対象から外す | `sandbox.excludedCommands` に `noriba-cli *` を書く | `noriba-cli` は最初からサンドボックスの外で実行される |

- 権限モードが auto のときは、サンドボックスの外での再実行を分類器が判断します。
- `sandbox.excludedCommands` に `noriba-cli` とだけ書いても効きません。`noriba-cli *` と書いてください。
- 許可の規則を `Bash(noriba-cli *)` のように広く書くと、`noriba-cli terminal open` も確認なしでサンドボックスの外で実行されます。
- 1 回目 (サンドボックスの中) の確認には、「Yes, and don't ask again for: noriba-cli msg \*」という選択肢があります。これを選ぶと、許可の規則を足したのと同じことになります。

### 4.3 noriba のスキルを使っている場合

noriba のスキルは、冒頭の `allowed-tools` に `noriba-cli` のコマンドを書いています。Claude Code では、スキルが読み込まれると、これが許可の規則として働きます。

- 利用者に出る確認は、「このスキルを使ってよいか」の 1 回だけです。
- そのあと `noriba-cli` は、サンドボックスの中で失敗し、確認なしでサンドボックスの外で再実行されます。サンドボックスの外に出るという表示は出ません。
- つまり、Claude Code に noriba のスキルを入れることは、[4.2](#42-noriba-cli-をサンドボックスの外で実行する) の「許可の規則を足す」を選ぶことと同じです。

## 5. Codex CLI

Codex CLI は、macOS では、何も設定しなくてもコマンドをサンドボックスの中で実行します。Windows のふつうのセッションでは、`noriba-cli` の接続は止められませんでした。

以下は、macOS の場合の手順です。WSL は [7. WSL で使う場合](#7-wsl-で使う場合) を見てください。

### 5.1 サンドボックスなしで動かす

`--sandbox danger-full-access` を付けて起動するか、設定ファイル (`~/.codex/config.toml`) の `sandbox_mode` を `danger-full-access` にします。ファイルと通信の制限は、すべてなくなります。承認のしくみは、別の設定として残ります。

### 5.2 IPC エンドポイントだけを許す

権限プロファイルを作り、既定のプロファイルとして選びます。権限プロファイルは、Codex の公式文書でベータとされている機能です。`<フォルダー>` には、[3.](#3-ipc-エンドポイントのあるフォルダーを調べる-macos) で調べたフォルダーを書きます。

設定ファイルに書く場合は、次のようになります。プロジェクトの `.codex/config.toml` は、信頼済みにしたプロジェクトでだけ読み込まれます。

```toml
default_permissions = "noriba"

[permissions.noriba]
extends = ":workspace"

[permissions.noriba.network]
enabled = true

[permissions.noriba.network.unix_sockets]
"<フォルダー>" = "allow"

[features]
network_proxy = true
```

起動のときに渡す場合は、次のようになります。

```sh
codex \
  -c 'default_permissions="noriba"' \
  -c 'permissions.noriba.extends=":workspace"' \
  -c 'permissions.noriba.network.enabled=true' \
  -c 'permissions.noriba.network.unix_sockets={"<フォルダー>"="allow"}' \
  -c 'features.network_proxy=true'
```

- 5 つの指定は、すべて必要です。`network.enabled` と `features.network_proxy` がないと、ソケットの許可は効きません。
- この設定で、`noriba-cli` はサンドボックスの中から noriba に届きます。外部への通信は、プロキシが止めます。
- `--sandbox` を一緒に指定しないでください。権限プロファイルが、警告なしで無視されます。
- プロファイルの名前 (例では `noriba`) は、自由に決められます。

### 5.3 noriba-cli をサンドボックスの外で実行する

やり方は 3 つあります。

| やり方 | 設定 | 動き |
| :- | :- | :- |
| 規則を保存する | `~/.codex/rules/default.rules` に、`noriba-cli` のコマンドを許す規則を書く | 規則に当てはまるコマンドは、最初からサンドボックスの外で、確認なしで実行される。エージェントがサンドボックスの外での実行を申請する必要はない |
| 確認のたびに承認する | 承認の方針を `on-request` にして起動する (`-a on-request`) | エージェントがサンドボックスの外での実行を申請すると、確認の画面が出る。承認するとサンドボックスの外で実行される |
| 自動の審査に任せる | `approvals_reviewer = "auto_review"` | エージェントがサンドボックスの外での実行を申請すれば、審査役が判断し、承認されるとサンドボックスの外で実行される |

規則は、次のように書きます。この例は、`noriba-cli msg` で始まるコマンドを許します。

```python
prefix_rule(pattern=["noriba-cli", "msg"], decision="allow")
```

規則がコマンドに当てはまるかどうかは、次のコマンドで確かめられます。コマンドは実行されません。当てはまると、出力に `"decision":"allow"` が含まれます。

```sh
codex execpolicy check -r ~/.codex/rules/default.rules -- noriba-cli msg status
```

- 規則を保存すると、当てはまる `noriba-cli` のコマンドは、確認の画面も、サンドボックスの外で実行されるという表示もなしに実行されます。[1.](#1-先に知っておくこと) のリスクを、確認なしで受け入れることになります。
- 規則は、対話のセッションでも、`codex exec` でも効きました。
- 規則の範囲は、書いた語の並びで決まります。`["noriba-cli", "msg"]` は、`msg send` や `msg join` を含む、`msg` のすべての操作を許します。`["noriba-cli", "msg", "status"]` のように語を足すと、範囲を狭められます。`["noriba-cli"]` と書くと、`noriba-cli terminal open` も確認なしでサンドボックスの外で実行されます。
- 確認の画面の 2 番目の選択肢「Yes, and don't ask again for commands that start with ...」を選ぶと、Codex が同じファイルに規則を書きます。範囲は、選択肢に表示されている語の並びです (`noriba-cli msg status` を承認したときは、その 3 語でした)。
- 設定ファイルに承認の方針を書かずに、フラグなしで起動した対話のセッション (`/status` の Permissions が `Workspace (granular)`) では、規則がないと、サンドボックスの外での実行の申請は、確認の画面なしで自動で拒否されました。確認に答える形で使うには、`-a on-request` を付けて起動します (`/status` の Permissions は `Workspace (Ask for approval)` になります)。保存した規則は、どちらのセッションでも効きました。
- 「確認のたびに承認する」と「自動の審査に任せる」では、エージェントが自分からサンドボックスの外での実行を申請するとは限りません。「サンドボックスに止められたら、サンドボックスの外での実行を申請して」と頼むと申請しました。頼まなかったときは、失敗のまま終わりました。
- サンドボックスを有効にしたまま、頼み方に左右されずに使いたい場合は、「規則を保存する」やり方か、[5.2](#52-ipc-エンドポイントだけを許す) の方法を使ってください。

## 6. Antigravity CLI

Antigravity CLI のサンドボックスは、`enableTerminalSandbox` を `true` にしたとき、`--sandbox` を付けて起動したとき、auto モードで動かしたときに働きます。macOS でも Windows でも、`noriba-cli` の接続は止められます。

Antigravity CLI には、IPC エンドポイントだけを許す設定がありません。使える方法は、「サンドボックスなしで動かす」か、「noriba-cli をサンドボックスの外で実行する」です。WSL は [7. WSL で使う場合](#7-wsl-で使う場合) を見てください。

### 6.1 サンドボックスなしで動かす

設定ファイル (`~/.gemini/antigravity-cli/settings.json`) の `enableTerminalSandbox` を `false` にし、auto モードを使わないようにします。auto モードは、サンドボックスを自動で有効にします。

### 6.2 noriba-cli をサンドボックスの外で実行する

| やり方 | 設定 | 動き |
| :- | :- | :- |
| 確認のたびに承認する | なし | `noriba-cli` はまずサンドボックスの中で実行されて失敗する。エージェントがサンドボックスの外での再実行を求め、確認が出る。承認するとサンドボックスの外で実行される |
| 許可の規則を足す | 設定ファイルの `permissions.allow` に規則を書く | 1 回目はサンドボックスの中で失敗し、サンドボックスの外での再実行が確認なしで通る |

許可の規則は、次のように書きます。1 つ目はコマンドの行全体が一致したときに効き、2 つ目は `regex:` を付けた正規表現で、`noriba-cli msg` で始まるコマンドをまとめて許します。

```json
{
  "permissions": {
    "allow": [
      "command(noriba-cli msg status)",
      "command(regex:^noriba-cli msg .*)"
    ]
  }
}
```

- サンドボックスの外での再実行の確認は、最初の確認と同じ文面です。サンドボックスの外で実行されるという表示は出ません。同じコマンドの確認が 2 回目に出たら、それはサンドボックスの外での実行の確認です。
- 確認の画面の「常に許可」は、対象の範囲を確かめてから選んでください。範囲は「`noriba-cli` で始まるコマンド」と表示され、`noriba-cli terminal open` も含まれます。
- `regex:` を付けない規則は、行全体が一致したときだけ効きます。`noriba-cli` の操作ごとに規則を書くか、`regex:` を使ってください。
- auto モードでは、サンドボックスの外での再実行を審査役のエージェントが判断します。

## 7. WSL で使う場合

Windows の noriba で WSL のターミナルを開き、その中でエージェントを動かしている場合の説明です。WSL では、エージェントのサンドボックスは Linux のしくみで働きます。使える方法が、macOS や Windows の場合とは違います。

### 7.1 WSL で使える方法

- WSL の中の `noriba-cli` は、Windows の `noriba-cli.exe` を起動するシェルスクリプトです。
- サンドボックスが働いていると、Windows のプログラムを起動できません。`noriba-cli` は、noriba 本体に接続する前に失敗します。
- そのため、「IPC エンドポイントだけを許す」方法は、WSL では使えません。使えるのは、「サンドボックスなしで動かす」方法と、「noriba-cli をサンドボックスの外で実行する」方法です。

### 7.2 Claude Code (WSL)

- WSL でサンドボックスを働かせるには、`bwrap` と `socat` が必要です。`socat` がないと、`sandbox.enabled` を `true` にしても、警告が出て、コマンドはサンドボックスなしで実行されます。このとき `noriba-cli` は動きますが、サンドボックスによる保護はありません。
- サンドボックスの外で実行する (対象から外す): `sandbox.excludedCommands` に `noriba-cli *` を書くと、`noriba-cli` は最初からサンドボックスの外で実行されます。
- サンドボックスの外で実行する (許可の規則を足す): `permissions.allow` に `Bash(noriba-cli msg *)` のような許可の規則を書くと、1 回目はサンドボックスの中で失敗し、サンドボックスの外での再実行が確認なしで通ります。規則を広く書いたときの注意は、[4.2](#42-noriba-cli-をサンドボックスの外で実行する) と同じです。
- サンドボックスの外で実行する (確認のたびに承認する): 規則を書かない場合は、macOS と同じ「Bash command · unsandboxed」の確認が出ます。
- `sandbox.network.allowUnixSockets` は、WSL では効果がありません。

### 7.3 Codex CLI (WSL)

- サンドボックスなしで動かす: `sandbox_mode` を `danger-full-access` にすると、`noriba-cli` を使えます。
- サンドボックスの外で実行する: [5.3](#53-noriba-cli-をサンドボックスの外で実行する) の 3 つのやり方 (規則を保存する、確認のたびに承認する、自動の審査に任せる) は、WSL でも macOS と同じ結果でした。規則の書き方と注意も同じです。
- WSL では「IPC エンドポイントだけを許す」方法を使えないので、頼み方に左右されずに使えるのは、「サンドボックスなしで動かす」方法と、「規則を保存する」やり方です。
- 権限プロファイルで `/run/WSL` を許しても、ネットワークを有効にしても、効果はありません。

### 7.4 Antigravity CLI (WSL)

- サンドボックスなしで動かす: `noriba-cli` をそのまま使えます。
- サンドボックスの外で実行する: 確認への承認でも、許可の規則 ([6.2](#62-noriba-cli-をサンドボックスの外で実行する) と同じ書き方) でも、1 回目はサンドボックスの中で失敗し、サンドボックスの外での再実行が通りました。エージェントがサンドボックスの外で再実行しないこともありました。

### 7.5 WSL でうまくいかないとき

| 表示や症状 | 考えられる原因 |
| :- | :- |
| `UtilBindVsockAnyPort:317: socket failed 1` や `UtilConnectUnix:552: connect failed 2` を含む、`WSL` で始まるエラー | サンドボックスが、Windows のプログラムの起動を止めている。このあとに `noriba-cli: hint:` の行が続く |
| `Sandbox disabled` と `socat not installed` を含む警告 (Claude Code) | サンドボックスが働いていない。コマンドは制限なしで実行されている |
| `noriba-cli: command not found` (Antigravity CLI、サンドボックスあり) | シェルスクリプトのあるフォルダーが、サンドボックスの中から見えていない。サンドボックスの外での再実行では見つかる |
| コマンドが終わらない (Antigravity CLI) | noriba が v1.0.0 以前の版である (#442)。noriba を更新する |

## 8. noriba のスキルを使う場合

noriba のスキル (`noriba-messaging`、`noriba-terminal`、`noriba-viewer`、`noriba-list`、`noriba-guided-tour`、`noriba-subagent-driven-development`) は、すべて `noriba-cli` を呼びます。そのため、スキルは、[1.](#1-先に知っておくこと) のリスクを受け入れている場合にだけ使えます。

- サンドボックスをかけたエージェントでスキルを使うには、[2. 選べる方法](#2-選べる方法) の 3 つの方法のどれかが必要です。
- Claude Code では、スキルを入れると、「noriba-cli をサンドボックスの外で実行する」方法の「許可の規則を足す」を選んだことになります ([4.3](#43-noriba-のスキルを使っている場合))。
- Codex CLI と Antigravity CLI は、スキルの `allowed-tools` を許可として扱いませんでした。スキルを入れても、承認の動きは変わりません。Codex CLI で確認なしにしたい場合は、規則を保存します ([5.3](#53-noriba-cli-をサンドボックスの外で実行する))。
- `noriba-terminal` と `noriba-subagent-driven-development` は、`noriba-cli terminal open` を使います。エージェントは、新しいターミナルで別のエージェントやコマンドを起動します。

## 9. うまくいかないとき

| 表示や症状 | 考えられる原因 |
| :- | :- |
| `noriba-cli: hint: a sandbox may be keeping noriba-cli from reaching noriba ...` | 権限のエラーで noriba に届かなかったとき (WSL では、Windows のプログラムを起動できなかったとき) に、`noriba-cli` が足す行。サンドボックスが理由かもしれない、という意味で、確実ではない (WSL では、interop を無効にしているなど、ほかの理由で Windows のプログラムを起動できないときにも出る)。1 つ前の行のエラーを、この表で探す |
| `Operation not permitted (os error 1)` (macOS) | サンドボックスが、Unix ソケットへの接続を止めている |
| 「アクセスが拒否されました (os error 5)」(Windows) | サンドボックスの中のコマンドが、名前付きパイプに接続できない |
| `Command denied by sandbox` (Codex CLI) | 上と同じ。Codex がエラーの文を差し替えている |
| サンドボックスの外での実行の申請が、確認の画面なしで拒否される (Codex CLI)。エラーの文に `sandbox_approval: false` が含まれる | セッションの承認の方針が、申請を受け付けていない。`-a on-request` を付けて起動するか、規則を保存する ([5.3](#53-noriba-cli-をサンドボックスの外で実行する)) |
| `noriba-cli: unknown terminal` (Codex CLI、フラグなしで起動した対話のセッション) | サンドボックスとは関係がない。Codex の常駐プロセス (`/status` に `Server: Local background server` と表示される) が、以前に別のターミナルで起動されたままになっていて、そのターミナルの `NORIBA_TERMINAL_ID` を持ち続けている。`-c` の指定を付けて起動したセッションは常駐プロセスを使わず、この症状は出なかった |
| `run this inside a noriba terminal` | サンドボックスとは関係がない。エージェントが noriba のターミナルの中で動いていない |
| Antigravity CLI を人が操作せずに実行したとき、コマンドが実行されずに終わる | 承認が必要な操作が、自動で拒否されている。終了コードは 0 のまま |
| Codex CLI に権限プロファイルを足したのに失敗する | `--sandbox` を一緒に指定していて、権限プロファイルが無視されている |
| 「noriba-cli をサンドボックスの外で実行する」方法にしたのに、失敗のまま終わる | エージェントがサンドボックスの外での再実行をしていない。「失敗したらサンドボックスの外で再実行して」と頼む |

## 10. 確かめた環境と、確かめていないこと

この文書の手順は、2026-12-25 から 2026-12-28 に、次の版で確かめました。エージェントのツールは更新が速いので、新しい版では設定の名前や動きが変わっている可能性があります。

- Claude Code 2.1.358、Codex CLI 0.180.0、Antigravity CLI 1.6.4
- macOS 27.0.1 (noriba v0.14.0)、Windows 11 (noriba v1.0.0)、Windows 11 の WSL2 の Ubuntu 24.04 (noriba v1.0.0)
- それぞれ 1 台の PC で、多くは 1 回ずつの実行です。

確かめていないことは、次のとおりです。

- 設定を、利用者ごとの設定ファイル (`~/.claude/settings.json`、`~/.codex/config.toml`、`~/.gemini/antigravity-cli/settings.json`) に書いた形。確かめたのは、プロジェクトの設定ファイルに書いた形と、起動のときに渡した形です。Codex CLI の規則のファイル (`~/.codex/rules/default.rules`) は、利用者ごとのファイルで確かめました。
- Codex CLI の Windows 用のサンドボックスを有効にした場合。確かめたのは、機能フラグが既定の状態の PC です。
- Codex CLI の規則が、`noriba-cli` を絶対パスで書いたコマンドや、前に `env` を付けたコマンドにも当てはまるか。確かめたのは、`noriba-cli` と名前だけで書いたコマンドです。
- Codex CLI の常駐プロセスが古いターミナルの `NORIBA_TERMINAL_ID` を持ち続けている状態を、確実に直す手順。
- Windows の Codex CLI に規則を保存した場合。
- WSL ではない Linux。
- WSL の Antigravity CLI を、v1.0.0 より後の版をインストールした状態で使った場合。確かめたのは、v1.0.0 に、あとの版で変わる `noriba-cli` のファイルのコピーを組み合わせた状態です。
- macOS と Windows の Codex CLI と Antigravity CLI が、スキルの `allowed-tools` をどう扱うか。確かめたのは WSL です。
