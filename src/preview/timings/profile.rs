//! Extra probes for a single offscreen sweep. No I/O inside the measured loop.
use super::*;
use bevy::{render::renderer::RenderAdapterInfo, tasks::ComputeTaskPool};
use std::fmt::Write;

pub(super) fn enabled() -> bool {
    matches!(
        std::env::var("CHESNOV_PROFILE").as_deref(),
        Ok("1" | "stages")
    )
}

#[derive(Default)]
pub(super) struct Detail {
    queue: OnceLock<Instant>,
    prepare: OnceLock<Instant>,
    pub(super) graph: [OnceLock<Instant>; 2],
    submitted: OnceLock<Instant>,
    poll: [OnceLock<Instant>; 2],
    cpu: OnceLock<[u64; 7]>,
    render_cpu: OnceLock<u64>,
}

impl Probe {
    fn mark(&self, field: impl FnOnce(&Detail) -> &OnceLock<Instant>) {
        if let Some(row) = self.profile.get(self.index) {
            field(row).set(Instant::now()).unwrap();
        }
    }

    pub(in crate::preview) fn poll_started(&self) {
        self.mark(|r| &r.poll[0]);
    }

    pub(in crate::preview) fn poll_finished(&self) {
        self.mark(|r| &r.poll[1]);
    }
}

pub(super) fn install(app: &mut App) {
    let render = app.sub_app_mut(RenderApp);
    // Bevy orders these sets weakly. Only the detailed mode forces a boundary.
    if std::env::var("CHESNOV_PROFILE").as_deref() == Ok("stages") {
        render.add_systems(
            Render,
            (
                (|p: Res<Probe>| p.mark(|r| &r.queue))
                    .after(RenderSystems::PrepareViews)
                    .before(RenderSystems::Queue),
                (|p: Res<Probe>| p.mark(|r| &r.prepare))
                    .after(RenderSystems::PhaseSort)
                    .before(RenderSystems::Prepare),
            ),
        );
    }
    render.add_systems(
        RenderGraph,
        submitted
            .after(RenderGraphSystems::Submit)
            .before(RenderGraphSystems::Finish),
    );
}

// An exclusive system runs on the render thread, not a task pool worker.
fn submitted(world: &mut World) {
    let p = world.resource::<Probe>();
    p.mark(|r| &r.submitted);
    #[cfg(windows)]
    if let Some(row) = p.profile.get(p.index)
        && p.index.is_multiple_of(60)
    {
        assert_eq!(std::thread::current().name(), Some("Render thread"));
        row.render_cpu.set(thread_time()).unwrap();
    }
}

#[cfg(windows)]
fn thread_time() -> u64 {
    let (_, _, kernel, user) = winsafe::HTHREAD::GetCurrentThread()
        .GetThreadTimes()
        .unwrap();
    u64::from(kernel) + u64::from(user)
}

impl Detail {
    // Cumulative counters in 100 ns units. Difference over many frames because
    // Windows charges CPU time in much larger increments than one render stage.
    pub(super) fn sample_cpu(&self, _index: usize) {
        #[cfg(windows)]
        if _index.is_multiple_of(60) {
            let (_, _, kernel, user) = winsafe::HPROCESS::GetCurrentProcess()
                .GetProcessTimes()
                .unwrap();
            let (idle, sys, apps) = winsafe::GetSystemTimes().unwrap();
            let [u, k, i, s, a] = [user, kernel, idle, sys, apps].map(u64::from);
            let utc = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap();
            self.cpu
                .set([u, k, i, s, a, thread_time(), utc.as_millis() as u64])
                .unwrap();
        }
    }
}

pub(super) fn start(app: &App, count: usize) -> Arc<[Detail]> {
    let adapter = app.world().resource::<RenderAdapterInfo>();
    println!(
        "Profile {:?} {}, logical {}, compute {}",
        adapter.backend,
        adapter.name,
        std::thread::available_parallelism().unwrap(),
        ComputeTaskPool::get().thread_num()
    );
    (0..count).map(|_| Detail::default()).collect()
}

// Row i spans render starts i..i+1. In the pipelined run it largely
// overlaps host interval i+1, including the wait for render i to finish.
pub(super) fn save(detail: &[Detail], rows: &[Cpu], gpu: Option<&[Gpu]>) {
    let stages = detail[0].queue.get().is_some();
    let early = if stages {
        "views_ms,queue_sort_ms,prepare_ms"
    } else {
        "pre_graph_ms"
    };
    let mut csv = format!(
        "index,{early},graph_ms,submit_ms,finish_ms,cleanup_ms,poll_ms,handoff_ms,gpu_gap_after_ms,user,kernel,idle,system_kernel,system_user,main_thread,unix_ms,render_thread\n",
    );
    for (i, pair) in rows.windows(2).enumerate() {
        let row = &detail[i];
        let at = |t: &OnceLock<Instant>| *t.get().unwrap();
        let start = at(&pair[0].render_start);
        let mut previous = start;
        write!(csv, "{i}").unwrap();
        let mut mark = |time: Instant| {
            let span = time
                .checked_duration_since(previous)
                .expect("render phases out of order");
            write!(csv, ",{:.5}", span.as_secs_f64() * 1000.).unwrap();
            previous = time;
        };
        if stages {
            mark(at(&row.queue));
            mark(at(&row.prepare));
        }
        for time in [
            at(&row.graph[0]),
            at(&row.graph[1]),
            at(&row.submitted),
            start + *pair[0].render.get().unwrap(),
            at(&row.poll[0]),
            at(&row.poll[1]),
            at(&pair[1].render_start),
        ] {
            mark(time);
        }
        csv.push(',');
        if let Some(gap) = gpu.and_then(|g| g[i + 1].gap_before) {
            write!(csv, "{:.5}", gap.as_secs_f64() * 1000.).unwrap();
        }
        if let Some(cpu) = row.cpu.get() {
            for counter in cpu {
                write!(csv, ",{counter}").unwrap();
            }
            writeln!(csv, ",{}", row.render_cpu.get().unwrap()).unwrap();
        } else {
            csv.push_str(",,,,,,,,\n");
        }
    }
    std::fs::write("target/frame_profile.csv", csv).unwrap();
}
