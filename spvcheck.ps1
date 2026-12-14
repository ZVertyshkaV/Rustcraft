# Проверка SPIR-V шейдера рельефа за один запуск.
#
# Что делает:
#   1) собирает rustcraft-pc в release;
#   2) запускает с RUSTCRAFT_SPV_DEBUG=1, получает full.spv;
#   3) гоняет spirv-val и печатает ошибку;
#   4) при ошибке показывает 8 инструкций вокруг указанной строки.
#
# Пример:  .\spvcheck.ps1
#          .\spvcheck.ps1 -NoBuild      # без пересборки
param(
    [switch]$NoBuild
)

$ErrorActionPreference = 'Continue'
$root = 'C:\Users\VIP KAZAX\Documents\deepseek-harness\default-workspace\rustcraft'
$val  = 'C:\VulkanSDK\1.4.363.1\Bin\spirv-val.exe'
Set-Location $root

# ---------- 1. Сборка ----------
if (-not $NoBuild) {
    $build = cargo build -p rustcraft-pc --release 2>&1
    $errors = $build | Select-String -Pattern '^error' -Context 0,6
    if ($errors) {
        Write-Host '=== ОШИБКА СБОРКИ ===' -ForegroundColor Red
        $errors | Select-Object -First 3 | ForEach-Object {
            Write-Host $_.Line -ForegroundColor Red
            $_.Context.PostContext | ForEach-Object { Write-Host "    $_" }
        }
        exit 1
    }
    Write-Host 'сборка: ок' -ForegroundColor Green
}

# ---------- 2. Генерация full.spv ----------
Remove-Item 'full.spv' -ErrorAction SilentlyContinue
$env:RUSTCRAFT_SPV_DEBUG = '1'
$out = & "$root\target\release\rustcraft.exe" 2>&1
$out | Select-Object -Last 1 | ForEach-Object { Write-Host "генератор: $_" }
if (-not (Test-Path 'full.spv')) {
    Write-Host 'full.spv не создан' -ForegroundColor Red
    exit 1
}
$size = (Get-Item 'full.spv').Length
Write-Host ("full.spv: {0} байт" -f $size)

# ---------- 3. Валидация ----------
$valOut = & $val --target-env vulkan1.1 'full.spv' 2>&1
if (-not $valOut) {
    Write-Host '=== spirv-val: ПРОШЁЛ ===' -ForegroundColor Green
    exit 0
}

Write-Host '=== spirv-val: ОШИБКА ===' -ForegroundColor Yellow
$line = $null
foreach ($l in $valOut) {
    Write-Host $l -ForegroundColor Yellow
    if ($l -match 'line (\d+)') { $line = [int]$Matches[1] }
}

# ---------- 4. Контекст вокруг места ошибки ----------
if ($line) {
    $from = [Math]::Max(1, $line - 6)
    $to   = $line + 4
    Write-Host ''
    Write-Host ("--- инструкции {0}..{1} ---" -f $from, $to)
    & "$root\dis2.ps1" -Path 'full.spv' -From $from -To $to
}
