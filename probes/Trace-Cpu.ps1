# C3CPU: Windows' own look at the processors while larp flies a bench pass (docs/topics/core3-sixty-line.md "The trace
# from outside"): wpr with the profile below, begun when the run's log says <Pattern>, for <Seconds>, into
# Logs\cputrace-<Tag>.etl (some 60 MB a second). It needs administrator rights:
#
#   Trace-Cpu.ps1 -Ask -Tag c3x -Seconds 25     asks for them through Windows' own question, which the user answers, and
#                                               starts the recorder below; exit 0 once it waits, also if it did already
#   (elevated) Trace-Cpu.ps1 -Tag c3x ...       the recorder: it waits for the run, at most <Wait> seconds, records once
#                                               and ends; it starts nothing else
#
# So the question can come long before the run: a run that starts under a remote session does not count (Run.ps1).
# Its words are in <etl>.txt. Read with: python probes\cputrace.py <etl> <the LARP_JOBS file> <larp.exe>
param([Parameter(Mandatory = $true)][ValidatePattern('^[\w-]+$')][string]$Tag, [int]$Seconds = 12, [switch]$Ask,
      [string]$Pattern = 'sixty jobs: events begin', [int]$Wait = 7200)
. (Join-Path $PSScriptRoot 'paths.ps1')
$log = "$Root\Logs\probe-$Tag.log"
$out = "$Root\Logs\cputrace-$Tag.etl"
$say = "$out.txt"

if ($Ask) {
  # A recorder that waits for this run already (its process, by the id it wrote; ours cannot look into it).
  $there = Get-Content $say -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($there -match '^recorder (\d+) waits' -and (Get-Process -Id $Matches[1] -ErrorAction SilentlyContinue) -and
      -not (Select-String -Path $say -Pattern '^(recording|no trace)' -Quiet)) {
    Write-Host "CpuTrace: the recorder waits already ($say)"; exit 0
  }
  Remove-Item $out, $say -ErrorAction SilentlyContinue
  try {
    Start-Process -FilePath powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"", '-Tag', $Tag, '-Seconds', $Seconds, '-Wait', $Wait -Verb RunAs -WindowStyle Hidden -ErrorAction Stop
  } catch { Write-Host "CpuTrace: not allowed ($($_.Exception.Message))"; exit 1 }
  for ($i = 0; $i -lt 40 -and -not (Test-Path $say); $i++) { Start-Sleep -Milliseconds 250 }
  if (-not (Test-Path $say)) { Write-Host 'CpuTrace: allowed, but the recorder did not start'; exit 2 }
  Write-Host "CpuTrace: allowed; it waits for the run $Tag, then records $Seconds s into $out"
  exit 0
}

# What is recorded: every processor interrupted 1,000 times a second for where it stands, every switch from thread to thread
# and every wake, with stacks. (Here and not in a file of its own: the repository's policy takes no .wprp.)
$profileXml = @'
<?xml version="1.0" encoding="utf-8"?>
<WindowsPerformanceRecorder Version="1.0" Author="larp" Comments="processor time">
  <Profiles>
    <SystemCollector Id="Kernel" Name="NT Kernel Logger">
      <BufferSize Value="1024"/>
      <Buffers Value="512"/>
    </SystemCollector>
    <SystemProvider Id="Processor">
      <Keywords>
        <Keyword Value="ProcessThread"/>
        <Keyword Value="Loader"/>
        <Keyword Value="CSwitch"/>
        <Keyword Value="ReadyThread"/>
        <Keyword Value="SampledProfile"/>
        <Keyword Value="Interrupt"/>
        <Keyword Value="DPC"/>
      </Keywords>
      <Stacks>
        <Stack Value="SampledProfile"/>
        <Stack Value="CSwitch"/>
        <Stack Value="ReadyThread"/>
      </Stacks>
    </SystemProvider>
    <Profile Id="Cpu.Verbose.File" Name="Cpu" DetailLevel="Verbose" LoggingMode="File" Description="Processor time">
      <Collectors>
        <SystemCollectorId Value="Kernel">
          <SystemProviderId Value="Processor"/>
        </SystemCollectorId>
      </Collectors>
    </Profile>
  </Profiles>
</WindowsPerformanceRecorder>
'@

$began = Get-Date
Set-Content $say "recorder $PID waits for '$Pattern' in $log since $(Get-Date -Format s)"
$found = $false; $pos = 0L; $carry = ''
while (-not $found -and ((Get-Date) - $began).TotalSeconds -lt $Wait) {
  Start-Sleep -Milliseconds 200
  $f = Get-Item $log -ErrorAction SilentlyContinue
  if (-not $f -or $f.LastWriteTime -lt $began) { continue }
  try {
    $fs = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite, Delete')
    if ($fs.Length -lt $pos) { $pos = 0L; $carry = '' }
    if ($fs.Length -gt $pos) {
      $fs.Seek($pos, 'Begin') | Out-Null
      $text = $carry + (New-Object IO.StreamReader $fs).ReadToEnd(); $pos = $fs.Length
      $found = $text.Contains($Pattern)
      $carry = $text.Substring([Math]::Max(0, $text.Length - 200))
    }
    $fs.Dispose()
  } catch { }
}
if (-not $found) { Add-Content $say 'no trace: the line never came'; exit 1 }
$free = (Get-PSDrive E).Free / 1GB
if ($free -lt 20) { Add-Content $say "no trace: only $free GB free"; exit 3 }
Start-Sleep 1
$tmp = "$Root\Work\tmp"
$profileFile = "$tmp\cputrace-$PID.wprp"
[IO.File]::WriteAllText($profileFile, $profileXml)
& wpr -start "$profileFile!Cpu" -filemode -recordtempto $tmp *>&1 | ForEach-Object { "start: $_" } | Add-Content $say
if ($LASTEXITCODE -ne 0) { Add-Content $say "no trace: wpr did not start ($LASTEXITCODE)"; exit 2 }
Add-Content $say "recording since $(Get-Date -Format o)"
Start-Sleep $Seconds
& wpr -stop $out -skipPdbGen *>&1 | ForEach-Object { "stop: $_" } | Add-Content $say
Remove-Item $profileFile -ErrorAction SilentlyContinue
Add-Content $say ("done {0}: exit {1}, {2:N0} MB" -f (Get-Date -Format o), $LASTEXITCODE, ((Get-Item $out -ErrorAction SilentlyContinue).Length / 1MB))
