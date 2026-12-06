# Builds llama-server (CPU backends + Vulkan backend) from source into
# out\ai\llama\, with only what Kombu uses: no chat web page, no HTTPS, no
# model downloads. Needs Visual Studio Build Tools, the Vulkan SDK, Ninja and
# clang (Mozc's src\third_party\llvm is used when present).
param([string]$Out)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$tag = 'b12986'
$src = Join-Path $repo 'out\llama.cpp'
$build = Join-Path $repo 'out\llama-build'
if (-not $Out) { $Out = Join-Path $repo 'out\ai\llama' }

if (-not (Test-Path $src)) {
  git clone --quiet --depth 1 --branch $tag https://github.com/ggml-org/llama.cpp.git $src
}
$have = (git -C $src describe --tags --exact-match 2>$null)
if ($have -ne $tag) { throw "out\llama.cpp is at '$have', expected $tag" }

$llvm = Join-Path $repo 'src\third_party\llvm\bin'
if (Test-Path "$llvm\clang-cl.exe") {
  # Mozc's LLVM has only clang-cl; the same program acts as clang/clang++
  # when named so (it must stay in this folder to find its headers).
  foreach ($n in 'clang.exe', 'clang++.exe') {
    if (-not (Test-Path "$llvm\$n")) { Copy-Item "$llvm\clang-cl.exe" "$llvm\$n" }
  }
} else {
  $llvm = 'C:\Program Files\LLVM\bin'
}
$vcvars = (Get-ChildItem 'C:\Program Files*\Microsoft Visual Studio\*\*\VC\Auxiliary\Build\vcvars64.bat' |
  Select-Object -First 1).FullName
if (-not $env:VULKAN_SDK) {
  $env:VULKAN_SDK = (Get-ChildItem 'C:\VulkanSDK' -Directory | Sort-Object Name | Select-Object -Last 1).FullName
}

$options = @(
  '-G', '"Ninja Multi-Config"',
  '-D', 'CMAKE_TOOLCHAIN_FILE=cmake/x64-windows-llvm.cmake',
  '-DGGML_NATIVE=OFF', '-DGGML_BACKEND_DL=ON', '-DGGML_CPU_ALL_VARIANTS=ON',
  '-DGGML_OPENMP=OFF', '-DGGML_VULKAN=ON', '-DGGML_RPC=OFF',
  '-DLLAMA_BUILD_SERVER=ON', '-DLLAMA_BUILD_TOOLS=ON', '-DLLAMA_BUILD_TESTS=OFF',
  '-DLLAMA_BUILD_EXAMPLES=OFF', '-DLLAMA_BUILD_APP=OFF',
  '-DLLAMA_BUILD_UI=OFF', '-DLLAMA_USE_PREBUILT_UI=OFF',
  '-DLLAMA_OPENSSL=OFF', '-DLLAMA_BUILD_BORINGSSL=OFF', '-DLLAMA_SUBPROCESS=OFF'
) -join ' '
# Run through a batch file: PowerShell 5 mangles quotes passed to cmd /c.
New-Item -ItemType Directory -Force $build | Out-Null
$bat = Join-Path $build 'kombu-build.cmd'
@(
  '@echo off',
  "call `"$vcvars`" >nul || exit /b 1",
  "set `"PATH=$llvm;$(Join-Path $repo 'src\third_party\ninja');%PATH%`"",
  "cmake -S `"$src`" -B `"$build`" $options || exit /b 1",
  "cmake --build `"$build`" --config Release || exit /b 1"
) | Set-Content -Encoding ascii $bat
cmd /c "`"$bat`""
if ($LASTEXITCODE -ne 0) { throw "build failed: $LASTEXITCODE" }

New-Item -ItemType Directory -Force $Out | Out-Null
Remove-Item "$Out\*" -Force -ErrorAction SilentlyContinue
$bin = Join-Path $build 'bin\Release'
# The server and the libraries it loads; not the other tools.
Get-ChildItem $bin -File | Where-Object {
  ($_.Extension -eq '.dll' -and
   ($_.Name -notlike '*-impl.dll' -or $_.Name -eq 'llama-server-impl.dll')) -or
  $_.Name -eq 'llama-server.exe'
} | Copy-Item -Destination $Out
Copy-Item (Join-Path $src 'LICENSE') (Join-Path $Out 'LICENSE-llama.cpp')
# The C++ runtime next to the server: a new PC may not have the Visual C++
# Redistributable, and the copies in the install folder are not on this
# folder's DLL search path.
$vc = Split-Path (Split-Path (Split-Path $vcvars))  # the VC folder
$crt = Get-ChildItem "$vc\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory |
  Sort-Object FullName | Select-Object -Last 1
if (-not $crt) { throw "Visual C++ runtime not found under $vc\Redist" }
foreach ($n in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
  Copy-Item (Join-Path $crt.FullName $n) $Out
}
Get-ChildItem $Out | Select-Object Name, Length
