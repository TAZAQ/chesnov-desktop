//! Shared decoders for bindings and the reader. No archive
//! entries are extracted to disk and document links never leave the archive.
use base64::prelude::*;
use image::{ImageReader, RgbImage};
use roxmltree::{Document, Node};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};
use zip::ZipArchive;

const LIMIT: u64 = 32 * 1024 * 1024;

pub(super) enum Page {
    Picture(RgbImage),
    Text(String),
}
pub(super) type Pages = (Option<Page>, Option<Page>);

pub(super) fn load(path: &Path) -> Option<(Pages, usize)> {
    let (_, ext) = super::details(path)?;
    let covers = match ext {
        #[cfg(windows)]
        "pdf" => return pdf(path),
        "epub" => epub(path),
        "fb2" | "txt" => {
            let source = decode(&bytes(File::open(path).ok()?)?);
            if ext == "fb2" {
                fb2(&source)
            } else {
                Some((text(&source, false), text(&source, true)))
            }
        }
        _ => None,
    }?;
    // Use the reader's fixed page layout, independent of the screen and file size.
    let count = super::reader::page_count(path, ext).unwrap_or_default();
    Some((covers, count))
}

pub(super) fn bytes(reader: impl Read) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    reader.take(LIMIT + 1).read_to_end(&mut data).ok()?;
    (data.len() <= LIMIT as usize).then_some(data)
}

pub(super) fn picture(data: Vec<u8>) -> Option<Page> {
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let mut rgba = reader.decode().ok()?.into_rgba8();
    for px in rgba.pixels_mut() {
        let alpha = u16::from(px[3]);
        for c in &mut px.0[..3] {
            *c = 255 - ((255 - u16::from(*c)) * alpha / 255) as u8;
        }
    }
    Some(Page::Picture(
        image::DynamicImage::ImageRgba8(rgba).into_rgb8(),
    ))
}

#[cfg(windows)]
fn pdf(path: &Path) -> Option<(Pages, usize)> {
    with_pdf(path, |doc| {
        let last = doc.PageCount().ok()?.checked_sub(1)?;
        let covers = (
            Some(pdf_page(&doc, 0, |_| (1024., 1))?),
            pdf_page(&doc, last, |_| (1024., 1)),
        );
        Some((covers, last as usize + 1))
    })
}

#[cfg(windows)]
pub(super) fn pdf_page(
    doc: &windows::Data::Pdf::PdfDocument,
    i: u32,
    resolution: impl FnOnce(f32) -> (f32, u32),
) -> Option<Page> {
    use windows::{
        Data::Pdf::PdfPageRenderOptions,
        Storage::Streams::{DataReader, InMemoryRandomAccessStream},
    };
    let page = doc.GetPage(i).ok()?;
    let size = page.Size().ok()?;
    let (longest, samples) = resolution(size.Width / size.Height);
    let limit = longest.round();
    let scale = limit / size.Width.max(size.Height);
    let width = (size.Width * scale).round().clamp(1., limit) as u32;
    let height = (size.Height * scale).round().clamp(1., limit) as u32;
    let options = PdfPageRenderOptions::new().ok()?;
    options.SetDestinationWidth(width * samples).ok()?;
    options.SetDestinationHeight(height * samples).ok()?;
    options.SetIsIgnoringHighContrast(true).ok()?;
    let stream = InMemoryRandomAccessStream::new().ok()?;
    page.RenderWithOptionsToStreamAsync(&stream, &options)
        .ok()?
        .join()
        .ok()?;
    page.Close().ok()?;
    let n = stream.Size().ok()?;
    if n > LIMIT {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let count = reader.LoadAsync(n as u32).ok()?.join().ok()?;
    let mut data = vec![0; count as usize];
    reader.ReadBytes(&mut data).ok()?;
    // WinRT paints onto opaque white paper. Skip a second per-pixel alpha pass.
    let pixels = image::load_from_memory(&data).ok()?.into_rgb8();
    Some(Page::Picture(if samples == 1 {
        pixels
    } else {
        // Average small glyphs once on the worker, before uploading a native-size page.
        image::imageops::thumbnail(&pixels, width, height)
    }))
}

#[cfg(windows)]
pub(super) fn with_pdf<T>(
    path: &Path,
    mut render: impl FnMut(windows::Data::Pdf::PdfDocument) -> Option<T>,
) -> Option<T> {
    use windows::{
        Data::Pdf::PdfDocument,
        Storage::{
            StorageFile,
            Streams::{DataWriter, InMemoryRandomAccessStream},
        },
        core::HSTRING,
    };
    let _com = winsafe::CoInitializeEx(winsafe::co::COINIT::MULTITHREADED).ok()?;
    // StorageFile permissions may differ from regular file access.
    let mut from_file = || {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))
            .ok()?
            .join()
            .ok()?;
        render(PdfDocument::LoadFromFileAsync(&file).ok()?.join().ok()?)
    };
    from_file().or_else(|| {
        let file = File::open(path).ok()?;
        if file.metadata().ok()?.len() > LIMIT {
            return None;
        }
        let data = bytes(file)?;
        let source = InMemoryRandomAccessStream::new().ok()?;
        let writer = DataWriter::CreateDataWriter(&source).ok()?;
        writer.WriteBytes(&data).ok()?;
        writer.StoreAsync().ok()?.join().ok()?;
        writer.DetachStream().ok()?;
        source.Seek(0).ok()?;
        render(
            PdfDocument::LoadFromStreamAsync(&source)
                .ok()?
                .join()
                .ok()?,
        )
    })
}

pub(super) fn decode(data: &[u8]) -> String {
    if let Some((enc, n)) = encoding_rs::Encoding::for_bom(data) {
        enc.decode(&data[n..]).0.into_owned()
    } else if let Ok(s) = std::str::from_utf8(data) {
        s.into()
    } else {
        encoding_rs::WINDOWS_1251.decode(data).0.into_owned()
    }
}

pub(super) fn parse(s: &str) -> Option<Document<'_>> {
    Document::parse_with_options(
        s,
        roxmltree::ParsingOptions {
            nodes_limit: 250_000,
            ..Default::default()
        },
    )
    .ok()
}

fn text(s: &str, last: bool) -> Option<Page> {
    let mut excerpt: String = if last {
        s.chars()
            .rev()
            .take(1800)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    } else {
        s.chars().take(1800).collect()
    };
    excerpt = excerpt.split_whitespace().collect::<Vec<_>>().join(" ");
    (!excerpt.is_empty()).then_some(Page::Text(excerpt))
}

fn passage(node: Node, last: bool) -> Option<Page> {
    let words = node
        .descendants()
        .filter(Node::is_text)
        .filter(|n| {
            !n.ancestors()
                .any(|a| matches!(a.tag_name().name(), "style" | "script" | "head"))
        })
        .filter_map(|n| n.text())
        .collect::<Vec<_>>()
        .join(" ");
    text(&words, last)
}

pub(super) fn attribute<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == name)
        .map(|a| a.value())
}

fn fb2(s: &str) -> Option<Pages> {
    let doc = parse(s)?;
    let body = doc.descendants().find(|n| n.tag_name().name() == "body")?;
    let extract = |node| {
        let id = attribute(node, "href")?.strip_prefix('#')?;
        let raw = doc
            .descendants()
            .find(|n| n.tag_name().name() == "binary" && n.attribute("id") == Some(id))?
            .text()?;
        let encoded = raw
            .bytes()
            .filter(|b| !b.is_ascii_whitespace())
            .collect::<Vec<_>>();
        picture(BASE64_STANDARD.decode(encoded).ok()?)
    };
    let front = doc
        .descendants()
        .find(|n| n.tag_name().name() == "coverpage")
        .and_then(|n| n.descendants().find(|n| n.tag_name().name() == "image"))
        .or_else(|| {
            body.descendants()
                .find(|n| matches!(n.tag_name().name(), "image" | "p"))
                .filter(|n| n.tag_name().name() == "image")
        })
        .and_then(extract)
        .or_else(|| passage(body, false));
    let back = body
        .descendants()
        .rfind(|n| matches!(n.tag_name().name(), "image" | "p"))
        .filter(|n| n.tag_name().name() == "image")
        .and_then(extract)
        .or_else(|| passage(body, true));
    Some((front, back))
}

// EPUB hrefs are relative to the document that owns them, not the ZIP root.
pub(super) fn relative(file: &str, href: &str) -> Option<String> {
    let href = href.split(['#', '?']).next()?.replace("%20", " ");
    if href.contains(':') || href.starts_with('/') {
        return None;
    }
    let mut parts = file.split('/').collect::<Vec<_>>();
    parts.pop();
    for part in href.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

pub(super) type Archive = ZipArchive<File>;
pub(super) fn entry(zip: &mut Archive, name: &str) -> Option<Vec<u8>> {
    let item = zip.by_name(name).ok()?;
    if item.size() > LIMIT {
        return None;
    }
    bytes(item)
}

fn leaf(zip: &mut Archive, name: &str, last: bool) -> Option<Page> {
    let data = entry(zip, name)?;
    if image::guess_format(&data).is_ok() {
        return picture(data);
    }
    let s = decode(&data);
    let doc = parse(&s)?;
    let body = doc
        .descendants()
        .find(|n| n.tag_name().name() == "body")
        .unwrap_or(doc.root_element());
    let mut images = body
        .descendants()
        .filter(|n| matches!(n.tag_name().name(), "img" | "image"))
        .filter_map(|n| {
            let href = attribute(n, "src").or_else(|| attribute(n, "href"))?;
            relative(name, href)
        });
    let image = if last {
        images.next_back()
    } else {
        images.next()
    };
    let content = passage(body, last);
    if let Some(target) = image
        && (!last || !matches!(&content,Some(Page::Text(t)) if t.len()>160))
        && let Some(pic) = entry(zip, &target).and_then(picture)
    {
        return Some(pic);
    }
    content
}

pub(super) fn package(path: &Path) -> Option<(Archive, String, String)> {
    let mut zip = ZipArchive::new(File::open(path).ok()?).ok()?;
    let container = decode(&entry(&mut zip, "META-INF/container.xml")?);
    let container = parse(&container)?;
    let opf = container
        .descendants()
        .find(|n| n.tag_name().name() == "rootfile")?
        .attribute("full-path")?;
    let package = decode(&entry(&mut zip, opf)?);
    Some((zip, opf.to_owned(), package))
}

fn epub(path: &Path) -> Option<Pages> {
    let (mut zip, opf, package) = package(path)?;
    let doc = parse(&package)?;
    let cover_id = doc
        .descendants()
        .find(|n| n.attribute("name") == Some("cover"))
        .and_then(|n| n.attribute("content"));
    let items = || doc.descendants().filter(|n| n.tag_name().name() == "item");
    let file = |item: Node| relative(&opf, item.attribute("href")?);
    let explicit = items()
        .find(|n| {
            n.attribute("properties")
                .is_some_and(|p| p.split_whitespace().any(|v| v == "cover-image"))
                || cover_id.is_some() && n.attribute("id") == cover_id
        })
        .and_then(file);
    let order = || {
        doc.descendants()
            .filter(|n| n.tag_name().name() == "itemref")
            .filter_map(|n| n.attribute("idref"))
    };
    let lookup = |id| {
        items()
            .find(|n| n.attribute("id") == Some(id))
            .and_then(file)
    };
    let front = explicit
        .and_then(|p| leaf(&mut zip, &p, false))
        .or_else(|| {
            order()
                .next()
                .and_then(lookup)
                .and_then(|p| leaf(&mut zip, &p, false))
        });
    let back = order()
        .next_back()
        .and_then(lookup)
        .and_then(|p| leaf(&mut zip, &p, true));
    Some((front, back))
}
