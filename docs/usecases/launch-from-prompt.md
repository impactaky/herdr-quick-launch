# 思いついた作業をすぐ agent に渡す

- 誰が: 開発者
- 目的: 今見ている作業から離れずに、思いついた作業を呼び出し元または設定した起点ディレクトリで agent に始めさせる。workspace の作成、agent の起動、prompt の送信を手で行わなくて済む
- 始まり: 開発者が Herdr の中で Quick Launch の shortcut を押す

## 基本シナリオ

1. 開発者が Quick Launch の shortcut を押す。
2. システムが今の画面の上に popup を開く。prompt 欄に cursor があり、agent・model・effort は前回の選択、入れ先は「新規 workspace」が選ばれている。
3. 開発者が prompt を書いて Enter を押す。
4. システムが popup を閉じ、起点ディレクトリを cwd とする新しい workspace を、`Quick Launch` の label で作る。
5. システムがその workspace で、選んだ agent を選んだ model・effort で起動し、入力を待つ状態になったら prompt を送る。
6. 開発者は元の pane に居たまま、sidebar で新しい agent が働き始めたのを見る。

## extension

- **既存の workspace に入れる**: 手順 3 で分かれる。下に手順を書く。目的に届く。
- **agent・model・effort を変える**: 手順 3 の前に pull down で選び直す。model と effort の候補は agent ごとに変わる。手順 3 に戻る。目的に届く。
- **入れ先を提案してもらう**: 手順 3 の前に、提案のボタンを押す。下に手順を書く。手順 3 に戻る。目的に届く。
- **やめる**: 手順 3 で Esc を押す。何も作らずに popup を閉じる。目的に届かない（意図どおり）。
- **空の prompt**: 手順 3 で prompt が空のまま Enter を押す。何も起動せず、popup に留まる。手順 3 に戻る。
- **起動に失敗する**: 手順 5 で agent が一定時間内に入力待ちにならない。prompt は送らず、Herdr の通知で失敗した段階を知らせる。作った workspace は残す。目的に届かない。

### 既存の workspace に入れる

手順 3 で分かれ、手順 6 に戻る。目的に届く。

1. 開発者が入れ先の pull down で既存の workspace を選び、Enter を押す。
2. システムがその workspace に起点ディレクトリを cwd とする `Quick Launch` の tab を作り、手順 5 と同じように agent を起動して prompt を送る。

### 入れ先を提案してもらう

手順 3 の前に分かれ、手順 3 に戻る。目的に届く。

1. 開発者が prompt を書いてから、提案のボタンを押す（マウスか key）。
2. システムが「判定中…」と出し、prompt の全文と、既存の workspace の一覧（label、repo 名、中の agent の公開タイトル）を Jev に送って、どの workspace で続けるのが適切かを選ばせる。
3. 一番の候補の確からしさが閾値以上なら、システムがその workspace を入れ先の欄に選び、確からしさを添える（例: `auto 96%`）。閾値未満なら入れ先を変えず、「提案なし（最大 41% wD）」のように出す。
4. 開発者が結果を見て、Enter で起動するか、入れ先を選び直す。

- **判定に失敗する**: 手順 2 で key を取れない、または Jev が失敗・時間切れになる。入れ先を変えず、理由を一行出す。手順 3（基本シナリオ）に戻る。
- **判定中に Enter を押す**: 判定を待たずに、その時の入れ先で起動する。届いた判定は捨てる。

## 出力の例

popup（大きさ・配置・key は例）:

```
Quick Launch
  Prompt: 調査結果を記事にまとめて▏

  Agent  [claude ▼]
  Model  [opus ▼]
  Effort [high ▼]
  入れ先 [調査作業 ▼] auto 96%  [Suggest]
           ├ 新規 workspace
           ├ 既存の作業
           └ 調査作業

  [ Launch ]  [ Cancel ]
  Enter: 決定  Ctrl+G: 提案  Ctrl+J: 改行  Tab: 次へ  Esc: 取消
```

起動後の sidebar（例。focus は元の workspace のまま）:

```
▸ 設定した起点ディレクトリ       ← 今居る
  調査作業
  Quick Launch                  ● claude  working
```

## 制約

- 事前条件: Herdr の中に居る。起点ディレクトリが存在する。選んだ agent の CLI が入っている。
- 事後条件: 新しい workspace か tab が 1 つ増え、その中の agent が prompt を受け取って working になっている。focus は元の pane のまま。
- 未確認の前提: popup の中の TUI で、ssh 越しの日本語 IME 入力が崩れずに扱えること。全角の崩れが文字幅の数え方の違いで起きていること（Herdr と同じ `unicode-width` で直るか）。Enter と改行の key を区別できること（仮に Ctrl+J を改行にする）。popup を閉じた後も、新しい session に切り離した裏の処理は続く（`cargo test --test runtime` で検査）。
- 合意: 合意した前提は [一覧](README.md#合意した前提) を参照（2026-10-25）。前回の選択を既定値にし、起動の失敗は通知で知らせる。

## test case

| 通るシナリオ | 確かめること | 実行するもの |
|---|---|---|
| 基本シナリオ | prompt「README の誤字を探して」、claude / opus / high、新規。`herdr workspace list` に label が `Quick Launch` の workspace が 1 つ増え、cwd は起点ディレクトリ。`herdr agent list` でその agent が claude で working または done。focus された workspace は押す前と同じ | 実 Herdr で手動検査（`cargo test` では fake Host / CLI で検査） |
| 基本シナリオ | 起動の引数: claude / opus / high から `claude --model opus --effort high` を組み立てる。codex / xhigh から `-c model_reasoning_effort="xhigh"` を組み立てる | `cargo test --test launch` |
| 既存の workspace に入れる | 入れ先に既存の workspace を選ぶと、workspace の数は変わらず、その workspace に `Quick Launch` の tab が 1 つ増え、agent が prompt を受け取る | `cargo test` |
| やめる | Esc で workspace・tab・agent の数が押す前と同じ | `cargo test` |
| 空の prompt | 空で Enter を押しても popup が開いたままで、何も増えない | `cargo test` |
| 起動に失敗する | 存在しない model など、agent が入力待ちにならない設定で、prompt を送らず、失敗した段階だけを含む通知が 1 件出る。prompt 送信時のエラーに CLI が引数を出力しても、通知は定型文で送信は再試行しない | `cargo test` |
| 基本シナリオ（速さ） | shortcut を押してから popup の最初の描画まで 100 ms 以下。binary 単体の起動から最初の frame を出すまでの時間を 10 回測り、中央値で判定 | `python3 scripts/measure-startup.py target/release/herdr-quick-launch` |
| 基本シナリオ（背景） | 実機の popup を tmux で撮った色付きのセルで、Herdr の枠の背景色と popup の中身の背景色が一致する（中身に枠と違う背景色のセルがない。pull down・ボタン・選択行のように意図して色を変えた部品は除く） | `python3 scripts/check-background.py <capture.ansi>` |
| agent・model・effort を変える | 開いた pull down の一覧は、下の欄と違う背景色か枠で区別できる。欄の上で Enter を押すと一覧が開き、起動しない | `cargo test --test ui` + 撮った画像を目で確認 |
| agent・model・effort を変える（マウス） | 欄のクリックで pull down が開き、項目のクリックで選ばれる。Launch のクリックで起動する | `cargo test` |
| 見た目 | 140×40 の端末で popup（70%×50%）を開いたとき、入れ先の欄まで全部の欄が見える。全角と半角が混ざる prompt で、cursor の位置と折り返しが Herdr の表示とずれない | 撮った画像を目で確認 + 利用者が iTerm2 で確認 |
| 入れ先を提案してもらう | 提案のボタンか key を押すまで、key の取得も Jev への送信もしない。押すと、model `typesafe/jev`、`state` が prompt の全文、choice の `criteria` が `{候補 id: 説明}` の object（`new` と全 workspace。説明に label・repo・公開タイトル）の request を 1 回送る | `cargo test --test suggest` |
| 入れ先を提案してもらう | 確からしさが閾値以上なら入れ先がその workspace になり `auto NN%` が出る。閾値未満なら入れ先は変わらない。提案の後に手で選び直すとそれが使われる | `cargo test --test suggest` |
| 判定に失敗する | key の取得に失敗、Jev が 4xx/5xx、時間切れのどれでも、入れ先は変わらず一行の理由が出て、そのまま起動できる | `cargo test --test suggest` |
| 判定中に Enter を押す | 判定を待たずにその時の入れ先で起動し、後から届いた判定で何も変わらない | `cargo test --test suggest` |
| 入れ先を提案してもらう（実機） | 実際の prompt で提案のボタンを押すと、初回は約 2 秒、2 回目以降は約 1 秒で結果が出る。popup の最初の描画は 100 ms 以下のまま | 実機で手動検査 |

## 扱わないもの

- 起点のディレクトリを選ぶこと: 起点は呼び出し元または事前に設定した固定ディレクトリ。popup を開くたびに選ぶ操作は設けない。
- worktree を作ること: 普段と同じ使い方にする（2026-10-25 合意）。
- 会話の resume: 不要（2026-10-25 合意）。
- prompt の履歴やテンプレート: 今回の目的に要らない。要るようになったら extension に足す。

- agent・model・effort の自動選択: 入れ先の当たり具合を見てから別に扱う（2026-10-26 合意）。
- 打つ手が止まるたびの自動判定: 提案はボタンを押したときだけ（2026-10-27 合意）。
