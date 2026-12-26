<p align="center">
  <img src="app/src-tauri/icons/source/icon.svg" width="128" alt="Splashdown's logo: a space capsule splashing down under an orange-and-white parachute">
</p>

<h1 align="center">Splashdown</h1>

<p align="center">
  <strong>Dictation that cleans up after you.</strong><br>
  Hold a key, talk, let go. Clean text appears in whatever app you're in.<br>
  The speech model and the AI editor both run on your Mac or PC: no subscription, no account, no API key.
</p>

<p align="center">
  <a href="https://splashdown.app">Website</a> ·
  <a href="#install">Install</a> ·
  <a href="docs/FEATURES.md">All features</a> ·
  <a href="docs/AGENTS.md">Coding agents</a> ·
  <a href="docs/PRIVACY.md">Privacy</a> ·
  <a href="docs/TROUBLESHOOTING.md">Troubleshooting</a>
</p>

<p align="center">
  <a href="https://github.com/bhowerton/splashdown/releases/latest"><img src="https://img.shields.io/github/v/release/bhowerton/splashdown?label=version&color=F2551F" alt="Latest version"></a>
  <a href="#install"><img src="https://img.shields.io/badge/macOS%2012%2B%20%C2%B7%20Windows%2010%2B-16337A" alt="macOS 12 or later, Windows 10 or later"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-16337A" alt="MIT or Apache-2.0"></a>
  <a href="https://github.com/bhowerton/splashdown/releases"><img src="https://img.shields.io/github/downloads/bhowerton/splashdown/total?color=16337A" alt="Downloads"></a>
  <a href="https://github.com/bhowerton/splashdown/actions/workflows/ci.yml"><img src="https://github.com/bhowerton/splashdown/actions/workflows/ci.yml/badge.svg?branch=main&event=push" alt="CI status"></a>
</p>

<p align="center">
  <a href="https://github.com/bhowerton/splashdown/releases/latest/download/Splashdown-mac.dmg"><img src="https://img.shields.io/badge/Download_for_Mac-F2551F?style=for-the-badge&logo=apple&logoColor=white" alt="Download for Mac"></a>
  <a href="https://github.com/bhowerton/splashdown/releases/latest/download/Splashdown-windows-x64-setup.exe"><img src="https://img.shields.io/badge/Download_for_Windows-16337A?style=for-the-badge&logo=data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI+PHBhdGggZmlsbD0iI2ZmZiIgZD0iTTAgMGgxMS4zdjExLjNIMHpNMTIuNyAwSDI0djExLjNIMTIuN3pNMCAxMi43aDExLjNWMjRIMHpNMTIuNyAxMi43SDI0VjI0SDEyLjd6Ii8+PC9zdmc+" alt="Download for Windows"></a>
</p>

<p align="center">
  <img src="docs/assets/demo.svg" width="800" alt="Animation: holding Option and saying 'um, so can we meet Tuesday… actually Thursday at 3' types 'Can we meet Thursday at 3?' into an email; then tapping Shift and saying 'make it more formal' rewrites it to 'Would Thursday at 3 p.m. work for you?'">
  <br>
  <a href="https://youtu.be/rW0RhD7pt7c">▶ Watch the 1-minute demo</a>
</p>

## You talk, it edits

| You say | You get |
|---|---|
| "um so let's meet at three, no wait, four o'clock" | Let's meet at four o'clock. |
| "for the offsite we need snacks, a projector and name tags", then tap **Right Shift** and say "make this a bulleted list" | A bulleted list, ready to send |
| Select a paragraph, hold the key, say "make it more formal" | The paragraph, rewritten in place |
| "can we move the call to Thursday afternoon", with **T** tapped first | The same request, in Spanish or another language you pick |

It works wherever you type: email, chat, documents, the browser, your terminal and your code editor. If you'd rather have exactly what you said, **⌃⌥Z** right afterward swaps it back in, and you can turn the AI off altogether.

## Why this one

- **The editor is included.** Some open-source dictation apps stop at the transcript, and leave the cleanup to an API key or a local AI server you set up yourself. Splashdown downloads its own AI model and runs it for you.
- **It stays on your computer.** Once the models are downloaded it works with the internet off. There is no server of ours, no account and no analytics.
- **It fits the app you're in.** Casual in Messages, polished in email, exact in the terminal. Fix a name once and it's learned.
- **It's free, on Mac and Windows.** MIT or Apache-2.0, with no paid tier and no word limit. If you prefer a cloud model, add your own key and set a spending limit.

## Your coding agent can ask you out loud

Claude Code, Codex, Cursor and other MCP clients can put a question to you through Splashdown. Splashdown reads the question to you and shows it on screen. You say your answer, tap the key, and the cleaned-up text goes back to the agent. One switch turns the voice off.

Set it up in **Settings → Privacy & system → Set up an agent**, or for Claude Code on a Mac:

```sh
claude mcp add --scope user splashdown -- /Applications/Splashdown.app/Contents/MacOS/splashdown-mcp
```

Agents can also search your notes and meetings, but only after you turn that on. [Voice input for coding agents](docs/AGENTS.md) has the details.

## When you want more

You can ignore all of this and just dictate. It's there when you need it:

| | |
|---|---|
| [Voice actions](docs/FEATURES.md#talk-to-it) | "Remind me at 5 to stretch", "open Spotify", or your own scripts and links |
| [Write it for me](docs/FEATURES.md#write-it-for-me) | "Reply saying I'm in and ask about parking" |
| [Translate](docs/FEATURES.md#translate) | Speak your language, write in theirs |
| [Read aloud](docs/FEATURES.md#hear-it-read-back) | "Read me a summary of this" |
| [Meetings and transcripts](docs/FEATURES.md#any-apps-audio-meetings-and-transcripts) | Calls without a bot, podcasts, videos and voice memos, as notes |
| [Notes](docs/FEATURES.md#notes) | Plain Markdown files you can ask questions about |
| [Hooks](docs/HOOKS.md) | A follow-up draft after each meeting, a review every Friday |

**[Everything it does, and every key →](docs/FEATURES.md)**

<p align="center">
  <img src="docs/assets/readme/presets.png" width="400" alt="Settings, Presets: Default, Email, Texting, Work chat and Code presets, with cleanup level and tone choices">
  <img src="docs/assets/readme/privacy.png" width="400" alt="Settings, Privacy: where speech and text go for the current settings, and local-only mode">
</p>

## Install

**Mac** (macOS 12 or later, Apple Silicon or Intel): [download the DMG](https://github.com/bhowerton/splashdown/releases/latest/download/Splashdown-mac.dmg), open it and drag Splashdown to Applications. Or with [Homebrew](https://brew.sh):

```sh
brew install --cask bhowerton/tap/splashdown
```

It's signed and notarized, so macOS opens it without warnings.

**Windows** (10 or 11, x64; ARM PCs run it through emulation): [download the installer](https://github.com/bhowerton/splashdown/releases/latest/download/Splashdown-windows-x64-setup.exe) and run it. You don't need administrator rights. It's code-signed, but a new release can still get a SmartScreen notice until enough people have downloaded it: choose **More info → Run anyway**.

A short setup guide opens the first time. It asks for the microphone (and Accessibility on a Mac) and downloads the models. Speech comes first, about half a gigabyte, and you can dictate as soon as it's there. The AI editor follows in the background.

Then hold **Right Option** (**Right Ctrl** on Windows), speak, and let go.

Older versions are on the [releases page](https://github.com/bhowerton/splashdown/releases).

### Before you download

- **It's a big download:** about 3 GB with the AI editor.
- **The AI editor uses about 3 GB of memory** while it runs. A smaller one suits computers with 8 GB, and setup tells you if yours is too slow for it.
- **There's no Linux version and no phone app.** An [iPhone shortcut](https://splashdown.app/iphone/) sends spoken notes to your computer.
- **Some features are Mac only,** such as calendar briefs and recognizing speakers by voice. Recording meetings on a Mac needs macOS 14.2 or later. [All the requirements](docs/FEATURES.md#what-you-need).

## Private by default

In the default setup, your voice and text go nowhere. The only connections are the daily update check, which you can turn off, model downloads, and feedback you choose to send. If you add a cloud provider's key, your words go straight from your computer to that provider and to no one else. Local-only mode refuses every cloud provider, even with a key saved.

API keys live in the system keychain, history is off until you turn it on, and logs never contain what you said. [docs/PRIVACY.md](docs/PRIVACY.md) lists everything that leaves your computer and everything it keeps.

## How well it works

The built-in AI model passes 89% of our cleanup tests (112 of 126). The default cloud models passed between 85% and 98% of an earlier, smaller set, depending on the provider, so a key is worth trying if you want the best results. The tests cover filler words, changes of mind, formatting, instructions, summaries, dictation in 11 languages, and text that tries to give the AI orders. They're a small set, and the speech tests use a synthetic voice, so treat the scores as a guide.

[eval/README.md](eval/README.md) has the score for every model tried and shows how to run the tests yourself.

<details>
<summary><strong>Model and component licenses</strong></summary>

**Models you download keep their own licenses**, shown next to each one in Settings:
- NVIDIA Nemotron Speech Streaming (English): NVIDIA Open Model License.
- Nemotron 3.5 ASR Streaming: OpenMDW-1.1.
- NVIDIA Parakeet TDT: CC-BY-4.0.
- NVIDIA Streaming Sortformer (tells speakers apart in meetings): NVIDIA Open Model License.
- NVIDIA TitaNet-small (recognizes people you've named in meetings), as exported by sherpa-onnx: NeMo Toolkit license, Apache-2.0.
- OpenAI Whisper: MIT.
- Cohere Transcribe 2 and 2 Nano: Apache-2.0.
- Qwen3 and Qwen3 Embedding (finds notes by meaning): Apache-2.0.
- Gradium Phonon 31M and its voices (reads text aloud): Apache-2.0.

Built in: Silero VAD (finds the speech in a recording), MIT. sherpa-onnx (Apache-2.0) and ONNX Runtime (MIT), which run the voice model. The Notes editor is built on CodeMirror and Lezer, MIT ([app/ui/vendor/editor.LICENSES.txt](app/ui/vendor/editor.LICENSES.txt)).

Downloaded when you first transcribe a page link (YouTube and the like): yt-dlp, public domain (the Unlicense), and QuickJS-NG, MIT.

The speech models are the GGUF conversions published by the transcribe.cpp project.

</details>

## Building from source

```sh
cargo build --workspace
cargo test --workspace
scripts/run-mac-app.sh        # macOS: build, sign and launch the menu bar app
scripts\run-win-app.ps1       # Windows: build and launch the tray app
```

You need stable Rust, `cmake` (for local speech-to-text), and on macOS Xcode 26 or later; on Windows, the MSVC build tools and LLVM. [CONTRIBUTING.md](CONTRIBUTING.md) has the details, including API keys for development, the checks a change must pass, and packaging releases.

The `splashdown-cli` command-line tool runs the same pipeline without the app, which is handy for testing providers and prompts:

```sh
cargo run --release -p splashdown-cli -- clean "um so I think uh we ship friday no wait thursday"
cargo run --release -p splashdown-cli -- record                    # speak, press Enter
cargo run --release -p splashdown-cli -- eval cleanup --ai openrouter
```

<details>
<summary><strong>Project layout</strong></summary>

| Path | What |
|---|---|
| `crates/splashdown-core` | Pipeline, prompts, sanity guard, hotkey gestures (no OS code) |
| `crates/splashdown-audio` | Microphone capture, resampling, silence trimming |
| `crates/splashdown-providers` | Speech-to-text and AI providers: OpenAI-compatible (OpenAI, Groq, Gemini, custom servers), OpenRouter, Anthropic, local speech-to-text (transcribe.cpp), the built-in local model, Apple; the model catalog and the natural reading voice |
| `crates/splashdown-platform` | Hotkeys, text insertion, focus and selection, the overlay (`mac/`, `win/`) |
| `crates/splashdown-apple-shim` | Swift bridge to Apple's on-device speech and language models, calendar, system voices and the computer's sound for meetings |
| `crates/splashdown-llm` | The helper process that runs the built-in local text model (llama.cpp) |
| `crates/splashdown-config` | Settings, provider resolution, presets, keychain, paths |
| `crates/splashdown-cli` | The `splashdown-cli` developer tool and evals, and `splashdown-cli toggle`/`listen`/`note`/`notes` for the running app; the app ships that remote control alone (`--no-default-features`) |
| `crates/splashdown-control` | The running app's control socket: protocol, client, server |
| `crates/splashdown-mcp` | `splashdown-mcp`, voice input and notes for coding agents ([docs/AGENTS.md](docs/AGENTS.md)) |
| `app/` | The menu bar and tray app (Tauri) and its windows: Settings, setup guide, Notes, Ask, Compose and a few small panels; `app/editor` builds the Notes editor |
| `docs/` | [Architecture](docs/ARCHITECTURE.md), [roadmap](docs/ROADMAP.md), [coding agents](docs/AGENTS.md), [privacy](docs/PRIVACY.md), [hooks](docs/HOOKS.md), [troubleshooting](docs/TROUBLESHOOTING.md) |

</details>

## Uninstall

**Mac:** quit Splashdown and move it to the Trash, or `brew uninstall --cask splashdown`. Add `--zap` to also remove its settings, history and downloaded models.

**Windows:** Settings → Apps → Installed apps → Splashdown → Uninstall.

To remove everything it stored, including API keys, see [Deleting everything](docs/PRIVACY.md#deleting-everything).

## Documentation

- [Everything it does](docs/FEATURES.md), with every key
- [Privacy](docs/PRIVACY.md) and [troubleshooting](docs/TROUBLESHOOTING.md)
- [Coding agents](docs/AGENTS.md), [hooks](docs/HOOKS.md) and [Splashdown for teams](docs/TEAMS.md)
- [Contributing](CONTRIBUTING.md), [architecture](docs/ARCHITECTURE.md) and [roadmap](docs/ROADMAP.md)
- [Changelog](CHANGELOG.md) and [security](SECURITY.md)

## Community

Splashdown is made by [@bhowerton](https://github.com/bhowerton), who uses it every day. It's young, so your first impressions are especially useful: what confused you during setup, which app it didn't work in, what you expected it to do.

Choose **Send feedback** in the app's Help menu, or [open an issue](https://github.com/bhowerton/splashdown/issues). Pull requests are welcome too, and [CONTRIBUTING.md](CONTRIBUTING.md) is the place to start. The [code of conduct](CODE_OF_CONDUCT.md) applies everywhere. If Splashdown earns its key on your keyboard, a ⭐ helps other people find it.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option. Contributions are accepted under the same terms; see [CONTRIBUTING.md](CONTRIBUTING.md). The license covers the code: if you publish a fork, please give it its own name and icon.

Releases are signed and published by Point Dynamics, LLC, which is why macOS and Windows name it as the developer.

<p align="center">
  <a href="https://www.opensourcealternatives.to"><img src="https://www.opensourcealternatives.to/badge-osa.svg" alt="As seen on Open Source Alternatives"></a>
</p>

<p align="center">
  <sub>Made by <a href="https://github.com/bhowerton">@bhowerton</a></sub>
</p>
