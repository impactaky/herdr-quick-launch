# Quick Launch

Herdr の popup に prompt を書いて Enter を押すと、開いた場所を起点に agent が作業を始めます。新規 workspace、または選んだ既存 workspace の新しい tab を作り、元の pane に focus を残します。

## Herdr plugin として使う

Linux、Rust 1.88.0 以上の toolchain、Herdr 0.9.5 以上、および起動する `claude` / `codex` CLI が必要です。

公開リポジトリは [impactaky/herdr-quick-launch](https://github.com/impactaky/herdr-quick-launch) です。タグを指定してインストールすると、そのタグに同梱された manifest に従い、`Cargo.lock` の依存バージョンで release binary をビルドします。

```bash
herdr plugin install impactaky/herdr-quick-launch --ref v0.1.0
```

ローカルの checkout から使う場合は、リポジトリのルートでビルドしてから link します。GitHub install と同じく binary は checkout の `bin/` に入り、`CARGO_TARGET_DIR` はビルド中間成果物の場所に使えます。

```bash
cargo install --path . --root . --locked --force --no-track
herdr plugin link "$PWD" --enabled
herdr plugin list
```

Herdr の session 内で action を一覧に表示し、`herdr-quick-launch.open` を実行できます。action は呼び出し元の pane ID で現在の foreground cwd を取得し、そのディレクトリで overlay を開きます。

```bash
herdr plugin action list --plugin herdr-quick-launch
herdr plugin action invoke herdr-quick-launch.open
```

prefix → Space で開くには、Herdr の `config.toml` に次の binding を追加し、設定を reload します。同じキーの binding があれば置き換えます。

```toml
[[keys.command]]
key = "prefix+space"
type = "plugin_action"
command = "herdr-quick-launch.open"
```

shell から開く場合や起点を固定する場合は、pane entrypoint に `--cwd` を明示します。既存 workspace を入れ先に選んだ場合も、この起点から起動します。

```bash
herdr plugin pane open --plugin herdr-quick-launch --entrypoint popup --cwd "$PWD"
herdr plugin pane open --plugin herdr-quick-launch --entrypoint popup --cwd "/path/to/my project"
```

固定の起点をキーに割り当てる場合は、binding の `type` を `"shell"` にして、上の固定パス付きコマンドを `command` に設定します。

## Standalone で使う

Linux x86_64 では [GitHub Releases](https://github.com/impactaky/herdr-quick-launch/releases) から `herdr-quick-launch-linux-x86_64.tar.gz` と `herdr-quick-launch-linux-x86_64.tar.gz.sha256` を同じディレクトリにダウンロードし、照合して展開できます。Rust toolchain は不要です。

```bash
sha256sum -c herdr-quick-launch-linux-x86_64.tar.gz.sha256 &&
  tar -xzf herdr-quick-launch-linux-x86_64.tar.gz &&
  ./herdr-quick-launch --cwd "$PWD"
```

ソースからビルドする場合、binary は `target/release/herdr-quick-launch` に生成されます。

```bash
cargo build --release --locked
cargo test --locked
```

Herdr の `config.toml` に追加します。binary と起点ディレクトリは実際の絶対パスに置き換えてください。空白を含むパスは command 内でも shell の引用符で囲みます。

```toml
[[keys.command]]
key = "prefix+space"
type = "popup"
width = "70%"
height = "50%"
command = '"/path/to/herdr-quick-launch" --cwd "/path/to/my project"'
```

設定を reload すると、prefix → Space で開けます。既存 workspace を選んだ場合も、cwd は `--cwd` の値です。worktree 作成や会話の resume は扱いません。

## 操作

| 操作 | 動作 |
|---|---|
| Prompt で Enter / Launch をクリック | plugin は「Launching…」を表示し、起動処理を終えて閉じる。standalone はすぐに閉じ、worker が起動を続ける |
| Ctrl+J | prompt 内で改行 |
| Ctrl+G / 入れ先の右の `[Suggest]` | Jev で入れ先を提案 |
| Tab / Shift+Tab | Prompt → Agent → Model → Effort → 入れ先 → Launch → Cancel → Suggest を移動 |
| pull down で Enter / Space / ↓ / クリック | 一覧を開く。起動はしない |
| 一覧で ↑ / ↓ / Home / End、Enter | 項目を移動して選択 |
| 一覧の項目をクリック / ホイール | 選択 / 移動 |
| Prompt をクリック、矢印 / Home / End | cursor を移動 |
| Esc / Ctrl+C / Cancel | 入力中は何も作らず閉じる |

空白だけの prompt では起動せず、その場で入力を続けられます。貼り付けた複数行はそのまま保持します。workspace 一覧は初回描画後に取得するため、server の応答を待たずに入力できます。取得失敗時は下部に表示し、新規 workspace への起動は使えます。

140×40 の端末で 70%×50% の popup に全欄が収まります。内側の最小サイズは 32×17 セルです。日本語の cursor と折り返しには Herdr と同じ幅計算を使い、結合文字はまとめて削除します。iTerm2 / ssh / IME の候補ウィンドウや実フォントでの見え方は端末側でも確認してください。

## Model と前回の選択

model 候補は `--models <path>`、plugin の `$HERDR_PLUGIN_CONFIG_DIR/models.toml`、`$XDG_CONFIG_HOME/herdr-quick-launch/models.toml`（未設定なら `~/.config/herdr-quick-launch/models.toml`）、同梱の [models.toml](models.toml) の順に探します。`--models` で指定したファイルは必須です。それ以外の上書き用ファイルは、存在しない場合に次の候補を探します。読み込めないファイルや不正な TOML はエラーになります。standalone は plugin の環境変数を無視します。

plugin の候補を編集するには、たとえば次を実行します。

```bash
config_dir=$(herdr plugin config-dir herdr-quick-launch)
"${EDITOR:-vi}" "$config_dir/models.toml"
```

```toml
claude = ["opus", "sonnet", "haiku"]
codex = ["gpt-6.1-sol", "gpt-6-sol"]
```

候補名は各 CLI が受け付けるものを指定します。空の候補リスト、不正な model 名・effort は起動前に拒否します。

| Agent | Effort | CLI に渡す引数 |
|---|---|---|
| claude | low, medium, high, max | `--model <model> --effort <effort>` |
| codex | none, minimal, low, medium, high, xhigh | `--no-daemon --model <model> -c model_reasoning_effort="<effort>"` |

plugin は起動時の選択を `$HERDR_PLUGIN_STATE_DIR/preferences.json` にアトミックに保存します。plugin のファイルがまだなければ、standalone の `$XDG_STATE_HOME/herdr-quick-launch/preferences.json`（未設定なら `~/.local/state/herdr-quick-launch/preferences.json`）から前回の選択を読み込みます。plugin の状態ディレクトリが環境にない場合と standalone の保存先はこの XDG パスです。不正な plugin の JSON はエラーになります。有効な保存済みの選択がなければ claude / 最初の model / medium で開きます。入れ先は毎回「新規 workspace」です。prompt 自体は保存しません。

## 入れ先の提案

prompt を書き、入れ先の右の `[Suggest]` をクリックするか Ctrl+G を押します。判定中は入力を続けられ、重ねて押しても二重に送信しません。確からしさが既定の 70% 以上なら入れ先を選び `auto NN%` を表示します。`new` は「新規 workspace」です。未満なら入れ先を変えず「提案なし（最大 NN% 候補）」を表示します。結果を見て Enter で起動するか、入れ先を手で選び直せます。agent・model・effort は変更しません。

判定中に Prompt または Launch で Enter を押すと、その時の入れ先で起動し、後から届く結果を捨てます。plugin は起動に移るときや入力を取り消したときに、実行中の提案コマンドを停止します。key の取得失敗、HTTP エラー、時間切れは一行で表示し、そのまま起動できます。workspace 一覧の読み込みが終わるまでは提案できません。

**外部送信:** 提案を押した時だけ、prompt の全文と、既存 workspace の label・repo 名・各 workspace 内の agent の公開タイトル（`tokens.public_title`、最大3件）を [Command Code Provider API](https://commandcode.ai/docs/provider) の Jev に送ります。非公開の terminal title や repo の絶対パスは送りません。Jev は ZDR に対応しないため、内容が保持され得ます。`x-cmd-zdr` は付けません。提案を押すまでは key command も HTTP も実行しません。

同じ `models.toml` に以下を追加して設定できます（すべて省略可）。key command は shell を介さず配列の command と引数として実行します。

```toml
[suggest]
key_command = ["herdr-quick-launch-key"]
endpoint = "https://api.commandcode.ai/provider/v1/systemone"
model = "typesafe/jev"
threshold = 0.7
```

既定の key command は glolias の alias `herdr-quick-launch-key` を PATH から探します。popup の PATH に shim がない場合は、`glolias path` で調べた shim の絶対パスを `key_command` に指定してください。見つからない場合は一行のエラーを表示します。key command の stdout は key 一行だけにしてください。最初の提案時に一度だけ取得し、失敗結果も含め process 内に保持します。設定や環境を直したら popup を開き直します。key は preferences・ログ・画面・エラー文に保存しません。

提案には PATH 上の `curl` が必要です。提案時だけ起動し、key と JSON は標準入力経由で渡します。key command と HTTP はそれぞれ最大5秒です。通常の起動と最初の描画は key 取得や HTTP を待ちません。endpoint と model は fake server を使うテストでも差し替えられます。

## 背景色

Herdr の `HERDR_CONFIG_PATH`、または `$XDG_CONFIG_HOME/herdr/config.toml`（未設定なら `~/.config/herdr/config.toml`）から `[theme].name` と `[theme.custom]` の `panel_bg`、`text`、`accent`、`surface0` を読みます。18 種の組み込み theme と別名に対応します。popup の配色を保つため、`NO_COLOR` が設定されていても色を描画します。一覧は独立した枠と背景色で重なった欄と区別します。

参照するのはローカルの設定ファイルです。Herdr の自動 light/dark 切替、未保存の theme 変更、remote client 独自の theme には追従しません。その場合は `--background '#rrggbb'` で表示中の `panel_bg` を明示してください。

色の対応は [Herdr v0.9.5 の palette](https://github.com/herdrdev/herdr/blob/v0.9.5/src/app/state.rs) と [popup の描画](https://github.com/herdrdev/herdr/blob/v0.9.5/src/client/shell/composition.rs#L570) に合わせています。

## 起動処理と失敗時

plugin は `Launching…` の表示中に追加入力を受け付けず、pane 内で起動を完了します。standalone では同じ binary の worker を別の POSIX session に切り離します。どちらも `workspace create` / `tab create` に `--no-focus` と `--env CODEX_THREAD_ID=` を渡し、作成された pane の shell を待ち、`agent start` → `agent wait --until idle --until done` → `agent prompt` の順に実行します。新規 workspace と新しい tab の label はどちらも `Quick Launch` です。prompt と引数は shell を通さず渡します。

shell の準備は最大約10秒、agent の起動・入力待ちはそれぞれ60秒待ちます。失敗時は作成済み workspace / tab を残し、`Quick Launch failed` の通知を1件出します。本文には失敗した段階や定型の理由だけを表示します。prompt の送信は再試行しません。plugin は送信が完了するか、失敗通知を出したあとに pane を閉じます。pane を外から閉じると、残りの起動処理と補助コマンドを停止します。Herdr がすでに作成した workspace や起動した agent は残ります。standalone で worker を開始できない場合は popup 内にエラーを表示します。`HERDR_BIN_PATH` で Herdr CLI を差し替えられます。

## メンテナー向け

Marketplace 掲載用に、公開リポジトリの既定ブランチにルートの `herdr-plugin.toml` を置き、GitHub topic `herdr-plugin` を付けます。[Herdr の Marketplace 掲載条件](https://herdr.dev/tui/docs/plugins/#marketplace)

1. `Cargo.toml` と `herdr-plugin.toml` の version を同じ値にし、`Cargo.lock` のプロジェクトの version も更新します。PR を作成し、CI が通った変更を `main` にマージします。
2. 公開する `main` のコミットに、その version と一致する安定版タグ（例 `v0.1.0`）を付け、公開リポジトリへ push します。

   ```bash
   git switch main
   git pull --ff-only
   git tag -a v0.1.0 -m 'Release v0.1.0'
   git push origin refs/tags/v0.1.0
   ```

3. Actions の `CI and release` が成功し、GitHub Release に自動生成のリリースノート、Linux x86_64 の tarball、SHA256 ファイルが揃っていることを確認します。公開前に失敗した場合は同じ run を再実行できます。
4. 新しい Herdr 環境で対象タグからインストールし、action の実行と Esc での取消を確認します。

```bash
herdr plugin install impactaky/herdr-quick-launch --ref v0.1.0
```

## 検証

テストと計測には Python 3、実機撮影には tmux を使います。

```bash
cargo test --locked
cargo build --release --locked
python3 scripts/measure-startup.py target/release/herdr-quick-launch --cwd "$PWD"
python3 scripts/check-background.py /tmp/quick-launch-popup.ansi
```

計測は `--measure-startup` で通常と同じ初期化・描画を行い、実際の PTY へ最初の frame を flush した印を外から観測します。プロセス起動を含む10回の中央値が100 msを超えると非0で終了します。`--help` の速度や TestBackend の速度ではありません。Herdr の shortcut 配送と ssh の通信時間はこの計測に含みません。

実機の撮影手順は [docs/capture.md](docs/capture.md)。背景判定は外枠と内部の全セルを比較し、色が違うと非0で終了します。通常は一覧を閉じ、Prompt に focus を置いた状態を撮ります。意図して色を変えた部品を含むときだけ、`--exclude x,y,width,height`（画面全体の0始まりセル座標）を明示できます。

`cargo test --test suggest` は local HTTP server と fake key command で request・提案・失敗・入力を検査します。

`cargo test --locked` は fake Host によるコマンド列、TestBackend による描画・入力、fake CLI と実際の PTY による plugin と standalone の起動・取消・設定の優先順位を検査します。実 agent の起動は行いません。

Linux x86_64 の Rust 1.88.0 で、上記の manifest と同じ `cargo install --path . --root . --locked --force --no-track` が成功することを確認しています。

依存版は ratatui **0.30.0**、crossterm **0.29.0**、unicode-width **0.2.2**（Herdr 0.9.5 と同じ）。ほかに serde / serde_json、toml、unicode-segmentation、libc を使います。解決された版は `Cargo.lock` に固定しています。

ユースケースと期待する結果は [docs/usecases/](docs/usecases/) にあります。
