# ユースケース

Herdr の Quick Launch を、誰が何のために使えるかの一覧です。

## 利用者

| 利用者 | 説明 |
|---|---|
| 開発者 | Herdr を端末から使い、複数の agent を並行して回す人。思いついた作業を、呼び出し元または設定した起点ディレクトリから agent に渡す |

## ユースケース

状態はこの一覧に記録します。

| ユースケース | 誰が | 目的 | 状態 | 受け入れ検査書 |
|---|---|---|---|---|
| [思いついた作業をすぐ agent に渡す](launch-from-prompt.md) | 開発者 | 今の作業から離れずに、prompt を書いて Enter するだけで agent が作業を始める | Scenario Structure Understood | |
| 中断した会話を再開する | 開発者 | resume で会話を続ける | 対象外: 不要 | |
| 既存の workspace へ移る | 開発者 | 見たい作業に切り替える | 対象外: 組み込みの `workspace_picker` がある | |

| 状態 | 意味 |
|---|---|
| Goal Established | 目的と価値が決まった |
| Scenario Structure Understood | 基本シナリオと extension の構造が分かった |
| Basic Scenario Enabled | 基本シナリオが最初から最後まで通る |
| Sufficient Scenarios Fulfilled | 使える範囲のシナリオが満たされた |
| All Scenarios Fulfilled | すべてのシナリオが満たされた |

Basic Scenario Enabled から先は、受け入れ検査書で確かめたものだけに付けます。

## 用語と共通の要求

workspace、tab、pane、agent、popup は Herdr の語彙に従います。Quick Launch は popup と起動処理の名前です。

## 合意した前提

- cwd は呼び出し元のディレクトリ。固定の起点も設定できる。開くたびに場所を選ばせない。
- 入力するのは prompt だけ。agent・model・effort・入れ先は pull down で選ぶ。
- 入れ先の既定は「新規 workspace」。既存を選ぶとその中の新しい tab に起動する。
- 起動後も focus は元の pane に留まる。
- worktree を作らない。resume を扱わない。
- pull down は縦に並べてよい。
- マウスで欄の選択・一覧の開閉・項目の選択・起動・取消ができる。キーボード操作も残す。
- Rust + ratatui で実装し、shortcut から最初の描画まで100 ms以下。
- popup の背景色は Herdr の枠と揃える。実機の色付きセルで比較する。
- 一覧は下の欄と背景色か枠で区別できる。欄での Enter は一覧を開き、起動しない。

- 入れ先の提案は Jev（Command Code Provider API、model `typesafe/jev`）で行う。capability-router は通さない。
- 提案はボタンか key を押したときだけ。自動送信しない。
- 送るのは prompt 全文と workspace の label・repo 名・agent の公開タイトル。Jev は ZDR に対応せず保持され得ることを許容する。
- key は glolias の alias `herdr-quick-launch-key` から最初の提案時に一度だけ取得し、memory にだけ保持する。disk には書かない。
- 範囲は入れ先だけ。agent・model・effort は自動で選ばない。
- 初回の既定は claude / opus / medium。

## 実装の前提

- `--cwd` で起点を渡す。設定と build、操作方法は [README](../../README.md) を参照。
- workspace / tab 作成 → shell の準備待ち → agent 起動 → 入力待ち → prompt 送信。plugin は処理中に「Launching…」を表示する。standalone は popup をすぐに閉じ、worker が続ける。
- 前回の agent・model・effort を保存する。新規 workspace と新しい tab の label は `Quick Launch`。起動失敗の通知は失敗した段階や定型の理由だけを表示する。
- Claude: `--model <model> --effort <low|medium|high|max>`。
- Codex: `--no-daemon --model <model> -c model_reasoning_effort="<none|minimal|low|medium|high|xhigh>"`。
- ratatui、crossterm、unicode-width は Herdr 0.9.5 と同じ版を使う。
- Linux の Herdr server に iTerm2 から ssh 接続し、日本語を IME で入力する。
- shortcut は `prefix+space`。実機の描画は [使い捨て session での撮影](../capture.md) で確認する。

- Jev: `POST https://api.commandcode.ai/provider/v1/systemone`、`Authorization: Bearer <key>`。body は `model`・`state`・`questions`。choice の `criteria` は候補 ID と説明の object（`new` を含む）。response は `answers.destination.choice`・`confidence`・`probabilities`。`x-cmd-zdr` は付けない。
- 公開タイトルは `herdr agent list` の `tokens.public_title`。`pane_id` の `:` の前が workspace ID。repo 名は workspace の `worktree.repo_name`。
- key command・endpoint・model・閾値の設定は [設定リファレンス](../reference.md#settings) を参照。PATH に glolias shim がなければ command の絶対パスを設定する。

## Test case

repository で `cargo test` を実行します。個々の期待する結果と、実機で確認する項目は [シナリオ](launch-from-prompt.md#test-case) にあります。
