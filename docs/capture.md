# 使い捨て Herdr session で popup を撮る

既定 session を使わず、自分で作った session のみを操作します。撮影中は Launch を押しません。以下は bash の例です。binary は先に release build してください。

```bash
ql_binary="$PWD/target/release/herdr-quick-launch"
ql_cwd="$PWD"
ql_capture=$(mktemp -d /tmp/ql-dev-XXXXXXXX)
ql_session=$(basename "$ql_capture")
ql_tmux_socket="$ql_capture/tmux.sock"

# subshell 内だけで隔離する。実際の利用環境と同じ theme を下の設定に指定する。
(
    unset HERDR_SOCKET_PATH HERDR_SESSION HERDR_PANE_ID HERDR_TAB_ID HERDR_WORKSPACE_ID
    unset TMUX CODEX_THREAD_ID
    export XDG_CONFIG_HOME="$ql_capture/config"
    export XDG_STATE_HOME="$ql_capture/state"
    export HERDR_CONFIG_PATH="$ql_capture/config.toml"
    export TERM=xterm-256color COLORTERM=truecolor

    # この例の path には空白や引用符を含めない。
    cat > "$HERDR_CONFIG_PATH" <<EOF_CONFIG
onboarding = false
[theme]
name = "one-dark"
[[keys.command]]
key = "prefix+space"
type = "popup"
width = "70%"
height = "50%"
command = "$ql_binary --cwd $ql_cwd"
EOF_CONFIG
    cat > "$ql_capture/tmux.conf" <<'EOF_TMUX'
set -g default-terminal "tmux-256color"
set -as terminal-features ",xterm-256color:RGB"
set -g status off
set -g prefix C-a
EOF_TMUX
    trap 'herdr --session "$ql_session" server stop; tmux -S "$ql_tmux_socket" kill-server' EXIT
    tmux -S "$ql_tmux_socket" -f "$ql_capture/tmux.conf" new-session \
        -d -x 140 -y 40 -s shot "herdr --session $ql_session"
    sleep 2
    tmux -S "$ql_tmux_socket" send-keys -t shot C-b Space
    sleep 1
    tmux -S "$ql_tmux_socket" capture-pane -t shot -e -p > "$ql_capture/popup.ansi"

    # Prompt → Agent → Model。ここでの Enter は一覧を開く。
    tmux -S "$ql_tmux_socket" send-keys -t shot Tab Tab Enter
    sleep 1
    tmux -S "$ql_tmux_socket" capture-pane -t shot -e -p > "$ql_capture/dropdown.ansi"
    tmux -S "$ql_tmux_socket" send-keys -t shot Escape
)
python3 scripts/check-background.py "$ql_capture/popup.ansi"
```

`PASS frame=#282c34` のように、実際の枠の色と比較したセル数を表示します。一覧の画像も目で確認し、背景・枠・選択行が読み取れることを確かめます。日本語と英数字を混ぜて入力し、Ctrl+J の改行と折り返し、cursor の位置を確認したら Esc で閉じます。iTerm2 の IME 候補位置と実フォントの幅は、実際の接続でも確認します。
