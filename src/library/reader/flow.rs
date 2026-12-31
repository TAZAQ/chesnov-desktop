//! Paginate local text once, then paint only requested leaves. Use a fixed
//! type area so the same bookmark survives resolution and window changes.
use super::{Index, Link};
use crate::library::pages;
use image::{Rgb, RgbImage};
use std::{collections::HashMap, fs::File, path::Path, sync::LazyLock};
use swash::{
    FontRef,
    scale::{Render, ScaleContext, Source},
};

const W: u32 = 1260;
const H: u32 = 1800;
const MARGIN: f32 = 120.;
const LINE: f32 = 51.;

fn typeface() -> Option<FontRef<'static>> {
    static BYTES: LazyLock<Vec<u8>> = LazyLock::new(|| {
        let fonts = std::env::var_os("WINDIR")
            .map(|s| Path::new(&s).join("Fonts"))
            .unwrap_or_default();
        ["georgia.ttf", "segoeui.ttf"]
            .iter()
            .find_map(|f| std::fs::read(fonts.join(f)).ok())
            .unwrap_or_default()
    });
    FontRef::from_index(&BYTES, 0)
}

pub(super) struct Run {
    text: String,
    x: f32,
    y: f32,
    size: f32,
    link: bool,
}
#[derive(Default)]
pub(super) struct Book {
    pub pages: Vec<Vec<Run>>,
    pub index: Index,
}
struct Layout {
    book: Book,
    font: FontRef<'static>,
    x: f32,
    y: f32,
    anchors: HashMap<String, usize>,
    pending: Vec<(String, Link)>,
}

impl Layout {
    fn newline(&mut self, extra: f32) {
        if self.x > MARGIN {
            self.x = MARGIN;
            self.y += LINE + extra;
        }
    }
    fn check(&mut self) {
        if self.y > H as f32 - MARGIN {
            self.book.pages.push(Vec::new());
            self.y = MARGIN + 36.;
            self.x = MARGIN;
        }
    }
    fn write(&mut self, text: &str, heading: bool, href: Option<&str>) -> Option<()> {
        let size = if heading { 43. } else { 34. };
        let cmap = self.font.charmap();
        let metrics = self.font.glyph_metrics(&[]).scale(size);
        let advance = |c| metrics.advance_width(cmap.map(c));
        for word in text.split_whitespace() {
            if word.len() > 16384 || self.book.pages.len() > 10000 {
                return None;
            }
            let mut s = word;
            while !s.is_empty() {
                let mut width = 0.;
                let mut len = 0;
                for ch in s.chars() {
                    let dx = advance(ch);
                    if width + dx > W as f32 - 2. * MARGIN && len > 0 {
                        break;
                    }
                    width += dx;
                    len += ch.len_utf8();
                }
                if self.x + width > W as f32 - MARGIN {
                    self.newline(0.);
                }
                self.check();
                if let Some(href) = href {
                    let uv = |x, y| [x / W as f32, y / H as f32];
                    self.pending.push((
                        href.to_owned(),
                        Link::new(
                            self.book.pages.len(),
                            0,
                            uv(self.x, self.y - size),
                            uv(self.x + width, self.y + 10.),
                        ),
                    ));
                }
                self.book.pages.last_mut()?.push(Run {
                    text: s[..len].to_owned(),
                    x: self.x,
                    y: self.y,
                    size,
                    link: href.is_some(),
                });
                self.x += width + advance(' ');
                s = &s[len..];
            }
        }
        Some(())
    }
    fn section(&mut self, file: &str, source: &str) -> Option<()> {
        let doc = pages::parse(source)?;
        let body = doc.descendants().find(|n| n.has_tag_name("body"))?;
        self.newline(12.);
        self.check();
        self.anchors
            .insert(format!("{file}#"), self.book.pages.len());
        let mut heading = false;
        let mut href = None;
        for body in body
            .parent_element()?
            .children()
            .filter(|n| n.has_tag_name("body"))
        {
            // Iterative enter/leave traversal keeps deeply nested XHTML off the call stack.
            let mut cursor = Some((body, true));
            while let Some((node, open)) = cursor {
                cursor = if open {
                    Some(node.first_child().map_or((node, false), |c| (c, true)))
                } else if node == body {
                    None
                } else {
                    node.next_sibling()
                        .map(|n| (n, true))
                        .or_else(|| node.parent().map(|n| (n, false)))
                };
                if node.is_text()
                    && open
                    && !node
                        .ancestors()
                        .any(|a| matches!(a.tag_name().name(), "style" | "script" | "binary"))
                {
                    self.write(node.text()?, heading, href.as_deref())?;
                }
                if !node.is_element() {
                    continue;
                }
                let tag = node.tag_name().name();
                if matches!(
                    tag,
                    "br" | "p" | "div" | "li" | "section" | "blockquote" | "v" | "tr" | "body"
                ) {
                    self.newline(9.);
                }
                if matches!(
                    tag,
                    "title" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "subtitle"
                ) {
                    self.newline(23.);
                    heading = open;
                    if open {
                        if self.y > H as f32 - MARGIN - 2. * LINE {
                            self.y = H as f32;
                        }
                        self.check();
                        let name = node
                            .descendants()
                            .filter_map(|n| if n.is_text() { n.text() } else { None })
                            .flat_map(str::split_whitespace)
                            .collect::<Vec<_>>()
                            .join(" ");
                        if !name.is_empty() {
                            self.book.index.chapters.push((name, self.book.pages.len()));
                        }
                    }
                }
                if open && let Some(id) = pages::attribute(node, "id") {
                    self.check();
                    self.anchors
                        .insert(format!("{file}#{id}"), self.book.pages.len());
                }
                if tag == "a" {
                    href = if open {
                        pages::attribute(node, "href").and_then(|h| {
                            let (path, id) = h.split_once('#').unwrap_or((h, ""));
                            let dest = if path.is_empty() {
                                file.to_owned()
                            } else {
                                pages::relative(file, path)?
                            };
                            Some(format!("{dest}#{id}"))
                        })
                    } else {
                        None
                    };
                }
            }
        }
        Some(())
    }
}

impl Book {
    pub(super) fn open(path: &Path, format: &str) -> Option<Self> {
        let mut layout = Layout {
            book: Book {
                pages: vec![vec![]],
                ..Default::default()
            },
            font: typeface()?,
            x: MARGIN,
            y: MARGIN + 36.,
            anchors: HashMap::new(),
            pending: Vec::new(),
        };
        if format == "epub" {
            let (mut zip, opf, xml) = pages::package(path)?;
            let doc = pages::parse(&xml)?;
            let items: HashMap<_, _> = doc
                .descendants()
                .filter(|n| n.has_tag_name("item"))
                .filter_map(|n| {
                    Some((
                        n.attribute("id")?,
                        pages::relative(&opf, n.attribute("href")?)?,
                    ))
                })
                .collect();
            let mut budget = 32 * 1024 * 1024usize;
            for part in doc.descendants().filter(|n| n.has_tag_name("itemref")) {
                if let Some(name) = items.get(part.attribute("idref")?) {
                    let data = pages::entry(&mut zip, name)?;
                    budget = budget.checked_sub(data.len())?;
                    let source = pages::decode(&data);
                    layout.section(name, &source.replace("&nbsp;", " "))?;
                }
            }
        } else {
            let source = pages::decode(&pages::bytes(File::open(path).ok()?)?);
            if format == "fb2" {
                layout.section("", &source)?;
            } else {
                for line in source.lines() {
                    layout.write(line, false, None)?;
                    layout.newline(9.);
                }
            }
        }
        let mut book = layout.book;
        while book.pages.last().is_some_and(Vec::is_empty) {
            book.pages.pop();
        }
        for (target, mut link) in layout.pending {
            if let Some(&to) = layout.anchors.get(&target)
                && to <= book.pages.len()
            {
                link.to = to;
                book.index.links.push(link);
            }
        }
        (!book.pages.is_empty()).then_some(book)
    }

    pub(super) fn raster(&self, n: usize, height: u32) -> Option<RgbImage> {
        let page = self.pages.get(n.checked_sub(1)?)?;
        let font = typeface()?;
        let cmap = font.charmap();
        // Keep pagination in layout units, but draw the outlines at display resolution.
        let scale = height as f32 / H as f32;
        let width = (W as f32 * scale).round() as u32;
        let mut image = RgbImage::from_pixel(width, height, Rgb([255; 3]));
        let mut ctx = ScaleContext::new();
        let folio = Run {
            text: n.to_string(),
            x: if n.is_multiple_of(2) {
                MARGIN
            } else {
                W as f32 - MARGIN - 60.
            },
            y: H as f32 - 60.,
            size: 25.,
            link: false,
        };
        for run in page.iter().chain([&folio]) {
            let metrics = font.glyph_metrics(&[]).scale(run.size * scale);
            let mut scaler = ctx.builder(font).size(run.size * scale).build();
            let mut pen = run.x * scale;
            let ink = if run.link {
                [20, 112, 137]
            } else {
                [34, 35, 34]
            };
            for ch in run.text.chars() {
                let id = cmap.map(ch);
                if let Some(g) = Render::new(&[Source::Outline]).render(&mut scaler, id) {
                    let w = g.placement.width as i32;
                    for (i, &alpha) in g.data.iter().enumerate() {
                        let x = pen.round() as i32 + g.placement.left + i as i32 % w;
                        let y = (run.y * scale).round() as i32 - g.placement.top + i as i32 / w;
                        if let Some(px) = image.get_pixel_mut_checked(x as u32, y as u32) {
                            px.0 = ink
                                .map(|c| 255 - ((255 - c as u16) * u16::from(alpha) / 255) as u8);
                        }
                    }
                }
                pen += metrics.advance_width(id);
            }
        }
        Some(image)
    }
}
