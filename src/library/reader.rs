//! A modal reader. Printed page numbers are one-based, with even pages on the left.
mod flow;
mod pdf;
mod source;
#[cfg(test)]
mod tests;
mod ui;

use super::Library;
use bevy::{input::mouse::AccumulatedMouseScroll, prelude::*};
use serde::{Deserialize, Serialize};
use source::{Reply, Source};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};

#[derive(Default)]
struct Index {
    prefix: usize,
    chapters: Vec<(String, usize)>,
    links: Vec<Link>,
}

struct Link {
    page: usize,
    to: usize,
    rect: Rect,
}
impl Link {
    fn new(page: usize, to: usize, from: [f32; 2], end: [f32; 2]) -> Self {
        Self {
            page,
            to,
            rect: Rect::from_corners(Vec2::from(from), Vec2::from(end)),
        }
    }
}

#[derive(Default, Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Place {
    page: usize,
    marks: BTreeSet<usize>,
}

pub(super) fn page_count(path: &Path, format: &str) -> Option<usize> {
    Some(flow::Book::open(path, format)?.pages.len())
}

pub(super) fn marked(manifest: &Path, book: &Path) -> bool {
    journal(&manifest.with_file_name("reading.json"))
        .is_ok_and(|j| j.get(book).is_some_and(|p| !p.marks.is_empty()))
}
type Journal = BTreeMap<PathBuf, Place>;
fn journal(file: &Path) -> std::io::Result<Journal> {
    match fs::read(file) {
        Ok(b) => serde_json::from_slice(&b).map_err(std::io::Error::other),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Journal::new()),
        Err(e) => Err(e),
    }
}
fn store(file: &Path, book: &Path, place: &Place) -> std::io::Result<()> {
    let mut entries = journal(file)?;
    entries.insert(book.to_owned(), place.clone());
    let tmp = file.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(&entries)?)?;
    fs::rename(tmp, file)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Chapters,
    Marks,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Prev,
    Next,
    Jump(usize),
    Menu(Menu),
    Back,
    Mark(usize),
    Close,
    Scroll(i32),
    Number,
}

struct Leaf {
    viewport: UVec2,
    image: Handle<Image>,
    ratio: f32,
}
struct Turn {
    from: usize,
    elapsed: f32,
}
const LIFT_SECONDS: f32 = 0.43;
const HANDOFF_SECONDS: f32 = 0.12;
pub(super) struct Reader {
    pub(super) book: Entity,
    jacket: Handle<Image>,
    covers: super::binding::Covers,
    raised: f32,
    file: PathBuf,
    journal: PathBuf,
    source: Source,
    viewport: UVec2,
    index: Option<Index>,
    place: Place,
    count: usize,
    shown: usize,
    wanted: usize,
    history: Vec<usize>,
    turn: Option<Turn>,
    cache: HashMap<usize, Leaf>,
    error: Option<&'static str>,
    saved: bool,
    menu: Option<Menu>,
    offset: usize,
    number: Option<String>,
    dirty: bool,
    view: ui::View,
    first_frame: bool,
}

// The file's leading cover or Roman-numbered preface belongs to a separate
// sequence. Store physical page ids even when the visible folios start later.
#[derive(Clone, Copy, Default)]
struct Folios {
    prefix: usize,
    // PDF ids are never renumbered, including after covers are excluded.
    start: usize,
    end: usize,
}
impl Folios {
    fn bounds(count: usize, prefix: usize, covers: super::binding::Covers) -> Self {
        let start = 1 + usize::from(count >= 4 && covers.front);
        let end = count - usize::from(count >= 4 && covers.back);
        Self { start, end, prefix }
    }
    fn inside(self, n: usize) -> usize {
        n.clamp(self.start, self.end)
    }
    fn number(self, n: usize) -> usize {
        if n <= self.prefix { n } else { n - self.prefix }
    }
    fn label(self, n: usize) -> String {
        if n == 1 && self.prefix == 1 {
            "Обложка".into()
        } else if n <= self.prefix {
            format!("i·{n}")
        } else {
            self.number(n).to_string()
        }
    }
    fn first(self, n: usize) -> usize {
        if n == 0 {
            0
        } else if n > self.start && self.number(n) > 1 && self.number(n) % 2 == 1 {
            n - 1
        } else {
            n
        }
    }
    fn last(self, n: usize) -> usize {
        let first = self.first(n);
        if first == 0 || self.number(first) == 1 || first == self.prefix {
            first
        } else {
            (first + 1).min(self.end)
        }
    }
    fn pair(self, n: usize) -> [usize; 2] {
        let first = self.first(n);
        if self.number(first) == 1 {
            [0, first]
        } else if self.last(n) == first {
            [first, 0]
        } else {
            [first, first + 1]
        }
    }
    fn prev(self, n: usize) -> usize {
        self.first(self.first(n).saturating_sub(1).max(self.start))
    }
    fn next(self, n: usize) -> usize {
        self.last(n) + 1
    }
}
impl Reader {
    pub(super) fn open(
        file: &Path,
        manifest: &Path,
        book: Entity,
        jacket: &super::binding::Jacket,
        original: bool,
    ) -> Self {
        let journal_path = manifest.with_file_name("reading.json");
        let place = journal(&journal_path)
            .unwrap_or_default()
            .remove(file)
            .unwrap_or_default();
        Self {
            book,
            jacket: jacket.image.clone(),
            covers: if original { default() } else { jacket.covers },
            raised: 0.,
            file: file.to_owned(),
            journal: journal_path,
            source: Source::open(file.to_owned()),
            viewport: UVec2::ZERO,
            place,
            index: None,
            count: 0,
            shown: 0,
            wanted: 0,
            history: vec![],
            turn: None,
            cache: default(),
            error: None,
            saved: true,
            menu: None,
            offset: 0,
            number: None,
            dirty: true,
            view: default(),
            first_frame: true,
        }
    }
    pub(super) fn lift(&self) -> f32 {
        (self.raised / LIFT_SECONDS).min(1.)
    }
    pub(super) fn unfolded(&self) -> bool {
        self.shown != 0
            && !self
                .turn
                .as_ref()
                .is_some_and(|t| t.from == 0 && t.elapsed < HANDOFF_SECONDS)
    }
    pub(super) fn animating(&self) -> bool {
        self.turn.is_some()
            || self.error.is_none() && (self.shown == 0 || self.shown != self.wanted)
    }
    fn save(&mut self) {
        self.saved = store(&self.journal, &self.file, &self.place).is_ok();
        self.dirty = true;
    }
    fn folios(&self) -> Folios {
        Folios::bounds(
            self.count,
            self.index.as_ref().map_or(0, |idx| idx.prefix),
            self.covers,
        )
    }
    fn request(&mut self, n: usize) {
        self.wanted = self.folios().inside(n);
        self.error = None;
        self.dirty = true;
        let f = self.folios();
        let base = f.first(self.wanted);
        let range = f.prev(base)..=f.last(f.next(base).min(f.end));
        self.cache.retain(|p, _| {
            range.contains(p)
                || f.first(*p) == f.first(self.shown)
                || self
                    .turn
                    .as_ref()
                    .is_some_and(|turn| f.first(*p) == f.first(turn.from))
        });
        let mut batch = Vec::new();
        // The jacket is already on the GPU. Decode the requested spread first.
        for n in [base, f.next(base), f.prev(base)] {
            if n > f.end {
                continue;
            }
            for p in f.first(n)..=f.last(n) {
                if self
                    .cache
                    .get(&p)
                    .is_none_or(|leaf| leaf.viewport != self.viewport)
                    && !batch.contains(&p)
                {
                    batch.push(p);
                }
            }
        }
        batch.reverse();
        let _ = self.source.ask.send((batch, self.viewport));
    }
    fn receive(&mut self, images: &mut Assets<Image>) {
        let replies: Vec<_> = self.source.replies.lock().unwrap().try_iter().collect();
        for reply in replies {
            let f = self.folios();
            match reply {
                Reply::Open(n) if n > 0 => {
                    self.count = n;
                    let bounds = self.folios();
                    self.place.marks = self
                        .place
                        .marks
                        .iter()
                        .copied()
                        .filter(|m| (1..=n).contains(m))
                        .map(|m| bounds.inside(m))
                        .collect();
                    self.request(self.place.page);
                }
                Reply::Navigation(mut index) => {
                    index.chapters.retain(|(title, n)| {
                        !title.trim().is_empty() && (f.start..=f.end).contains(n)
                    });
                    if index.prefix >= self.count {
                        index.prefix = 0;
                    }
                    let changed = index.prefix != f.prefix && self.wanted > 1;
                    self.index = Some(index);
                    if changed {
                        self.request(self.wanted);
                    }
                    self.dirty = true;
                }
                Reply::Leaf(n, viewport, Some(image)) if viewport == self.viewport => {
                    if n.abs_diff(self.wanted) <= 3 {
                        let ratio = image.width() as f32 / image.height() as f32;
                        self.dirty |= self.shown != 0 && f.first(n) == f.first(self.shown);
                        self.cache.insert(
                            n,
                            Leaf {
                                viewport,
                                image: images.add(image),
                                ratio,
                            },
                        );
                    }
                }
                Reply::Leaf(n, viewport, None) if viewport == self.viewport => {
                    if f.first(n) == f.first(self.wanted) {
                        self.error = Some("Не удалось прочитать страницу");
                        self.dirty = true;
                    }
                }
                Reply::Failed(e) => {
                    self.error = Some(e);
                    self.dirty = true;
                }
                _ => {}
            }
        }
        if self.count == 0
            || self.turn.is_some()
            || self.wanted == self.shown
            || self.error.is_some()
        {
            return;
        }
        let f = self.folios();
        if self.lift() < 1.
            || (self.index.is_none() && self.wanted > 1)
            || !(f.first(self.wanted)..=f.last(self.wanted)).all(|n| self.cache.contains_key(&n))
        {
            return;
        }
        if self.shown == 0 || f.first(self.shown) != f.first(self.wanted) {
            self.turn = Some(Turn {
                from: self.shown,
                elapsed: 0.,
            });
        }
        self.shown = self.wanted;
        self.place.page = self.shown;
        self.save();
    }
    fn act(&mut self, a: Action) {
        self.dirty = true;
        self.number = None;
        match a {
            Action::Menu(m) => {
                self.menu = if self.menu == Some(m) { None } else { Some(m) };
                self.offset = 0;
            }
            Action::Scroll(by) => self.offset = self.offset.saturating_add_signed(by as isize),
            Action::Number => {
                self.number = Some(String::new());
                self.menu = None;
            }
            Action::Mark(n) if (1..=self.count).contains(&n) => {
                if !self.place.marks.remove(&n) {
                    self.place.marks.insert(n);
                }
                self.save();
            }
            _ if self.count == 0 => {}
            _ => {
                let f = self.folios();
                let n = match a {
                    Action::Prev => f.prev(self.wanted),
                    Action::Next => f.next(self.wanted),
                    Action::Back => self.history.pop().unwrap_or(self.shown),
                    Action::Jump(n) => {
                        let n = f.inside(n);
                        if n != self.shown && self.shown > 0 {
                            self.history.push(self.shown);
                        }
                        n
                    }
                    _ => return,
                };
                if (f.start..=f.end).contains(&n) {
                    self.menu = None;
                    self.request(n);
                }
            }
        }
    }
    fn input(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        buttons: &ButtonInput<MouseButton>,
        wheel: f32,
        cursor: Option<Vec2>,
    ) -> Option<Action> {
        use Action::*;
        use KeyCode::*;
        if keys.just_pressed(Escape) {
            if self.number.take().is_some() || self.menu.take().is_some() {
                self.dirty = true;
                return None;
            }
            return Some(Close);
        }
        if self.shown == 0 && self.error.is_none() {
            return None;
        }
        if buttons.just_pressed(MouseButton::Left)
            && let Some(p) = cursor
        {
            if let Some(action) = self.view.hit(p) {
                return Some(action);
            }
            if self.menu.take().is_some() || self.number.take().is_some() {
                self.dirty = true;
                return None;
            }
            if self.turn.is_none() {
                return self.link(p);
            }
        }
        let digit = keys.get_just_pressed().find_map(|k| match k {
            Digit0 | Numpad0 => Some('0'),
            Digit1 | Numpad1 => Some('1'),
            Digit2 | Numpad2 => Some('2'),
            Digit3 | Numpad3 => Some('3'),
            Digit4 | Numpad4 => Some('4'),
            Digit5 | Numpad5 => Some('5'),
            Digit6 | Numpad6 => Some('6'),
            Digit7 | Numpad7 => Some('7'),
            Digit8 | Numpad8 => Some('8'),
            Digit9 | Numpad9 => Some('9'),
            _ => None,
        });
        if let Some(ch) = digit {
            let buf = self.number.get_or_insert_with(String::new);
            if buf.len() < 6 {
                buf.push(ch);
            }
            self.menu = None;
            self.dirty = true;
        }
        let prefix = self.folios().prefix;
        if let Some(buf) = &mut self.number {
            if keys.just_pressed(Backspace) {
                buf.pop();
                self.dirty = true;
            }
            if keys.any_just_pressed([Enter, NumpadEnter]) && self.count > 0 {
                return buf
                    .parse::<usize>()
                    .ok()
                    .map(|n| Jump((n + prefix).clamp(1, self.count)));
            }
            return None;
        }
        if keys.just_pressed(KeyG) {
            return Some(Number);
        }
        if keys.any_just_pressed([KeyC, Tab]) {
            return Some(Action::Menu(self::Menu::Chapters));
        }
        if keys.just_pressed(KeyK) {
            return Some(Action::Menu(self::Menu::Marks));
        }
        if keys.just_pressed(KeyB) {
            let n = if keys.any_pressed([ShiftLeft, ShiftRight]) {
                self.folios().last(self.shown)
            } else {
                self.shown
            };
            return Some(Mark(n));
        }
        if keys.just_pressed(Backspace) {
            return Some(Back);
        }
        let prev = wheel > 0. || keys.any_just_pressed([ArrowLeft, ArrowUp, PageUp]);
        let next = wheel < 0. || keys.any_just_pressed([ArrowRight, ArrowDown, PageDown, Space]);
        if self.menu.is_some() && (prev || next) {
            return Some(Scroll(if prev { -3 } else { 3 }));
        }
        if prev
            || buttons.just_pressed(MouseButton::Middle)
                && keys.any_pressed([ShiftLeft, ShiftRight])
        {
            return Some(Prev);
        }
        if next || buttons.just_pressed(MouseButton::Middle) {
            return Some(Next);
        }
        if keys.just_pressed(Home) {
            return Some(Jump(self.folios().start));
        }
        if keys.just_pressed(End) {
            return Some(Jump(self.folios().end));
        }
        None
    }
}

#[derive(Resource)]
pub(crate) struct Face(pub bevy::text::FontSource);

pub(super) fn install(app: &mut App) {
    install_paper(app);
    app.add_systems(Update, update.after(super::update).before(crate::present));
}

fn install_paper(app: &mut App) {
    #[cfg(feature = "dev-assets")]
    let shader = fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/library/reader/reader.wesl"
    ))
    .expect("missing local reader.wesl");
    #[cfg(not(feature = "dev-assets"))]
    let shader = include_bytes!("reader/reader.wesl");
    app.world()
        .resource::<bevy::asset::io::embedded::EmbeddedAssetRegistry>()
        .insert_asset("src/reader.wesl".into(), "reader.wesl".as_ref(), shader);
    app.add_plugins(UiMaterialPlugin::<ui::Spread>::default());
}

#[derive(bevy::ecs::system::SystemParam)]
struct Display<'w, 's> {
    window: Single<'w, 's, &'static Window>,
    camera: Single<'w, 's, &'static Camera, With<IsDefaultUiCamera>>,
    scale: Res<'w, UiScale>,
    font: Res<'w, Face>,
    tabs: Query<'w, 's, (&'static super::binding::Tab, &'static mut Visibility)>,
}
fn update(
    mut commands: Commands,
    mut library: ResMut<Library>,
    time: Res<Time<Real>>,
    (keys, buttons, scroll): (
        Res<ButtonInput<KeyCode>>,
        Res<ButtonInput<MouseButton>>,
        Res<AccumulatedMouseScroll>,
    ),
    Display {
        window,
        camera,
        scale,
        font,
        mut tabs,
    }: Display,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<ui::Spread>>,
) {
    let Some(r) = library.reader.as_mut() else {
        return;
    };
    let Some(size) = camera.logical_viewport_size().map(|s| s / scale.0) else {
        return;
    };
    // Retain the old spread until replacement textures arrive, including after F11.
    if let Some(viewport) = camera.physical_viewport_size()
        && viewport.min_element() > 0
        && r.viewport != viewport
    {
        r.viewport = viewport;
        if r.count > 0 {
            r.request(r.wanted);
        }
    }
    let cursor = window.cursor_position().map(|p| p / scale.0);
    if !r.first_frame
        && window.focused
        && let Some(action) = r.input(&keys, &buttons, scroll.delta.y, cursor)
    {
        if action == Action::Close {
            r.view.clear(&mut commands);
            if !r.saved {
                r.save();
            }
            for (tab, mut visibility) in &mut tabs {
                if tab.0 == r.file {
                    *visibility = if r.place.marks.is_empty() {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    };
                }
            }
            library.reader = None;
            return;
        }
        r.act(action);
    }
    r.first_frame = false;
    let dt = time.delta_secs().min(0.05);
    r.raised = (r.raised + dt).min(LIFT_SECONDS);
    r.receive(&mut images);
    r.show(&mut commands, &mut materials, &font.0, size, dt, cursor);
}
