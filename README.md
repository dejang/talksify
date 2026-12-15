# Talksify

Local voice dictation for macOS. Press a shortcut, talk, press it again, and cleaned-up text gets typed into whatever window you have focused. Dictation runs on your machine.

## How it works

Audio is captured from your mic and passed through a three-stage local pipeline:

1. **Voice activity detection (Silero VAD)** splits speech at natural pauses so long dictations are processed in chunks.
2. **Speech-to-text (Nvidia Parakeet TDT 0.6B v3)** transcribes each chunk via `sherpa-onnx` (int8, ~490 MB).
3. **Cleanup (Qwen3.5-0.8B + rules)** strips filler words (`um`, `uh`), collapses repeated words and phrases ("this is this is"), formats spoken lists, fixes punctuation and capitalization, and resolves self-corrections ("no wait, make that Tuesday") via `mistral.rs` on Metal (Q6_K GGUF, ~640 MB).

Once processed, the text is typed into the active app (or pasted via the clipboard if the app doesn't accept synthetic keystrokes). If the LLM isn't available, dictation falls back to basic rule-based cleanup.

## Supported languages

Parakeet TDT 0.6B v3 detects and transcribes **25 European languages** automatically without needing to switch settings:

Bulgarian, Croatian, Czech, Danish, Dutch, English, Estonian, Finnish, French, German, Greek, Hungarian, Italian, Latvian, Lithuanian, Maltese, Polish, Portuguese, Romanian, Russian, Slovak, Slovenian, Spanish, Swedish, and Ukrainian.

## Getting started

Requires **macOS on Apple Silicon**, Rust, Node.js, and `pnpm`.

```bash
pnpm install
./scripts/download-models.sh   # downloads ~1.2 GB of models into src-tauri/models/
pnpm tauri dev
```

On first launch, grant **Microphone** access when prompted, and add the app under **System Settings -> Privacy & Security -> Accessibility** so it can type into other windows.

The default shortcut is **`Ctrl+Alt+Space`** (press once to start recording, press again to finish).

To build a release app bundle:

```bash
pnpm tauri build
```

## Configuration

To save microphone audio, right-click the Talksify menu bar icon and select **Save recordings**. The change applies to the next recording, including spoken assistant requests. Talksify saves WAV files in `~/Library/Application Support/talksify/recordings/`. Saving turns off when you quit Talksify. Existing files stay on your Mac until you delete them.

To configure the assistant, right-click the Talksify menu bar icon and choose **Settings…**. Close Chat before you change the provider, local endpoint, or active ChatGPT account.

- **Local** (default): Enter your server’s base URL (for example, `http://localhost:11434/v1`) and model ID. The server must support the OpenAI Responses API (`POST /responses`). A server that supports only Chat Completions can list models but cannot answer requests from Talksify.
- **OpenAI**: Sign in with ChatGPT, grant access to your plan, and select a model from your account. Chat and web page summaries use your plan or credits. Prompts, conversation history, and tool results, including local command output and page contents, can go to OpenAI. Dictation stays on your Mac.

Talksify remembers both model selections. It does not switch providers if a request fails.

**Thinking level** sets how much reasoning the assistant requests for replies, follow-ups, and repairs. **Low** is the initial setting. **Server default** lets the server decide. **Off** requests no reasoning. Available levels depend on your model. This setting does not affect web page summaries.

Under **Advanced**, set how many web pages the assistant can read at once and how many times it can try to repair an invalid response. Set repair attempts to `0` to disable repairs. Choose **Save** to apply the settings to the next request.

To connect a ChatGPT account on macOS, open **Settings…** and choose **ChatGPT account** → **Continue with ChatGPT**. Sign in through your browser. Connecting an account does not change the assistant’s provider.

Talksify saves account details and tokens in macOS Keychain. Signing out clears that account’s tokens but keeps its registration for the next sign-in. To review usage or disconnect Talksify, open [ChatGPT settings](https://chatgpt.com/settings/usage).

You can edit `~/Library/Application Support/talksify/config.toml` to change the shortcut or pin a specific microphone. Restart Talksify to apply changes you make directly to the file.

```toml
hotkey = "Ctrl+Alt+Space"
# audio_device = "MacBook Pro Microphone"
```
