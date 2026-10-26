# Quick Launch

Herdr の popup に prompt を書いて Enter を押すと、設定した起点ディレクトリで agent が作業を始めます。新規 workspace、または選んだ既存 workspace の新しい tab を作り、元の pane に focus を残します。

## Build と設定

Linux、Rust toolchain（edition 2024 対応）、Herdr 0.9.5、および起動する `claude` / `codex` CLI が必要です。テストと計測には Python 3、実機撮影には tmux を使います。

```bash
cargo build --release
cargo test
```

Herdr の `config.toml` に追加します。binary と起点ディレクトリは実際の絶対パスに置き換えてください。空白を含むパスは command 内でも shell の引用符で囲みます。

```toml
[[keys.command]]
key = "prefix+space"
type = "popup"
width = "70%"
height = "50%"
command = "<binary の絶対 path> --cwd <起点ディレクトリ>"
```

設定を reload すると、prefix → Space で開けます。既存 workspace を選んだ場合も、cwd は `--cwd` の値です。worktree 作成や会話の resume は扱いません。

## 操作

| 操作 | 動作 |
|---|---|
| Prompt で Enter / Launch をクリック | popup を閉じ、裏で agent を起動して prompt を送信 |
| Ctrl+J | prompt 内で改行 |
| Tab / Shift+Tab | Prompt → Agent → Model → Effort → 入れ先 → Launch → Cancel を移動 |
| pull down で Enter / Space / ↓ / クリック | 一覧を開く。起動はしない |
| 一覧で ↑ / ↓ / Home / End、Enter | 項目を移動して選択 |
| 一覧の項目をクリック / ホイール | 選択 / 移動 |
| Prompt をクリック、矢印 / Home / End | cursor を移動 |
| Esc / Ctrl+C / Cancel | 何も作らず閉じる |

空白だけの prompt では起動せず、その場で入力を続けられます。貼り付けた複数行はそのまま保持します。workspace 一覧は初回描画後に取得するため、server の応答を待たずに入力できます。取得失敗時は下部に表示し、新規 workspace への起動は使えます。

140×40 の端末で 70%×50% の popup に全欄が収まります。内側の最小サイズは 32×17 セルです。日本語の cursor と折り返しには Herdr と同じ幅計算を使い、結合文字はまとめて削除します。iTerm2 / ssh / IME の候補ウィンドウや実フォントでの見え方は端末側でも確認してください。

## Model と前回の選択

`$XDG_CONFIG_HOME/herdr-quick-launch/models.toml`（未設定なら `~/.config/herdr-quick-launch/models.toml`）で候補を設定できます。省略時は同梱の [models.toml](models.toml) を使います。`--models <path>` で別ファイルを指定することもできます。

```toml
claude = ["opus", "sonnet", "haiku"]
codex = ["gpt-6.1-sol", "gpt-6-sol"]
```

候補名は各 CLI が受け付けるものを指定します。空の候補リスト、不正な model 名・effort は起動前に拒否します。

| Agent | Effort | CLI に渡す引数 |
|---|---|---|
| claude | low, medium, high, max | `--model <model> --effort <effort>` |
| codex | none, minimal, low, medium, high, xhigh | `--no-daemon --model <model> -c model_reasoning_effort="<effort>"` |

起動時の選択を `$XDG_STATE_HOME/herdr-quick-launch/preferences.json`（未設定なら `~/.local/state/herdr-quick-launch/preferences.json`）へ保存します。初回は claude / 最初の model / medium。入れ先は毎回「新規 workspace」です。prompt 自体は保存しません。

## 背景色

Herdr の `HERDR_CONFIG_PATH`、または `$XDG_CONFIG_HOME/herdr/config.toml`（未設定なら `~/.config/herdr/config.toml`）から `[theme].name` と `[theme.custom]` の `panel_bg`、`text`、`accent`、`surface0` を読みます。18 種の組み込み theme と別名に対応します。popup の配色を保つため、`NO_COLOR` が設定されていても色を描画します。一覧は独立した枠と背景色で重なった欄と区別します。

参照するのはローカルの設定ファイルです。Herdr の自動 light/dark 切替、未保存の theme 変更、remote client 独自の theme には追従しません。その場合は `--background '#rrggbb'` で表示中の `panel_bg` を明示してください。

色の対応は [Herdr v0.9.5 の palette](https://github.com/herdrdev/herdr/blob/v0.9.5/src/app/state.rs) と [popup の描画](https://github.com/herdrdev/herdr/blob/v0.9.5/src/client/shell/composition.rs#L570) に合わせています。

## 起動処理と失敗時

同じ binary の worker を別の POSIX session に切り離します。`workspace create` / `tab create` に `--no-focus` と `--env CODEX_THREAD_ID=` を渡し、作成された pane の shell を待ち、`agent start` → `agent wait --until idle --until done` → `agent prompt` の順に実行します。label は空白・改行をまとめた prompt の先頭24文字です。prompt と引数は shell を通さず渡します。

shell の準備は最大約10秒、agent の起動・入力待ちはそれぞれ60秒待ちます。失敗時は作成済み workspace / tab を残し、`Quick Launch failed` の通知を1件出します。本文には prompt 全文を含めます。prompt の送信は再試行しません。worker を開始できない場合は popup 内にエラーを表示します。`HERDR_BIN_PATH` で Herdr CLI を差し替えられます。

## 検証

```bash
cargo test
cargo build --release
python3 scripts/measure-startup.py target/release/herdr-quick-launch --cwd "$PWD"
python3 scripts/check-background.py /tmp/quick-launch-popup.ansi
```

計測は `--measure-startup` で通常と同じ初期化・描画を行い、実際の PTY へ最初の frame を flush した印を外から観測します。プロセス起動を含む10回の中央値が100 msを超えると非0で終了します。`--help` の速度や TestBackend の速度ではありません。Herdr の shortcut 配送と ssh の通信時間はこの計測に含みません。

実機の撮影手順は [docs/capture.md](docs/capture.md)。背景判定は外枠と内部の全セルを比較し、色が違うと非0で終了します。通常は一覧を閉じ、Prompt に focus を置いた状態を撮ります。意図して色を変えた部品を含むときだけ、`--exclude x,y,width,height`（画面全体の0始まりセル座標）を明示できます。

`cargo test` は fake Host によるコマンド列、TestBackend による描画・入力、fake CLI と実際の PTY による worker の切り離しを検査します。実 agent の起動は行いません。

依存版は ratatui **0.30.0**、crossterm **0.29.0**、unicode-width **0.2.2**（Herdr 0.9.5 と同じ）。ほかに serde / serde_json、toml、unicode-segmentation、libc を使います。解決された版は `Cargo.lock` に固定しています。

ユースケースと期待する結果は [docs/usecases/](docs/usecases/) にあります。
