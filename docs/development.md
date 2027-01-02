# Сборка, проверки и выпуск

[Карта проекта](README.md) · [История фич](history.md)

## Проверить сборку

В PowerShell открой `dist/` или распакуй артефакт `windows-x64` из [Actions](https://github.com/TAZAQ/chesnov-desktop/actions/workflows/windows.yml) в пустую папку и перейди в неё. В папке должен быть один переносимый ZIP с файлом SHA-256.

```powershell
$zip = Get-Item .\chesnov-desktop-*-windows-x64-*.zip -ErrorAction Stop
if (@($zip).Count -ne 1) { throw 'Expected exactly one build' }
$expected = (Get-Content -LiteralPath "$($zip.FullName).sha256" -Raw -ErrorAction Stop).Split(' ')[0]
if ((Get-FileHash $zip.FullName -Algorithm SHA256 -ErrorAction Stop).Hash -ne $expected) { throw 'Checksum mismatch' }
$dest = Join-Path $zip.DirectoryName $zip.BaseName
if (Test-Path -LiteralPath $dest) { throw 'Destination already exists' }
Expand-Archive -LiteralPath $zip.FullName -DestinationPath $dest -ErrorAction Stop
& "$dest\chesnov-desktop.exe"
```

SHA-256 проверяет целостность архива. EXE без цифровой подписи, поэтому выбирай доверенный коммит.

## Собрать локально

Для документации нужны Git и Python 3.8 или новее. Для сборки добавь rustup (x64 MSVC), Visual Studio Build Tools с C++ и Windows SDK. Версию Rust задаёт `rust-toolchain.toml`. Работай из корня проекта без прав администратора.

Запускай `RestorePoint.Tests.ps1` в Windows PowerShell (`powershell.exe`), `Build.ps1` — в PowerShell 7.3 или новее (`pwsh`). Политика выполнения в каждой оболочке должна разрешать запуск этих скриптов.

### Короткий цикл разработки

Редактируй [копию планировки](world.md#предметы-и-моды) на ходу через `--layout`. Для Rust выбери [команду Cargo](../.cargo/config.toml). Запускай по одной сборке. При фильтрации убедись, что выполнился хотя бы один тест.

| Команда | Когда применять |
| --- | --- |
| `.\scripts\Iterate.ps1` | Проверить читалку или другой модуль (`-Filter seating::`). Скрипт проверяет число тестов и пишет время в `target/iteration.jsonl` |
| `.\scripts\Iterate.ps1 -Book 'C:\Books\sample.pdf'` | Проверить переход по номеру, закладку и повторное открытие PDF в 3440 × 1440. Без своего PDF используй `-Gpu` |
| `cargo quick --ignored reader_edge` | На GPU без сцены и PDF проверить сглаживание краёв книги и убедиться, что линия сноски толщиной в пиксель остаётся прямой. Кадр 3440 × 1440 в `target/preview/reader-edge.png` |
| `cargo quick-check` | Проверить типы в коде и тестах без линковки |
| `cargo quick library::` | Запустить тесты одного модуля |
| `cargo quick` | Прогнать все обычные тесты приложения без интеграционного запуска EXE |
| `cargo quick --ignored borrow_and_return` | Проверить перенос и возврат книги на GPU. Имя теста можно заменить |
| `cargo look` | Подбирать расстановку и ракурсы без перезагрузки сцены |
| `cargo plan` | Построить план участка и границы ходьбы в `target/preview/world-plan.html` |
| `cargo quick-build` | Собрать локальный EXE для игры без упаковки |

**Номера страниц PDF.** `read_spread` вычисляет ожидаемый лист с тем же смещением `prefix`, что и читалка. Сверь печатный номер на `target/preview/reader-open.png` с оригиналом. Через `CHESNOV_TEST_BOUNDS` можно задать ожидаемые границы внутренних листов (`начало-конец`).

**Правила помещений.** При запуске EXE передаёт [правила](../src/interactions.rs) библиотеке через ресурс Bevy `RoomRules`. При правке [лампы](../src/interactions/lamp.rs), [двери кухни](../src/interactions/kitchen.rs) или [каменки](../src/interactions/banya.rs) Cargo пересобирает EXE со всеми тремя модулями. Если [интерфейс](../src/lib.rs), общие системы и встроенные ресурсы прежние, Cargo берёт библиотеку из кэша. В её тестах модули подключены по `#[cfg(test)]`. Запусти `cargo quick` и профильный тест GPU.

**Серия правок.** Проверь `target/preview/live/` на чужие и несохранённые в Git правки. Один раз запусти `cargo look`. В этом каталоге появятся `layout.json` и `views.json` (камера). Сохрани правки в любом из них. После `Preview ready` открой `target/preview/view-0.png`. Без правок новых кадров нет, при ошибке JSON остаётся предыдущий.

Пример `views.json` для тумбы и террасы

```json
{"full":false,"views":[[0.82,3.58,1.06,0.84,4.996],[0,-3.1,0,1.1,-13]]}
```

Для контрольного кадра смени `full` с `false` (1720 × 720) на `true` (3440 × 1440). Сеанс завершится при сохранении `{"full":false,"views":[]}` или после двух минут без правок. Черновик расстановки останется. Перенеси выбранные правки в `assets/world/layout.json` и проверь их отдельно. После изменения Rust или замены моделей перезапусти `cargo look`.

**Один запуск.** Задай один или несколько ракурсов в метрах. Первые два числа — позиция игрока (X, Z), остальные — точка взгляда (X, Y, Z). За одну загрузку получишь `target/preview/view-0.png`, `view-1.png` и т. д. Смена координат и разрешения не требует пересборки.

```powershell
$env:CHESNOV_VIEWS='[[0.82,3.58,1.06,0.84,4.996],[0,-3.1,0,1.1,-13]]'
try {
    $env:CHESNOV_PILOT='1'
    cargo quick --ignored peek_views
    Remove-Item Env:CHESNOV_PILOT
    cargo quick --ignored peek_views
} finally {
    Remove-Item Env:CHESNOV_VIEWS,Env:CHESNOV_PILOT -ErrorAction SilentlyContinue
}
```

Для малых правок достаточно профильных тестов и при необходимости контрольного кадра. Записывай видео только по запросу.

`quick` и `quick-build` берут зависимости Windows x64 из `target`. Первая сборка может занять несколько минут. [Локальный профиль](../.cargo/quick.toml) включает для приложения инкрементальную сборку, отладочные проверки и проверку переполнения.

С `dev-assets` приложение читает с диска модели и текстуры `assets/world` из [списка сборки](../build.rs), `assets/desktop.png`, `assets/creekwood.rgb9e5` и `src/library/reader/reader.wesl`. После их замены перезапусти приложение. При изменении списка или встроенных ресурсов, включая `assets/clouds.png` и `src/clouds.wesl`, повтори сборку.

На Windows x64 используй [общий `rust-lld` из Rust](../.cargo/config.toml) для тестов и обычной сборки. Смена линковщика пересобирает зависимости каждого профиля. Для разовой диагностики задай `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=link.exe` в отдельном сеансе.

**EXE из `cargo quick-build` привязан к этой копии проекта.** Путь совпадает с обычной сборкой — `target/x86_64-pc-windows-msvc/release/chesnov-desktop.exe`. На другой компьютер передавай проверенный архив из `dist/`.

### Проверка перед слиянием

В ветке выполни `python scripts/check_docs.py main`. [Скрипт](../scripts/check_docs.py) учитывает новые файлы вне индекса, проверяет локальные ссылки и якоря Markdown, пропускает внешние URL и блоки кода. При доступной базе запускает `git diff --check`.

- **`docs`** — изменены только Markdown в `docs/`, `README.md`, `AGENTS.md`, `RECOVERY.md` или `assets/CREDITS.md`. Проверь содержание. Сборка не нужна.
- **`code`** — другие изменения, пустая разница или недоступная база. Команды ниже проверят форматирование, запустят Clippy, тесты и тестовый EXE с `--version` без упаковки ZIP. Если `CARGO_PROFILE_DEV_DEBUG` не задан, на время сборки используется `0`, как в `quick-check`.

```powershell
powershell.exe -NoProfile -File .\tests\RestorePoint.Tests.ps1
pwsh -NoProfile -File .\scripts\Build.ps1 -CheckOnly
```

При изменении выбора проверок запусти `python -m unittest discover -s tests -p test_docs.py`, при изменении упаковки — полную проверку. После пуша сверь удалённый коммит, проведи [локальный аудит](../AGENTS.md) и сообщи статус CI или ссылку. Сохраняй кэш Cargo, `incremental` и актуальные тестовые EXE. До версии 1.0 жди CI только по запросу.

### Полная проверка выпуска

```powershell
powershell.exe -NoProfile -File .\tests\RestorePoint.Tests.ps1
pwsh -NoProfile -File .\scripts\Build.ps1
```

Первая команда имитирует создание и пропуск точки восстановления. Вторая запускает rustfmt, Clippy и тесты с зафиксированными зависимостями, собирает EXE для Windows x64, распаковывает ZIP во временную папку, сверяет EXE и запускает его оттуда с `--version`. Результат в `dist/`.

### Проверить звук

`cargo test --locked --workspace` проверяет чередование голосов, громкость в доме и на террасе, затухание, стык петли и привязку звука к камере. Для проверки устройства по умолчанию задай `$env:CHESNOV_AUDIO_DEVICE=1`, запусти `cargo test --locked bevy_player_tracks_the_listener`, затем выполни `Remove-Item Env:CHESNOV_AUDIO_DEVICE`. В этом тесте микшер заглушён.

В `target/forest-sampler.pcm` тест пишет стерео тем же микшером с короткими паузами, чтобы за 45 секунд прозвучали все пять голосов. Камера поворачивается в комнате, проходит вдоль стекла и между 14-й и 18-й секундами выходит на террасу. На 32-й секунде наступают сумерки. Для прослушивания экспортируй запись через FFmpeg.

```powershell
ffmpeg -n -f s16le -ar 24000 -ac 2 -i target/forest-sampler.pcm target/forest.wav
```

В записи по четыре шага на каждом покрытии. Сначала в сланцах, затем босиком.

```powershell
cargo test --locked listen_to_the_paving_edge -- --ignored
ffmpeg -n -f s16le -ar 24000 -ac 2 -i target/steps.pcm -af volume=21dB target/steps.wav
```

### Проверить сцену на GPU

Для кадров, читалки и замеров [текстура камеры и тестовое окно](../src/preview.rs) имеют размер 3440 × 1440. Игра стартует в окне 1280 × 800, на полном экране подстраивается под монитор. Цикл ниже запускает каждый сценарий в отдельном процессе.

```powershell
foreach ($test in 'walk_home','check_surfaces','check_hands','check_chairs','check_context','check_contacts','check_seating','check_standing','check_beach','check_desk_lamp','check_kitchen_rules','check_steam','check_reading_chair','borrow_and_return','lake_tilt') {
    cargo quick --ignored $test
    if ($LASTEXITCODE) { throw $test }
}
```

Кадры попадают в `target/preview`. Сценарий `lake_tilt` проверяет отражение при смене разрешения и освещения в `target/lake-tilt`.

Если задана `CHESNOV_FILM`, `render_walkthrough` пишет видео со звуком через FFmpeg. Даже `0` включает запись. Чтобы её отключить, выполни `Remove-Item Env:CHESNOV_FILM -ErrorAction SilentlyContinue`.

**Мерцание.** `cargo quick --ignored check_surfaces` останавливает игровое время и сравнивает яркость центральной области каждого ракурса на восьми кадрах с временным сглаживанием. Тест выдаёт ошибку, если более 0,5% пикселей области меняются минимум на 32 уровня из 255. В `target/surfaces` остаются исходные виды, карты перепадов яркости и `variation.csv`.

**Отражения.** `cargo quick --ignored check_reflections` проверяет шаг вдоль воды в трёх ракурсах 3440 × 1440 по 35 последовательных кадров. Тест считает скачком изменение яркости пикселя минимум на 32 уровня из 255 в одну сторону относительно обоих соседних кадров. Допустим один скачок на 50 000 сравнений. Тест также исключает застывшее отражение. Разница между началом и концом шага должна превышать удвоенное среднее изменение за кадр. Кадры и `flashes.csv` — в `target/reflections`.

Для `peek_views`, `check_reflections` и `preview::measure_hike` свет задаёт `CHESNOV_LIGHT` (`dawn`, `day`, `sunset` или `dusk`).

Для замеров используй обычную оптимизированную сборку и не запускай другие графические тесты одновременно.

```powershell
$tests = 'preview::measure_lake','preview::measure_hike','preview::costs::measure_costs'
foreach ($test in $tests) {
    cargo test --locked --release --target x86_64-pc-windows-msvc --lib -- --test-threads=1 --ignored --nocapture --exact $test
    if ($LASTEXITCODE) { throw $test }
}
$env:CHESNOV_FULL_REFLECTION='1'
try {
    cargo test --locked --release --target x86_64-pc-windows-msvc --lib -- --test-threads=1 --ignored --nocapture --exact preview::costs::measure_costs
} finally {
    Remove-Item Env:CHESNOV_FULL_REFLECTION
}
```

- `target/lake` — одни и те же ракурсы при разном свете и `frames.csv`. Перед каждым ракурсом — прогрев.
- `target/hike.csv` — два прохода от дома до конца пирса и обратно за запуск. Строки содержат координаты, состояние подготовки шейдеров и число загруженных мешей и изображений. Днём замер начинается сразу после вступления, иначе игра сначала переключает свет и лампу и прогревает 48 кадров. Каждый запуск перезаписывает CSV.
- `target/costs.csv` и `target/costs-full.csv` сравнивают одинаковые повороты камеры, отключение отдельных групп и полное разрешение отражения.

`python scripts/measurements.py` сводит замеры по участкам и ракурсам в `target/summary.csv`. Средний FPS считают по суммарному времени кадров, 1% low — по средней длительности самого медленного процента кадров. Их число округляют вверх.

Тесты рендерят в текстуру 3440 × 1440 без вывода на монитор. В очереди до двух кадров. Интервал обновлений включает ожидание видеокарты. Время CPU до конца основного обновления может перекрываться с работой потока рендеринга. Столбец GPU показывает разность временных меток конца и начала графа рендеринга, если адаптер их поддерживает. Измерители доступны только в тестах.

### Разбор времени кадра

Запускай `preview::measure_hike` отдельным процессом. Для сравнения версий запиши план питания Windows (`powercfg /getactivescheme`) и не меняй его между запусками. Для заката замени `dawn` на `sunset`.

```powershell
$env:CHESNOV_LIGHT='dawn'
$env:CHESNOV_PROFILE='1'
try {
    cargo test --locked --release --target x86_64-pc-windows-msvc --lib -- --test-threads=1 --ignored --nocapture --exact preview::measure_hike
} finally {
    Remove-Item Env:CHESNOV_LIGHT,Env:CHESNOV_PROFILE
}
```

После прохода [профиль](../src/preview/timings/profile.rs) в `target/frame_profile.csv` содержит N−1 строк для N кадров. Столбцы до `handoff_ms` включительно идут по порядку от начала рендера i до начала i+1. `submit_ms` — завершение и отправка буферов команд, `poll_ms` — ожидание предыдущей отправки в тесте, `handoff_ms` — всё от конца ожидания до следующего рендера, включая перенос данных из основного мира.

При конвейерном рендеринге сопоставляй `index = i` в профиле со строкой данных `i + 1` в `hike.csv`. Считай строки с нуля по обоим кругам подряд, пропуская заголовок. Поле `frame` обнуляется на каждом круге, поэтому сквозной номер строки равен `(pass − 1) × длина_круга + frame`.

`CHESNOV_PROFILE=stages` разбивает `pre_graph_ms` на подготовку видов, очередь с сортировкой и подготовку ресурсов. Такое разделение может снизить параллелизм Bevy. Сверяй выводы с режимом `1`. Столбец `gpu_gap_after_ms` показывает интервал между концом графа i и началом i+1. В нём могут выполняться другие команды GPU. Времена CPU и GPU не складываются.

В Windows каждые 60 кадров записываются отметка времени Unix в миллисекундах и накопительные счётчики в единицах по 100 нс. Для загрузки процесса раздели приращение суммы `user` и `kernel` на реальное время между отсчётами в тех же единицах и число логических процессоров. Для `main_thread` и `render_thread` дели только на время, каждый поток учитывается отдельно от задач пула. В системных счётчиках `system_kernel` включает `idle`. Частота CPU измеряется отдельно от игры.

## Выпуск

- [Windows x64](../.github/workflows/windows.yml) в PR сравнивает тестовое слияние с базой, при обновлении `main` — результат с предыдущей вершиной. Если в неглубоком клоне нет предыдущего коммита, включаются проверки кода.
- CI кэширует индекс и архивы реестра Cargo, `~/.cargo/git/db` и `target/debug/build` с исключением `chesnov-desktop/**`. Каталоги `target/debug/deps` и `target/debug/.fingerprint` в кэш не входят. Ключ учитывает платформу, версию инструментов, настройки Cargo, манифест и файл блокировки.
- Для ZIP запусти workflow вручную или отправь тег выпуска. В имени ZIP указаны версия и короткий хеш коммита. Артефакт `windows-x64` хранится 14 дней.
- Для релиза обнови версию в `Cargo.toml` и `Cargo.lock`. После успешной проверки в `main` отправь тег вида `vX.Y.Z`, совпадающий с версией. Отдельная задача проверит SHA-256 и создаст черновик GitHub Release. Публикация ручная.
- Храни последнюю рабочую версию отдельно.

## Откат

**Сборка.** Закрой приложение и запусти предыдущую проверенную версию из её папки. Установки, автозагрузки и обновления на месте пока нет.

**Код.** В новой ветке от актуальной `main` выполни `git revert <SHA>` для нужного squash-коммита и открой PR. Если исходный коммит есть в локальной истории, открой его отдельно командой `git worktree add --detach ../chesnov-baseline 5769ce11fbd326183db8730d2145fc3a179baab9`.

**Windows.** Перед системными экспериментами следуй [порядку восстановления](RECOVERY.md). Создание точки не входит в сборку.

## План проверок Shell Host

Хост и оба инструмента пока в планах. Чтобы проверять решения хоста по событиям, отделим его логику от запуска процессов и системных часов.

- **[Stateright](https://docs.rs/stateright/)**. Смоделировать запуск, ожидание готовности, сбои, повторы и восстановление. В сеансе должен быть один владелец оболочки. До подтверждения новой версии сохранять последнюю рабочую. Исчерпав попытки перезапуска, запустить Explorer, при отказе или тайм-ауте открыть аварийный интерфейс.
- **[Proptest](https://docs.rs/proptest/)**. Проверять логику хоста на сгенерированных последовательностях сбоев, тайм-аутов и повторных уведомлений. Запоздалый сигнал готовности от старого процесса не должен подтверждать новую версию. Минимальный сценарий сбоя сохранять как тест в CI.

Модель охватывает только заданные состояния и события. Перед сменой оболочки проверить откат в тестовой Windows и выполнить [порядок восстановления](RECOVERY.md). Оценка Blood — в [issue #2](https://github.com/TAZAQ/chesnov-desktop/issues/2).
