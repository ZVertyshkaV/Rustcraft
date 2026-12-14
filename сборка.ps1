# Собирает исходники ПК-версии RustCraft в один Markdown-файл.
# Запуск:  pwsh -File сборка.ps1
# Результат: ВЕСЬ_КОД.md рядом с этим скриптом.

$ErrorActionPreference = 'Stop'
$корень = Split-Path -Parent $MyInvocation.MyCommand.Path
$выход  = Join-Path $корень 'ВЕСЬ_КОД.md'

# Порядок файлов: сначала то, что нужно для разбора бага, потом остальное.
$список = @(
    'README.md'
    'Cargo.toml'
    'crates\pc\Cargo.toml'
    'crates\core\Cargo.toml'
    'crates\pc\src\main.rs'
    'crates\pc\src\app.rs'
    'crates\pc\src\gpu.rs'
    'crates\pc\src\vk.rs'
    'crates\pc\src\win32.rs'
    'crates\pc\src\spirv.rs'
    'crates\pc\src\shaders\ui.vert'
    'crates\pc\src\shaders\ui.frag'
    'crates\pc\src\shaders\world.vert'
    'crates\pc\src\shaders\world.frag'
    'crates\core\src\lib.rs'
    'crates\core\src\ui.rs'
    'crates\core\src\texgen.rs'
    'crates\core\src\mesh.rs'
    'crates\core\src\world.rs'
    'crates\core\src\blocks.rs'
    'crates\core\src\math.rs'
    'crates\core\src\player.rs'
    'crates\core\src\hud.rs'
    'crates\core\src\raster.rs'
    'crates\core\src\save.rs'
)

# spirv_data.rs — это гигантский массив байт, он не нужен для разбора.
# layout_probe.rs — отладочная утилита.

$sb = [System.Text.StringBuilder]::new()

# ---------- Шапка ----------
[void]$sb.AppendLine('# RustCraft — весь код ПК-версии в одном файле')
[void]$sb.AppendLine()
[void]$sb.AppendLine('Игра-клон Minecraft на Rust + Vulkan, без сторонних библиотек:')
[void]$sb.AppendLine('Vulkan вызывается напрямую через `dlopen`/`GetProcAddress`, окно создаётся через Win32 API.')
[void]$sb.AppendLine()
[void]$sb.AppendLine('## Что сломано (главная задача)')
[void]$sb.AppendLine()
[void]$sb.AppendLine('Мир рисуется, но **интерфейс (меню) не виден**, и мир **серый, без текстуры**.')
[void]$sb.AppendLine()
[void]$sb.AppendLine('Проверено и исключено:')
[void]$sb.AppendLine()
[void]$sb.AppendLine('- Вершины интерфейса доходят до видеокарты: 4008 вершин, координаты в пикселях,')
[void]$sb.AppendLine('  первая вершина `[0, 0, 0, 0, 0.04, 0.07, 0.12, 0.7]`.')
[void]$sb.AppendLine('- Атлас текстур загружается верно: обратное чтение дало `R93 G151 B65 A255` в первом пикселе.')
[void]$sb.AppendLine('- Валидация Vulkan включена, ошибок не выдаёт.')
[void]$sb.AppendLine('- Шейдеры собраны, SPIR-V дизассемблирован и сверен — локации и push constants совпадают.')
[void]$sb.AppendLine('- Пайплайн: отсечение выключено (`VK_CULL_MODE_NONE`), тест глубины выключен,')
[void]$sb.AppendLine('  смешивание `SRC_ALPHA`/`ONE_MINUS_SRC_ALPHA` включено.')
[void]$sb.AppendLine('- Дескрипторный набор привязан, push constants переданы, `vkCmdDraw` вызван.')
[void]$sb.AppendLine()
[void]$sb.AppendLine('Ключевой опыт: подмена атласа на **сплошной красный** не дала красного вообще.')
[void]$sb.AppendLine('Значит текстура не попадает в шейдер — и у интерфейса, и у мира одна причина.')
[void]$sb.AppendLine()
[void]$sb.AppendLine('## Оглавление')
[void]$sb.AppendLine()

$нужно = @()
foreach ($f in $список) {
    $полный = Join-Path $корень $f
    if (Test-Path $полный) { $нужно += $f }
}

$i = 1
foreach ($f in $нужно) {
    $якорь = ($f -replace '[\\/]', '-' -replace '[^\w\-]', '') -replace '^-+', ''
    [void]$sb.AppendLine("$i. [$f](#файл-$i--$($f.ToLower() -replace '[\\/]', '-' -replace '\.', ''))")
    $i++
}
[void]$sb.AppendLine()

# ---------- Содержимое ----------
$i = 1
$всего = 0
foreach ($f in $нужно) {
    $полный = Join-Path $корень $f
    $текст = Get-Content -Raw -LiteralPath $полный
    $строк = ($текст -split "`n").Count
    $всего += $строк

    # Расширение → язык для подсветки
    $язык = switch -Regex ($f) {
        '\.rs$'            { 'rust' }
        '\.toml$'          { 'toml' }
        '\.vert$|\.frag$'  { 'glsl' }
        '\.md$'            { 'markdown' }
        default            { '' }
    }

    [void]$sb.AppendLine("---")
    [void]$sb.AppendLine()
    [void]$sb.AppendLine("## Файл $i — ``$f``")
    [void]$sb.AppendLine()
    [void]$sb.AppendLine("Строк: $строк")
    [void]$sb.AppendLine()
    [void]$sb.AppendLine("````$язык")
    [void]$sb.AppendLine($текст.TrimEnd())
    [void]$sb.AppendLine("````")
    [void]$sb.AppendLine()
    $i++
}

[void]$sb.AppendLine('---')
[void]$sb.AppendLine()
[void]$sb.AppendLine("Всего файлов: $($нужно.Count), строк: $всего")

Set-Content -LiteralPath $выход -Value $sb.ToString() -Encoding UTF8
"готово: $выход"
"файлов: $($нужно.Count), строк: $всего, размер: $([math]::Round((Get-Item $выход).Length/1KB,0)) КБ"
