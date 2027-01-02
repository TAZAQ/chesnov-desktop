# Звук, модели и материалы Chesnov Desktop

Пути к ресурсам указаны относительно [assets/](../assets). Описание ранних сцен сохранено для истории.

## Звуки леса

Восемь звуков созданы для проекта с помощью OpenAI Sound. Это художественная имитация летнего леса. В роли дневных голосов выступают чёрный дрозд, большая синица, зяблик и кукушка. В сумерках слышна сова. При подготовке в FFmpeg обрезаны паузы, подстроены уровни и частотный диапазон. У кукушки и совы понижен тон. В папке `audio` лежат готовые файлы PCM S16LE, 24 000 Гц, без заголовков. `bed.pcm` содержит два канала, у каждого голоса один канал. Файлы `stone.pcm` и `grass.pcm` содержат по пять монофонических шагов длиной 8400 отсчётов. Для версии 0.11 исходные записи подошвы и травы обработаны отдельно. Огибающие учитывают касание пятки, перенос веса и затухание. Модель опирается на [осциллограмму записанных шагов, рис. 1](https://www.mdpi.com/2673-3161/2/2/16) и [работу Луки Турчета о синтезе звука шагов](https://www.lucaturchet.it/PUBLIC_DOWNLOADS/publications/journals/Footstep_sounds_synthesis.pdf). Аудио из этих исследований в проекте не используется. Все восемь файлов встраиваются в EXE при сборке.

## Графика

Исходные модели, материалы и фотографии неба взяты из [Poly Haven](https://polyhaven.com/license) на условиях [CC0](https://creativecommons.org/publicdomain/zero/1.0/). Сцена собрана локально. Приложение не обращается к API.

Планировку версии 0.10 вдохновило разделение крытого входа и видовой террасы в [Cabin Budor, R21 Arkitekter](https://www.archdaily.com/1186292/cabin-budor-r21-arkitekter). Геометрия прихожей, крыльца, лестниц, поленницы и сланцев создана для этой сцены. В ранней сцене с двумя входами игра находила сланцы по имени материала `Flip flops`. В World 2.0 пара с идентификатором `sandals` лежит у единственного выхода на террасу. Когда игрок надевает сланцы, [игра скрывает их у порога](../src/scene.rs).

В модулях `world/house`, `world/furniture`, `world/props` и общих файлах `world/textures` находятся архитектура, интерьер, иллюстрации и текстуры. Каркас кровати, постельное бельё, ноутбук и белый телефон созданы процедурно. Светлая стилизация интерфейса Codex, легенды клавиатуры и надпись на телефоне отрисованы скриптом `desk.ps1`. Вложение на экране снято в самой сцене. Деревянные перила смоделированы для версии 0.6 с текстурами Oak Veneer 01. Модули можно открыть в редакторе glTF. Загрузчик использует имя материала `desk_lamp_arm_01_light` для управления лампой. Габариты и массы задаются в `world/layout.json`.

В модулях `world/nature` находятся рельеф, деревья, кусты и папоротники, камни, пни и трава. Дорожки, бортики, цветы, кусты шиповника и беседка созданы для проекта по визуальным референсам. На плитах использована фактура Grey Plaster 02, на беседке Oak Veneer 01 и Wood Floor Deck. Рельеф и тропа, стволы и кроны деревьев, хвоя и мелкие травинки созданы процедурно. Сосны одинаковой формы используют общую геометрию. Листья молодых деревьев используют текстуру Tree Small 02.

Видимое небо рисует [шейдер облаков](../src/clouds.wesl) по карте `clouds.png`. Для освещения и отражений используется отдельная карта окружения `creekwood.rgb9e5`, подготовленная из Sunflowers (Pure Sky). Деревья не входят в карту окружения. Шесть квадратных граней размером 1024 × 1024 пикселя идут в порядке +X, −X, +Y, −Y, +Z, −Z. Формат пикселей RGB9E5, little-endian.

Рабочее кресло с сетчатой спинкой и телескопические опоры стола созданы в `scripts/furniture.py`. Для формы кресла использованы присланный референс и фотографии [МЕТТА Samurai](https://www.metta.ru/catalog/samurai/kreslo_samurai_s_1_1017896/). Модель и материалы построены процедурно.

На мониторе остался кадр версии 0.4 по мотивам фотографии Чарльза О’Риэра [Bliss](https://en.wikipedia.org/wiki/Bliss_(photograph)). Для него использовались Sunflowers (Pure Sky) и Grass Ground. Оригинальная фотография в сборку не входит. Панель задач и часы в `desktop.png` нарисованы.

| Ресурс | Авторство |
| --- | --- |
| [Plank Flooring 04](https://polyhaven.com/a/plank_flooring_04) | Dimitrios Savva |
| [Red Brick 03](https://polyhaven.com/a/red_brick_03) | Rob Tuytel |
| [White Plaster 02](https://polyhaven.com/a/white_plaster_02) | Rob Tuytel |
| [Wood Floor Deck](https://polyhaven.com/a/wood_floor_deck) | Dimitrios Savva |
| [Oak Veneer 01](https://polyhaven.com/a/oak_veneer_01) | Jenelle van Heerden |
| [Fabric Leather 01](https://polyhaven.com/a/fabric_leather_01) | Rob Tuytel |
| [Fabric Pattern 05](https://polyhaven.com/a/fabric_pattern_05) | Rob Tuytel |
| [Qwantani Sunset](https://polyhaven.com/a/qwantani_sunset) | Greg Zaal, Jarod Guest |
| [Desk Lamp Arm 01](https://polyhaven.com/a/desk_lamp_arm_01) | Yann Kervran, Kuutti Siitonen |
| [Binder Notebook](https://polyhaven.com/a/binder_notebook) | DaDrood |
| [Potted Plant 04](https://polyhaven.com/a/potted_plant_04) | James Ray Cock |
| [Modern Arm Chair 01](https://polyhaven.com/a/modern_arm_chair_01) в промежуточной студии | Vibrant Nordic |
| [Mid Century Lounge Chair](https://polyhaven.com/a/mid_century_lounge_chair) | Kuutti Siitonen |
| [Modern Coffee Table 01](https://polyhaven.com/a/modern_coffee_table_01) | Amin |
| [Modern Ceiling Lamp 01](https://polyhaven.com/a/modern_ceiling_lamp_01) | James Ray Cock |
| [Industrial Wall Sconce](https://polyhaven.com/a/industrial_wall_sconce) | Ulan Cabanilla |
| [Potted Plant 01](https://polyhaven.com/a/potted_plant_01) | Rico Cilliers |
| [Potted Plant 02](https://polyhaven.com/a/potted_plant_02) | Rico Cilliers |
| [Modern Wooden Cabinet](https://polyhaven.com/a/modern_wooden_cabinet) | Patrik Pangerl |
| [Book Encyclopedia Set 01](https://polyhaven.com/a/book_encyclopedia_set_01) | John Malcolm |
| [Ceramic Vase 03](https://polyhaven.com/a/ceramic_vase_03) | James Ray Cock |
| [Sunflowers (Pure Sky)](https://polyhaven.com/a/sunflowers_puresky) | Jarod Guest, Sergej Majboroda |
| [Grey Plaster 02](https://polyhaven.com/a/grey_plaster_02) | Rob Tuytel |
| [Grass Ground](https://polyhaven.com/a/grass_ground) | Charlotte Baglioni |
| [Pine Bark](https://polyhaven.com/a/pine_bark) | Dimitrios Savva |
| [Knotted Pine Bark](https://polyhaven.com/a/knotted_pine_bark) | Dimitrios Savva |
| [Forest Ground 04](https://polyhaven.com/a/forest_ground_04) | Rob Tuytel, Rico Cilliers |
| [Fern 02](https://polyhaven.com/a/fern_02) | Rob Tuytel, Rico Cilliers |
| [Grass Medium 01](https://polyhaven.com/a/grass_medium_01) | Rob Tuytel, Rico Cilliers |
| [Shrub 02](https://polyhaven.com/a/shrub_02) | Rico Cilliers |
| [Shrub 03](https://polyhaven.com/a/shrub_03) | Rico Cilliers |
| [Tree Small 02](https://polyhaven.com/a/tree_small_02) | Rico Cilliers |
| [Rock Moss Set 01](https://polyhaven.com/a/rock_moss_set_01) | Kless Gyzen |
| [Tree Stump 02](https://polyhaven.com/a/tree_stump_02) | Rob Tuytel |
