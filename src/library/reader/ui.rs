use super::{Action, Reader};
use bevy::{
    prelude::*, reflect::TypePath, render::render_resource::AsBindGroup, shader::ShaderRef,
    text::FontSource,
};

#[derive(AsBindGroup, Asset, TypePath, Debug, Clone)]
pub(super) struct Spread {
    #[uniform(0)]
    motion: Vec4,
    #[texture(1)]
    #[sampler(2)]
    l: Handle<Image>,
    #[texture(3)]
    r: Handle<Image>,
    #[texture(4)]
    front: Handle<Image>,
    #[texture(5)]
    back: Handle<Image>,
}
impl UiMaterial for Spread {
    fn fragment_shader() -> ShaderRef {
        "embedded://reader.wesl".into()
    }
}

#[cfg(test)]
#[test]
#[ignore = "render only the book silhouette at 5120 x 2160"]
fn reader_edge() {
    let (mut app, handle) =
        crate::preview::render_with(false, true, UVec2::new(5120, 2160), |app| {
            super::install_paper(app);
            let w = app.world_mut();
            w.spawn((
                Camera3d::default(),
                IsDefaultUiCamera,
                Camera {
                    clear_color: ClearColorConfig::Custom(Color::BLACK),
                    ..default()
                },
            ));
            let white = w.resource_mut::<Assets<Image>>().add(Image::default());
            let material = w.resource_mut::<Assets<Spread>>().add(Spread {
                motion: Vec4::new(1., 1., 0., 0.),
                l: white.clone(),
                r: white.clone(),
                front: white.clone(),
                back: white,
            });
            w.spawn((node(area(1203., 84., 2714., 1992.)), MaterialNode(material)));
        });
    app.finish();
    app.cleanup();
    for _ in 0..10 {
        app.update();
    }
    let frame = crate::preview::snapshot(&mut app, &handle)
        .try_into_dynamic()
        .unwrap()
        .into_rgb8();
    std::fs::create_dir_all("target/preview").unwrap();
    image::imageops::crop_imm(&frame, 1232, 92, 2656, 104)
        .to_image()
        .save("target/preview/reader-edge.png")
        .unwrap();
    assert!(frame[(1910, 510)][1] > 220, "page interior missing");
    // On black, a fully covered green binding is brighter than 60. A smooth
    // curved boundary should have partial coverage in most columns.
    let blended = (1310..3810)
        .filter(|&x| (98..160).any(|y| (5..=60).contains(&frame[(x, y)][1])))
        .count();
    println!("Blended columns: {blended}/2500");
    assert!(blended > 1250, "missing or aliased book outline");
}

#[derive(Default)]
pub(super) struct View {
    root: Option<Entity>,
    sheet: Option<Entity>,
    size: Vec2,
    paper: Rect,
    buttons: Vec<(Rect, Action)>,
    hover: Option<Action>,
    material: Handle<Spread>,
}
impl View {
    pub(super) fn hit(&self, p: Vec2) -> Option<Action> {
        self.buttons
            .iter()
            .rev()
            .find(|(rect, _)| rect.contains(p))
            .map(|(_, a)| *a)
    }
    pub(super) fn clear(&mut self, commands: &mut Commands) {
        if let Some(id) = self.root.take() {
            commands.entity(id).despawn();
        }
        self.buttons.clear();
        self.sheet = None;
    }
}

fn node(rect: Rect) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(rect.min.x),
        top: px(rect.min.y),
        width: px(rect.width()),
        height: px(rect.height()),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    }
}
fn label(font: &FontSource, text: String, size: f32) -> impl Bundle {
    (
        crate::library::Caption,
        Text::new(text),
        TextFont {
            font: font.clone(),
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(Color::srgb(0.09, 0.19, 0.18)),
        TextLayout::no_wrap(),
    )
}
fn area(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(x, y, x + w, y + h)
}
fn trim(title: &str, limit: usize) -> String {
    let s = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > limit {
        s.chars().take(limit - 1).chain(['…']).collect()
    } else {
        s
    }
}

impl Reader {
    fn page_size(&self, ratio: f32) -> Vec2 {
        let size = self.view.size;
        let h = (size.y - 146.).min((size.x - 142.) / (2. * ratio)).max(1.);
        Vec2::new(h * ratio, h)
    }
    pub(in crate::library) fn height_fraction(&self) -> f32 {
        let ratio = crate::library::WIDTH / crate::library::HEIGHT;
        self.page_size(ratio).y / self.view.size.y.max(1.)
    }
    fn cover_scale(&self, t: f32) -> UiTransform {
        // The printed board has a fixed format. Grow into the document aspect as it unfolds.
        let board = self.page_size(crate::library::WIDTH / crate::library::HEIGHT);
        let page = self.view.paper.size() * Vec2::new(0.5, 1.);
        UiTransform::from_scale((board / page).lerp(Vec2::ONE, t))
    }
    pub(super) fn link(&self, p: Vec2) -> Option<Action> {
        if self.turn.is_some() || self.menu.is_some() || self.number.is_some() {
            return None;
        }
        let paper = self.view.paper;
        if paper.width() == 0. {
            return None;
        }
        // Inverse of the resting page warp in reader.wesl.
        let uv = (p - paper.min) / paper.size();
        let x = 2. * uv.x - 1.;
        let bow = 0.007 * (x.abs() * std::f32::consts::PI).sin() + 0.004 * (x.abs() * 5.).min(1.);
        let xy = Vec2::new(
            if x < 0. { 1. + x } else { x },
            (uv.y - 0.5) / (1. + 2. * bow) + 0.5,
        );
        let page = self.folios().pair(self.shown)[usize::from(x >= 0.)];
        self.index
            .as_ref()?
            .links
            .iter()
            .find(|l| l.page == page && l.rect.contains(xy))
            .map(|l| Action::Jump(l.to))
    }
    fn spread(&self, t: f32, fade: f32) -> Spread {
        let photo = |n: &usize| {
            self.cache
                .get(n)
                .unwrap_or(&self.cache[&self.shown])
                .image
                .clone()
        };
        let f = self.folios();
        let [a, b] = f.pair(self.shown);
        let from = self
            .turn
            .as_ref()
            .map(|turn| turn.from)
            .unwrap_or(self.shown);
        let [c, d] = f.pair(from);
        let backward = from > self.shown;
        let opening = from == 0;
        let (l, r, front, back) = if opening {
            (a, b, 1, a)
        } else if backward {
            (a, d, c, b)
        } else {
            (c, b, d, a)
        };
        let blank = [l, r, front, back]
            .into_iter()
            .enumerate()
            .map(|(i, n)| if n == 0 { 1 << i } else { 0 })
            .sum::<u32>() as f32;
        Spread {
            motion: Vec4::new(
                t,
                if backward { -1. } else { 1. },
                if opening { 1. + fade } else { 0. },
                blank,
            ),
            l: photo(&l),
            r: photo(&r),
            front: if opening {
                self.jacket.clone()
            } else {
                photo(&front)
            },
            back: photo(&back),
        }
    }
    pub(super) fn show(
        &mut self,
        commands: &mut Commands,
        materials: &mut Assets<Spread>,
        font: &FontSource,
        size: Vec2,
        dt: f32,
        cursor: Option<Vec2>,
    ) {
        if self.shown == 0 && self.error.is_none() {
            self.view.size = size;
            return;
        }
        let mut t = 1.;
        let mut fade = 1.;
        let shade = |a: f32| BackgroundColor(Color::srgba(0.012, 0.024, 0.022, 0.64 * a));
        if let Some(turn) = &mut self.turn {
            turn.elapsed += dt;
            let opening = turn.from == 0;
            let f = if opening {
                fade = (turn.elapsed / super::HANDOFF_SECONDS).min(1.);
                if let Some(root) = self.view.root
                    && turn.elapsed <= super::HANDOFF_SECONDS + dt
                {
                    commands.entity(root).insert(shade(fade));
                }
                ((turn.elapsed - super::HANDOFF_SECONDS) / 0.48).clamp(0., 1.)
            } else {
                (turn.elapsed / 0.34).min(1.)
            };
            t = f * f * (3. - 2. * f);
            if f >= 1. {
                self.turn = None;
                self.dirty = true;
            } else if let Some(mut page) = materials.get_mut(&self.view.material) {
                page.motion.x = t;
                if opening {
                    page.motion.z = 1. + fade;
                }
            }
        }
        let opening = self.turn.as_ref().is_some_and(|turn| turn.from == 0);
        if opening && let Some(sheet) = self.view.sheet {
            commands.entity(sheet).insert(self.cover_scale(t));
        }
        let hover = cursor.and_then(|p| self.view.hit(p).or_else(|| self.link(p)));
        if !self.dirty && self.view.size == size && self.view.hover == hover {
            return;
        }
        self.dirty = false;
        self.view.clear(commands);
        self.view.hover = hover;
        self.view.size = size;
        let center = size * 0.5;
        let root = commands
            .spawn((
                node(Rect::from_corners(Vec2::ZERO, size)),
                GlobalZIndex(80),
                shade(fade),
            ))
            .id();
        self.view.root = Some(root);
        let white = Color::srgb(0.974, 0.968, 0.934);
        let mint = Color::srgb(0.68, 0.88, 0.82);
        let yellow = Color::srgb(1., 0.825, 0.42);
        let mid = center.x;
        if self.shown != 0 {
            let ratio = self.cache[&self.shown].ratio.clamp(0.28, 2.4);
            let page = self.page_size(ratio);
            self.view.paper = Rect::from_center_size(center, page * Vec2::new(2., 1.));
            self.view.material = materials.add(self.spread(t, fade));
            let sheet = commands
                .spawn((
                    ChildOf(root),
                    node(Rect::from_center_size(
                        center,
                        page * Vec2::new(2.088, 1.08),
                    )),
                    self.cover_scale(if opening { t } else { 1. }),
                    MaterialNode(self.view.material.clone()),
                ))
                .id();
            if opening {
                self.view.sheet = Some(sheet);
                return;
            }
        }
        let paper = self.view.paper;
        let target = cursor.and_then(|p| self.link(p));
        let f = self.folios();
        let mut button = |rect: Rect, caption: String, act: Option<Action>, bg: Color, rad: f32| {
            let highlight = act.is_some() && hover == act;
            if let Some(a) = act {
                self.view.buttons.push((rect, a));
            }
            let mut n = node(rect);
            n.border_radius = BorderRadius::all(px(rad));
            n.overflow = Overflow::clip();
            let id = commands
                .spawn((
                    ChildOf(root),
                    n,
                    BackgroundColor(if highlight { mint } else { bg }),
                    BoxShadow::new(Color::srgba(0., 0., 0., 0.22), px(0), px(2), px(0), px(6)),
                ))
                .id();
            if !caption.is_empty() {
                commands.spawn((ChildOf(id), label(font, caption, 14.)));
            }
        };
        use Action::*;
        if self.shown == 0
            && let Some(message) = self.error
        {
            button(
                area(mid - 215., center.y - 22., 430., 44.),
                message.into(),
                None,
                white,
                22.,
            );
            button(
                area(mid - 59., center.y + 35., 118., 33.),
                "Закрыть  ×".into(),
                Some(Close),
                white,
                18.,
            );
            return;
        }
        let mut x = mid - if self.history.is_empty() { 184. } else { 231. };
        for (text, width, action, active) in [
            ("Назад".into(), 86., Back, false),
            (
                "Содержание".into(),
                128.,
                Menu(super::Menu::Chapters),
                self.menu == Some(super::Menu::Chapters),
            ),
            (
                format!("Закладки  ·  {}", self.place.marks.len()),
                128.,
                Menu(super::Menu::Marks),
                self.menu == Some(super::Menu::Marks),
            ),
            ("Закрыть  ×".into(), 96., Close, false),
        ] {
            if action == Back && self.history.is_empty() {
                continue;
            }
            button(
                area(x, 14., width, 34.),
                text,
                Some(action),
                if active { mint } else { white },
                17.,
            );
            x += width + 8.;
        }
        let y = size.y - 49.;
        let start = f.label(f.first(self.shown));
        let end = f.label(f.last(self.shown));
        let numbers = if let Some(str) = &self.number {
            format!("Страница   {str}│")
        } else if let Some(message) = self.error {
            message.into()
        } else if !self.saved {
            "Ошибка записи".into()
        } else if start == end {
            format!("{start}   /   {}", f.number(self.count))
        } else {
            format!("{start} – {end}   /   {}", f.number(self.count))
        };
        button(
            area(mid - 192., y, 40., 36.),
            "←".into(),
            Some(Prev),
            white,
            18.,
        );
        button(
            area(mid - 146., y, 158., 36.),
            numbers,
            Some(Number),
            white,
            18.,
        );
        button(
            area(mid + 18., y, 40., 36.),
            "→".into(),
            Some(Next),
            white,
            18.,
        );
        let marked = self.place.marks.contains(&self.shown);
        button(
            area(mid + 66., y, 126., 36.),
            if marked {
                "Снять закладку"
            } else {
                "+ Закладка"
            }
            .into(),
            Some(Mark(self.shown)),
            if marked { yellow } else { white },
            18.,
        );
        if self.turn.is_none() {
            let slots = ((paper.height() - 52.) / 35.).max(1.) as usize;
            let first = self
                .place
                .marks
                .range(..self.shown)
                .count()
                .saturating_sub(slots / 2)
                .min(self.place.marks.len().saturating_sub(slots));
            for (i, &n) in self.place.marks.iter().skip(first).take(slots).enumerate() {
                let present = f.first(n) == f.first(self.shown);
                let on_left = if present {
                    f.number(n).is_multiple_of(2)
                } else {
                    n < self.shown
                };
                let x = if on_left {
                    paper.min.x - 48.
                } else {
                    paper.max.x - 9.
                };
                let ink = if present {
                    yellow
                } else {
                    Color::srgb(0.88, 0.69, 0.37)
                };
                button(
                    area(x, paper.min.y + 32. + i as f32 * 35., 57., 29.),
                    f.label(n),
                    Some(if self.shown == n { Mark(n) } else { Jump(n) }),
                    ink,
                    3.,
                );
            }
            if let Some(Jump(n)) = target
                && let Some(p) = cursor
            {
                button(
                    area(p.x + 10., p.y - 36., 94., 28.),
                    format!("К стр. {n}"),
                    None,
                    mint,
                    14.,
                );
            }
        }
        if let Some(menu) = self.menu {
            let toc = menu == super::Menu::Chapters;
            let chapters = self
                .index
                .as_ref()
                .map(|idx| idx.chapters.as_slice())
                .unwrap_or_default();
            let total = if toc {
                chapters.len()
            } else {
                self.place.marks.len()
            };
            let rows = (((size.y - 196.) / 36.) as usize).clamp(1, 17);
            self.offset = self.offset.min(total.saturating_sub(rows));
            let x = (paper.min.x - 384.).max(14.);
            let y = paper.min.y;
            let bg = Color::srgb(0.895, 0.91, 0.88);
            button(
                area(x, y, 368., 70. + 36. * total.clamp(1, rows) as f32),
                String::new(),
                None,
                bg,
                12.,
            );
            let title = if toc {
                "Содержание"
            } else {
                "Закладки"
            };
            button(
                area(x + 10., y + 10., 256., 34.),
                format!("{title}  ·  {total}"),
                Some(Menu(menu)),
                mint,
                7.,
            );
            for (i, d) in [-1, 1].into_iter().enumerate() {
                button(
                    area(x + 274. + i as f32 * 45., y + 10., 39., 34.),
                    if d < 0 { "↑" } else { "↓" }.into(),
                    Some(Scroll(d * rows as i32)),
                    white,
                    7.,
                );
            }
            if total == 0 {
                let hint = if !toc {
                    "B    Поставить закладку"
                } else if self.index.is_none() {
                    "Ищем главы…"
                } else {
                    "В книге нет оглавления"
                };
                button(
                    area(x + 10., y + 55., 348., 34.),
                    hint.into(),
                    None,
                    white,
                    6.,
                );
            }
            for (i, k) in (self.offset..total).take(rows).enumerate() {
                let y = y + 55. + 36. * i as f32;
                if toc {
                    let (name, page) = &chapters[k];
                    button(
                        area(x + 10., y, 348., 32.),
                        format!("{}  ·  {}", trim(name, 33), f.label(*page)),
                        Some(Jump(*page)),
                        white,
                        6.,
                    );
                } else if let Some(&n) = self.place.marks.iter().nth(k) {
                    button(
                        area(x + 10., y, 301., 32.),
                        format!("Страница {}", f.label(n)),
                        Some(Jump(n)),
                        white,
                        6.,
                    );
                    button(
                        area(x + 318., y, 40., 32.),
                        "×".into(),
                        Some(Mark(n)),
                        yellow,
                        6.,
                    );
                }
            }
        }
    }
}
