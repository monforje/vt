# Локальная проверка нативного vt.exe в Docker Desktop (Linux containers).
param([string]$VtPath = 'vt.exe')
$ErrorActionPreference = 'Stop'
$vt = (Get-Command $VtPath -CommandType Application -ErrorAction Stop).Source

function Invoke-Vt {
    & $vt @args
    if ($LASTEXITCODE -ne 0) { throw "vt $args завершился с кодом $LASTEXITCODE" }
}

function Invoke-Docker {
    & docker @args
    if ($LASTEXITCODE -ne 0) { throw "docker $args завершился с кодом $LASTEXITCODE" }
}

if ((Invoke-Docker info --format '{{.OSType}}') -ne 'linux') {
    throw 'Переключите Docker Desktop в режим Linux containers.'
}

$id = [guid]::NewGuid().ToString('N').Substring(0, 10)
$root = Join-Path $env:USERPROFILE "vt smoke.$id"
$project = Join-Path $root 'project with spaces'
$site = "vt-platform-smoke-$id"
$variables = 'DOCKER_CONFIG', 'USERPROFILE', 'VT_REPO', 'VT_NO_CONFIG', 'VT_PORT', 'VT_CHROME_DIR', 'VT_NO_SERVE'
$saved = @{}
foreach ($name in $variables) { $saved[$name] = [Environment]::GetEnvironmentVariable($name) }
New-Item -ItemType Directory -Path $project | Out-Null
$started = $false
Push-Location -LiteralPath $project
try {
    if (-not $env:DOCKER_CONFIG) { $env:DOCKER_CONFIG = Join-Path $env:USERPROFILE '.docker' }
    $env:USERPROFILE = $root
    $env:VT_REPO = "vt-platform-smoke/$id"
    $env:VT_NO_CONFIG = '1'
    $env:VT_PORT = '19333'
    Remove-Item Env:VT_CHROME_DIR, Env:VT_NO_SERVE -ErrorAction SilentlyContinue
    Write-Host "Артефакты: $project"

    Invoke-Docker run -d --name $site -p '127.0.0.1::80' nginx:alpine | Out-Null
    $started = $true
    $addr = Invoke-Docker port $site '80/tcp'
    if ($addr -notmatch '^127\.0\.0\.1:(\d+)$') { throw "Неожиданный адрес: $addr" }
    $url = "http://localhost:$($Matches[1])/"
    $ready = $false
    for ($i = 0; $i -lt 15 -and -not $ready; $i++) {
        try {
            $ready = (Invoke-WebRequest -Uri $url -UseBasicParsing -TimeoutSec 2).StatusCode -eq 200
        } catch {
            Start-Sleep -Seconds 1
        }
    }
    if (-not $ready) { throw "Тестовый сайт не ответил: $url" }

    Invoke-Vt chrome install
    Invoke-Vt chrome use (Join-Path $root '.cache/vibe-harness/chrome-headless-shell')
    $doctor = Invoke-Vt doctor --json | Tee-Object -FilePath doctor.json | ConvertFrom-Json
    if (-not $doctor.ok -or $doctor.chrome.source -ne 'chrome use') { throw 'Проверка doctor / chrome use не прошла.' }

    $env:VT_NO_SERVE = '1'
    $cold = Invoke-Vt shot $url --run-name cold --json | Tee-Object -FilePath cold.json | ConvertFrom-Json
    Remove-Item Env:VT_NO_SERVE
    if (-not $cold.ok -or $cold.env.mode -ne 'cold') { throw 'Нет холодной съёмки.' }
    Invoke-Vt serve start
    Invoke-Vt serve status
    $warm = Invoke-Vt shot $url --run-name warm --json | Tee-Object -FilePath warm.json | ConvertFrom-Json
    if (-not $warm.ok -or $warm.env.mode -ne 'serve') { throw 'Нет съёмки через vt serve.' }
    foreach ($mode in 'cold', 'warm') {
        if ((Get-Item -LiteralPath ".vt/runs/$mode/shots/01-shot.png").Length -eq 0) { throw "Пустой PNG: $mode" }
    }
    $diff = Invoke-Vt diff-run cold latest --json | Tee-Object -FilePath diff.json | ConvertFrom-Json
    if (-not $diff.ok -or $diff.frames_compared -ne 1) { throw 'Прогоны не совпали или latest не разрешился.' }
    Write-Host "PASS: $project"
} finally {
    try {
        & $vt serve stop | Out-Null
        if ($started) { & docker rm -f $site | Out-Null }
    } finally {
        Pop-Location
        foreach ($name in $variables) { [Environment]::SetEnvironmentVariable($name, $saved[$name], 'Process') }
    }
}
