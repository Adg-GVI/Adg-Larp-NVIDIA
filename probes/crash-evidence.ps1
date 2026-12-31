# C3HUNT. Keep only the new bytes from this process, before the next reset of the data copy.
# See docs/topics/workflow.md "Debugging a removed device or a hang".
function Get-LarpDeviceLossPattern {
  'every fence reads as a removed device|the fences read as a removed device|host GPU device removed|device removed: |host device was removed|GPU device instance has been suspended|0x887A000[5-7]'
}

function Get-LarpCrashOffsets([string]$DataDir) {
  $sizes = @{}
  foreach ($dir in @(Get-ChildItem -LiteralPath $DataDir -Directory -ErrorAction SilentlyContinue)) {
    if ($dir.Name -notmatch '^[0-9a-f]{8}$') { continue }
    $path = Join-Path $dir.FullName 'crashes.log'
    if (Test-Path -LiteralPath $path -PathType Leaf) { $sizes[$path] = (Get-Item -LiteralPath $path).Length }
  }
  $sizes
}

function Save-LarpCrashEvidence {
  param([string]$DataDir, [hashtable]$Before, [string]$Folder, [string]$Log, [string]$Exe,
        [datetime]$Started, [int]$Code, [string]$Reason, [string]$Interlock)
  $reports = Get-LarpCrashOffsets $DataDir
  $files = @()
  foreach ($path in $reports.Keys) {
    $offset = [long]$Before[$path]
    if ($reports[$path] -lt $offset) { $offset = 0 }
    if ($reports[$path] -le $offset) { continue }
    $id = Split-Path (Split-Path $path) -Leaf
    New-Item -ItemType Directory -Force -Path $Folder -ErrorAction Stop | Out-Null
    $dest = Join-Path $Folder "$id-crashes.log"
    $inputLog = [IO.File]::Open($path, 'Open', 'Read', 'ReadWrite')
    try {
      $inputLog.Position = $offset
      $outputLog = [IO.File]::Create($dest)
      try { $inputLog.CopyTo($outputLog) } finally { $outputLog.Dispose() }
    } finally { $inputLog.Dispose() }
    $files += $dest
  }
  if (!$files.Count -and $Code -eq 0 -and !(Test-Path -LiteralPath $Folder)) { return }
  New-Item -ItemType Directory -Force -Path $Folder -ErrorAction Stop | Out-Null
  if (Test-Path -LiteralPath $Interlock) {
    Copy-Item -LiteralPath $Interlock -Destination (Join-Path $Folder 'device-lost.txt') -Force
  }
  $info = [ordered]@{
    began = $Started.ToString('o')
    ended = (Get-Date).ToString('o')
    outcome = $Reason
    code = $Code
    log = Split-Path $Log -Leaf
    exe_sha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
    dred_requested = $env:LARP_D3D12_DRED
    dred_required = $env:LARP_DRED_REQUIRED
    reports = @($files | ForEach-Object { Split-Path $_ -Leaf })
  }
  $info | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $Folder 'run.json') -Encoding UTF8
  Write-Host "Crash evidence in $Folder"
}
