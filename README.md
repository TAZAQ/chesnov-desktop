# Chesnov Desktop

[![Windows x64](https://github.com/TAZAQ/chesnov-desktop/actions/workflows/windows.yml/badge.svg?branch=main)](https://github.com/TAZAQ/chesnov-desktop/actions/workflows/windows.yml)

Экспериментальная трёхмерная оболочка для Windows 11 на Rust и Bevy. В **World 2.0** коттедж, баня, кухня и беседка стоят на одном склоне у озера. Прототип работает в отдельном окне и оставляет Explorer на месте. Базовая сцена и звук встроены в EXE. Установка и сеть для прогулки не требуются.

## Быстрый старт

[Проверь и распакуй сборку Windows x64](docs/development.md#проверить-сборку), запусти `chesnov-desktop.exe`. Пробел пропускает подъём с кровати. Ходи на **WASD**, осматривайся с зажатой **ПКМ**. Нажми **E** для действия или удерживай для переноса предмета. Выход из дома ведёт через террасу.

## Документация

- **[С чего начать в новом чате](docs/README.md)** · [История фич и решений](docs/history.md) · [Журнал экспериментов](docs/experiments.md)
- [Первая прогулка](docs/guide.md#первая-прогулка) · [Библиотека](docs/guide.md#библиотека) · [Чтение](docs/guide.md#чтение) · [Мебель](docs/guide.md#мебель) · [Звук](docs/guide.md#как-послушать-лес)
- [План участка и границы ходьбы](docs/world.md#план-участка-сверху) · [Предметы и моды](docs/world.md#предметы-и-моды) · [Сборка сцены](docs/world.md#как-пересобрать-участок) · [Источники ресурсов](docs/CREDITS.md)
- [Собрать локально](docs/development.md#собрать-локально) · [Короткий цикл разработки](docs/development.md#короткий-цикл-разработки) · [Перед слиянием](docs/development.md#проверка-перед-слиянием) · [Полная проверка](docs/development.md#полная-проверка-выпуска) · [Выпуск](docs/development.md#выпуск) · [Откат](docs/development.md#откат)
- [Восстановление Windows](docs/RECOVERY.md) · [Правила для агентов](AGENTS.md)

## План проверок Shell Host

Замена Explorer остаётся будущим этапом. [План проверок запуска и восстановления](docs/development.md#план-проверок-shell-host) хранится вместе с инструкциями для разработчиков.
