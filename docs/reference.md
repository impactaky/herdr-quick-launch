# Quick Launch reference

[Launch your first task](../README.md)

<a id="shortcut"></a>

## Open Quick Launch with a shortcut

Add this binding to Herdr's `config.toml` and reload the configuration. Then press your Herdr prefix followed by **Space**.

```toml
[[keys.command]]
key = "prefix+space"
type = "plugin_action"
command = "herdr-quick-launch.open"
```

## Editing, cancelling and recovering

| While the launcher is open | What happens |
| --- | --- |
| **Ctrl+J** in the prompt | Insert a newline. Pasted multiline text is preserved. |
| **Tab / Shift+Tab** | Move forward or back between the prompt, options and buttons. |
| **Enter** on an empty prompt | Stay in the editor. |
| **Esc** while editing or **Cancel** | Close the overlay before creating a workspace or tab. |
| **Quick Launch failed** notification | Read the stage that failed and inspect any workspace or tab already created. The launcher sends the prompt at most once and keeps its text out of the notification. |

<a id="settings"></a>

## Configure the model list, suggestion service and preferences

Find the plugin configuration directory and edit its `models.toml`. Start with the bundled [model list](../models.toml) and use model names your CLI accepts.

```sh
config_dir=$(herdr plugin config-dir herdr-quick-launch)
"${EDITOR:-vi}" "$config_dir/models.toml"
```

```toml
claude = ["opus", "sonnet", "haiku"]
codex = ["gpt-6.1-sol", "gpt-6-sol"]
```

Suggestions require `curl` and a command that prints your provider API key as one line on stdout. The default command is `herdr-quick-launch-key` on the popup's `PATH`. To use another helper, append the following section to the same file. The launcher reads the key on the first suggestion and keeps it in memory for that popup. If lookup or the request fails, you can still choose a workspace yourself.

```toml
[suggest]
key_command = ["/path/to/your-key-helper"]
threshold = 0.7
```

Model lookup order is an explicit `--models <path>`, the plugin's `models.toml`, the standalone config at `$XDG_CONFIG_HOME/herdr-quick-launch/models.toml`, then the bundled defaults. An explicit file must exist. Standalone uses the same order with the plugin directory omitted. The default XDG config root is `~/.config`.

The optional `[suggest]` table also accepts `endpoint` (default `https://api.commandcode.ai/provider/v1/systemone`) and `model` (default `typesafe/jev`). Both the key helper and HTTP request time out after five seconds.

The plugin saves launch choices in `$HERDR_PLUGIN_STATE_DIR/preferences.json` and can read previous standalone choices on first use from `$XDG_STATE_HOME/herdr-quick-launch/preferences.json` (default state root: `~/.local/state`). Prompt text is excluded from preferences.

## Use a fixed working directory or a local checkout

To always launch from a particular project, open the plugin pane with an absolute path:

```sh
herdr plugin pane open --plugin herdr-quick-launch --entrypoint popup --cwd "/path/to/my project"
```

To install a development checkout, run these commands from its root:

```sh
cargo install --path . --root . --locked --force --no-track
herdr plugin link "$PWD" --enabled
```

## Run a standalone binary

[GitHub Releases](https://github.com/impactaky/herdr-quick-launch/releases) has one archive and SHA256 file per platform:

| Archive | Platform |
|---|---|
| `herdr-quick-launch-linux-x86_64-musl.tar.gz` | Linux x86_64, statically linked (any distribution) |
| `herdr-quick-launch-linux-aarch64-musl.tar.gz` | Linux aarch64, statically linked (any distribution) |
| `herdr-quick-launch-linux-x86_64.tar.gz` | Linux x86_64, glibc 2.39 or newer |
| `herdr-quick-launch-linux-aarch64.tar.gz` | Linux aarch64, glibc 2.39 or newer |
| `herdr-quick-launch-macos-aarch64.tar.gz` | macOS on Apple silicon |
| `herdr-quick-launch-macos-x86_64.tar.gz` | macOS on Intel |

Download the archive for your platform and its SHA256 file into the same directory. From a Herdr pane on Linux:

```sh
sha256sum -c herdr-quick-launch-linux-x86_64-musl.tar.gz.sha256 &&
  tar -xzf herdr-quick-launch-linux-x86_64-musl.tar.gz &&
  ./herdr-quick-launch --cwd "$PWD"
```

On macOS, check the archive with `shasum -a 256 -c` instead of `sha256sum -c`. The binary is not signed or notarized, so a browser download may need `xattr -d com.apple.quarantine herdr-quick-launch` before it runs. The Herdr plugin manifest still targets Linux only; on macOS use the standalone popup binding below.

The prebuilt binary runs without a Rust toolchain. Standalone dismisses the editor immediately and delivers the prompt in the background. To open it as a Herdr popup, configure a `[[keys.command]]` binding with `type = "popup"`, `width = "70%"`, `height = "50%"` and a command such as `'"/absolute/path/herdr-quick-launch" --cwd "/path/to/my project"'`. Use `--background '#rrggbb'` to override the popup background if the active terminal theme differs from the local Herdr configuration.

## Build, test or release a change

Run `cargo test --locked` and `cargo build --release --locked`. The tests exercise keyboard input, workspace and tab creation, prompt delivery, failure notifications and suggestions using fake services. The [use cases](usecases/) and [terminal capture guide](capture.md) are in Japanese.

For a release, update the package version in `Cargo.toml` and `Cargo.lock`, match it in `herdr-plugin.toml`, and merge the tested commit into `main`. Push a stable `vMAJOR.MINOR.PATCH` tag for that commit. The [release workflow](../.github/workflows/ci-release.yml) tests, builds and publishes the archives and checksums listed above. Each platform builds and runs the tests natively on its own runner; the PTY integration tests run on Linux only. Verify the published tag in a fresh Herdr session by installing it, invoking the open action and cancelling with **Esc**.
