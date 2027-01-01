//! A book owns one permanent slot. Only its pose and collision shape change
//! when it moves between that slot and the normal prop simulation.
mod binding;
mod pages;
pub(crate) mod reader;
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

const CAPACITY: usize = 25;
const GAP: f32 = 0.0025;
const MAX_THICKNESS: f32 = 0.052;
const HEIGHT: f32 = 0.239;
const WIDTH: f32 = 0.168;
const HALF_ROW: f32 = (CAPACITY as f32 * (MAX_THICKNESS + GAP) - GAP) * 0.5;

// Two 3 mm boards, endpapers and one 0.105 mm leaf per pair of pages.
fn thickness(pages: usize) -> f32 {
    if pages == 0 {
        return 0.024; // No pagination for an unavailable or cover-only file.
    }
    (0.008 + pages.div_ceil(2) as f32 * 0.000105).min(MAX_THICKNESS)
}

// Local to the movable sideboard. Leave space on the right for the vases.
pub(crate) fn row(cabinet: &Body) -> Vec3 {
    Vec3::new(0.087 + HALF_ROW - cabinet.half().x, cabinet.size[1], 0.075)
}

#[derive(Component, Clone, Copy)]
pub(crate) struct Book {
    slot: usize,
    thickness: f32,
    pub shelved: bool,
    back: bool,
}

impl Book {
    fn body(self) -> Body {
        let size = if self.shelved {
            [self.thickness, HEIGHT, WIDTH]
        } else {
            [WIDTH, self.thickness, HEIGHT]
        };
        Body {
            mode: Mode::Carry,
            kg: 0.64,
            surface: !self.shelved,
            ..Body::fixed(size)
        }
    }

    fn home(slot: usize, thickness: f32, shelf: Entity) -> impl Bundle {
        let book = Self {
            slot,
            thickness,
            shelved: true,
            back: false,
        };
        (book, book.body(), Transform::default(), ChildOf(shelf))
    }

    pub(crate) fn take(mut self, commands: &mut Commands, id: Entity, ray: Ray3d, yaw: f32) {
        self.shelved = false;
        // Pull the book clear of its neighbours before laying it flat.
        let pose = Transform::from_translation(ray.get_point(0.65))
            .with_rotation(Quat::from_rotation_y(yaw));
        commands
            .entity(id)
            .remove::<ChildOf>()
            .insert((self, self.body(), pose));
    }
}

// Reserve the width of a borrowed volume, even while it lies on a table.
// Only an addition or deletion changes the neighbouring spines.
fn arrange(
    shelf: Single<&Body, With<Shelf>>,
    mut books: Query<(&Book, &mut Transform)>,
    changed: Query<(), Changed<Book>>,
    mut removed: RemovedComponents<Book>,
) {
    if removed.read().count() == 0 && changed.is_empty() {
        return;
    }
    let mut offsets = [0.; CAPACITY];
    for (book, _) in &books {
        offsets[book.slot] = book.thickness;
    }
    let mut x = -HALF_ROW;
    for width in &mut offsets {
        if *width > 0. {
            let center = x + *width * 0.5;
            x += *width + GAP;
            *width = center;
        }
    }
    let start = row(&shelf);
    for (book, mut pose) in &mut books {
        if book.shelved {
            pose.set_if_neq(Transform::from_translation(
                start + Vec3::X * offsets[book.slot],
            ));
        }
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
pub(crate) fn pick_file(photo: bool) -> Choice {
    use winsafe::{self as w, co, prelude::*};
    fn dialog(photo: bool) -> w::HrResult<Option<PathBuf>> {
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
        if photo {
            picker.SetTitle("Выбрать изображение для рамки")?;
            picker.SetFileTypes(&[("Фотографии", "*.png;*.jpg;*.jpeg")])?;
        } else {
            picker.SetTitle("Добавить книгу в библиотеку")?;
            let pattern = format!("*.{}", FORMATS.join(";*."));
            picker.SetFileTypes(&[
                ("Книги", pattern.as_str()),
                ("PDF", "*.pdf"),
                ("EPUB", "*.epub"),
                ("FictionBook", "*.fb2"),
            ])?;
        }
        let owner = w::HWND::GetForegroundWindow()
            .filter(|hwnd| hwnd.GetWindowThreadProcessId().1 == std::process::id())
            .unwrap_or(w::HWND::NULL);
        if !picker.Show(&owner)? {
            return Ok(None);
        }
        let path = picker.GetResult()?.GetDisplayName(co::SIGDN::FILESYSPATH)?;
        Ok(Some(path.into()))
    }
    dialog(photo).map_err(|_| "Не удалось открыть окно выбора файла")
}

#[cfg(not(windows))]
pub(crate) fn pick_file(_photo: bool) -> Choice {
    Err("Выбор файлов доступен в Windows")
}

#[derive(Resource, Default)]
pub(crate) struct Library {
    reader: Option<reader::Reader>,
    files: Vec<Option<PathBuf>>,
    removing: Option<Entity>,
    manifest: Option<PathBuf>,
    picker: Option<JoinHandle<Choice>>,
    notice: Option<(String, Duration)>,
    hint: String,
    near_shelf: bool,
    reading_slot: usize,
}

impl Library {
    fn load(path: PathBuf) -> Self {
        let files = match fs::read(&path) {
            Ok(raw) => serde_json::from_slice::<Vec<Option<PathBuf>>>(&raw).ok(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Vec::new()),
            Err(_) => None,
        };
        let Some(files) = files
            .filter(|v| v.len() <= CAPACITY && v.iter().flatten().all(|p| details(p).is_some()))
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

    pub(crate) fn confirming(&self) -> bool {
        self.removing.is_some()
    }

    pub(crate) fn turning_page(&self) -> bool {
        self.reader.as_ref().is_some_and(reader::Reader::animating)
    }
    pub(crate) fn reading(&self) -> bool {
        self.reader.is_some()
    }

    fn file(&self, slot: usize) -> Option<&Path> {
        self.files.get(slot)?.as_deref()
    }

    fn vacant(&self) -> usize {
        self.files
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.files.len())
    }

    fn add(&mut self, path: PathBuf) -> Result<usize, &'static str> {
        if details(&path).is_none() || !path.is_file() {
            return Err("Проверь формат и доступность файла");
        }
        if self
            .files
            .iter()
            .flatten()
            .any(|p| p.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
        {
            return Err("Эта книга уже в библиотеке");
        }
        let slot = self.vacant();
        if slot >= CAPACITY {
            return Err("На тумбе нет свободных мест");
        }
        self.store(slot, Some(path))?;
        Ok(slot)
    }

    fn remove(&mut self, slot: usize) -> Result<(), &'static str> {
        self.file(slot).ok_or("Книги уже нет в библиотеке")?;
        self.store(slot, None)
    }

    // Commit the index first. A failed save must leave both the file list
    // and the physical books intact. Interior gaps preserve other slot IDs.
    fn store(&mut self, slot: usize, path: Option<PathBuf>) -> Result<(), &'static str> {
        let index = self
            .manifest
            .as_ref()
            .ok_or("Проверь файл library.json рядом с приложением")?;
        let mut next = self.files.clone();
        if slot == next.len() {
            next.push(path);
        } else {
            next[slot] = path;
        }
        while next.last() == Some(&None) {
            next.pop();
        }
        let tmp = index.with_extension("json.tmp");
        serde_json::to_vec_pretty(&next)
            .map_err(std::io::Error::other)
            .and_then(|bytes| fs::write(&tmp, bytes))
            .and_then(|_| fs::rename(tmp, index))
            .map_err(|_| "Не удалось сохранить library.json рядом с приложением")?;
        self.files = next;
        Ok(())
    }

    pub fn hint(&self) -> Option<&str> {
        (self.near_shelf || !self.hint.is_empty()).then_some(&self.hint)
    }
}

pub(super) fn install(app: &mut App) {
    reader::install(app);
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
            (arrange, binding::orient)
                .chain()
                .before(TransformSystems::Propagate),
        );
}

// Decode one file at a time, including on startup with a full cabinet.
struct PrintJob {
    slot: usize,
    path: PathBuf,
    task: JoinHandle<Option<binding::Print>>,
}

// Reloading a mod may remove a support and its children. Rebuild only missing slots.
fn populate(
    mut commands: Commands,
    shelf: Single<Entity, With<Shelf>>,
    mut library: ResMut<Library>,
    books: Query<&Book>,
    mut art: binding::Art,
    mut printing: Local<Option<PrintJob>>,
    time: Res<Time<Real>>,
) {
    if printing.as_ref().is_some_and(|job| !job.task.is_finished()) {
        return;
    }
    let mut ready = printing.take();
    if books.iter().len() == library.files.iter().flatten().count() {
        return;
    }
    for slot in 0..library.files.len() {
        let Some(path) = library.file(slot) else {
            continue;
        };
        if books.iter().any(|b| b.slot == slot) {
            continue;
        }
        let (title, format) = details(path).unwrap();
        let fallback = || binding::Print {
            image: binding::jacket(slot, title, format, (None, None)),
            count: 0,
            covers: default(),
        };
        let (print, failed) =
            if let Some(job) = ready.take_if(|job| job.slot == slot && job.path == path) {
                match job.task.join().ok().flatten() {
                    Some(print) => (print, false),
                    None => (fallback(), format == "pdf"),
                }
            } else if path.is_absolute() && matches!(format, "pdf" | "epub" | "fb2" | "txt") {
                if printing.is_none() {
                    let file = path.to_owned();
                    *printing = Some(PrintJob {
                        slot,
                        path: file.clone(),
                        task: std::thread::spawn(move || binding::from_file(slot, &file)),
                    });
                }
                continue;
            } else {
                (fallback(), false)
            };
        let thick = thickness(print.count);
        let id = commands
            .spawn((
                Object(format!("library/{slot}")),
                Book::home(slot, thick, *shelf),
                Name::new(title.to_owned()),
                Visibility::Inherited,
            ))
            .id();
        let marked = library
            .manifest
            .as_deref()
            .is_some_and(|m| reader::marked(m, path));
        art.bind(&mut commands, id, print, path, marked, thick);
        if failed {
            library.notice = Some((
                format!("Не удалось прочитать обложку PDF «{title}»"),
                time.elapsed() + Duration::from_secs(4),
            ));
        }
    }
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Add,
    Return,
    Remove,
    Cancel,
}

#[derive(Component)]
pub(super) struct Caption;

#[derive(Component)]
pub(crate) struct Panel;

const BUTTON_WIDTH: f32 = 172.;
const RETURN_WIDTH: f32 = 150.;
const SPACE: f32 = 9.;
const BUTTON_HEIGHT: f32 = 40.;

pub(super) fn panel(commands: &mut Commands, font: bevy::text::FontSource) {
    let label = |text: &str, size| {
        (
            Caption,
            Text::new(text),
            TextColor(Color::srgb(1., 0.985, 0.94)),
            TextFont {
                font: font.clone(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextShadow {
                offset: Vec2::new(0., 1.),
                color: Color::srgba(0., 0., 0., 0.75),
            },
        )
    };
    let sheen = |top, middle, bottom| {
        LinearGradient::to_bottom(
            [top, middle, bottom]
                .map(|a| Color::srgba(1., 1., 1., a).into())
                .to_vec(),
        )
        .into()
    };
    let bubble = |action, key: &str, text, width| {
        (
            action,
            Node {
                width: px(width),
                height: px(BUTTON_HEIGHT),
                column_gap: px(9),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(1.)),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor::default(),
            BackgroundGradient(vec![sheen(0.16, 0.018, 0.046)]),
            BorderGradient(vec![sheen(0.53, 0.15, 0.31)]),
            BoxShadow::new(Color::srgba(0., 0., 0., 0.22), px(0), px(3), px(0), px(9)),
            children![
                (
                    Node {
                        width: px(if key.len() > 1 { 48. } else { 23. }),
                        height: px(23),
                        border_radius: BorderRadius::MAX,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1., 1., 1., 0.16)),
                    children![label(key, 13.)]
                ),
                label(text, 15.)
            ],
        )
    };
    commands.spawn((
        Panel,
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            column_gap: px(SPACE),
            ..default()
        },
        children![
            bubble(Action::Add, "L", "Добавить книгу", BUTTON_WIDTH),
            bubble(Action::Return, "H", "Вернуть все", RETURN_WIDTH),
            bubble(Action::Remove, "Enter", "Убрать", BUTTON_WIDTH),
            bubble(Action::Cancel, "Esc", "Отмена", RETURN_WIDTH)
        ],
    ));
}

// Clip the lower edge in homogeneous coordinates before perspective division.
// The anchor moves continuously even if a shelf end passes behind the camera.
fn visible_edge(mut a: Vec4, mut b: Vec4) -> Option<[Vec2; 2]> {
    for plane in [
        Vec4::W + Vec4::X,
        Vec4::W - Vec4::X,
        Vec4::W + Vec4::Y,
        Vec4::W - Vec4::Y,
        Vec4::Z,
        Vec4::W - Vec4::Z,
    ] {
        let (u, v) = (a.dot(plane), b.dot(plane));
        if u < 0. && v < 0. {
            return None;
        }
        if u < 0. {
            a = a.lerp(b, u / (u - v));
        } else if v < 0. {
            b = b.lerp(a, v / (v - u));
        }
    }
    if a.w <= 0. || b.w <= 0. {
        return None;
    }
    Some([a, b].map(|p| Vec2::new(1. + p.x / p.w, 1. - p.y / p.w) * 0.5))
}

// Follow the row of spines even when the cabinet is moved or rotated.
fn anchor(
    camera: &Camera,
    view: Transform,
    board: &GlobalTransform,
    center: Vec3,
    scale: f32,
    away: bool,
) -> Option<Vec2> {
    let size = camera.logical_viewport_size()? / scale;
    let width = BUTTON_WIDTH + if away { SPACE + RETURN_WIDTH } else { 0. };
    if size.x < width + 16. {
        return None;
    }
    let clip = camera.clip_from_view() * view.to_matrix().inverse();
    let end = |sign: f32| {
        let local = center + Vec3::new(HALF_ROW * sign, 0., WIDTH * 0.5);
        clip * board.transform_point(local).extend(1.)
    };
    let [a, b] = visible_edge(end(-1.), end(1.))?.map(|p| p * size);
    let x = ((a.x + b.x - width) * 0.5).clamp(8., size.x - width - 8.);
    let under = |x: f32| {
        if (b.x - a.x).abs() < 1. {
            return a.y.max(b.y);
        }
        a.lerp(b, ((x - a.x) / (b.x - a.x)).clamp(0., 1.)).y
    };
    let y = under(x).max(under(x + width)) + 17.;
    (y + BUTTON_HEIGHT + 8. <= size.y).then_some(Vec2::new(x, y))
}

pub(crate) fn nearby(walk: &Walk, board: Vec3) -> bool {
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

type BubbleAnchor<'w, 's> =
    Single<'w, 's, (&'static mut Visibility, &'static mut Node), (With<Panel>, Without<Action>)>;

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Controls<'w, 's> {
    panel: BubbleAnchor<'w, 's>,
    jackets: Query<'w, 's, &'static binding::Jacket>,
    camera: Single<'w, 's, &'static Camera, With<IsDefaultUiCamera>>,
    scale: Res<'w, UiScale>,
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

impl Controls<'_, '_> {
    fn show(
        &mut self,
        at: Option<Vec2>,
        away: bool,
        confirming: bool,
        window: &Window,
        mouse: &ButtonInput<MouseButton>,
    ) -> Option<Action> {
        let (visibility, panel) = &mut *self.panel;
        let was_visible = **visibility != Visibility::Hidden;
        visibility.set_if_neq(if at.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let at = at?;
        if panel.left != px(at.x) || panel.top != px(at.y) {
            panel.left = px(at.x);
            panel.top = px(at.y);
        }
        let mut clicked = None;
        for (action, rect, transform, mut node, mut color) in &mut self.buttons {
            let shown = match action {
                Action::Add => !confirming,
                Action::Return => !confirming && away,
                Action::Remove | Action::Cancel => confirming,
            };
            let hovered = shown
                && was_visible
                && node.display != Display::None
                && !mouse.pressed(MouseButton::Right)
                && window
                    .physical_cursor_position()
                    .is_some_and(|p| rect.contains_point(*transform, p));
            if hovered && mouse.just_pressed(MouseButton::Left) {
                clicked = Some(*action);
            }
            let display = if shown { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
            let fill = match (action, hovered) {
                (Action::Remove, true) => Color::srgba(0.54, 0.12, 0.09, 0.84),
                (Action::Remove, false) => Color::srgba(0.34, 0.07, 0.05, 0.62),
                (_, true) => Color::srgba(0.09, 0.26, 0.24, 0.72),
                (_, false) => Color::srgba(0.04, 0.065, 0.08, 0.42),
            };
            color.set_if_neq(BackgroundColor(fill));
        }
        clicked
    }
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
    shelf: Single<(Entity, &Body, &GlobalTransform), With<Shelf>>,
    books: Query<(Entity, &Book)>,
    mut ui: Controls,
) {
    let now = time.elapsed();
    let (board, cabinet, pose) = *shelf;
    let center = row(cabinet);
    let near = nearby(&walk, pose.transform_point(center));
    // The bay chair can browse the same collection without moving physical copies.
    let in_chair = walk.in_reading_chair();
    let selected = if in_chair {
        let start = (lib.reading_slot
            + usize::from(window.focused && keys.just_pressed(KeyCode::Tab)))
            % CAPACITY;
        let book = books
            .iter()
            .min_by_key(|(_, b)| (b.slot + CAPACITY - start) % CAPACITY);
        if let Some((_, b)) = book {
            lib.reading_slot = b.slot;
        }
        book
    } else {
        hands.book.and_then(|id| books.get(id).ok())
    };
    let was_confirming = lib.confirming();
    if window.focused
        && !was_confirming
        && lib.picker.is_none()
        && !hands.busy()
        && (hands.fired == Some(crate::handling::Action::Read)
            || keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]))
        && let Some((id, book)) = selected
        && let Ok(jacket) = ui.jackets.get(id)
        && let (Some(file), Some(index)) = (lib.file(book.slot), lib.manifest.as_deref())
    {
        let original = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
        lib.reader = Some(reader::Reader::open(file, index, id, jacket, original));
        lib.hint.clear();
        lib.near_shelf = false;
        ui.panel.0.set_if_neq(Visibility::Hidden);
        return;
    }
    if !was_confirming
        && !in_chair
        && window.focused
        && lib.picker.is_none()
        && (keys.just_pressed(KeyCode::Delete) || mouse.just_pressed(MouseButton::Middle))
        && let Some((id, _)) = selected
    {
        lib.removing = Some(id);
    }
    let confirming = lib.confirming();
    let away = books.iter().any(|(_, b)| !b.shelved);
    let at = if near && (confirming || walk.hud && !hands.busy()) {
        anchor(
            &ui.camera,
            walk.camera(),
            pose,
            center,
            ui.scale.0,
            away || confirming,
        )
    } else {
        None
    };
    lib.near_shelf = at.is_some();
    let at = at.or_else(|| {
        if !confirming {
            return None;
        }
        let size = ui.camera.logical_viewport_size()? / ui.scale.0;
        Some(Vec2::new(
            (size.x - BUTTON_WIDTH - SPACE - RETURN_WIDTH) * 0.5,
            size.y - 146.,
        ))
    });
    let click = ui.show(at, away, confirming, &window, &mouse);
    if let Some(id) = lib.removing {
        // Keep the selected entity fixed while the cursor moves to a button.
        let book = books.get(id).ok().map(|(_, b)| b);
        let cancel =
            !window.focused || keys.just_pressed(KeyCode::Escape) || click == Some(Action::Cancel);
        if let Some(book) = book.filter(|_| !cancel)
            && let Some(path) = lib.file(book.slot)
        {
            let title = details(path).unwrap().0;
            if !was_confirming
                || !(keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter])
                    || click == Some(Action::Remove))
            {
                lib.hint =
                    format!("Убрать «{title}» из библиотеки?    ·    Файл останется на диске");
                return;
            }
            let message = match lib.remove(book.slot) {
                Ok(()) => {
                    hands.put_back(id);
                    crate::handling::unload(&mut commands, id);
                    commands.entity(id).despawn();
                    "Книга убрана из библиотеки"
                }
                Err(message) => message,
            };
            lib.notice = Some((message.into(), now + Duration::from_secs(3)));
        }
        lib.removing = None;
        lib.hint.clear();
        ui.panel.0.set_if_neq(Visibility::Hidden);
        return;
    }
    let add = hands.fired == Some(crate::handling::Action::Add)
        || keys.just_pressed(KeyCode::KeyL)
        || click == Some(Action::Add);
    let recall = !in_chair && (keys.just_pressed(KeyCode::KeyH) || click == Some(Action::Return));

    if window.focused
        && (near || in_chair || walk.in_library())
        && add
        && !hands.busy()
        && lib.picker.is_none()
    {
        if lib.vacant() == CAPACITY {
            lib.notice = Some((
                "На тумбе нет свободных мест".into(),
                now + Duration::from_secs(3),
            ));
        } else {
            lib.picker = Some(std::thread::spawn(|| pick_file(false)));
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
                Ok(slot) => format!(
                    "В библиотеке   ·   {}",
                    details(lib.file(slot).unwrap()).unwrap().0
                ),
                Err(message) => message.into(),
            }),
            Ok(None) => None,
            Err(message) => Some(message.into()),
        };
        lib.notice = result.map(|s| (s, now + Duration::from_secs(3)));
    }

    if window.focused
        && keys.just_pressed(KeyCode::KeyV)
        && !recall
        && hands.busy()
        && let Some((id, book)) = selected
        && !book.shelved
    {
        commands.entity(id).insert(Book {
            back: !book.back,
            ..*book
        });
    }
    if window.focused
        && recall
        && lib.picker.is_none()
        && (selected.is_some() || near && !hands.busy())
    {
        for (id, book) in &books {
            if book.shelved || selected.is_some_and(|(e, b)| !b.shelved && e != id) {
                continue;
            }
            crate::handling::unload(&mut commands, id);
            commands.entity(id).remove::<Motion>().insert(Book::home(
                book.slot,
                book.thickness,
                board,
            ));
            hands.put_back(id);
            lib.notice = Some(("Возвращено на тумбу".into(), now + Duration::from_secs(2)));
        }
    }
    lib.hint = if lib.picker.is_some() {
        "Выбери книгу в окне Windows".into()
    } else if let Some((msg, until)) = &lib.notice
        && now < *until
        && !hands.busy()
    {
        msg.clone()
    } else if in_chair {
        if let Some((_, book)) = selected {
            let title = details(lib.file(book.slot).unwrap()).unwrap().0;
            format!(
                "{title}    ·    Enter   Читать    ·    Tab   Следующая книга    ·    L   Добавить    ·    E   Встать"
            )
        } else {
            "Библиотека    ·    L   Добавить книгу    ·    E   Встать".into()
        }
    } else if let Some((_, book)) = selected.filter(|_| !recall) {
        let (title, format) = details(lib.file(book.slot).unwrap()).unwrap();
        let action = if hands.busy() && hands.keyboard {
            "Отпусти E, чтобы положить    ·    V   Перевернуть    ·    Колесо   Повернуть"
        } else if hands.busy() {
            "Отпусти ЛКМ, чтобы положить    ·    V   Перевернуть    ·    Колесо   Повернуть"
        } else if hands.focus == Some(crate::handling::Action::Read) {
            "E   Читать    ·    Удерживай E, чтобы взять"
        } else {
            "Enter   Читать    ·    ЛКМ   Взять"
        };
        let back = if book.shelved {
            ""
        } else {
            "    ·    H   Вернуть на тумбу"
        };
        format!(
            "{title}    /    {}    ·    {action}{back}    ·    Del   Убрать",
            format.to_uppercase()
        )
    } else {
        String::new()
    };
}
