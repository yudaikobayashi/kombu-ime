"""Writes assets/licenses.txt: every third-party component Kombu ships or runs,
with its license text. Run from kombu-settings/: python tools/gen_licenses.py

Format: a section starts with a line
    ### <name>\t<license>\t<url>
followed by the license text.
"""
import html
import json
import pathlib
import re
import subprocess

here = pathlib.Path(__file__).resolve().parent.parent
repo = here.parent.parent  # top of the repository
out = here / "assets" / "licenses.txt"
texts = here / "tools" / "texts"

NL = chr(10)
sections = []


def add(name, lic, url, text):
    sections.append(f"### {name}\t{lic}\t{url}\n{text.strip()}\n")


add("Kombu IME", "MIT", "",
    (repo / "kombu" / "LICENSE").read_text(encoding="utf-8"))

# Mozc and the components it bundles (Qt is no longer used).
add("Mozc", "BSD-3-Clause", "https://github.com/google/mozc",
    (repo / "LICENSE").read_text(encoding="utf-8"))
credits = (repo / "src/data/installer/credits_en.html").read_text(encoding="utf-8")
for m in re.finditer(r'<span class="title">(.*?)</span>.*?<a href="(.*?)">.*?<pre>(.*?)</pre>',
                     credits, re.S):
    name, url, text = html.unescape(m.group(1)), m.group(2), html.unescape(m.group(3))
    if name in ("Mozc", "Qt Base"):
        continue
    lic = {
        "Abseil - C++ Common Libraries": "Apache-2.0",
        "IPAdic": "IPAdic license (NAIST)",
        "Japanese Usage Dictionary": "BSD-3-Clause",
        "Okinawa dictionary": "Public domain",
        "Protocol Buffers": "BSD-3-Clause",
        "Tamachi Phonetic Kanji Alphabet": "Public domain",
        "Windows Implementation Library": "MIT",
        "zipcode": "Public domain (Japan Post)",
        "zipcode for jigyosyo": "Public domain (Japan Post)",
    }.get(name, "See text")
    add(name, lic, url, text)

# Language models and the runtime that runs them.
add("llama.cpp", "MIT", "https://github.com/ggml-org/llama.cpp",
    (texts / "llama.cpp.txt").read_text(encoding="utf-8"))
# Components built into the llama.cpp release binaries (llama-server, mtmd).
for name, lic, url, f in [
    ("cpp-httplib", "MIT", "https://github.com/yhirose/cpp-httplib", "cpp-httplib.txt"),
    ("JSON for Modern C++ (nlohmann/json)", "MIT", "https://github.com/nlohmann/json", "nlohmann-json.txt"),
    ("BoringSSL", "Apache-2.0 and others", "https://boringssl.googlesource.com/boringssl", "boringssl.txt"),
    ("stb_image", "MIT OR Public domain", "https://github.com/nothings/stb", "stb.txt"),
    ("miniaudio", "Public domain OR MIT-0", "https://github.com/mackron/miniaudio", "miniaudio.txt"),
    ("subprocess.h", "Unlicense", "https://github.com/sheredom/subprocess.h", "subprocess.txt"),
]:
    add(name, lic, url, (texts / f).read_text(encoding="utf-8"))
add("zenz-v3.2-small (Keita Miwa)", "CC-BY-SA-4.0",
    "https://huggingface.co/Miwa-Keita/zenz-v3.2-small-gguf",
    "zenz-v3.2-small by Keita Miwa, used without modification (GGUF, Q5_K_M).\n"
    "Based on gpt2-small-japanese-char by the Kyoto University NLP lab (ku-nlp),\n"
    "CC-BY-SA-4.0. https://huggingface.co/ku-nlp/gpt2-small-japanese-char\n"
    "Licensed under the Creative Commons Attribution-ShareAlike 4.0 International License.\n"
    "https://creativecommons.org/licenses/by-sa/4.0/")
add("Sarashina2.2 0.5B (SB Intuitions)", "MIT", "https://huggingface.co/sbintuitions/sarashina2.2-0.5b",
    "Used without modification. GGUF (Q4_K_M) by mradermacher:\n"
    "https://huggingface.co/mradermacher/sarashina2.2-0.5b-GGUF\n\n"
    + (texts / "sarashina2.2.txt").read_text(encoding="utf-8"))
add("LLVM OpenMP runtime", "Apache-2.0 WITH LLVM-exception", "https://llvm.org",
    (texts / "llvm-openmp.txt").read_text(encoding="utf-8"))

# Rust crates linked into the settings window and the AI launcher
# (build-time-only crates excluded).
pkgs, nodes, stack, seen = {}, {}, [], set()
for crate_dir in (here, repo / "kombu" / "ai"):
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"],
        cwd=crate_dir))
    pkgs.update({p["id"]: p for p in meta["packages"]})
    nodes.update({n["id"]: n for n in meta["resolve"]["nodes"]})
    stack.append(meta["resolve"]["root"])
while stack:
    i = stack.pop()
    for d in nodes[i]["deps"]:
        if any(k["kind"] is None for k in d["dep_kinds"]) and d["pkg"] not in seen:
            seen.add(d["pkg"])
            stack.append(d["pkg"])
crates = sorted((pkgs[i]["name"], pkgs[i]["version"], pkgs[i].get("license") or "See crate", i)
                for i in seen)
# Each crate's own license files, grouped where the text is identical.
groups = {}
missing = []
for n, v, l, i in crates:
    d = pathlib.Path(pkgs[i]["manifest_path"]).parent
    pat = r"(?i)(licen[cs]e|copying|notice|copyright|ofl|ufl)"
    files = sorted(f for f in d.iterdir() if f.is_file() and re.match(pat, f.name))
    fonts = d / "fonts"
    if fonts.is_dir():  # bundled fonts and their licenses
        files += sorted(f for f in fonts.iterdir() if f.suffix == ".txt")
    if not files:
        missing.append((n, v, l))
        continue
    for f in files:
        t = f.read_text(encoding="utf-8", errors="replace").strip()
        groups.setdefault(t, []).append(f"{n} {v}")
lines = [f"{n} {v}: {l}" for n, v, l, _ in crates]
add(f"Rust crates ({len(crates)})", "MIT / Apache-2.0 and others", "https://crates.io",
    NL.join(lines))
for t, names in sorted(groups.items(), key=lambda kv: kv[1][0]):
    shown = ", ".join(sorted(set(names)))
    add(f"Crate license: {shown[:80]}{'...' if len(shown) > 80 else ''}", "", "",
        "Applies to: " + shown + NL + NL + t)
if missing:
    add("Crates without a license file", "MIT / Apache-2.0 (see above)", "",
        NL.join(f"{n} {v}: {l}" for n, v, l in missing)
        + NL + NL + "These use the standard texts below.")
add("egui (Emil Ernerfeldt)", "MIT OR Apache-2.0", "https://github.com/emilk/egui",
    (texts / "egui-MIT.txt").read_text(encoding="utf-8"))
add("AccessKit", "MIT OR Apache-2.0", "https://github.com/AccessKit/accesskit",
    (texts / "accesskit-MIT.txt").read_text(encoding="utf-8"))
add("Boost Software License 1.0 (text, clipboard-win)", "BSL-1.0", "https://www.boost.org/LICENSE_1_0.txt",
    (texts / "BSL-1.0.txt").read_text(encoding="utf-8"))
add("MIT License (text)", "MIT", "https://opensource.org/license/mit",
    (texts / "MIT.txt").read_text(encoding="utf-8"))
add("Apache License 2.0 (text)", "Apache-2.0", "https://www.apache.org/licenses/LICENSE-2.0",
    (texts / "Apache-2.0.txt").read_text(encoding="utf-8"))

out.write_text("\n".join(sections), encoding="utf-8")
# The same list at the top of the repository.
(repo / "THIRD_PARTY_NOTICES.txt").write_text(
    "Third-party components of Kombu IME and their licenses.\n"
    "Generated by kombu-settings/tools/gen_licenses.py.\n\n" + "\n".join(sections[1:]),
    encoding="utf-8")
print(out, len(sections), "sections;", len(crates), "crates")
print(len(groups), "unique crate texts;", len(missing), "without files:", missing[:20])
