use super::{Action, Reader};
use bevy::{
    prelude::*, reflect::TypePath, render::render_resource::AsBindGroup, shader::ShaderRef,
    text::FontSource,
};

#[derive(AsBindGroup, Asset, TypePath, Debug, Clone)]
pub(super) struct Spread {
    #[uniform(0)]
    motion: Vec4,
    #[uniform(6)]
    stacks: Vec4,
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

fn spread_rect(center: Vec2, page: Vec2) -> Rect {
    Rect::from_center_size(center, page * Vec2::new(2.088, 1.08))
}

#[cfg(test)]
#[test]
#[ignore = "render only the book silhouette at the target resolution"]
fn reader_edge() {
    let size = crate::preview::SIZE;
    let page_extent = page_size(size.as_vec2(), 0.707);
    let raster = page_extent.round().as_uvec2();
    let rule = raster.y * 3 / 4;
    let (mut app, handle) = crate::preview::render_with(false, true, size, |app| {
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
        // A one-pixel footnote rule must keep its baseline across the page.
        let mut page = image::RgbaImage::from_pixel(raster.x, raster.y, image::Rgba([255; 4]));
        for x in 0..page.width() {
            page.put_pixel(x, rule, image::Rgba([0, 0, 0, 255]));
        }
        let white = w.resource_mut::<Assets<Image>>().add(Image::from_dynamic(
            page.into(),
            true,
            default(),
        ));
        let material = w.resource_mut::<Assets<Spread>>().add(Spread {
            motion: Vec4::new(1., 1., 0., 0.),
            stacks: Vec4::splat(0.012),
            l: white.clone(),
            r: white.clone(),
            front: white.clone(),
            back: white,
        });
        let sheet = spread_rect(size.as_vec2() * 0.5, page_extent);
        w.spawn((node(sheet), MaterialNode(material)));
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
    assert_eq!(frame.dimensions(), size.into());
    let left = size.x / 2 - raster.x;
    let top = (size.y - raster.y) / 2;
    image::imageops::crop_imm(&frame, left - 24, 0, raster.x * 2 + 48, top + 32)
        .to_image()
        .save("target/preview/reader-edge.png")
        .unwrap();
    assert!(
        frame[(left + raster.x / 2, top + raster.y / 5)][1] > 220,
        "page interior missing"
    );
    // On black, a fully covered green binding is brighter than 60. A smooth
    // curved boundary should have partial coverage in most columns.
    let inset = raster.x / 25;
    let columns = left + inset..size.x - left - inset;
    let count = columns.len();
    let blended = columns
        .filter(|&x| (0..top + 4).any(|y| (5..=60).contains(&frame[(x, y)][1])))
        .count();
    println!("Blended columns: {blended}/{count}");
    assert!(blended > count / 2, "missing or aliased book outline");
    let row = top + rule;
    let margin = raster.x / 10;
    assert!(
        (row - 3..=row + 3).any(|y| (left + margin..size.x / 2 - margin).all(|x| {
            frame[(x, y)][0] < 35 && frame[(x, y - 1)][0] > 220 && frame[(x, y + 1)][0] > 220
        })),
        "footnote rule must stay straight and one pixel thick"
    );
}

#[test]
fn spread_fits_the_side_buttons_and_conserves_paper() {
    for size in [
        Vec2::new(1280., 800.),
        crate::preview::SIZE.as_vec2(),
        Vec2::new(1920., 1080.),
    ] {
        let p = page_size(size, 0.707);
        assert!(p.y > size.y * 0.93 && p.y * 1.064 < size.y);
        assert!(p.x * 1.031 + 48. < size.x * 0.5);
        assert!((p.x / p.y - 0.707).abs() < 1e-5);
    }
    let first = paper_stacks(322, 1);
    let mid = paper_stacks(322, 162);
    let end = paper_stacks(322, 322);
    assert!(first.x < mid.x && mid.x < end.x && end.y < mid.y && mid.y < first.y);
    assert!(first.y > paper_stacks(150, 1).y);
    assert!((first.element_sum() - mid.element_sum()).abs() < 1e-6);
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

// Use the same proportions for logical UI units and physical raster pixels.
// Reserve room for the thickest binding and the compact side controls.
pub(super) fn page_size(size: Vec2, ratio: f32) -> Vec2 {
    let margin = (size.min_element() * 0.066).max(0.);
    let height = (size.y * 0.938)
        .min((size.x * 0.5 - margin) / (1.031 * ratio))
        .max(1.);
    Vec2::new(height * ratio, height)
}

// The first printed leaf starts on the right, the turned leaves collect on the left.
fn paper_stacks(count: usize, first: usize) -> Vec2 {
    let turned = first.saturating_sub(1).div_ceil(2) as f32 / count.div_ceil(2).max(1) as f32;
    let depth = (crate::library::thickness(count) - 0.006) * 0.48;
    Vec2::splat(0.002) + Vec2::new(turned, 1. - turned) * depth
}

impl Reader {
    pub(in crate::library) fn height_fraction(&self) -> f32 {
        let ratio = crate::library::WIDTH / crate::library::HEIGHT;
        page_size(self.view.size, ratio).y / self.view.size.y.max(1.)
    }
    fn cover_scale(&self, t: f32) -> UiTransform {
        // The printed board has a fixed format. Grow into the document aspect as it unfolds.
        let board = page_size(
            self.view.size,
            crate::library::WIDTH / crate::library::HEIGHT,
        );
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
        let pair = self.folios().pair(self.shown);
        let x = 2. * uv.x - 1.
            + match pair {
                [0, _] => 0.5,
                [_, 0] => -0.5,
                _ => 0.,
            };
        if x.abs() > 1. {
            return None;
        }
        let bow = 0.007 * (x.abs() * std::f32::consts::PI).sin() + 0.004 * (x.abs() * 5.).min(1.);
        let v = uv.y - 0.5;
        let margin = ((v.abs() - 0.45) / (0.05 + bow)).clamp(0., 1.);
        let bend = bow * margin * margin * (3. - 2. * margin);
        let xy = Vec2::new(if x < 0. { 1. + x } else { x }, v / (1. + 2. * bend) + 0.5);
        let page = pair[usize::from(x >= 0.)];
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
        // Missing stationary and turning faces, then the starting and ending pairs.
        let blank = [l, r, front, back, c, d, a, b]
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
            stacks: {
                let before = paper_stacks(self.count, f.first(from));
                let after = paper_stacks(self.count, f.first(self.shown));
                Vec4::new(before.x, before.y, after.x, after.y)
            },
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
            let page = page_size(size, ratio);
            self.view.paper = Rect::from_center_size(center, page * Vec2::new(2., 1.));
            self.view.material = materials.add(self.spread(t, fade));
            let sheet = commands
                .spawn((
                    ChildOf(root),
                    node(spread_rect(center, page)),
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
        let paper = if f.first(self.shown) == f.last(self.shown) {
            Rect::from_center_size(paper.center(), paper.size() * Vec2::new(0.5, 1.))
        } else {
            paper
        };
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
                let len = caption.chars().count() as f32;
                let size = if len == 1. && rect.height() >= 36. {
                    21.
                } else {
                    14_f32.min((rect.width() - 8.) / (0.55 * len)).max(9.)
                };
                commands.spawn((ChildOf(id), label(font, caption, size)));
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
        // Keep all persistent controls in the two gutters. On narrow windows
        // collapse the labels before sacrificing page height.
        let margin = paper.min.x - 0.031 * paper.width() * 0.5;
        let width = (margin - 16.).clamp(34., 140.);
        let slim = width < 110.;
        let compact = width < 68.;
        let left = (margin - width - 18.).clamp(4., width * 0.52);
        let right = size.x - left - width;
        let controls = |x: f32, y: f32| area(x, y, width, 36.);
        let top = 24.;
        let bottom = size.y - 60.;
        let marked = self.place.marks.contains(&self.shown);
        let chapter = super::Menu::Chapters;
        let marks = super::Menu::Marks;
        for (i, (text, menu)) in [
            (
                if compact {
                    "≡"
                } else if slim {
                    "Оглавл."
                } else {
                    "Содержание"
                }
                .into(),
                chapter,
            ),
            (
                if compact {
                    "Закл.".into()
                } else if slim {
                    format!("Закл. · {}", self.place.marks.len())
                } else {
                    format!("Закладки · {}", self.place.marks.len())
                },
                marks,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            button(
                controls(left, top + i as f32 * 45.),
                text,
                Some(Menu(menu)),
                if self.menu == Some(menu) { mint } else { white },
                18.,
            );
        }
        button(
            controls(right, top),
            if compact {
                "×"
            } else if slim {
                "Закрыть"
            } else {
                "Закрыть  ×"
            }
            .into(),
            Some(Close),
            white,
            18.,
        );
        let mark_label = match (slim, marked) {
            (true, true) if !compact => "Снять",
            (true, false) if !compact => "+ Закл.",
            (true, true) => "−",
            (true, false) => "+",
            (false, true) if width < 127. => "Снять",
            (false, true) => "Снять закладку",
            (false, false) => "+ Закладка",
        };
        button(
            controls(right, top + 45.),
            mark_label.into(),
            Some(Mark(self.shown)),
            if marked { yellow } else { white },
            18.,
        );
        for (x, text, action) in [(left, "←", Prev), (right, "→", Next)] {
            if (action == Prev && f.first(self.shown) == f.start)
                || (action == Next && f.last(self.shown) == f.end)
            {
                continue;
            }
            let diameter = width.min(50.);
            let center = Vec2::new(x + width * 0.5, center.y);
            button(
                Rect::from_center_size(center, Vec2::splat(diameter)),
                text.into(),
                Some(action),
                white,
                diameter * 0.5,
            );
        }
        if !self.history.is_empty() {
            button(
                controls(left, bottom),
                if compact { "←" } else { "Назад" }.into(),
                Some(Back),
                white,
                18.,
            );
        }
        let start = f.label(f.first(self.shown));
        let end = f.label(f.last(self.shown));
        let total = f.number(f.end);
        let numbers = if let Some(value) = &self.number {
            if slim {
                format!("{value}│")
            } else {
                format!("Стр.  {value}│")
            }
        } else if compact {
            f.number(self.shown).to_string()
        } else if slim {
            format!("{} / {total}", f.number(self.shown))
        } else if start == end {
            format!("{start}  /  {total}")
        } else {
            format!("{start}–{end}  /  {total}")
        };
        button(controls(right, bottom), numbers, Some(Number), white, 18.);
        if let Some(msg) = self.error.or((!self.saved).then_some("Ошибка записи")) {
            button(
                area(mid - 165., bottom, 330., 36.),
                msg.into(),
                None,
                white,
                18.,
            );
        }
        if self.turn.is_none() {
            // Tabs stay on the paper but clear the side buttons even in a small window.
            let first_y = (paper.min.y + 16.).max(top + 94.);
            let last_y = (paper.max.y - 42.).min(bottom - 42.);
            let rows = (0..=((last_y - first_y) / 35.) as usize)
                .map(|i| first_y + i as f32 * 35.)
                .filter(|&y| y <= last_y && (y + 14.5 - center.y).abs() > 49.);
            let slots = rows.clone().count();
            let first = self
                .place
                .marks
                .range(..self.shown)
                .count()
                .saturating_sub(slots / 2)
                .min(self.place.marks.len().saturating_sub(slots));
            for (y, &n) in rows.zip(self.place.marks.iter().skip(first)) {
                let present = f.first(n) == f.first(self.shown);
                let on_left = if present {
                    f.number(n).is_multiple_of(2)
                } else {
                    n < self.shown
                };
                let w = 57_f32.min(paper.min.x + 5.);
                let x = if on_left {
                    paper.min.x + 9. - w
                } else {
                    paper.max.x - 9.
                };
                let ink = if present {
                    yellow
                } else {
                    Color::srgb(0.88, 0.69, 0.37)
                };
                button(
                    area(x, y, w, 29.),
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
            let x = (left + width + 10.).min((size.x - 376.).max(4.));
            let y = top;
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
