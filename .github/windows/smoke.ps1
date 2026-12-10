param(
  [Parameter(Mandatory)] [string] $Kino,
  [Parameter(Mandatory)] [string] $ReleasedVersion
)

$ErrorActionPreference = 'Stop'

function Invoke-Checked([string] $Label, [scriptblock] $Body) {
  Write-Host "== $Label"
  $ErrorActionPreference = 'Continue'
  & $Body
  if ($LASTEXITCODE -ne 0) { throw "$Label failed with exit code $LASTEXITCODE" }
  $ErrorActionPreference = 'Stop'
}

$fixtures = $PSScriptRoot
$Kino = (Resolve-Path $Kino).Path
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$node = Split-Path (Get-Command node.exe).Source
$work = Join-Path $env:RUNNER_TEMP "$([char]0xC1)ngel Test"
New-Item -ItemType Directory -Force $work | Out-Null

$env:PATH = "$env:SystemRoot\System32;$env:SystemRoot;$env:SystemRoot\System32\WindowsPowerShell\v1.0;$node"
$env:KINO_CACHE_DIR = Join-Path $work 'kino cache'
foreach ($tool in 'sha256sum', 'shasum', 'ffmpeg') {
  if (Get-Command $tool -ErrorAction SilentlyContinue) { throw "$tool must not be on PATH in this test" }
}

$base = "https://github.com/trogui/kino/releases/download/v$ReleasedVersion"
$zip = Join-Path $work 'kino.zip'
Invoke-Checked 'download released kino zip' { curl.exe -fsSL --retry 3 -o $zip "$base/kino-$ReleasedVersion-x86_64-pc-windows-msvc.zip" }
$env:KINO_TEST_ZIP = $zip
$env:KINO_TEST_OUT = Join-Path $work 'npm out'
$env:KINO_TEST_WRAPPER = Join-Path $repo 'npm\bin\kino.js'
$env:KINO_TEST_EXE = "kino-$ReleasedVersion-x86_64-pc-windows-msvc\kino.exe"
Invoke-Checked 'npm wrapper extraction' { node (Join-Path $fixtures 'extract.js') }

$env:KINO_ULTRAFAST_WIN_URL = "$base/ultrafast-0.3.0-x86_64-pc-windows-gnu.zip"
Invoke-Checked 'kino doctor --install' { & $Kino doctor --install --json }
$cache = Join-Path $env:KINO_CACHE_DIR 'ultrafast\0.3.0'
foreach ($exe in 'ultrafast.exe', 'ffmpeg.exe', 'ffprobe.exe') {
  if (-not (Test-Path (Join-Path $cache $exe))) { throw "$exe was not installed in $cache" }
}

Remove-Item (Join-Path $cache 'ffmpeg.exe')
Invoke-Checked 'kino doctor --install repairs ffmpeg' { & $Kino doctor --install --json | Out-Null }
if (-not (Test-Path (Join-Path $cache 'ffmpeg.exe'))) { throw 'doctor --install did not restore ffmpeg.exe' }

$demo = Join-Path $work 'demo'
New-Item -ItemType Directory -Force $demo | Out-Null
$report = & $Kino doctor
if (-not ($report -match 'cannot use the GPU')) { throw 'doctor did not explain the missing Vulkan driver' }
Copy-Item (Join-Path $fixtures 'smoke.kino.json'), (Join-Path $fixtures 'page.html') $demo
Set-Location $demo
Invoke-Checked 'install playwright' { npm.cmd init -y | Out-Null; npm.cmd install --no-fund --no-audit playwright@1.55.0 }
$env:PLAYWRIGHT_BROWSERS_PATH = Join-Path $work 'browsers'
Invoke-Checked 'install chromium' { node node_modules\playwright\cli.js install chromium }

$spec = @{
  url = ([Uri](Join-Path $demo 'page.html')).AbsoluteUri
  out_dir = 'captures'
  viewport = @(640, 360)
  scale = 1
  clips = @(
    @{ name = 'step'; mode = 'step'; steps = @(@{ action = 'click'; selector = '#go' }, @{ action = 'wait'; ms = 200 }) },
    @{ name = 'live'; mode = 'realtime'; steps = @(@{ action = 'click'; selector = '#go' }, @{ action = 'wait'; ms = 300 }) }
  )
} | ConvertTo-Json -Depth 6
[IO.File]::WriteAllText((Join-Path $demo 'demo.capture.json'), $spec)
Invoke-Checked 'kino capture' { & $Kino capture demo.capture.json }
foreach ($clip in 'step', 'live') {
  Invoke-Checked "probe $clip.mp4" { & (Join-Path $cache 'ffprobe.exe') -v error -show_entries stream=codec_name,width,height -of csv=p=0 "captures\$clip.mp4" }
}

Invoke-Checked 'kino check' { & $Kino check smoke.kino.json --no-uf }

$loader = Get-ChildItem $env:PLAYWRIGHT_BROWSERS_PATH -Recurse -Filter 'vulkan-1.dll' | Select-Object -First 1
if (-not $loader) { throw 'no Vulkan loader found in the Chromium download' }
Copy-Item $loader.FullName $cache
$mesa = Join-Path $env:RUNNER_TEMP 'mesa'
$mesaZip = Join-Path $work 'mesa.7z'
Invoke-Checked 'download Mesa lavapipe' { curl.exe -fsSL --retry 3 -o $mesaZip 'https://github.com/pal1000/mesa-dist-win/releases/download/26.3.1/mesa3d-26.3.1-release-msvc.7z' }
if ((Get-FileHash $mesaZip).Hash -ne '64e84cf13d67dd354640bf443ed0445e6a83afd06a5729f0750b3744d633b3f1') { throw 'Mesa checksum mismatch' }
Invoke-Checked 'extract Mesa' { & "$env:ProgramFiles\7-Zip\7z.exe" x $mesaZip "-o$mesa" -y | Out-Null }
$icd = Get-ChildItem (Join-Path $mesa 'x64') -Filter 'lvp_icd*.json' | Select-Object -First 1
if (-not $icd) { throw 'no lavapipe driver manifest found' }
$drivers = 'HKLM:\SOFTWARE\Khronos\Vulkan\Drivers'
New-Item $drivers -Force | Out-Null
New-ItemProperty $drivers -Name $icd.FullName -Value 0 -PropertyType DWord -Force | Out-Null

$env:VK_LOADER_DEBUG = 'error,warn,driver'
Invoke-Checked 'ultrafast info' { & (Join-Path $cache 'ultrafast.exe') info }
Remove-Item Env:VK_LOADER_DEBUG
Invoke-Checked 'kino doctor with a Vulkan driver' { & $Kino doctor }
Invoke-Checked 'kino frame' { & $Kino frame smoke.kino.json --at 0.5 -o frame.png }
Invoke-Checked 'kino render' { & $Kino render smoke.kino.json -o out.mp4 --no-history }
$streams = & (Join-Path $cache 'ffprobe.exe') -v error -show_entries stream=codec_name,nb_frames -of csv=p=0 out.mp4
Write-Host ($streams -join '; ')
if (-not ($streams -match '^h264,30')) { throw 'out.mp4 does not have 30 H.264 frames' }
if (-not ($streams -match '^aac')) { throw 'out.mp4 has no AAC audio' }
New-Item -ItemType Directory -Force (Join-Path $repo 'smoke-output') | Out-Null
Copy-Item frame.png, out.mp4 (Join-Path $repo 'smoke-output')
