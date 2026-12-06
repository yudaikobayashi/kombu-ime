Kombu IME
=========

Kombu IME is a Japanese input method for Windows that runs small language
models on your own PC. It is built on [Mozc](https://github.com/google/mozc).

- **Conversion** is re-ranked by [zenz](https://huggingface.co/Miwa-Keita/zenz-v3.2-small-gguf),
  a model made for kana-kanji conversion, using what you typed before.
- **Suggestions** continue the sentence with a small general model
  ([Sarashina2.2 0.5B](https://huggingface.co/sbintuitions/sarashina2.2-0.5b)
  by default, or any GGUF file you choose).
- Everything runs locally through [llama.cpp](https://github.com/ggml-org/llama.cpp)
  (GPU via Vulkan when available, otherwise CPU). Nothing is sent over the network.
- A new settings window (Japanese / English) and installer updates that do not
  close running apps.

Status: early development. Windows (64-bit) only; no release yet.

Layout
------

| Path | What |
|---|---|
| `src/` | Mozc, with Kombu changes (the language-model rewriter is `src/rewriter/ai_rewriter.cc`) |
| `kombu/settings/` | Settings window (Rust, egui) |
| `kombu/ai/` | Starts and watches the llama.cpp servers (Rust) |
| `kombu/tools/` | Build and development scripts |

Building
--------

Set up the Mozc Windows build first ([docs/build_mozc_in_windows.md](docs/build_mozc_in_windows.md)),
and install Rust and the [Vulkan SDK](https://vulkan.lunarg.com/sdk/home).
Then, from Git Bash at the top of the repository:

```sh
powershell -ExecutionPolicy Bypass -File kombu/tools/fetch-models.ps1  # models -> out/ai/models
powershell -ExecutionPolicy Bypass -File kombu/tools/build-llama.ps1   # llama-server -> out/ai/llama
sh kombu/tools/stage-update.sh                                          # programs -> out/update
sh kombu/tools/build-msi.sh                                             # installer -> out/Kombu64.msi
```

`fetch-models.ps1` downloads pinned versions and checks their SHA-256.
`build-llama.ps1` builds a pinned llama.cpp release with only what Kombu
uses (no web page, no HTTPS).

License
-------

Code written for Kombu IME is under the MIT License ([kombu/LICENSE](kombu/LICENSE)).
Mozc keeps its BSD 3-Clause License ([LICENSE](LICENSE)).
Other components, including the models and llama.cpp, are listed with their
licenses in [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt).

Kombu IME is not affiliated with Google or the Mozc project.
