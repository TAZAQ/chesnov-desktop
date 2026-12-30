//! A cloth case around a recessed paper block. One printed atlas per file,
//! shared between the front board and the spine, in either orientation.
use super::{Book, HEIGHT, THICK, WIDTH};
use bevy::{
    image::{ImageSampler, ImageSamplerDescriptor},
    mesh::VertexAttributeValues,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use swash::{
    FontRef,
    scale::{Render, ScaleContext, Source},
};

#[derive(Component)]
pub(super) struct Cover;

pub(super) fn orient(
    books: Query<(&Book, &Children), Changed<Book>>,
    mut bindings: Query<&mut Transform, With<Cover>>,
) {
    for (book, children) in &books {
        for child in children.iter() {
            if let Ok(mut t) = bindings.get_mut(child) {
                *t = if book.shelved {
                    Transform::from_xyz(0., HEIGHT * 0.5, 0.)
                } else {
                    Transform::from_xyz(0., THICK * 0.5, 0.).with_rotation(Quat::from_mat3(
                        &Mat3::from_cols(Vec3::Y, Vec3::NEG_Z, Vec3::NEG_X),
                    ))
                };
            }
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Art<'w, 's> {
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    images: ResMut<'w, Assets<Image>>,
    font: Local<'s, Option<Vec<u8>>>,
}

impl Art<'_, '_> {
    pub fn bind(
        &mut self,
        commands: &mut Commands,
        book: Entity,
        slot: usize,
        title: &str,
        format: &str,
    ) {
        let bytes = self.font.get_or_insert_with(|| {
            std::env::var_os("WINDIR")
                .and_then(|dir| {
                    std::fs::read(std::path::Path::new(&dir).join("Fonts/georgiab.ttf")).ok()
                })
                .unwrap_or_default()
        });
        let image = jacket(slot, title, format, FontRef::from_index(bytes, 0));
        let ink = self.materials.add(StandardMaterial {
            base_color_texture: Some(self.images.add(image)),
            perceptual_roughness: 0.62,
            ..default()
        });
        let paper = self.materials.add(Color::srgb(0.94, 0.86, 0.69));
        let pivot = commands
            .spawn((
                Cover,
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
                uv.fill([0.245, 0.008]);
                // Bevy cuboid faces +Z (spine) and +X (front cover).
                if start == 0 {
                    uv[0..4].copy_from_slice(&[[0., 1.], [0.21875, 1.], [0.21875, 0.], [0., 0.]]);
                } else if start == 8 {
                    uv[8..12].copy_from_slice(&[[1., 1.], [1., 0.], [0.21875, 0.], [0.21875, 1.]]);
                }
            }
            commands.spawn((
                ChildOf(pivot),
                Mesh3d(self.meshes.add(mesh)),
                MeshMaterial3d(material),
                Transform::from_xyz(x, 0., z),
            ));
        };
        part(
            [THICK - 0.006, HEIGHT - 0.007, WIDTH - 0.008],
            0.,
            0.,
            None,
            paper,
        );
        for side in [-1., 1.] {
            part(
                [0.003, HEIGHT, WIDTH - 0.004],
                side * (THICK - 0.003) * 0.5,
                -0.002,
                Some(if side > 0. { 8 } else { 4 }),
                ink.clone(),
            );
        }
        part(
            [THICK, HEIGHT, 0.004],
            0.,
            (WIDTH - 0.004) * 0.5,
            Some(0),
            ink,
        );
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

fn jacket(slot: usize, title: &str, ext: &str, font: Option<FontRef<'_>>) -> Image {
    let base = LINEN[slot % LINEN.len()];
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
            let field = (160..465).contains(&x) && y < 397;
            let band =
                x < 112 && (matches!(y,20..=24|31..=32|87..=90|422..=425|479..=480|487..=491));
            let ink = if band || matches!(edge, 17..=20 | 27) || (field && y == 396) {
                GOLD
            } else if field && y > 302 + ridge {
                if y > 330 + (d + 45).abs() / 3 && y > 365 - d / 6 {
                    base
                } else {
                    base.map(|v| v.saturating_add(38))
                }
            } else if field && sun {
                GOLD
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
        );
        print(&mut px, font, &ext.to_uppercase(), (56, 451), 19., false);
        let short = if title.chars().count() > 26 {
            format!("{}…", title.chars().take(25).collect::<String>())
        } else {
            title.to_owned()
        };
        print(&mut px, font, &short, (56, 256), 36., true);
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
            );
        }
        print(
            &mut px,
            font,
            &format!("{}    /    {:02}", ext.to_uppercase(), slot + 1),
            (312, 438),
            21.,
            false,
        );
    }
    let mut img = Image::new(
        Extent3d {
            width: N as u32,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        px,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    // Minify the fine type and gold rules as the player walks away.
    let data = img.data.as_mut().unwrap();
    let mut side = N;
    while side > 4 {
        let start = data.len() - side * side * 4;
        for y in (0..side).step_by(2) {
            for x in (0..side).step_by(2) {
                for c in 0..4 {
                    let i = start + (y * side + x) * 4 + c;
                    let pair = |j: usize| u16::from(data[j]) + u16::from(data[j + 4]);
                    data.push(((pair(i) + pair(i + side * 4) + 2) / 4) as u8);
                }
            }
        }
        side /= 2;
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
                for (p, ink) in px[at..at + 3].iter_mut().zip(CREAM) {
                    let a = u16::from(alpha);
                    *p = ((u16::from(*p) * (255 - a) + u16::from(ink) * a) / 255) as u8;
                }
            }
        }
        pen += advance(ch) * fit;
    }
}
