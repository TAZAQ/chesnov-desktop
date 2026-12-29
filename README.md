# Chesnov Desktop

[![Windows x64](https://github.com/TAZAQ/chesnov-desktop/actions/workflows/windows.yml/badge.svg?branch=main)](https://github.com/TAZAQ/chesnov-desktop/actions/workflows/windows.yml)

Экспериментальная трёхмерная оболочка для Windows 11 на Rust. Сейчас готова только инфраструктура. Тестовый `chesnov-desktop.exe` выводит версию и завершается. Запуск не меняет настройки Windows.

## Проверить сборку

В [Actions](https://github.com/TAZAQ/chesnov-desktop/actions/workflows/windows.yml) открой успешный запуск ветки `main` и скачай артефакт `windows-x64`. Распакуй внешний архив в пустую папку. Внутри лежат переносимый ZIP и его SHA-256. В PowerShell из этой папки выполни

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

Контрольная сумма позволяет проверить целостность архива. Тестовый EXE пока без цифровой подписи. Используй сборку из доверенного коммита.

## Собрать локально

Нужны Git, rustup с хостом x64 MSVC, Visual Studio Build Tools с C++ и Windows SDK, PowerShell 7.3 или новее. Точную версию Rust задаёт `rust-toolchain.toml`. Запускай из корня проекта без прав администратора.

```powershell
powershell.exe -NoProfile -File .\tests\RestorePoint.Tests.ps1
pwsh -NoProfile -File .\scripts\Build.ps1
```

Первая команда проверяет реакцию на успешное и пропущенное создание точки с помощью подставных функций. Вторая запускает rustfmt, Clippy и тесты с зафиксированными зависимостями, собирает EXE под Windows x64, распаковывает ZIP во временную папку, сверяет бинарник и запускает его оттуда. Результат находится в `dist/`.

## Выпуск

- PR в `main`, изменения в `main` и ручной запуск создают артефакт на 14 дней. Каждый архив содержит версию и короткий идентификатор собранного коммита в имени. Для PR это тестовое слияние GitHub.
- Для релиза обнови версию в `Cargo.toml` и `Cargo.lock`. После успешной проверки в `main` отправь тег вида `vX.Y.Z`, совпадающий с версией. Отдельная задача проверит SHA-256 и создаст черновик GitHub Release. Публикация ручная.
- Сохраняй последнюю рабочую версию отдельно. Артефакты Actions имеют ограниченный срок хранения.

## Откат

**Сборка.** Закрой текущий экземпляр и запусти предыдущую проверенную версию из её папки. Установки, автозагрузки и обновления на месте пока нет.

**Код.** Для отмены изменения создай отдельную ветку от актуальной `main`, выполни `git revert <SHA>` для нужного squash-коммита и открой PR. Чтобы изучить исходное состояние без изменений текущей папки, используй `git worktree add --detach ../chesnov-baseline 5769ce11fbd326183db8730d2145fc3a179baab9`.

**Windows.** Перед системными экспериментами следуй [порядку восстановления](RECOVERY.md). Создание точки не входит в сборку.

## План проверок Shell Host

Когда начнём писать Shell Host, отделим принятие решений от запуска процессов и системных часов. В тестах будем передавать события и проверять, какие действия выбрал хост. Оба инструмента пока только в плане.

- **[Stateright](https://docs.rs/stateright/)**. Описать конечную модель запуска, ожидания готовности, падения, повторной попытки и восстановления. Проверить, что в одном сеансе активен только один владелец оболочки, а последняя рабочая версия сохраняется до подтверждения новой. После исчерпания лимита перезапусков хост должен перейти к запуску Explorer, а при его отказе или тайм-ауте открыть аварийный интерфейс.
- **[Proptest](https://docs.rs/proptest/)**. Подавать в реальную логику хоста сгенерированные последовательности сбоев, тайм-аутов и повторных уведомлений. Например, после перезапуска запоздалый сигнал готовности от старого процесса не должен подтверждать новую версию. Сохранять минимальный сценарий сбоя как регрессионный тест в CI.

Проверки модели охватывают только заданные состояния и события. Перед сменой оболочки отдельно проверить восстановление в тестовой Windows и выполнить [порядок восстановления](RECOVERY.md). Оценку Blood отслеживаем в [issue #2](https://github.com/TAZAQ/chesnov-desktop/issues/2).
