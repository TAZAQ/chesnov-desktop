//! Offscreen frame intervals. Simulation and rendering run on separate threads.
use bevy::{
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        renderer::{
            PendingCommandBuffers, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue,
        },
    },
};
use std::{
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};
use wgpu::{BufferUsages, Features, QuerySet};
mod profile;

const FRAMES_PER_SET: usize = wgpu::QUERY_SET_MAX_QUERIES as usize / 2;

pub(super) struct Sample {
    pub frame: Duration,
    pub main: Duration,
    pub render: Duration,
    pub gpu: Option<Duration>,
}

#[derive(Default)]
struct Cpu {
    start: OnceLock<Instant>,
    main: OnceLock<Duration>,
    render_start: OnceLock<Instant>,
    render: OnceLock<Duration>,
}

// Extraction carries the actual frame index into the pipelined renderer.
#[derive(Resource, Clone, Default)]
pub(super) struct Probe {
    index: usize,
    rows: Arc<[Cpu]>,
    profile: Arc<[profile::Detail]>,
    queries: Arc<[QuerySet]>,
}

pub(super) fn install(app: &mut App) {
    if profile::enabled() {
        profile::install(app);
    }
    app.init_resource::<Probe>()
        .add_systems(Last, |probe: Res<Probe>| {
            if let Some(row) = probe.rows.get(probe.index) {
                row.main.set(row.start.get().unwrap().elapsed()).unwrap();
            }
        });
    app.sub_app_mut(RenderApp)
        .init_resource::<Probe>()
        .add_systems(
            ExtractSchedule,
            |source: Extract<Res<Probe>>, mut target: ResMut<Probe>| {
                *target = (**source).clone();
            },
        )
        .add_systems(
            Render,
            (
                (|probe: Res<Probe>| {
                    if let Some(row) = probe.rows.get(probe.index) {
                        row.render_start.set(Instant::now()).unwrap();
                    }
                })
                .before(RenderSystems::ExtractCommands),
                (|probe: Res<Probe>| {
                    if let Some(row) = probe.rows.get(probe.index) {
                        row.render
                            .set(row.render_start.get().unwrap().elapsed())
                            .unwrap();
                    }
                })
                .after(RenderSystems::Render)
                .before(RenderSystems::Cleanup),
            ),
        )
        .add_systems(
            RenderGraph,
            (
                stamp::<0>.before(RenderGraphSystems::Begin),
                stamp::<1>
                    .after(RenderGraphSystems::Render)
                    .before(RenderGraphSystems::Submit),
            ),
        );
}

fn stamp<const OFFSET: u32>(
    probe: Res<Probe>,
    device: Res<RenderDevice>,
    mut pending: ResMut<PendingCommandBuffers>,
) {
    if let Some(detail) = probe.profile.get(probe.index) {
        detail.graph[OFFSET as usize].set(Instant::now()).unwrap();
    }
    let Some(queries) = probe.queries.get(probe.index / FRAMES_PER_SET) else {
        return;
    };
    let mut encoder = device.create_command_encoder(&default());
    encoder.write_timestamp(queries, (probe.index % FRAMES_PER_SET) as u32 * 2 + OFFSET);
    pending.push_encoder(encoder, "frame timestamp");
}

pub(super) fn measure(
    app: &mut App,
    count: usize,
    mut prepare: impl FnMut(&mut App, usize),
) -> Vec<Sample> {
    assert!(count > 0);
    let device = app.world().resource::<RenderDevice>();
    let required = Features::TIMESTAMP_QUERY | Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    let queries: Arc<[QuerySet]> = if device.features().contains(required) {
        (0..count)
            .step_by(FRAMES_PER_SET)
            .map(|first| {
                device
                    .wgpu_device()
                    .create_query_set(&wgpu::QuerySetDescriptor {
                        label: Some("offscreen frames"),
                        ty: wgpu::QueryType::Timestamp,
                        count: (count - first).min(FRAMES_PER_SET) as u32 * 2,
                    })
            })
            .collect()
    } else {
        Arc::default()
    };
    let rows: Arc<[Cpu]> = (0..count).map(|_| Cpu::default()).collect();
    let profile: Arc<[profile::Detail]> = if profile::enabled() {
        profile::start(app, count)
    } else {
        Arc::default()
    };
    app.insert_resource(Probe {
        index: 0,
        rows: rows.clone(),
        profile: profile.clone(),
        queries: queries.clone(),
    });
    let mut frames = Vec::with_capacity(count);
    let mut previous = Instant::now();
    for (i, row) in rows.iter().enumerate() {
        if let Some(detail) = profile.get(i) {
            detail.sample_cpu(i);
        }
        app.world_mut().resource_mut::<Probe>().index = i;
        prepare(app, i);
        row.start.set(Instant::now()).unwrap();
        app.update();
        let now = Instant::now();
        frames.push(now - previous);
        previous = now;
    }
    // The following extraction waits for submission of the last measured frame.
    app.insert_resource(Probe::default());
    app.update();
    let gpu = (!queries.is_empty()).then(|| read_gpu(app, &queries));
    if !profile.is_empty() {
        profile::save(&profile, &rows, gpu.as_deref());
    }
    frames
        .into_iter()
        .enumerate()
        .map(|(i, frame)| Sample {
            frame,
            main: *rows[i].main.get().unwrap(),
            render: *rows[i].render.get().unwrap(),
            gpu: gpu.as_ref().and_then(|times| times[i].duration),
        })
        .collect()
}

struct Gpu {
    duration: Option<Duration>,
    gap_before: Option<Duration>,
}

// Resolve and map the entire sweep once, outside the measured interval.
fn read_gpu(app: &App, queries: &[QuerySet]) -> Vec<Gpu> {
    let device = app.world().resource::<RenderDevice>();
    let queue = app.world().resource::<RenderQueue>();
    let bytes = |q: &QuerySet| u64::from(q.count()) * u64::from(wgpu::QUERY_SIZE);
    let size = queries.iter().map(bytes).sum::<u64>();
    let buffer = |usage| {
        device.wgpu_device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame timestamps"),
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let resolved = buffer(BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC);
    let read = buffer(BufferUsages::COPY_DST | BufferUsages::MAP_READ);
    let mut encoder = device.create_command_encoder(&default());
    // Every non-final set is full, so each resolve offset is 256-byte aligned.
    let mut offset = 0;
    for q in queries {
        encoder.resolve_query_set(q, 0..q.count(), &resolved, offset);
        offset += bytes(q);
    }
    encoder.copy_buffer_to_buffer(&resolved, 0, &read, 0, size);
    encoder.map_buffer_on_submit(&read, wgpu::MapMode::Read, .., |result| result.unwrap());
    let submission = queue.submit([encoder.finish()]);
    device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(Duration::from_secs(30)),
        })
        .expect("GPU timestamps did not finish");
    let seconds_per_tick = f64::from(queue.get_timestamp_period()) * 1e-9;
    let data = read.get_mapped_range(..).unwrap();
    decode_gpu(&data, seconds_per_tick)
}

fn decode_gpu(data: &[u8], seconds_per_tick: f64) -> Vec<Gpu> {
    let mut previous = None;
    data.as_chunks::<16>()
        .0
        .iter()
        .map(|pair| {
            let begin = u64::from_le_bytes(pair[..8].try_into().unwrap());
            let end = u64::from_le_bytes(pair[8..].try_into().unwrap());
            let duration = |ticks: u64| Duration::from_secs_f64(ticks as f64 * seconds_per_tick);
            let valid = end > begin;
            let gap = previous.and_then(|last| begin.checked_sub(last));
            previous = valid.then_some(end);
            Gpu {
                duration: valid.then(|| duration(end - begin)),
                gap_before: gap.filter(|_| valid).map(duration),
            }
        })
        .collect()
}

#[test]
fn gpu_gaps_use_consecutive_valid_frames() {
    let bytes: Vec<_> = [10_u64, 13, 17, 25, 24, 27, 0, 0, 40, 45]
        .into_iter()
        .flat_map(u64::to_le_bytes)
        .collect();
    let data = decode_gpu(&bytes, 2e-9);
    assert_eq!(data[0].gap_before, None);
    assert_eq!(data[1].duration, Some(Duration::from_nanos(16)));
    assert_eq!(data[1].gap_before, Some(Duration::from_nanos(8)));
    assert_eq!(data[2].gap_before, None);
    assert_eq!(data[3].duration, None);
    assert_eq!(data[4].gap_before, None);
}
