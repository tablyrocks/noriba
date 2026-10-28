# Spike: NIF_GUID 付き通知領域アイコンと exe パスの結びつき (Issue #144)

**日付:** 2026-10-28
**ブランチ:** `feat/tray-status` (スパイクのコードはリポジトリ外のスクラッチパッドに置いた使い捨て)
**関連:** `docs/superpowers/specs/` tray status spec の D18、plan の Task 10
**環境:** Windows 11 Pro 10.0.26300、Rust 1.98.1、`windows =0.62.2`

---

## 目的

「`NIF_GUID` 付きで登録した通知領域アイコンは、最初に登録した exe のパスに結びつく」という通説を、この環境で実測して確かめる。spec D18 (GUID を `instance_key_for_exe` から導き、`NIM_ADD` 失敗時は GUID なしで再試行) が妥当かを判断する材料にする。

## 方法

隠しウィンドウ (STATIC クラス) を作り、`NOTIFYICONDATAW` (`uID=1`、`NIF_ICON|NIF_TIP|NIF_GUID`、固定のランダム GUID、`IDI_APPLICATION`) で `NIM_ADD` し、BOOL と `GetLastError` を表示する。N 秒保持して `NIM_DELETE` する。`--no-guid` で `NIF_GUID` を外せる。同じ release バイナリを別ディレクトリ A / B にコピーして実行した。

| シナリオ | 内容 |
| :-- | :-- |
| a | A が GUID 付きで `NIM_ADD` |
| b | A 終了後 (`NIM_DELETE` 済み)、B が同じ GUID で `NIM_ADD` |
| c | A が保持中に B が同じ GUID で `NIM_ADD` |
| d | B の後でもう一度 A が `NIM_ADD` (c の後にも実施) |
| e | 失敗した場合に B が `--no-guid` で `NIM_ADD` |

## 結果

| シナリオ | `NIM_ADD` | `GetLastError` |
| :-- | :-- | :-- |
| a | TRUE | 0 |
| b | TRUE | 0 |
| c | **FALSE** | 2147500037 (0x80004005, E_FAIL) |
| d | TRUE | 0 |
| e (A 保持中に B が `--no-guid`) | TRUE | 0 |

補足:

- c の逆順 (B が保持中に A が同じ GUID) も同じく FALSE / 0x80004005 で、B 側は TRUE だった。
- `NIM_DELETE` はすべて TRUE。A / B の入れ替えを繰り返しても b / d は毎回成功した。
- 終了時に spike プロセスは 0 個、全アイコンは `NIM_DELETE` 済み。

要点: この環境では**パスの結びつきは再現しなかった**。b でコピー先 B が、A が登録済みの GUID をそのまま使えた。失敗したのは「同じ GUID のアイコンが別プロセスで現に存在している」c だけ。

## noriba への影響

- D18 の設計 (GUID を exe パス由来にし、`NIM_ADD` 失敗時は GUID なしで再試行) は**正しい**。パス結びつきが効く別の Windows ビルドや、署名・配置条件が異なる場合でも失敗は FALSE で返るので、フォールバックが受け止める。この環境では結びつきより「GUID 重複」が実際の失敗要因だった。
- GUID が exe パス由来なので、同一パスの exe を二重起動すると c と同じ状況になる。二重起動は単一インスタンス制御の範囲だが、`NIM_ADD` 失敗 → GUID なし (`uID` のみ) で再試行する経路は実際に通る前提で作る。
- Task 10 が扱うこと: (1) `NIM_ADD` の BOOL を必ず見て、FALSE なら `NIF_GUID` を外して 1 回だけ再試行する。(2) 再試行後も FALSE なら黙って諦め、アプリ本体は動かし続ける。(3) GUID なしで追加したアイコンは、`NIM_MODIFY` / `NIM_DELETE` でも `NIF_GUID` を付けず `uID` で操作する (GUID 有無を状態として保持する)。(4) `GetLastError` は E_FAIL (0x80004005) 固定で原因の判別に使えないので、ログには出すが分岐には使わない。(5) Explorer 再起動 (`TaskbarCreated`) 後の再追加でも同じフォールバックを通す。

## 未確認

- 通説のパス結びつき自体は、この Windows ビルド (26300) では確認できなかった。別ビルドや署名済み exe での挙動は未検証。
- (b) 所有者のいないポップアップが仮想デスクトップをまたぐ挙動と、(c) macOS で隠れている間の描画は、plan の台帳の判断どおり Task 11 / 12 の後の手動確認に回す。
