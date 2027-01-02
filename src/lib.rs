// Keep the same embedded:// paths and loaders in both modes. During local
// iteration, read each large asset once per process instead of linking it.
macro_rules! asset_bytes {
    ($path:literal) => {{
        #[cfg(feature = "dev-assets")]
        {
            const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/", $path);
            static BYTES: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(|| {
                std::fs::read(PATH).unwrap_or_else(|e| panic!("Cannot read {PATH}: {e}"))
            });
            BYTES.as_slice()
        }
        #[cfg(not(feature = "dev-assets"))]
        {
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/", $path)).as_slice()
        }
    }};
}

mod ambience;
mod breeze;
mod garden;
mod handling;
mod home;
mod lake;
mod library;
mod lift;
mod pacing;
mod portal;
#[cfg(test)]
mod preview;
mod sauna;
mod scene;
mod seating;
mod silhouette;
mod walk;
mod water;
mod world;

use bevy::{
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, MonitorSelection, WindowMode},
};
use walk::Walk;

/// Rules supplied by the executable. Picking and physics stay in the app.
#[derive(Resource, Clone, Copy)]
pub struct RoomRules {
    pub lamp: LampRules,
    pub kitchen_door: fn(f32) -> bool,
    pub heater: fn(Transform, Vec3) -> bool,
}

#[derive(Clone, Copy)]
pub struct LampRules {
    pub held: fn(f32) -> bool,
    pub reachable: fn(bool, Transform, Vec3) -> bool,
    pub toggle: fn(bool) -> bool,
    pub intensity: fn(bool) -> f32,
}

// Exercise the same rules in library tests without linking them into the game library.
#[cfg(test)]
mod interactions;

pub fn run(rules: RoomRules) -> AppExit {
    let mut args = std::env::args_os().skip(1);
    let mut app = App::new();
    let mut profile = world::Live::default();
    profile.mods = std::env::current_exe()
        .ok()
        .and_then(|path| Some(path.parent()?.join("mods")))
        .filter(|p| p.join("load-order.json").is_file());
    while let Some(arg) = args.next() {
        if arg == "--version" {
            println!("chesnov-desktop {}", env!("CARGO_PKG_VERSION"));
            return AppExit::Success;
        }
        if arg == "--no-mods" {
            profile.mods = None;
            continue;
        }
        if let Some(value) = args.next() {
            if arg == "--layout" {
                profile.path = Some(value.into());
                continue;
            }
            if arg == "--mods" {
                profile.mods = Some(value.into());
                continue;
            }
            if arg == "--check-mods" {
                if let Err(e) = world::Live::check(std::path::Path::new(&value)) {
                    eprintln!("{e}");
                    return AppExit::error();
                }
                return AppExit::Success;
            }
        }
        eprintln!(
            "Usage: chesnov-desktop [--version | --check-mods DIR | [--layout FILE] [--mods DIR | --no-mods]]"
        );
        return AppExit::error();
    }
    app.insert_resource(profile);
    app.insert_resource(pacing::settings(pacing::Mode::Active));
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Chesnov Desktop  /  World 2.0".into(),
            resolution: (1280, 800).into(),
            ..default()
        }),
        ..default()
    }));
    app.insert_resource(walk::begin());
    setup(&mut app, rules);
    pacing::install(&mut app);
    app.add_plugins(ambience::ForestSound)
        .add_systems(Update, walk::opening.before(input))
        .add_systems(Update, (input, pacing::adapt).chain().before(present))
        .run()
}

fn setup(app: &mut App, rules: RoomRules) {
    app.insert_resource(rules);
    app.world()
        .resource::<bevy::asset::io::embedded::EmbeddedAssetRegistry>()
        .insert_asset(
            "src/breeze.wesl".into(),
            "breeze.wesl".as_ref(),
            include_bytes!("breeze.wesl"),
        );
    app.add_plugins(MaterialPlugin::<breeze::Moving>::default());
    scene::cache_reflections(app);
    portal::install(app);
    world::install(app);
    water::install(app);
    handling::install(app);
    library::install(app);
    home::install(app);
    sauna::install(app);
    lift::panel::install(app);
    app.add_systems(
        PostUpdate,
        (
            scene::anchor_shadows,
            scene::pine_shadows.run_if(resource_exists::<scene::ForestReady>),
        )
            .after(bevy::light::cascade::build_directional_light_cascades)
            .before(bevy::light::update_directional_light_frusta),
    );
    app.init_resource::<Walk>()
        .add_systems(Startup, (scene::furnish, setup_view))
        .add_systems(Update, scene::adapt_display)
        .add_systems(
            Update,
            (
                present,
                scene::show_sandals,
                scene::switch_light,
                scene::daylight,
                breeze::switch,
            )
                .chain(),
        );
}

fn input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    (buttons, motion): (Res<ButtonInput<MouseButton>>, Res<AccumulatedMouseMotion>),
    mut window: Single<(&mut Window, &mut CursorOptions)>,
    mut walk: ResMut<Walk>,
    mut exit: MessageWriter<AppExit>,
    (hands, library): (Option<Res<handling::Hands>>, Option<Res<library::Library>>),
) {
    let (window, cursor) = &mut *window;
    if library.is_some_and(|lib| lib.confirming() || lib.reading()) {
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
        return;
    }
    let looking = window.focused
        && !time.delta().is_zero()
        && (buttons.pressed(MouseButton::Right)
            || hands.as_ref().is_some_and(|h| h.keyboard && h.busy())
                && keys.pressed(KeyCode::KeyE));
    cursor.visible = !looking;
    cursor.grab_mode = if looking {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
    if !window.focused {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
    if keys.just_pressed(KeyCode::KeyR) {
        if walk.cancel_bed() {
            return;
        }
        *walk = Walk {
            room: walk.room.clone(),
            muted: walk.muted,
            ..default()
        };
        return;
    }
    if keys.just_pressed(KeyCode::KeyM) && !walk.near_desk() {
        walk.muted = !walk.muted;
    }
    if keys.just_pressed(KeyCode::KeyB) {
        walk.wind = !walk.wind;
    }
    if keys.just_pressed(KeyCode::F1) {
        walk.hud = !walk.hud;
    }
    if keys.just_pressed(KeyCode::F11) {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
    if keys.just_pressed(KeyCode::KeyT) {
        walk.next_light();
    }
    if walk.opening.is_some() || time.delta().is_zero() {
        return;
    }
    let axis = |a, b| f32::from(keys.pressed(a)) - f32::from(keys.pressed(b));
    // Time spent asleep must not become a movement step on the first input.
    let dt = time.delta_secs().min(1. / 30.);
    let arrows = Vec2::new(
        axis(KeyCode::ArrowRight, KeyCode::ArrowLeft),
        axis(KeyCode::ArrowDown, KeyCode::ArrowUp),
    );
    let mouse = if looking {
        motion.delta * 0.003
    } else {
        Vec2::ZERO
    };
    let turn = arrows * (1.7 * dt) + mouse;
    let movement = Vec2::new(
        axis(KeyCode::KeyD, KeyCode::KeyA),
        axis(KeyCode::KeyS, KeyCode::KeyW),
    );
    if walk.work_blocked && (movement != Vec2::ZERO || !walk.can_work_standing()) {
        walk.work_blocked = false;
    }
    if keys.just_pressed(KeyCode::KeyF) && !hands.as_ref().is_some_and(|h| h.enabled || h.busy()) {
        walk.work_at_desk();
    }
    if walk.rest.is_some() {
        let up = keys.just_pressed(KeyCode::Space) || (walk.working() && movement != Vec2::ZERO);
        if up || turn != Vec2::ZERO {
            walk.seated_input(turn, up);
        }
        return;
    }
    if walk.inspecting && (turn != Vec2::ZERO || movement != Vec2::ZERO) {
        walk.inspecting = false;
    }
    if turn != Vec2::ZERO {
        walk.look(turn);
    }
    if movement != Vec2::ZERO {
        let fast = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        walk.walk(movement, dt * if fast { 1.8 } else { 1. });
    }
    if walk.inspecting && walk.focus < 1. || !walk.inspecting && walk.focus > 0. {
        walk.focus_step(dt);
    }
}

#[derive(Component)]
struct Hud;

fn setup_view(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let font: bevy::text::FontSource = std::env::var_os("WINDIR")
        .and_then(|dir| std::fs::read(std::path::Path::new(&dir).join("Fonts/seguisb.ttf")).ok())
        .map(|bytes| fonts.add(Font::from_bytes(bytes)).into())
        .unwrap_or_default();
    commands.insert_resource(library::reader::Face(font.clone()));
    library::panel(&mut commands, font.clone());
    commands.spawn((
        Hud,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![
            (
                Node {
                    width: px(7),
                    height: px(7),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(Color::WHITE),
                BorderColor::all(Color::srgba(0., 0., 0., 0.55))
            ),
            (
                Text::default(),
                TextFont {
                    font,
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                Node {
                    position_type: PositionType::Absolute,
                    bottom: px(25),
                    max_width: percent(94),
                    padding: UiRect::axes(px(20), px(10)),
                    border_radius: BorderRadius::all(px(10)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.035, 0.07, 0.105, 0.82))
            ),
        ],
    ));
}

fn present(
    (walk, controls, library): (Res<Walk>, Res<lift::Controller>, Res<library::Library>),
    mut camera: Single<(&mut Transform, &mut Camera, &mut Projection), With<IsDefaultUiCamera>>,
    mut hint: Single<(&mut Text, &mut Node), Without<library::Caption>>,
    house: Option<Res<home::Home>>,
    mut hud: Single<&mut Visibility, With<Hud>>,
    (bulb, forest): (Option<Res<scene::Bulb>>, Option<Res<scene::ForestReady>>),
    (live, time, hands): (
        Option<Res<world::Live>>,
        Res<Time<Real>>,
        Res<handling::Hands>,
    ),
) {
    camera.0.set_if_neq(walk.camera());
    if let Projection::Perspective(lens) = &*camera.2 {
        let fov = walk.lens(lens.aspect_ratio);
        if (lens.fov - fov).abs() > 1e-5
            && let Projection::Perspective(lens) = &mut *camera.2
        {
            lens.fov = fov;
        }
    }
    if camera.1.is_active != bulb.is_some() {
        camera.1.is_active = bulb.is_some();
    }
    let loading = bulb.is_none() || forest.is_none();
    hud.set_if_neq(if library.reading() {
        Visibility::Hidden
    } else if library.confirming()
        || (walk.hud && walk.opening.is_none())
        || (loading && bulb.is_none())
    {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    let label = if library.confirming() {
        library.hint().unwrap_or_default()
    } else if loading {
        "Загружаем дом и лес…"
    } else if let Some(ref profile) = live
        && time.elapsed() < profile.until
    {
        profile.message.as_str()
    } else if let Some(msg) = controls.notice() {
        msg
    } else if walk.in_reading_chair()
        && let Some(label) = library.hint()
    {
        label
    } else if let Some(info) = hands.prompt(&walk) {
        info
    } else if let Some(label) = house.as_ref().and_then(|h| h.hint) {
        label
    } else if let Some(label) = library.hint() {
        label
    } else if hands.enabled {
        "Предметы    ·    Удерживай E или ЛКМ, чтобы взять    ·    Колесо   Повернуть    ·    F2   Готово"
    } else if walk.near_desk() {
        "PgUp / PgDn   Высота    ·    M + 1 / 2 / 3   Запомнить    ·    1 / 2 / 3   Применить"
    } else if walk.in_library() {
        "Библиотека    ·    L   Добавить книгу    ·    M   Звук"
    } else if garden::cookhouse(walk.position) {
        "Кухня    ·    Через площадку можно спуститься к пляжу    ·    R   Домой"
    } else if garden::banya(walk.position) {
        "Баня    ·    M   Звук    ·    R   Домой"
    } else if lake::pier(walk.position) {
        "Пирс    ·    T   Время суток    ·    B   Ветер    ·    R   Домой"
    } else if !walk.indoors() && !walk.on_deck() {
        if garden::shelter(walk.position) {
            "Беседка     /     M   Звук     ·     R   Домой     ·     Esc   Выйти"
        } else {
            "Участок     /     WASD   Идти     ·     Shift   Быстрее     ·     B   Ветер     ·     M   Звук     ·     R   Домой     ·     Esc   Выйти"
        }
    } else if walk.on_deck() {
        if walk.wind {
            "Терраса   ·   По мосту в баню, по лестнице к кухне      /      B   Выключить ветер      ·      M   Звук      ·      R   В комнату      ·      Esc   Выйти"
        } else {
            "Терраса   ·   По мосту в баню, по лестнице к кухне      /      B   Включить ветер      ·      M   Звук      ·      R   В комнату      ·      Esc   Выйти"
        }
    } else {
        "WASD   Ходить    ·    Shift   Быстрее    ·    ПКМ или стрелки   Осмотр    ·    E   Действие    ·    M   Звук    ·    T   Время суток    ·    Удерживай E   Взять    ·    F11   Полный экран    ·    Esc   Выход"
    };
    let (text, node) = &mut *hint;
    let display = if label.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    if node.display != display {
        node.display = display;
    }
    if text.0 != label {
        text.0 = label.into();
    }
}
