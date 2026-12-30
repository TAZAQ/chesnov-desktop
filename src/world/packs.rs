//! No executable plugins. Compose bounded, versioned data overlays on a
//! fresh copy of the layout, then commit a single validated change.
use super::{BAKED, Layout, Part};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const MAX_MODS: usize = 128;
const MAX_MANIFEST: usize = 64 * 1024;
const MAX_RECORDS: usize = 1024;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    id: String,
    #[serde(default)]
    requires: Vec<String>,
    #[serde(default)]
    add: Vec<Instance>,
    #[serde(default)]
    props: Vec<Custom>,
    #[serde(default)]
    edit: Vec<Edit>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Custom {
    id: String,
    file: String,
    at: [f32; 3],
    yaw: f32,
    parent: Option<String>,
    body: super::Body,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Instance {
    id: String,
    from: String,
    at: [f32; 3],
    yaw: f32,
    parent: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    target: String,
    at: Option<[f32; 3]>,
    yaw: Option<f32>,
    model: Option<String>,
    kg: Option<f32>,
}

#[derive(Default, Debug)]
pub struct Report {
    pub order: Vec<String>,
    pub conflicts: Vec<String>,
}

fn slug(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')
}

fn read(root: &Path, rel: &Path) -> Result<Vec<u8>, String> {
    let mut data = bounded_read(root, rel, MAX_MANIFEST)?;
    if data.starts_with(b"\xef\xbb\xbf") {
        data.drain(..3);
    }
    Ok(data)
}
fn bounded_read(root: &Path, rel: &Path, max: usize) -> Result<Vec<u8>, String> {
    let path = root
        .join(rel)
        .canonicalize()
        .map_err(|e| format!("{}: {e}", rel.display()))?;
    if !path.starts_with(root) {
        return Err("manifest outside mod directory".into());
    }
    let meta = path.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > max as u64 {
        return Err("invalid or oversized manifest".into());
    }
    fs::read(path).map_err(|e| e.to_string())
}

fn catalog(root: &Path) -> Result<Vec<Manifest>, String> {
    let ids: Vec<String> = serde_json::from_slice(&read(root, Path::new("load-order.json"))?)
        .map_err(|e| e.to_string())?;
    if ids.len() > MAX_MODS {
        return Err("too many mods".into());
    }
    let mut seen = BTreeSet::new();
    let mut mods = Vec::new();
    let mut count = 0;
    for id in ids {
        if !slug(&id) || !seen.insert(id.clone()) {
            return Err(format!("invalid/duplicate mod id {id}"));
        }
        let data = read(root, &Path::new(&id).join("mod.json"))?;
        let m: Manifest = serde_json::from_slice(&data).map_err(|e| format!("{id}: {e}"))?;
        count += m.add.len() + m.edit.len() + m.props.len();
        if m.id != id || m.schema != 1 || count > MAX_RECORDS || m.requires.len() > MAX_MODS {
            return Err(format!("bad id, version or record limit in {id}"));
        }
        mods.push(m);
    }
    for m in &mods {
        for dep in &m.requires {
            if !seen.contains(dep) {
                return Err(format!("{} needs {dep}", m.id));
            }
        }
    }
    Ok(mods)
}

// A stable topological order: the earliest ready manifest wins the tie.
fn resolve(mut pending: Vec<Manifest>) -> Result<Vec<Manifest>, String> {
    let mut done = BTreeSet::new();
    let mut ordered = Vec::new();
    while !pending.is_empty() {
        let pos = pending
            .iter()
            .position(|m| m.requires.iter().all(|id| done.contains(id)))
            .ok_or_else(|| {
                format!(
                    "dependency cycle involving {}",
                    pending
                        .iter()
                        .map(|m| m.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })?;
        let m = pending.remove(pos);
        done.insert(m.id.clone());
        ordered.push(m);
    }
    Ok(ordered)
}

fn apply(
    root: &Path,
    mut parts: BTreeMap<String, Part>,
    mods: Vec<Manifest>,
) -> Result<(Layout, Report), String> {
    let mut report = Report::default();
    let mut writers = BTreeMap::new();
    let mut budget = 16 * 1024 * 1024;
    for m in mods {
        for prop in m.props {
            if !slug(&prop.id) || !slug(&prop.file) || prop.body.surface {
                return Err(format!("invalid prop {}", prop.id));
            }
            let rel = Path::new(&m.id).join(format!("{}.glb", prop.file));
            let bytes = bounded_read(root, &rel, budget.min(4 * 1024 * 1024))?;
            budget -= bytes.len();
            let geom = super::geometry::Geometry::parse(&bytes)
                .ok_or_else(|| format!("unsupported GLB {}", rel.display()))?;
            let id = format!("{}/{}", m.id, prop.id);
            let item = Part {
                id: id.clone(),
                model: format!("external/{id}"),
                at: prop.at,
                yaw: prop.yaw,
                scale: 1.,
                parent: prop.parent,
                body: Some(prop.body),
                geometry: Some(geom.into()),
            };
            if parts.insert(id, item).is_some() {
                return Err(format!("duplicate object {}", prop.id));
            }
        }
        for a in m.add {
            let mut item = BAKED
                .0
                .get(&a.from)
                .ok_or_else(|| format!("unknown prototype {}", a.from))?
                .clone();
            if !slug(&a.id) || !item.cloneable() {
                return Err(format!("invalid instance {}", a.id));
            }
            item.id = format!("{}/{}", m.id, a.id);
            item.at = a.at;
            item.yaw = a.yaw;
            item.parent = a.parent;
            if parts.insert(item.id.clone(), item).is_some() {
                return Err(format!("duplicate object {}", a.id));
            }
        }
        for change in m.edit {
            let p = parts
                .get_mut(&change.target)
                .ok_or_else(|| format!("unknown target {}", change.target))?;
            let mut mark = |field: &str| {
                let key = format!("{}.{}", change.target, field);
                if let Some(first) = writers.insert(key.clone(), m.id.clone()) {
                    report.conflicts.push(format!("{key}: {first} -> {}", m.id));
                }
            };
            if let Some(at) = change.at {
                mark("at");
                p.at = at;
            }
            if let Some(yaw) = change.yaw {
                mark("yaw");
                p.yaw = yaw;
            }
            if let Some(kg) = change.kg {
                mark("kg");
                let Some(b) = p.body.as_mut().filter(|b| b.mode != super::Mode::Fixed) else {
                    return Err(format!("no movable body {}", change.target));
                };
                b.kg = kg;
            }
            if let Some(model) = change.model {
                if p.geometry.is_some() {
                    return Err("cannot replace custom geometry by model name".into());
                }
                mark("model");
                p.model = model;
            }
        }
        report.order.push(m.id);
    }
    let layout = Layout::new(parts.into_values())?.validate()?;
    Ok((layout, report))
}

pub fn load(folder: &Path, base: Layout) -> Result<(Layout, Report), String> {
    let root = folder.canonicalize().map_err(|e| e.to_string())?;
    apply(&root, base.0, resolve(catalog(&root)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{hint::black_box, time::Instant};

    fn sample<S>(mut f: impl FnMut() -> S, n: usize) -> (f64, f64) {
        let mut v = Vec::new();
        for _ in 0..5 {
            black_box(f());
        }
        for _ in 0..n {
            let start = Instant::now();
            black_box(f());
            v.push(start.elapsed().as_secs_f64() * 1000.);
        }
        v.sort_by(f64::total_cmp);
        (v[n / 2], v[n * 95 / 100])
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = Path::new("target").join(format!("test-mods-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(dir: &Path, ids: &[&str], manifests: &[(&str, &str)]) {
        fs::write(
            dir.join("load-order.json"),
            serde_json::to_string(ids).unwrap(),
        )
        .unwrap();
        for (id, m) in manifests {
            fs::create_dir_all(dir.join(id)).unwrap();
            fs::write(dir.join(id).join("mod.json"), m).unwrap();
        }
    }

    #[test]
    fn dependencies_field_conflict_rollback_and_unique_instances() {
        let dir = folder("patch");
        write(
            &dir,
            &["style", "seat"],
            &[
                (
                    "seat",
                    r#"{"id":"seat","schema":1,"edit":[{"target":"phone","yaw":10,"at":[0.11,0.4641,0.2]}],"add":[{"id":"spare","from":"chair-a","at":[3,0,3],"yaw":40}]}"#,
                ),
                (
                    "style",
                    r#"{"id":"style","schema":1,"requires":["seat"],"edit":[{"target":"phone","yaw":22},{"target":"seat/spare","yaw":55}]}"#,
                ),
            ],
        );
        let (world, log) = load(&dir, BAKED.clone()).unwrap();
        assert_eq!(log.order, ["seat", "style"]);
        assert_eq!(log.conflicts, ["phone.yaw: seat -> style"]);
        assert_eq!(world.0["phone"].at[0], 0.11);
        assert_eq!(world.0["phone"].yaw, 22.);
        assert_eq!(world.0["seat/spare"].yaw, 55.);
        assert_ne!(world.0["chair-a"].yaw, 55.);
        write(&dir, &[], &[]);
        assert_eq!(load(&dir, BAKED.clone()).unwrap().0.0, BAKED.0);
    }

    #[test]
    fn reject_invalid_profiles() {
        let dir = folder("invalid");
        let fail = || assert!(load(&dir, BAKED.clone()).is_err());
        for ids in [&[".."][..], &["..\\bad"], &["a", "a"], &["/root"]] {
            write(&dir, ids, &[]);
            fail();
        }
        write(
            &dir,
            &["a", "b"],
            &[
                ("a", r#"{"id":"a","schema":1,"requires":["b"]}"#),
                ("b", r#"{"id":"b","schema":1,"requires":["a"]}"#),
            ],
        );
        fail();
        write(&dir, &["a"], &[]);
        fail();
        for bad in [
            r#"{"id":"a","schema":2}"#,
            r#"{"id":"b","schema":1}"#,
            r#"{"id":"a","schema":1,"script":"bad"}"#,
            r#"{"id":"a","schema":1,"edit":[{"target":"missing","yaw":12}]}"#,
            r#"{"id":"a","schema":1,"add":[{"from":"sandals","id":"copy","at":[1,1,1],"yaw":0}]}"#,
            r#"{"id":"a","schema":1,"edit":[{"target":"forest-paths","yaw":2}]}"#,
            r#"{"id":"a","schema":1,"edit":[{"target":"chair-a","model":"../../bad"}]}"#,
            r#"{"id":"a","schema":1,"edit":[{"target":"chair-a","at":[0,999,0]}]}"#,
            "{",
        ] {
            write(&dir, &["a"], &[("a", bad)]);
            fail();
        }
    }

    #[test]
    #[ignore = "benchmark local file IO, dependency resolution, field conflicts and validation"]
    fn measure_mod_stack() {
        let dir = folder("benchmark");
        println!(
            "baseline JSON (ms) {:?}",
            sample(|| Layout::parse(super::super::DEFAULT).unwrap(), 101)
        );
        for n in [0, 1, 10, 50, 100] {
            let ids: Vec<_> = (0..n).map(|i| format!("pack-{i}")).collect();
            for (i, id) in ids.iter().enumerate() {
                fs::create_dir_all(dir.join(id)).unwrap();
                let data = serde_json::json!({"id":id,"schema":1,"requires":if i>0 {vec![&ids[i-1]]}else{vec![]},
                    "edit":[{"target":"chair-a","yaw":i},{"target":"phone","yaw":i+1}]});
                fs::write(dir.join(id).join("mod.json"), data.to_string()).unwrap();
            }
            fs::write(
                dir.join("load-order.json"),
                serde_json::to_vec(&ids).unwrap(),
            )
            .unwrap();
            let (median, p95) = sample(|| load(&dir, BAKED.clone()).unwrap(), 101);
            let (_, report) = load(&dir, BAKED.clone()).unwrap();
            assert_eq!(report.order.len(), n);
            println!(
                "MODS {n} median={median:.4} p95={p95:.4} ms overrides={}",
                report.conflicts.len()
            );
        }
    }
}
