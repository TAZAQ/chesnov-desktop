//! A book owns one permanent slot. Only its pose and collision shape change
//! when it moves between that slot and the normal prop simulation.
mod binding;
#[cfg(test)]
mod tests;
use crate::{
    handling::{Hands, Motion},
    walk::Walk,
    world::{Body, Mode, Object},
};
use bevy::prelude::*;
use std::{
    fs,
    path::{Path, PathBuf},
    thread::JoinHandle,
    time::Duration,
};

#[derive(Component)]
pub(crate) struct Shelf;

// Bottom pivot of the walnut board in house/shell.glb.
pub(crate) const SHELF: Transform = Transform::from_xyz(-4.32, 2.0085, 2.82);
pub(crate) const BOARD: Body = Body::fixed([0.36, 0.063, 1.45]);
const CAPACITY: usize = 25;
const PITCH: f32 = 0.055;
const THICK: f32 = 0.046;
const HEIGHT: f32 = 0.239;
const WIDTH: f32 = 0.168;

#[derive(Component, Clone, Copy)]
pub(crate) struct Book {
    slot: usize,
    pub shelved: bool,
}

impl Book {
    fn body(self) -> Body {
        let size = if self.shelved {
            [THICK, HEIGHT, WIDTH]
        } else {
            [WIDTH, THICK, HEIGHT]
        };
        Body {
            mode: Mode::Carry,
            kg: 0.64,
            ..Body::fixed(size)
        }
    }

    fn home(slot: usize, shelf: Entity) -> impl Bundle {
        let book = Self {
            slot,
            shelved: true,
        };
        let z = ((CAPACITY - 1) as f32 * 0.5 - slot as f32) * PITCH;
        // Put the spine flush with the front edge so it's reachable from below.
        let local = Transform::from_xyz((BOARD.size[0] - WIDTH) * 0.5, BOARD.size[1], z)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        (book, book.body(), local, ChildOf(shelf))
    }

    pub(crate) fn take(mut self, commands: &mut Commands, id: Entity, ray: Ray3d, yaw: f32) {
        self.shelved = false;
        // Pull the book clear of its neighbours before laying it flat.
        let p = ray.get_point(0.65);
        let pose = Transform::from_xyz(p.x.max(SHELF.translation.x + 0.39), p.y.min(2.06), p.z)
            .with_rotation(Quat::from_rotation_y(yaw));
        commands
            .entity(id)
            .remove::<ChildOf>()
            .insert((self, self.body(), pose));
    }
}

const FORMATS: &[&str] = &["pdf", "epub", "fb2", "mobi", "azw3", "djvu", "rtf", "txt"];

fn details(path: &Path) -> Option<(&str, &'static str)> {
    let ext = path.extension()?.to_str()?;
    let format = FORMATS.iter().find(|f| ext.eq_ignore_ascii_case(f))?;
    let title = path.file_stem()?.to_str()?.trim();
    (!title.is_empty()).then_some((title, format))
}

type Choice = Result<Option<PathBuf>, &'static str>;

#[cfg(windows)]
fn choose() -> Choice {
    use winsafe::{self as w, co, prelude::*};
    fn dialog() -> w::HrResult<Option<PathBuf>> {
        let _com = w::CoInitializeEx(co::COINIT::APARTMENTTHREADED)?;
        let picker = w::CoCreateInstance::<w::IFileOpenDialog>(
            &co::CLSID::FileOpenDialog,
            None::<&w::IUnknown>,
            co::CLSCTX::INPROC_SERVER,
        )?;
        picker.SetOptions(
            picker.GetOptions()?
                | co::FOS::FORCEFILESYSTEM
                | co::FOS::FILEMUSTEXIST
                | co::FOS::NOCHANGEDIR
                | co::FOS::DONTADDTORECENT,
        )?;
        picker.SetTitle("Добавить книгу на полку")?;
        let pattern = format!("*.{}", FORMATS.join(";*."));
        picker.SetFileTypes(&[
            ("Книги", pattern.as_str()),
            ("PDF", "*.pdf"),
            ("EPUB", "*.epub"),
            ("FictionBook", "*.fb2"),
        ])?;
        let owner = w::HWND::GetForegroundWindow()
            .filter(|hwnd| hwnd.GetWindowThreadProcessId().1 == std::process::id())
            .unwrap_or(w::HWND::NULL);
        if !picker.Show(&owner)? {
            return Ok(None);
        }
        let path = picker.GetResult()?.GetDisplayName(co::SIGDN::FILESYSPATH)?;
        Ok(Some(path.into()))
    }
    dialog().map_err(|_| "Не удалось открыть окно выбора книги")
}

#[cfg(not(windows))]
fn choose() -> Choice {
    Err("Выбор файлов доступен в Windows")
}

#[derive(Resource, Default)]
pub(crate) struct Library {
    files: Vec<PathBuf>,
    manifest: Option<PathBuf>,
    picker: Option<JoinHandle<Choice>>,
    notice: Option<(String, Duration)>,
    hint: String,
}

impl Library {
    fn load(path: PathBuf) -> Self {
        let files = match fs::read(&path) {
            Ok(raw) => serde_json::from_slice::<Vec<PathBuf>>(&raw).ok(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Vec::new()),
            Err(_) => None,
        };
        let Some(files) =
            files.filter(|v| v.len() <= CAPACITY && v.iter().all(|p| details(p).is_some()))
        else {
            // Don't overwrite a damaged or newer index.
            return default();
        };
        Self {
            files,
            manifest: Some(path),
            ..default()
        }
    }

    fn add(&mut self, path: PathBuf) -> Result<usize, &'static str> {
        if details(&path).is_none() || !path.is_file() {
            return Err("Проверь формат и доступность файла");
        }
        if self
            .files
            .iter()
            .any(|p| p.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
        {
            return Err("Эта книга уже в библиотеке");
        }
        let slot = self.files.len();
        if slot >= CAPACITY {
            return Err("На полке нет свободных мест");
        }
        let index = self
            .manifest
            .as_ref()
            .ok_or("Проверь файл library.json рядом с приложением")?;
        self.files.push(path);
        let tmp = index.with_extension("json.tmp");
        let save = serde_json::to_vec_pretty(&self.files)
            .map_err(std::io::Error::other)
            .and_then(|bytes| fs::write(&tmp, bytes))
            .and_then(|_| fs::rename(tmp, index));
        if save.is_err() {
            self.files.pop();
            return Err("Не удалось сохранить library.json рядом с приложением");
        }
        Ok(slot)
    }

    pub fn hint(&self) -> Option<&str> {
        (!self.hint.is_empty()).then_some(&self.hint)
    }
}

pub(super) fn install(app: &mut App) {
    let library = if cfg!(test) {
        Library::default()
    } else {
        std::env::current_exe()
            .ok()
            .map(|p| Library::load(p.with_file_name("library.json")))
            .unwrap_or_default()
    };
    app.insert_resource(library)
        .add_systems(Update, populate.after(update).before(crate::present))
        .add_systems(
            PostUpdate,
            binding::orient.before(TransformSystems::Propagate),
        );
}

// Reloading a mod may remove a support and its children. Rebuild only missing slots.
fn populate(
    mut commands: Commands,
    shelf: Single<Entity, With<Shelf>>,
    library: Res<Library>,
    books: Query<&Book>,
    mut art: binding::Art,
) {
    if books.iter().len() == library.files.len() {
        return;
    }
    for (slot, path) in library.files.iter().enumerate() {
        if books.iter().any(|b| b.slot == slot) {
            continue;
        }
        let (title, format) = details(path).unwrap();
        let id = commands
            .spawn((
                Object(format!("library/{slot}")),
                Book::home(slot, *shelf),
                Name::new(title.to_owned()),
                Visibility::Inherited,
            ))
            .id();
        art.bind(&mut commands, id, slot, title, format);
    }
}

#[derive(Component)]
pub(crate) enum Action {
    Add,
    Return,
}
#[derive(Component)]
pub(super) enum Caption {
    Count,
    Button,
}
#[derive(Component)]
pub(crate) struct Panel;

pub(super) fn panel(commands: &mut Commands, font: bevy::text::FontSource) {
    let label = |text: &str, caption, color| {
        (
            caption,
            Text::new(text),
            TextColor(color),
            TextFont {
                font: font.clone(),
                font_size: FontSize::Px(16.),
                ..default()
            },
        )
    };
    let ink = Color::srgb(0.08, 0.19, 0.16);
    let button = |action, text, color| {
        (
            action,
            Node {
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(px(8)),
                height: px(42),
                ..default()
            },
            BackgroundColor::default(),
            children![label(text, Caption::Button, color)],
        )
    };
    commands.spawn((
        Panel,
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            right: px(26),
            top: px(26),
            flex_direction: FlexDirection::Column,
            row_gap: px(10),
            padding: UiRect::all(px(14)),
            width: px(258),
            border_radius: BorderRadius::all(px(14)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.98, 0.97, 0.93, 0.96)),
        children![
            label("", Caption::Count, ink),
            button(Action::Add, "L     Добавить книгу", Color::WHITE),
            button(Action::Return, "H     Вернуть все на полку", ink),
        ],
    ));
}

fn nearby(walk: &Walk, board: Vec3) -> bool {
    let to = board.xz() - walk.position;
    walk.indoors()
        && walk.rest.is_none()
        && walk.opening.is_none()
        && walk.focus <= 0.
        && to.length() < 2.25
        && (to.length() < 0.75
            || walk
                .camera()
                .forward()
                .xz()
                .normalize_or_zero()
                .dot(to.normalize_or_zero())
                > 0.42)
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Controls<'w, 's> {
    panel: Single<'w, 's, &'static mut Visibility, With<Panel>>,
    captions: Query<'w, 's, (&'static Caption, &'static mut Text)>,
    buttons: Query<
        'w,
        's,
        (
            &'static Action,
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static mut Node,
            &'static mut BackgroundColor,
        ),
    >,
}

pub(crate) fn update(
    mut commands: Commands,
    time: Res<Time<Real>>,
    (keys, window, mouse): (
        Res<ButtonInput<KeyCode>>,
        Single<&Window>,
        Res<ButtonInput<MouseButton>>,
    ),
    (walk, mut hands, mut lib): (Res<Walk>, ResMut<Hands>, ResMut<Library>),
    shelf: Single<(Entity, &GlobalTransform), With<Shelf>>,
    books: Query<(Entity, &Book)>,
    mut ui: Controls,
) {
    let now = time.elapsed();
    let (board, pose) = *shelf;
    let near = nearby(&walk, pose.translation());
    let away = books.iter().any(|(_, b)| !b.shelved);
    let visible = near && walk.hud && !hands.busy();
    ui.panel.set_if_neq(if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    let mut add = keys.just_pressed(KeyCode::KeyL);
    let mut recall = keys.just_pressed(KeyCode::KeyH);
    if visible {
        for (caption, mut text) in &mut ui.captions {
            if matches!(caption, Caption::Count) {
                let title = format!("Библиотека     ·     {} / {CAPACITY}", lib.files.len());
                if text.0 != title {
                    text.0 = title;
                }
            }
        }
        for (action, rect, transform, mut node, mut color) in &mut ui.buttons {
            let hovered = !mouse.pressed(MouseButton::Right)
                && window
                    .physical_cursor_position()
                    .is_some_and(|p| rect.contains_point(*transform, p));
            let pressed = hovered && mouse.just_pressed(MouseButton::Left);
            let (display, fill) = match action {
                Action::Add => {
                    add |= pressed;
                    (
                        Display::Flex,
                        if hovered {
                            Color::srgb(0.12, 0.41, 0.34)
                        } else {
                            Color::srgb(0.07, 0.29, 0.24)
                        },
                    )
                }
                Action::Return => {
                    recall |= away && pressed;
                    (
                        if away { Display::Flex } else { Display::None },
                        if hovered {
                            Color::srgb(0.76, 0.85, 0.8)
                        } else {
                            Color::srgb(0.87, 0.91, 0.87)
                        },
                    )
                }
            };
            if node.display != display {
                node.display = display;
            }
            color.set_if_neq(BackgroundColor(fill));
        }
    }

    if window.focused && near && add && !hands.busy() && lib.picker.is_none() {
        if lib.files.len() == CAPACITY {
            lib.notice = Some((
                "На полке нет свободных мест".into(),
                now + Duration::from_secs(3),
            ));
        } else {
            lib.picker = Some(std::thread::spawn(choose));
        }
    }
    if lib.picker.as_ref().is_some_and(JoinHandle::is_finished) {
        let choice = lib
            .picker
            .take()
            .unwrap()
            .join()
            .unwrap_or(Err("Не удалось выбрать книгу"));
        let result = match choice {
            Ok(Some(path)) => Some(match lib.add(path) {
                Ok(slot) => format!("На полке   ·   {}", details(&lib.files[slot]).unwrap().0),
                Err(message) => message.into(),
            }),
            Ok(None) => None,
            Err(message) => Some(message.into()),
        };
        lib.notice = result.map(|s| (s, now + Duration::from_secs(3)));
    }

    let selected = hands.book.and_then(|id| books.get(id).ok());
    if window.focused
        && recall
        && lib.picker.is_none()
        && (selected.is_some() || near && !hands.busy())
    {
        for (id, book) in &books {
            if book.shelved || selected.is_some_and(|(e, b)| !b.shelved && e != id) {
                continue;
            }
            commands
                .entity(id)
                .remove::<Motion>()
                .insert(Book::home(book.slot, board));
            hands.put_back(id);
            lib.notice = Some(("Возвращено на полку".into(), now + Duration::from_secs(2)));
        }
    }
    lib.hint = if lib.picker.is_some() {
        "Выбери книгу в окне Windows".into()
    } else if let Some((_, book)) = selected.filter(|_| !recall) {
        let (title, format) = details(&lib.files[book.slot]).unwrap();
        let action = if hands.busy() {
            "Отпусти ЛКМ, чтобы положить    ·    Q / E   Повернуть"
        } else {
            "Удерживай ЛКМ, чтобы взять"
        };
        let back = if book.shelved {
            ""
        } else {
            "    ·    H   Вернуть на полку"
        };
        format!(
            "{title}    /    {}    ·    {action}{back}",
            format.to_uppercase()
        )
    } else if let Some((msg, until)) = &lib.notice
        && now < *until
    {
        msg.clone()
    } else if visible {
        if lib.files.is_empty() { "PDF    ·    EPUB    ·    FB2    ·    MOBI    ·    AZW3    ·    DJVU    ·    RTF    ·    TXT" }
        else { "Наведись на корешок и удерживай ЛКМ, чтобы взять книгу" }.into()
    } else {
        String::new()
    };
}
