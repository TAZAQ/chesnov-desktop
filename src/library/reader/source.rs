use super::{Index, flow, pdf, ui};
use crate::library::{details, pages};
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::{
    path::PathBuf,
    sync::{
        Mutex,
        mpsc::{self, Receiver, Sender},
    },
};

pub(super) enum Reply {
    Open(usize),
    Navigation(Index),
    Leaf(usize, UVec2, Option<Image>),
    Failed(&'static str),
}

pub(super) struct Source {
    pub ask: Sender<(Vec<usize>, UVec2)>,
    pub replies: Mutex<Receiver<Reply>>,
}

fn texture(page: image::RgbImage) -> Image {
    let rgba = image::DynamicImage::ImageRgb8(page).into_rgba8();
    let mut image = Image::new(
        Extent3d {
            width: rgba.width(),
            height: rgba.height(),
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba.into_raw(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = bevy::image::ImageSampler::linear();
    image
}

fn serve(
    rx: &Receiver<(Vec<usize>, UVec2)>,
    tx: &Sender<Reply>,
    mut render: impl FnMut(usize, Vec2) -> Option<image::RgbImage>,
) {
    // Decode on demand. A jump supersedes any queued speculative reads.
    while let Ok((mut batch, mut viewport)) = rx.recv() {
        loop {
            if let Some(newer) = rx.try_iter().last() {
                (batch, viewport) = newer;
            }
            let Some(number) = batch.pop() else { break };
            let page = render(number, viewport.as_vec2()).map(texture);
            if tx.send(Reply::Leaf(number, viewport, page)).is_err() {
                return;
            }
        }
    }
}

impl Source {
    pub(super) fn open(path: PathBuf) -> Self {
        let (ask, rx) = mpsc::channel();
        let (tx, replies) = mpsc::channel();
        std::thread::spawn(move || {
            let format = details(&path).map(|p| p.1).unwrap_or_default();
            if !path.is_file() {
                let _ = tx.send(Reply::Failed("Файл книги недоступен"));
                return;
            }
            #[cfg(windows)]
            if format == "pdf" {
                let ready = pages::with_pdf(&path, |doc| {
                    let count = doc.PageCount().ok()? as usize;
                    if count == 0 {
                        return None;
                    }
                    if tx.send(Reply::Open(count)).is_err() {
                        return Some(());
                    }
                    let (events, file) = (tx.clone(), path.clone());
                    std::thread::spawn(move || {
                        let index = pdf::index(&file).unwrap_or_default();
                        let _ = events.send(Reply::Navigation(index));
                    });
                    serve(&rx, &tx, |n, viewport| {
                        match pages::pdf_page(&doc, (n - 1) as u32, |ratio| {
                            let longest = ui::page_size(viewport, ratio)
                                .max_element()
                                .clamp(128., 3072.);
                            (longest, if longest <= 1440. { 2 } else { 1 })
                        })? {
                            pages::Page::Picture(pic) => Some(pic),
                            _ => None,
                        }
                    });
                    Some(())
                });
                if ready.is_none() {
                    let _ = tx.send(Reply::Failed(
                        "Не удалось открыть PDF. Проверь файл и доступ.",
                    ));
                }
                return;
            }
            if !matches!(format, "epub" | "fb2" | "txt") {
                let _ = tx.send(Reply::Failed("Для чтения выбери PDF, EPUB, FB2 или TXT"));
                return;
            }
            if let Some(mut book) = flow::Book::open(&path, format) {
                let _ = tx.send(Reply::Open(book.pages.len()));
                let _ = tx.send(Reply::Navigation(std::mem::take(&mut book.index)));
                serve(&rx, &tx, |n, viewport| {
                    let height = ui::page_size(viewport, 0.7).y.round().clamp(128., 3072.);
                    book.raster(n, height as u32)
                });
            } else {
                let _ = tx.send(Reply::Failed("Не удалось прочитать текст книги"));
            }
        });
        Self {
            ask,
            replies: Mutex::new(replies),
        }
    }
}
