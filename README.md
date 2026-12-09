<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="160" alt="Grinch" />

# grinch

**A grumpy green helper that lives on your desktop.**
*Hates your questions. Answers every one of them.*

![Windows](https://img.shields.io/badge/Windows-11-3e6d17?style=flat-square)
![Tauri](https://img.shields.io/badge/Tauri-2-8cc63f?style=flat-square)
![Rust](https://img.shields.io/badge/Rust-🦀-5b9424?style=flat-square)

</div>

---

> *"You again. Fine. What do you want me to open this time?"*
> — the Grinch, every time you press Alt+`

The Grinch is a small, furry green head in the corner of your screen. Press the hotkey and he pops out, squints, listens, and gets it done: opens sites, apps and folders, finds files, searches the web, downloads stuff. Then he hides again, grumbling to himself.

Under the fur is a headless CLI agent, so it runs on **your regular subscription**. No API keys needed.

## 🎄 What he does

- **Shows up on a hotkey** from anywhere, and hides just as fast.
- **Does things, not just talks:** "open YouTube", "find my resume.pdf", "find a video about cats". He really opens, finds and plays it. No lists of options, no "shall I open it?".
- **Listens.** Hold `Space` in the input, talk, let go: speech is transcribed locally with Whisper and sent.
- **Sees screenshots.** Paste one with `Ctrl+V` (e.g. after `Win+Shift+S`) or drag an image onto the window.
- **Keeps it short.** One or two sentences, with a sigh.
- **Remembers the conversation** until you say "forget it" (Ctrl+N). The bubble shows only the latest reply; the full history opens in a terminal via the small ⧉ button.
- **Asks before anything nasty.** Deleting, overwriting or installing happens only after you click "Да, делай" (Yes, do it).
- **A living face:** blinks, bobs while thinking, moves his mouth while answering, and goes gray when something breaks.
- **Starts with Windows** and sits in the tray.

## ⌨️ Hotkeys

| Keys | What happens |
|---|---|
| `Alt` + `` ` `` | Summon the Grinch / send him away |
| `Alt` + `Esc` | Send him away, even while another window has focus |
| `Esc` | Send him away (or cancel, if he is still thinking) |
| Hold `Space` | Talk (push-to-talk) |
| `Ctrl` + `V` | Attach a screenshot |
| `Ctrl` + `N` | New conversation |
| Drag by the head | Move him somewhere else |

## 🧪 How it works

```
Alt+`  ──►  transparent Tauri window (WebView2) ── green face + speech bubble
                     │  prompt via stdin
                     ▼
            agent -p --output-format stream-json   ← your subscription
                     │  tools
                     ▼
            PowerShell · web search · WebFetch · files (read-only)
```

- Every request is a separate agent process; the conversation continues via `--resume`. Nothing runs in the background between requests.
- The agent runs **isolated**: none of your hooks, memory files or MCP servers. Small context, less of your limit spent.
- The model is set by the `MODEL` constant in `src-tauri/src/main.rs`.

## 🛡️ What the Grinch won't do without asking

By default he may read, search, browse and run PowerShell. Editing or writing files, `Remove-Item`/`rm`/`del`, `winget` and shutting down the PC are blocked. If a request needs any of that, he describes the plan and shows **"Да, делай" / "Нет"** (Yes / No) buttons. Only after "Yes" does the request run without restrictions.

> ⚠️ These blocks are command-prefix rules, not a sandbox. A cleverly chained command can slip past them. Don't give the Grinch anything you wouldn't trust yourself with at 3 a.m.

## 🍃 How much he eats

| State | CPU | Memory |
|---|---|---|
| Hidden | ~0% | ~176 MB (almost all of it WebView2) |
| On screen, bored | ~4% of one core | same |
| Thinking | whatever the agent eats | + the agent process while answering |

The fur is rendered once and never repainted, and all animations pause while the Grinch is hidden. His heart may be two sizes too small, but so is his appetite.

## 🔧 Build it yourself

You need: Windows 10/11, [Rust](https://rustup.rs), Visual Studio Build Tools (C++), Node.js, and a CLI agent you are already logged in to (the command from the `AGENT` constant in `src-tauri/src/main.rs` must be on PATH).

```powershell
npm install
npm run dev      # run in development mode
npm run build    # build the installer -> src-tauri/target/release/bundle/nsis/
```

The installer puts the Grinch in `%LOCALAPPDATA%\Grinch`; on first launch he adds himself to startup. To turn that off: Task Manager → Startup apps.

### Voice (optional)

Put the [whisper.cpp](https://github.com/ggml-org/whisper.cpp/releases) CPU build (`whisper-cli.exe` + its `.dll` files from `whisper-bin-x64.zip`) and the [`ggml-small.bin`](https://huggingface.co/ggerganov/whisper.cpp/blob/main/ggml-small.bin) model (~470 MB) into `%LOCALAPPDATA%\local.grinch.app\whisper`. Nothing runs while you are not talking; a short phrase takes ~2–3 s of CPU to transcribe.

> The Grinch speaks Russian out of the box. To change that, edit the `SYSTEM` prompt in `src-tauri/src/main.rs` and the UI strings in `src/`.

## 🗺️ What's next

- [ ] The Grinch points a finger at the window you need
- [ ] Confirmation for every risky tool call, right in the bubble
- [ ] Even less memory while hidden
