# Downloads the language models into out\ai\models\. Versions are pinned and
# every download is checked against its SHA-256. (The llama.cpp runtime is
# built from source by build-llama.ps1.)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$models = Join-Path $repo 'out\ai\models'
$cache = Join-Path $repo 'out\downloads'
New-Item -ItemType Directory -Force $models, $cache | Out-Null

$downloads = @(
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
  Copy-Item $file (Join-Path $models $d.Name) -Force
}
Write-Host "Done: $models"
