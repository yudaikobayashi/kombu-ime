# Updates an installed Kombu in place from out\update\ (made by
# stage-update.sh) without uninstalling. For development.
# Run elevated. Nothing is pulled out of running apps:
#   - TIP DLLs are copied under new names and only the registry is pointed at
#     them. Running apps keep the DLL they loaded; apps started later get the new one.
#   - Executables are renamed away (allowed while running) and the new file is
#     put in place. The server and the candidate window are then restarted;
#     the input method in each app reconnects to them by itself.
#   - Old files are deleted once no process holds them (on a later run).
$ErrorActionPreference = 'Stop'
$dir = 'C:\Program Files (x86)\Kombu'
$out = (Resolve-Path (Join-Path $PSScriptRoot '..\..\out')).Path
$src = Join-Path $out 'update'
$log = Join-Path $out 'update-kombu.log'
$stamp = Get-Date -Format 'yyyyMMdd_HHmmss'
$clsid = '{10A67BC8-22FA-4A59-90DC-2546652C56BF}'
$tipKeys = @{
  'kombu_tip64.dll' = "HKLM:\SOFTWARE\Classes\CLSID\$clsid\InprocServer32"
  'kombu_tip32.dll' = "HKLM:\SOFTWARE\WOW6432Node\Classes\CLSID\$clsid\InprocServer32"
}

function Write-Log($msg) { "$(Get-Date -Format s) $msg" | Add-Content $log }
function Same($a, $b) {
  (Test-Path $a) -and (Test-Path $b) -and
  ((Get-FileHash $a).Hash -eq (Get-FileHash $b).Hash)
}

"---- $stamp" | Add-Content $log
try {
  $changed = @{}

  # Input method DLLs: new file name + registry switch.
  foreach ($name in $tipKeys.Keys) {
    $new = Join-Path $src $name
    if (-not (Test-Path $new)) { continue }
    $key = $tipKeys[$name]
    $current = (Get-Item $key).GetValue('')
    if (Same $new $current) { Write-Log "same $name"; continue }
    $base = [IO.Path]::GetFileNameWithoutExtension($name)
    $target = Join-Path $dir "${base}_$stamp.dll"
    Copy-Item $new $target
    Set-ItemProperty -Path $key -Name '(default)' -Value $target
    Write-Log "registered $target"
    if ($name -eq 'kombu_tip32.dll') {
      # The keyboard list takes its name and icon from the 32-bit DLL. Point it
      # at the installed DLL, which is never deleted: the taskbar keeps the path
      # it read, and loses the icon when that file is removed.
      $fixed = Join-Path $dir 'kombu_tip32.dll'
      foreach ($p in Get-ChildItem "HKLM:\SOFTWARE\Microsoft\CTF\TIP\$clsid\LanguageProfile\*\*") {
        Set-ItemProperty $p.PSPath -Name 'Description' -Value 'Kombu IME'
        Set-ItemProperty $p.PSPath -Name 'Display Description' -Value "@$fixed,-202"
        Set-ItemProperty $p.PSPath -Name 'IconFile' -Value $fixed
      }
      Write-Log 'keyboard list name and icon point to the installed DLL'
    }
  }

  # The cache service keeps the server file open (no renaming while it runs),
  # so stop it first when either of them changes. It is started again below.
  $cacheStopped = $false
  foreach ($name in 'kombu_server.exe', 'kombu_cache_service.exe') {
    if (-not (Same (Join-Path $src $name) (Join-Path $dir $name)) -and -not $cacheStopped) {
      Stop-Service KombuCacheService -Force
      $cacheStopped = $true
      Write-Log 'stopped cache service'
    }
  }

  # Executables: rename the old one away, put the new one in place.
  foreach ($name in 'kombu_server.exe', 'kombu_renderer.exe', 'kombu_broker.exe',
                    'kombu_cache_service.exe', 'kombu_tool.exe', 'kombu_ai.exe') {
    $new = Join-Path $src $name
    $dst = Join-Path $dir $name
    if (-not (Test-Path $new)) { continue }
    if (Same $new $dst) { Write-Log "same $name"; continue }
    Rename-Item $dst "$name.old-$stamp"
    Copy-Item $new $dst
    $changed[$name] = $true
    Write-Log "replaced $name"
  }

  # Restart the background processes that changed.
  if ($cacheStopped -or $changed['kombu_cache_service.exe'] -or $changed['kombu_server.exe']) {
    Restart-Service KombuCacheService -Force
    Write-Log 'restarted cache service'
  }
  if ($changed['kombu_server.exe']) {
    Get-Process kombu_server -ErrorAction SilentlyContinue | Stop-Process -Force
    Write-Log 'stopped old server (apps start the new one when needed)'
  }
  if ($changed['kombu_renderer.exe']) {
    Get-Process kombu_renderer -ErrorAction SilentlyContinue | Stop-Process -Force
    Write-Log 'stopped old candidate window'
  }
  # The settings window is left open (it may have unsaved edits); the new one
  # is used the next time it is opened.

  # Clean up files that are no longer registered or running; locked ones stay.
  $registered = $tipKeys.Values | ForEach-Object { (Get-Item $_).GetValue('') }
  Get-ChildItem $dir -File | Where-Object {
    ($_.Name -like '*.old-*' -or $_.Name -like '*.orig' -or
     $_.Name -like 'kombu_tip64_*.dll' -or $_.Name -like 'kombu_tip32_*.dll') -and
    ($registered -notcontains $_.FullName)
  } | ForEach-Object {
    $n = $_.Name
    try { Remove-Item $_.FullName -Force -ErrorAction Stop; Write-Log "removed $n" }
    catch { Write-Log "in use, kept $n" }
  }
  Write-Log 'ok'
} catch {
  Write-Log "ERROR $_"
  Start-Service KombuCacheService -ErrorAction SilentlyContinue
  exit 1
}
