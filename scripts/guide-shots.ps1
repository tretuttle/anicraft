# Takes the user guide's screenshots (docs/guide/images, ADR 0069): the desktop app at its fixed
# window size (1600 x 940) with the sample creative's banners (scripts/guide-banner.json), one `--open` state per picture, scaled down
# to 1100 px across. Run it after a change that alters what a picture shows, look at every PNG,
# and commit them. The pictures are original work (ATTRIBUTION.md).
#
#   scripts/guide-shots.ps1            # all of them
#   scripts/guide-shots.ps1 library    # only the ones whose name contains "library"
param([string]$Only = "")
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root
$Out = "docs/guide/images"
$Width = 1100

cargo build -p anicraft --bin anicraft -p anicraft-cli --bin anicraft-cli
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root "target" }
$App = Join-Path $TargetDir "debug/anicraft.exe"
if (-not (Test-Path $App)) { $App = Join-Path $TargetDir "debug/anicraft" }
if (-not (Test-Path $App)) { Write-Error "$App was not built" }
$Cli = $App -replace 'anicraft(\.exe)?$', 'anicraft-cli$1'

# picture name, then the --open state ("-" for the window as it starts)
$Shots = @(
  @("workspace", "-"),
  @("document-tabs", "tabs"),
  @("start-screen", "start"),
  @("library", "library"),
  @("onion-skin", "timelinepolish"),
  @("motion-editor", "motion"),
  @("test-movie", "testmovieinside"),
  @("publish-settings", "publish"),
  @("preferences", "prefs"),
  @("audio-to-keyframes", "audiokeys"),
  @("lip-sync", "lipsynced"),
  @("data-chart", "datachart"),
  @("data-table", "datatable")
)
New-Item -ItemType Directory -Force $Out | Out-Null
$Work = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
New-Item -ItemType Directory -Force "$Work/motion" | Out-Null
# A copy of the sample opened on its Billboard, whose button slides in. The Motion Editor moves the
# mark across the banner, so there the headline makes room.
& $Cli new --out "$Work/blank.anicraft" | Out-Null
& $Cli run "$Work/blank.anicraft" scripts/guide-banner.json --save "$Work/takeover.anicraft" | Out-Null
'[{"cmd": "layer.select", "params": {"index": 2}}, {"cmd": "layer.delete", "params": {}}]' | Set-Content "$Work/clear.json"
& $Cli run "$Work/takeover.anicraft" "$Work/clear.json" --save "$Work/motion/takeover.anicraft" | Out-Null
foreach ($s in $Shots) {
  $name, $state = $s
  if ($Only -and -not $name.Contains($Only)) { continue }
  $doc = if ($state -eq "motion") { "$Work/motion/takeover.anicraft" } else { "$Work/takeover.anicraft" }
  $argv = @($doc, "--screenshot", "$Out/$name.png", "--shot-width", "$Width", "--lang", "en")
  if ($state -ne "-") { $argv += @("--open", $state) }
  & $App @argv
  if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
Remove-Item -Recurse -Force $Work
Write-Output "Pictures in ${Out}: look at each one before committing."
