# Chesnov Desktop · с чего начать

**Здесь можно пройти от кровати до пирса, переставить мебель и читать свои книги.** Прототип трёхмерного рабочего стола на Rust и Bevy работает в окне Windows 11 x64. Экраны компьютера и ноутбука декоративные. Замена Explorer — долгосрочная цель. Запуска приложений из сцены, регистрации оболочки и Shell Host пока нет.

## В начале чата

1. Прочитай [правила](../AGENTS.md). Проверь `git status -sb`, `git log -5 --oneline --decorate`, при локальной `main` — `git diff --stat main...HEAD`. Учти незакоммиченные правки. Если Git нет в PATH, проверь `.local\git\cmd\git.exe`.
2. Сверяй рабочую ветку с **кодом, сценой и тестами `main`**. Решения и коммиты ищи в [истории](history.md), при неглубоком клоне — по ссылкам на GitHub.
3. Выбери модуль и тест из таблицы. Для документации и перед слиянием [определи проверки](development.md#проверка-перед-слиянием) через `python scripts/check_docs.py main`. Выводы [экспериментов](experiments.md) перепроверь на целевой версии.

Версии пакета и мира независимы. В [`Cargo.toml`](../Cargo.toml) — `0.15.1-dev`, в окне — [World 2.0](history.md#world-20). R2 и R3 — итерации сцены.

## Где менять и как проверять

[Точка входа](../src/main.rs) передаёт [правила помещений](../src/interactions.rs) в [библиотеку](../src/lib.rs) с системами Bevy. [Walk](../src/walk.rs) хранит позу и режим игрока. [Room](../src/world.rs) по позам объектов определяет, где можно ходить и с чем взаимодействовать. Если вещь видна, но недоступна, проверь `id`, опору, коллизию и выбор действия.

Для [быстрой проверки](development.md#короткий-цикл-разработки) запускай `cargo quick <фильтр>`. Каждый тест GPU запускай отдельно через `cargo quick --ignored <имя>`. Проверь число выполненных тестов.

| Задача | С чего начать | Проверка |
| --- | --- | --- |
| Подъём, камера, бег, фокус и пауза | [walk.rs](../src/walk.rs), [pacing.rs](../src/pacing.rs) | `walk::`, `pacing::` |
| Маршрут, лестницы, берег, невидимые стены | [garden.rs](../src/garden.rs), [lake.rs](../src/lake.rs), [план участка](world.md#план-участка-сверху) | `garden::`, `lake::`, GPU `walk_home` |
| Лампа основного дома, дверь кухни, каменка | [lamp.rs](../src/interactions/lamp.rs), [kitchen.rs](../src/interactions/kitchen.rs), [banya.rs](../src/interactions/banya.rs) | GPU `check_desk_lamp`, `check_kitchen_rules`, `check_steam` |
| Движение дверей, картины, пар | [home.rs](../src/home.rs), [sauna.rs](../src/sauna.rs) | `home::`, `sauna::`, GPU `walk_home`, `check_steam` |
| Подсказка, нажатие и удержание E, перенос, стопки, мяч | [context.rs](../src/handling/context.rs), [handling.rs](../src/handling.rs), [опоры и удары](../src/handling) | `handling::`, GPU `check_context`, `check_hands`, `check_contacts` |
| Кресла, диван, лавки, кровать, шезлонг, подъёмный стол | [seating.rs](../src/seating.rs), [lift.rs](../src/lift.rs), [панель](../src/lift/panel.rs) | `seating::`, `lift::`, GPU `check_standing`, `check_beach` |
| Коллекция, обложки, место на тумбе, чтение в эркере | [library.rs](../src/library.rs), [переплёт](../src/library/binding.rs), [страницы](../src/library/pages.rs) | `library::`, GPU `borrow_and_return`, `check_reading_chair` |
| Разворот, номера PDF, сноски, закладки | [reader.rs](../src/library/reader.rs), [вёрстка, PDF и шейдер](../src/library/reader) | `library::reader::`, GPU `reader_edge`, затем `read_spread` |
| Расстановка, физические тела, загрузка модов | [layout.json](../assets/world/layout.json), [beach.json](../assets/world/beach.json), [world.rs](../src/world.rs), [packs.rs](../src/world/packs.rs) | `world::`, GPU `check_live_profile` |
| Свет, тени сосен, облака, ветер, видимость | [scene.rs](../src/scene.rs), [breeze.rs](../src/breeze.rs), [portal.rs](../src/portal.rs) | `portal::`, GPU `cloud_layers`, `check_surfaces`, `check_pine_shadows` |
| Песок, озеро, отражения и туман | [water.rs](../src/water.rs), [water.wesl](../src/water.wesl), [проверки мерцания](../src/preview/stability.rs) | `water::`, GPU `lake_tilt`, `check_reflections`, `sand_in_shadow` |
| Птицы, шаги, слышимость через двери | [ambience.rs](../src/ambience.rs), [acoustics.rs](../src/acoustics.rs), [карта птиц](../assets/birds.csv) | `ambience::`, [проверка звука](development.md#проверить-звук) |

## Что важно сохранить

- **Маршрут.** Единственный выход — через террасу. Мост ведёт в баню, лестница мимо кухни — на пляж. Расстановку из World 1.0 переноси в [новые координаты](world.md#устройство-сцены).
- **[Предметы](world.md#предметы-и-моды).** Сохраняй `id` для модов, опор и взаимодействий. При замене модели проверь [геометрию и контакты](world.md#как-пересобрать-участок).
- **Личные данные** рядом с EXE — `library.json`, `reading.json`, `desk-memory.json`, `picture-0.png` и `picture-1.png`. [Удаление книги](guide.md#библиотека) меняет только `library.json`. Исходный файл и записи в `reading.json` остаются. Используй тестовые данные. Личные файлы, пути и снимки храни локально.
- **Проверки.** Для кадров, читалки и [замеров](development.md#проверить-сцену-на-gpu) используй 3440 × 1440. Измеряй FPS на оптимизированной сборке конкретного коммита. Цель — 100–120 FPS, запасной ориентир — стабильные 60+. Для [разбора кадра](development.md#разбор-времени-кадра) в тестах есть `CHESNOV_PROFILE`.

## Как обновлять документацию

Обнови руководство в ветке с изменением. В начале [истории](history.md) поставь дату и пометку «Только в ветке». Укажи, что изменилось для пользователя, почему, что проверили и что осталось непроверенным. Дай ссылку на код или PR. После слияния сверь с `main` и замени пометку итоговым коммитом. При необходимости обнови эту страницу.

Опыты записывай в [журнал](experiments.md). При внедрении решения сохрани условия опыта и добавь ссылку на запись в истории.

[Управление](guide.md) · [Мир и моды](world.md) · [Разработка и выпуск](development.md) · [Восстановление Windows](RECOVERY.md) · [Источники ресурсов](CREDITS.md)
