# Copies out\ai (llama.cpp + models, from build-llama.ps1 and
# fetch-models.ps1) and kombu_ai.exe into the install folder. For development.
# Run elevated. Starting the launcher is done separately as the user.
$ErrorActionPreference = 'Stop'
$dir = 'C:\Program Files (x86)\Kombu'
$out = (Resolve-Path (Join-Path $PSScriptRoot '..\..\out')).Path
$log = Join-Path $out 'setup-ai.log'
try {
  Get-Process kombu_ai -ErrorAction SilentlyContinue | Stop-Process -Force
  Get-Process llama-server -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -like "$dir\*" } | Stop-Process -Force
  Start-Sleep -Milliseconds 500
  robocopy (Join-Path $out 'ai') "$dir\ai" /MIR /NFL /NDL /NJH /NJS | Out-Null
  if ($LASTEXITCODE -ge 8) { throw "robocopy failed: $LASTEXITCODE" }
  Copy-Item (Join-Path $out 'update\kombu_ai.exe') "$dir\kombu_ai.exe" -Force
  'ok' | Out-File $log
} catch {
  "ERROR $_" | Out-File $log
  exit 1
}
