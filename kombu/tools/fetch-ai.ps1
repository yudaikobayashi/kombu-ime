# Downloads the llama.cpp runtime and the language models into out\ai\.
# Versions are pinned and every download is checked against its SHA-256.
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$ai = Join-Path $repo 'out\ai'
$cache = Join-Path $repo 'out\downloads'
New-Item -ItemType Directory -Force "$ai\llama", "$ai\models", $cache | Out-Null

$llama = 'b12986'
$downloads = @(
  @{ Url = "https://github.com/ggml-org/llama.cpp/releases/download/$llama/llama-$llama-bin-win-cpu-x64.zip"
     Sha = 'f31318a01f23932bfd2bb401e38ad47049c3956d22f43c6fdd5bb7fc7c6ff9d2'; Name = "llama-$llama-cpu.zip" },
  @{ Url = "https://github.com/ggml-org/llama.cpp/releases/download/$llama/llama-$llama-bin-win-vulkan-x64.zip"
     Sha = '2ed5c3ed6c322f96a9e928b1967301f48673348005474dffde32c9e6e52f96e7'; Name = "llama-$llama-vulkan.zip" },
  @{ Url = 'https://huggingface.co/Miwa-Keita/zenz-v3.2-small-gguf/resolve/ef3e66e3665fe6a19598e6578e9b88a994b647fd/ggml-model-Q5_K_M.gguf'
     Sha = '29c223d4c23327b80fd13ebb5ab2555057a46317997d5da391584ffbef0db673'; Name = 'zenz-v3.2-small-Q5_K_M.gguf' },
  @{ Url = 'https://huggingface.co/mradermacher/sarashina2.2-0.5b-GGUF/resolve/2aed15b94f8c25b7582369f62d9801f3524e4721/sarashina2.2-0.5b.Q4_K_M.gguf'
     Sha = '0ca7eb4fde59abc5358abf8123377bdbe839dfc8c981b6747f63b4fdfaa967a3'; Name = 'sarashina2.2-0.5b.Q4_K_M.gguf' }
)

foreach ($d in $downloads) {
  $file = Join-Path $cache $d.Name
  if (-not (Test-Path $file) -or (Get-FileHash $file -Algorithm SHA256).Hash -ne $d.Sha) {
    Write-Host "Downloading $($d.Name)"
    Invoke-WebRequest $d.Url -OutFile $file -UseBasicParsing
    $hash = (Get-FileHash $file -Algorithm SHA256).Hash
    if ($hash -ne $d.Sha) { Remove-Item $file; throw "SHA-256 mismatch: $($d.Name) ($hash)" }
  }
}

# The runtime: llama-server and the CPU backends, plus the Vulkan backend.
# Only the files Kombu uses are kept.
$tmp = Join-Path $cache 'unpack'
Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
Expand-Archive (Join-Path $cache "llama-$llama-cpu.zip") $tmp
Expand-Archive (Join-Path $cache "llama-$llama-vulkan.zip") $tmp -Force
Remove-Item "$ai\llama\*" -Force -ErrorAction SilentlyContinue
$unused = 'ggml-rpc.dll'  # and the *-impl.dll of tools other than the server
Get-ChildItem $tmp -File | Where-Object {
  ($_.Name -like '*.dll' -and $_.Name -ne $unused -and
   ($_.Name -notlike '*-impl.dll' -or $_.Name -eq 'llama-server-impl.dll')) -or
  $_.Name -eq 'llama-server.exe' -or $_.Name -like 'LICENSE*'
} | Copy-Item -Destination "$ai\llama"
Remove-Item $tmp -Recurse -Force

foreach ($m in 'zenz-v3.2-small-Q5_K_M.gguf', 'sarashina2.2-0.5b.Q4_K_M.gguf') {
  Copy-Item (Join-Path $cache $m) "$ai\models\$m" -Force
}
Write-Host "Done: $ai"
