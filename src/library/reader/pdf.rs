//! Resolve only destinations inside this document. Never execute PDF actions.
use super::{Index, Link};
use lopdf::{Dictionary, Document, Object};
use std::path::Path;

fn rectangle(doc: &Document, value: &Object) -> Option<[f32; 4]> {
    let v = doc.dereference(value).ok()?.1.as_array().ok()?;
    let n = |i: usize| v.get(i)?.as_float().ok();
    Some([n(0)?, n(1)?, n(2)?, n(3)?])
}

fn inherited<'a>(doc: &'a Document, mut dict: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    for _ in 0..32 {
        if let Ok(v) = dict.get_deref(key, doc) {
            return Some(v);
        }
        dict = dict.get_deref(b"Parent", doc).ok()?.as_dict().ok()?;
    }
    None
}

pub(super) fn index(path: &Path) -> Option<Index> {
    // Rendering stays available for very large documents without a second full copy.
    if path.metadata().ok()?.len() > 128 * 1024 * 1024 {
        return None;
    }
    let doc = Document::load(path).ok()?;
    let mut index = Index::default();
    if let Ok(toc) = doc.get_toc() {
        index.chapters = toc.toc.into_iter().map(|t| (t.title, t.page)).collect();
    }
    let ids = doc.get_pages();
    let pages: std::collections::HashMap<_, _> =
        ids.iter().map(|(&page, &id)| (id, page as usize)).collect();
    let mut names = Default::default();
    let root = doc.catalog().ok()?;
    // Common PageLabels structure: front matter followed by one decimal range.
    if let Some(nums) = root
        .get_deref(b"PageLabels", &doc)
        .ok()
        .and_then(|v| v.as_dict().ok())
        .and_then(|d| d.get_deref(b"Nums", &doc).ok()?.as_array().ok())
        && let [.., start, style] = nums.as_slice()
        && let Ok(dict) = doc.dereference(style).and_then(|(_, v)| v.as_dict())
        && dict.get(b"S").and_then(Object::as_name).ok() == Some(b"D")
        && dict.get(b"St").and_then(Object::as_i64).unwrap_or(1) == 1
        && let Ok(offset) = start.as_i64()
    {
        index.prefix = offset.max(0) as usize;
    }
    if let Some(tree) = root
        .get_deref(b"Names", &doc)
        .ok()
        .and_then(|v| v.as_dict().ok())
        .and_then(|d| d.get_deref(b"Dests", &doc).ok()?.as_dict().ok())
    {
        let _ = doc.get_named_destinations(tree, &mut names);
    }
    let lookup = |dest: &Object| -> Option<usize> {
        let dest = doc.dereference(dest).ok()?.1;
        let target = match dest {
            Object::Array(array) => array.first()?,
            Object::Name(name) | Object::String(name, _) => {
                names.get(name.as_slice())?.page().ok()?
            }
            _ => return None,
        };
        pages.get(&target.as_reference().ok()?).copied()
    };
    for (number, id) in ids {
        let Ok(page) = doc.get_dictionary(id) else {
            continue;
        };
        let Some([l, b, r, t]) = inherited(&doc, page, b"CropBox")
            .or_else(|| inherited(&doc, page, b"MediaBox"))
            .and_then(|v| rectangle(&doc, v))
        else {
            continue;
        };
        if r <= l || t <= b {
            continue;
        }
        let rotate = inherited(&doc, page, b"Rotate")
            .and_then(|v| v.as_i64().ok())
            .unwrap_or(0)
            .rem_euclid(360);
        let point = |x: f32, y: f32| {
            let (u, v) = ((x - l) / (r - l), (t - y) / (t - b));
            match rotate {
                90 => [1. - v, u],
                180 => [1. - u, 1. - v],
                270 => [v, 1. - u],
                _ => [u, v],
            }
        };
        for a in doc.get_page_annotations(id).unwrap_or_default() {
            if a.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Link") {
                continue;
            }
            let jump = || {
                let action = a.get_deref(b"A", &doc).ok()?.as_dict().ok()?;
                if action.get(b"S").ok()?.as_name().ok()? != b"GoTo" {
                    return None;
                }
                lookup(action.get(b"D").ok()?)
            };
            let Some(to) = a.get(b"Dest").ok().and_then(lookup).or_else(jump) else {
                continue;
            };
            let Some([x, y, x2, y2]) = a.get(b"Rect").ok().and_then(|v| rectangle(&doc, v)) else {
                continue;
            };
            index
                .links
                .push(Link::new(number as usize, to, point(x, y), point(x2, y2)));
        }
    }
    Some(index)
}
