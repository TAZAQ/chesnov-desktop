//! A cloth case around a recessed paper block. One printed atlas per file,
//! for both boards, the spine and the exposed cloth edges.
use super::{
    Book, HEIGHT, WIDTH,
    pages::{self, Page, Pages},
};
use bevy::{
    image::{ImageSampler, ImageSamplerDescriptor},
    mesh::VertexAttributeValues,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::path::Path;
use swash::{
    FontRef,
    scale::{Render, ScaleContext, Source},
};

#[derive(Component, Default)]
pub(super) struct Cover(f32);

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) struct Covers {
    pub front: bool,
    pub back: bool,
}

impl Covers {
    // Look at the already decoded ends of the PDF on the binding worker.
    // A final text page is common, even in books with a printed front cover.
    pub fn detect(pages: &Pages, count: usize) -> Self {
        let (Some(Page::Picture(first)), last) = pages else {
            return Self::default();
        };
        if count < 4 || first.width() >= first.height() {
            return Self::default();
        }
        let illustrated = |image: &image::RgbImage| {
            let samples = image.pixels().step_by(37);
            let total = samples.len();
            let colour = samples
                .filter(|p| {
                    let [r, g, b] = p.0;
                    r.max(g).max(b) - r.min(g).min(b) > 40
                })
                .count();
            colour * 40 > total
        };
        let printed_edge = |image: &image::RgbImage, right: bool| {
            let x = image.width() / 25;
            let x = if right { image.width() - 1 - x } else { x };
            (1..20)
                .filter(|i| {
                    image
                        .get_pixel(x, image.height() * i / 20)
                        .0
                        .iter()
                        .all(|&v| v < 185)
                })
                .count()
                >= 17
        };
        let front = illustrated(first) || printed_edge(first, false);
        let back = front
            && matches!(last, Some(Page::Picture(p)) if p.width()<p.height()
            && (printed_edge(p, true) || barcode(p)));
        Self { front, back }
    }
}

// Repeated vertical dark bars near the foot of the back board. Require
// persistence across rows so a line of small type is not a barcode.
fn barcode(p: &image::RgbImage) -> bool {
    let (w, h) = p.dimensions();
    let step = (h / 100).max(1);
    (75..98).any(|i| {
        let y = h * i / 100;
        let mut runs = 0;
        let mut inside = false;
        for x in 0..w {
            let black = (0..=2).all(|j| p.get_pixel(x, (y + step * j).min(h - 1))[1] < 145);
            if black && !inside {
                runs += 1;
            }
            inside = black;
        }
        runs >= 22
    })
}

pub(super) struct Print {
    pub image: Image,
    pub count: usize,
    pub covers: Covers,
}

#[derive(Component)]
pub(super) struct Jacket {
    pub image: Handle<Image>,
    pub covers: Covers,
}

#[derive(Component)]
pub(super) struct Tab(pub std::path::PathBuf);

pub(super) fn orient(
    books: Query<(Entity, &Book, &Children, &GlobalTransform)>,
    mut bindings: Query<(&mut Transform, &mut Cover, &mut Visibility)>,
    library: Res<super::Library>,
    camera: Single<(&GlobalTransform, &Projection), With<IsDefaultUiCamera>>,
    time: Res<Time>,
) {
    let flat = Quat::from_mat3(&Mat3::from_cols(Vec3::Y, Vec3::NEG_Z, Vec3::NEG_X));
    let step = time.delta_secs() * 3.8;
    for (id, book, children, parent) in &books {
        for child in children.iter() {
            if let Ok((mut t, mut flip, mut visibility)) = bindings.get_mut(child) {
                let mut pose = if book.shelved {
                    flip.0 = 0.;
                    Transform::from_xyz(0., HEIGHT * 0.5, 0.)
                } else {
                    let target = if book.back { 1. } else { 0. };
                    flip.0 += (target - flip.0).clamp(-step, step);
                    let angle = std::f32::consts::PI * flip.0 * flip.0 * (3. - 2. * flip.0);
                    let y = (book.thickness * angle.cos().abs() + WIDTH * angle.sin().abs()) * 0.5;
                    Transform::from_xyz(0., y, 0.)
                        .with_rotation(Quat::from_rotation_z(angle) * flat)
                };
                let reader = library.reader.as_ref().filter(|r| r.book == id);
                let hidden = reader.is_some_and(|r| r.unfolded());
                visibility.set_if_neq(if hidden {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                });
                if let Some(reader) = reader
                    && !hidden
                    && let Projection::Perspective(lens) = camera.1
                {
                    // Animate the cover pivot only. Its support, collider and shelf slot stay put.
                    let u = reader.lift();
                    let ease = |v: f32| v * v * (3. - 2. * v);
                    let view = camera.0.compute_transform();
                    let start = parent.mul_transform(pose).compute_transform();
                    let depth = HEIGHT / (2. * (lens.fov * 0.5).tan() * reader.height_fraction());
                    let end = view.translation
                        + view.forward() * (depth.max(lens.near + 0.01) + book.thickness * 0.5);
                    let pull = if book.shelved {
                        start.rotation * Vec3::Z * WIDTH
                    } else {
                        Vec3::Y * 0.11
                    };
                    let raised = start.translation + pull * ease((u / 0.4).min(1.));
                    // Settle earlier in depth: a centimetre near the lens fills many more pixels.
                    let travel = ease(((u - 0.18) / 0.82).max(0.));
                    let p = travel * (2. - travel);
                    let mut world = Transform::from_translation(
                        raised.lerp(end, p) + Vec3::Y * (0.16 * p * (1. - p)),
                    );
                    world.rotation = start.rotation.slerp(
                        view.rotation * Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
                        ease(((u - 0.31) / 0.69).max(0.)),
                    );
                    pose = GlobalTransform::from(world).reparented_to(parent);
                }
                t.set_if_neq(pose);
            }
        }
    }
}

fn font() -> Option<FontRef<'static>> {
    static BYTES: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(|| {
        std::env::var_os("WINDIR")
            .and_then(|dir| std::fs::read(Path::new(&dir).join("Fonts/georgiab.ttf")).ok())
            .unwrap_or_default()
    });
    FontRef::from_index(&BYTES, 0)
}

// Prepare the final atlas before adding any meshes to the scene. The first
// frame of a PDF must already contain the decoded cover, even on a cold load.
pub(super) fn from_file(slot: usize, path: &Path) -> Option<Print> {
    let (title, format) = super::details(path)?;
    let (pages, count) = pages::load(path)?;
    if matches!(pages, (None, None)) {
        return None;
    }
    let covers = if format == "pdf" {
        Covers::detect(&pages, count)
    } else {
        Covers::default()
    };
    Some(Print {
        image: jacket(slot, title, format, pages),
        count,
        covers,
    })
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Art<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    images: ResMut<'w, Assets<Image>>,
}

impl Art<'_> {
    pub fn bind(
        &mut self,
        commands: &mut Commands,
        book: Entity,
        print: Print,
        file: &Path,
        marked: bool,
        thickness: f32,
    ) {
        let jacket = self.images.add(print.image);
        commands.entity(book).insert(Jacket {
            image: jacket.clone(),
            covers: print.covers,
        });
        let ink = self.materials.add(StandardMaterial {
            base_color_texture: Some(jacket),
            perceptual_roughness: 0.62,
            ..default()
        });
        let paper = self.materials.add(StandardMaterial {
            base_color: Color::srgb_u8(246, 246, 246),
            perceptual_roughness: 0.9,
            ..default()
        });
        let pivot = commands
            .spawn((
                Cover::default(),
                ChildOf(book),
                Transform::IDENTITY,
                Visibility::Inherited,
            ))
            .id();
        let mut part = |size: [f32; 3],
                        x: f32,
                        z: f32,
                        face: Option<usize>,
                        material: Handle<StandardMaterial>| {
            let mut mesh = Mesh::from(Cuboid::from_size(Vec3::from(size)));
            if let Some(start) = face
                && let Some(VertexAttributeValues::Float32x2(uv)) =
                    mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
            {
                uv.fill([0.94, 0.5]);
                // +Z spine, +X front, -X back. Leave the other edges as cloth.
                let a = 112. / 1024.;
                let b = 912. / 1024.;
                let coords = match start {
                    0 => [[0., 1.], [a, 1.], [a, 0.], [0., 0.]],
                    8 => [[0.5, 1.], [0.5, 0.], [a, 0.], [a, 1.]],
                    _ => [[b, 1.], [b, 0.], [0.5, 0.], [0.5, 1.]],
                };
                uv[start..start + 4].copy_from_slice(&coords);
            }
            commands.spawn((
                ChildOf(pivot),
                Mesh3d(self.meshes.add(mesh)),
                MeshMaterial3d(material),
                Transform::from_xyz(x, 0., z),
            ));
        };
        part(
            [thickness - 0.006, HEIGHT - 0.007, WIDTH - 0.008],
            0.,
            0.,
            None,
            paper,
        );
        for side in [-1., 1.] {
            part(
                [0.003, HEIGHT, WIDTH - 0.004],
                side * (thickness - 0.003) * 0.5,
                -0.002,
                Some(if side > 0. { 8 } else { 12 }),
                ink.clone(),
            );
        }
        part(
            [thickness, HEIGHT, 0.004],
            0.,
            (WIDTH - 0.004) * 0.5,
            Some(0),
            ink,
        );
        // A thin adhesive flag rides the same pivot as both boards, even when flipped.
        commands.spawn((
            ChildOf(pivot),
            Tab(file.to_owned()),
            Mesh3d(self.meshes.add(Cuboid::new(0.0012, 0.038, 0.024))),
            MeshMaterial3d(self.materials.add(StandardMaterial {
                base_color: Color::srgb_u8(255, 199, 71),
                perceptual_roughness: 0.83,
                ..default()
            })),
            Transform::from_xyz((thickness - 0.006) * 0.1, HEIGHT * 0.5, 0.038)
                .with_rotation(Quat::from_rotation_z(-0.15)),
            if marked {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
        ));
    }
}

const N: usize = 512;
const GOLD: [u8; 3] = [238, 190, 115];
const CREAM: [u8; 3] = [255, 241, 207];
const LINEN: [[u8; 3]; 8] = [
    [26, 88, 84],
    [129, 52, 51],
    [37, 62, 107],
    [169, 101, 38],
    [75, 58, 98],
    [62, 84, 48],
    [137, 59, 80],
    [37, 84, 116],
];

pub(super) fn cloth(page: &Page) -> [u8; 3] {
    let Page::Picture(pic) = page else {
        return [250; 3];
    };
    // Small white margins should not tint a coloured cover. If most of the
    // sheet is white it is the cover colour, even with dark artwork on top.
    let mut bins = [[0u32; 4]; 512];
    let mut paper = [0u32; 4];
    let mut count = 0;
    for p in pic.pixels().step_by((pic.len() / 3 / 16384).max(1)) {
        let [r, g, b] = p.0.map(u32::from);
        let i = ((r >> 5) * 64 + (g >> 5) * 8 + (b >> 5)) as usize;
        let bin = if r.min(g).min(b) > 216 {
            &mut paper
        } else {
            &mut bins[i]
        };
        bin[0] += 1;
        bin[1] += r;
        bin[2] += g;
        bin[3] += b;
        count += 1;
    }
    let [n, r, g, b] = if paper[0] * 2 >= count {
        paper
    } else {
        bins.into_iter().max_by_key(|bin| bin[0]).unwrap()
    };
    [r, g, b].map(|v| (v / n.max(1)) as u8)
}

pub(super) fn inks([r, g, b]: [u8; 3]) -> ([u8; 3], [u8; 3]) {
    if u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 > 145_000 {
        ([25, 31, 37], [128, 51, 39])
    } else {
        (CREAM, GOLD)
    }
}

fn typeset(text: &str, last: bool) -> image::RgbImage {
    let mut paper = [250, 250, 250, 255].repeat(N * N);
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().unwrap();
        if line.chars().count() + word.chars().count() > 32 && !line.is_empty() {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    let start = if last {
        lines.len().saturating_sub(16)
    } else {
        0
    };
    if let Some(font) = font() {
        for (i, s) in lines.iter().skip(start).take(16).enumerate() {
            print(
                &mut paper,
                font,
                s,
                (256, 57 + 26 * i as i32),
                18.,
                false,
                [48, 41, 33],
            );
        }
    }
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(N as u32, N as u32, paper).unwrap())
        .into_rgb8()
}

fn face(atlas: &mut [u8], page: Page, x0: usize, base: [u8; 3]) {
    let (page, ratio) = match page {
        Page::Picture(pic) => {
            let ratio = pic.width() as f32 / pic.height() as f32 * HEIGHT / WIDTH;
            (pic, ratio)
        }
        Page::Text(t) => (typeset(&t, x0 == N), 1.),
    };
    let w = (394. * ratio.min(1.)).round().max(1.) as usize;
    let h = (506. / ratio.max(1.)).round().max(1.) as usize;
    let picture = image::imageops::resize(
        &page,
        w as u32,
        h as u32,
        image::imageops::FilterType::Triangle,
    );
    let left = (400 - w) / 2;
    let top = (N - h) / 2;
    for y in 0..N {
        for x in 0..400 {
            let at = (y * 2 * N + x0 + x) * 4;
            let ink = if (left..left + w).contains(&x) && (top..top + h).contains(&y) {
                picture.get_pixel((x - left) as u32, (y - top) as u32).0
            } else {
                base
            };
            atlas[at..at + 3].copy_from_slice(&ink);
        }
    }
}

pub(super) fn jacket(slot: usize, title: &str, ext: &str, (front, back): Pages) -> Image {
    let font = font();
    let plain_pdf = ext == "pdf" && front.is_none();
    let base = if plain_pdf {
        [252; 3]
    } else {
        front
            .as_ref()
            .map(cloth)
            .unwrap_or(LINEN[slot % LINEN.len()])
    };
    let (lettering, trim) = inks(base);
    let mut px = vec![255u8; N * N * 4];
    for y in 0..N as i32 {
        for x in 0..N as i32 {
            let edge = (x - 112).min(511 - x).min(y).min(511 - y);
            let d = x - 312;
            let sun = (d + 22).pow(2) + (y - 294).pow(2) < 46 * 46;
            let ridge = (d + 32)
                .abs()
                .min((d - 53).abs() + 14)
                .min((d + 109).abs() + 30);
            let field = !plain_pdf && (160..465).contains(&x) && y < 397;
            let band =
                x < 112 && (matches!(y,20..=24|31..=32|87..=90|422..=425|479..=480|487..=491));
            let ink = if band || matches!(edge, 17..=20 | 27) || (field && y == 396) {
                trim
            } else if field && y > 302 + ridge {
                if y > 330 + (d + 45).abs() / 3 && y > 365 - d / 6 {
                    base
                } else {
                    base.map(|v| v.saturating_add(38))
                }
            } else if field && sun {
                trim
            } else if (110..123).contains(&x) || x < 6 {
                base.map(|v| v / 2)
            } else {
                base
            };
            let grain = ((x * 43 + y * 17 + x * y * 3) % 11 - 5) as i8;
            let i = (y as usize * N + x as usize) * 4;
            px[i..i + 3].copy_from_slice(&ink.map(|v| v.saturating_add_signed(grain)));
        }
    }
    if let Some(font) = font {
        print(
            &mut px,
            font,
            &format!("{:02}", slot + 1),
            (56, 57),
            32.,
            false,
            lettering,
        );
        print(
            &mut px,
            font,
            &ext.to_uppercase(),
            (56, 451),
            19.,
            false,
            lettering,
        );
        let short = if title.chars().count() > 26 {
            format!("{}…", title.chars().take(25).collect::<String>())
        } else {
            title.to_owned()
        };
        print(&mut px, font, &short, (56, 256), 36., true, lettering);
        let words: Vec<_> = short.split_whitespace().collect();
        let mut lines = Vec::new();
        let mut line = String::new();
        for word in words {
            if !line.is_empty()
                && line.chars().count() + word.chars().count() > 12
                && lines.len() < 2
            {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        lines.push(line);
        for (i, s) in lines.iter().enumerate() {
            print(
                &mut px,
                font,
                s,
                (312, 138 + 46 * i as i32 - 23 * (lines.len() as i32 - 1)),
                44.,
                false,
                lettering,
            );
        }
        print(
            &mut px,
            font,
            &format!("{}    /    {:02}", ext.to_uppercase(), slot + 1),
            (312, 438),
            21.,
            false,
            lettering,
        );
    }
    let mut atlas = Vec::with_capacity(N * N * 8);
    let swatch = [base[0], base[1], base[2], 255].repeat(N);
    for row in px.as_chunks::<{ N * 4 }>().0 {
        atlas.extend_from_slice(row);
        atlas.extend_from_slice(&swatch);
    }
    if let Some(page) = front {
        face(&mut atlas, page, 112, base);
    }
    if let Some(page) = back {
        face(&mut atlas, page, N, base);
    }
    let mut img = Image::new(
        Extent3d {
            width: 2 * N as u32,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        atlas,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    // Minify the fine type and gold rules as the player walks away.
    let data = img.data.as_mut().unwrap();
    let (mut width, mut height) = (2 * N, N);
    while height > 4 {
        let start = data.len() - width * height * 4;
        for y in (0..height).step_by(2) {
            for x in (0..width).step_by(2) {
                for c in 0..4 {
                    let i = start + (y * width + x) * 4 + c;
                    let pair = |j: usize| u16::from(data[j]) + u16::from(data[j + 4]);
                    data.push(((pair(i) + pair(i + width * 4) + 2) / 4) as u8);
                }
            }
        }
        width /= 2;
        height /= 2;
        img.texture_descriptor.mip_level_count += 1;
    }
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    img
}

fn print(
    px: &mut [u8],
    font: FontRef<'_>,
    text: &str,
    (cx, cy): (i32, i32),
    size: f32,
    vertical: bool,
    color: [u8; 3],
) {
    let cmap = font.charmap();
    let metrics = font.glyph_metrics(&[]).scale(size);
    let advance = |c| metrics.advance_width(cmap.map(c));
    let width = text.chars().map(advance).sum::<f32>();
    let fit = (310. / width).min(1.);
    let mut ctx = ScaleContext::new();
    let mut scaler = ctx.builder(font).size(size * fit).build();
    let mut pen = -width * fit * 0.5;
    for ch in text.chars() {
        if let Some(g) = Render::new(&[Source::Outline]).render(&mut scaler, cmap.map(ch)) {
            let w = g.placement.width as i32;
            for (i, &alpha) in g.data.iter().enumerate() {
                let x = pen.round() as i32 + g.placement.left + i as i32 % w;
                let y = (size * fit * 0.33) as i32 - g.placement.top + i as i32 / w;
                let (u, v) = if vertical {
                    (cx - y, cy + x)
                } else {
                    (cx + x, cy + y)
                };
                if !(0..N as i32).contains(&u) || !(0..N as i32).contains(&v) {
                    continue;
                }
                let at = (v as usize * N + u as usize) * 4;
                for (p, ink) in px[at..at + 3].iter_mut().zip(color) {
                    let a = u16::from(alpha);
                    *p = ((u16::from(*p) * (255 - a) + u16::from(ink) * a) / 255) as u8;
                }
            }
        }
        pen += advance(ch) * fit;
    }
}
