# Herdr Quick Launch

Hand a task to a fresh Claude Code or Codex agent while you keep working in your current Herdr pane. For example, while editing a project, open Quick Launch and ask an agent to check the installation examples in its README. The agent starts in your current directory, in a workspace or tab of its own.

![Quick Launch open over the notebook workspace with a two-line README review task ready to send](docs/images/compose.png)

## Launch your first task

1. On Linux, install the plugin with Herdr 0.9.5 or later and Rust 1.88.0 or later. Have the CLI for your chosen agent (`claude` or `codex`) installed and ready to use.

   ```sh
   herdr plugin install impactaky/herdr-quick-launch --ref v0.1.1
   ```

2. From the Herdr pane whose directory you want the agent to use, open the launcher.

   ```sh
   herdr plugin action invoke herdr-quick-launch.open
   ```

3. Type your task in **Prompt**. Leave the destination on **新規 workspace** (new workspace). The first launch defaults to Claude, the first configured model, and medium effort. If you use Codex, choose it under **Agent**. Press **Enter** in the prompt or click **Launch**.

The sidebar gains a workspace named **Quick Launch**. The plugin shows **Launching…** while it starts the agent and waits for it to accept the prompt. Once the prompt is delivered, the overlay closes and focus returns to your original pane. Open the new workspace whenever you want to inspect the agent's work. For frequent launches, [bind the action to prefix + Space](docs/reference.md#shortcut).

![The notebook workspace remains selected while a new Quick Launch workspace appears and the overlay shows Launching](docs/images/launching.png)

**Ctrl+J** inserts a newline, **Esc** cancels, and a blank prompt stays open. If launch fails, the notification identifies the failed stage. Inspect any workspace or tab already created before trying again.

## Put related work in an existing workspace

Suppose you already have a `docs-review` workspace and want the review in a new tab there. Open **入れ先** (destination), choose `docs-review`, then click **Launch**. Quick Launch creates a fresh tab named **Quick Launch** there. The agent still starts in the directory of the pane that opened the launcher. Choosing a workspace determines where the tab appears.

To add the tab to the workspace you are working in, open **入れ先** and pick the entry marked **· 現在** (current) right below **新規 workspace**: press **Enter**, **↓**, **Enter**.

![The destination menu with the existing docs-review workspace highlighted beneath the new-workspace option](docs/images/destination.png)

## Choose the agent, model and effort

Use **Tab** or click a field to focus it. **Enter** opens its menu, **↑ / ↓** highlight an option, and **Enter** selects it. Pick the agent first. The model menu shows the names configured for that agent, and the effort menu shows the levels its CLI supports.

![The Model menu showing the configured Codex models](docs/images/model.png)

For this review, you might select **high** effort. Quick Launch remembers the agent, model and effort used for a launch. Each time you open it, the destination starts at **new workspace**.

![Codex effort menu with high highlighted](docs/images/effort.png)

## Ask for a destination suggestion

With `curl` and a [provider key helper](docs/reference.md#settings) configured, wait for the workspace list to load, then type your prompt and click **Suggest** or press **Ctrl+G**. With the default threshold, confidence of 70% or higher selects the suggested destination, which can also be a new workspace. Lower confidence leaves your selection in place. Review the choice, then launch. If you submit while the suggestion is pending, the current destination is used.

![The destination field showing docs-review and auto 96% after an example suggestion](docs/images/suggestion.png)

*This capture uses the real launcher with a local test response.* In normal use, requesting a suggestion sends the full prompt, candidate workspace IDs and labels, repository names, and up to three public agent titles per workspace to Jev through the Command Code Provider API. The provider may retain the request. Only the explicit suggestion request calls this API. [Provider documentation](https://commandcode.ai/docs/provider)

[Configuration, shortcuts, standalone installation and release instructions](docs/reference.md) · [Use-case specification (Japanese)](docs/usecases/launch-from-prompt.md)
