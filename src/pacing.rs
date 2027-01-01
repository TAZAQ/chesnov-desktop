use crate::{scene::Bulb, walk::Walk};
use bevy::{
    ecs::system::NonSendMarker,
    prelude::*,
    winit::{UpdateMode, WINIT_WINDOWS, WinitSettings},
};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Active,
    Still,
    Background,
    Asleep,
}

// Let winit wait between updates. Raw mouse traffic must not defeat the cap.
fn timed(hz: u32) -> UpdateMode {
    UpdateMode::Reactive {
        wait: Duration::from_secs(1) / hz,
        react_to_device_events: false,
        react_to_user_events: false,
        react_to_window_events: false,
    }
}

pub fn settings(mode: Mode) -> WinitSettings {
    let wake = UpdateMode::reactive_low_power;
    WinitSettings {
        focused_mode: match mode {
            Mode::Active => timed(120),
            Mode::Still => timed(20),
            _ => wake(Duration::from_secs(1) / 60),
        },
        unfocused_mode: match mode {
            Mode::Asleep => wake(Duration::MAX),
            Mode::Background => timed(1),
            _ => wake(Duration::from_secs(1)),
        },
    }
}

fn choose(focused: bool, hidden: bool, quiet: Duration) -> Mode {
    if !focused {
        if hidden {
            Mode::Asleep
        } else {
            Mode::Background
        }
    } else if quiet < Duration::from_millis(650) {
        Mode::Active
    } else {
        Mode::Still
    }
}

pub fn adapt(
    _main_thread: NonSendMarker,
    (window, time): (Single<(Entity, &Window)>, Res<Time<Real>>),
    (walk, library): (Res<Walk>, Option<Res<crate::library::Library>>),
    bulb: Option<Res<Bulb>>,
    moving_ball: Query<(), (With<crate::handling::Ball>, Changed<Transform>)>,
    mut last_action: Local<Option<Duration>>,
    mut config: ResMut<WinitSettings>,
) {
    let (entity, window) = *window;
    if !window.focused {
        *last_action = None;
    } else if last_action.is_none()
        || walk.is_changed()
        || library.is_some_and(|lib| lib.turning_page())
        || !moving_ball.is_empty()
        || bulb.is_none_or(|b| b.is_added())
    {
        *last_action = Some(time.elapsed());
    }
    let hidden = !window.focused
        && (!window.visible
            || WINIT_WINDOWS.with_borrow(|windows| {
                windows
                    .get_window(entity)
                    .and_then(|w| w.is_minimized())
                    .unwrap_or(false)
            })
            || foreground_fullscreen().unwrap_or(false));
    let next = settings(choose(
        window.focused,
        hidden,
        time.elapsed()
            .saturating_sub(last_action.unwrap_or(time.elapsed())),
    ));
    if config.focused_mode != next.focused_mode || config.unfocused_mode != next.unfocused_mode {
        *config = next;
    }
}

// winit's Occluded event is unavailable on Windows. Inspect geometry only.
#[cfg(windows)]
fn foreground_fullscreen() -> Option<bool> {
    use winsafe::{HWND, co};
    let window = HWND::GetForegroundWindow()?;
    if !window.IsWindowVisible()
        || window.IsIconic()
        || HWND::GetShellWindow().as_ref() == Some(&window)
    {
        return Some(false);
    }
    let bounds = window.ClientToScreenRc(window.GetClientRect().ok()?).ok()?;
    let monitor = window
        .MonitorFromWindow(co::MONITOR::DEFAULTTONEAREST)
        .GetMonitorInfo()
        .ok()?;
    Some(covers(bounds, monitor.rcMonitor))
}

#[cfg(windows)]
fn covers(window: winsafe::RECT, screen: winsafe::RECT) -> bool {
    window.left <= screen.left
        && window.top <= screen.top
        && window.right >= screen.right
        && window.bottom >= screen.bottom
}

#[cfg(not(windows))]
fn foreground_fullscreen() -> Option<bool> {
    None
}

// Driver clocks can fall to the idle P-state when the window is asleep.
// Keep the previous pose and virtual time until the GPU has drained the
// cold frames. Never spin or render extra frames while the window sleeps.
#[derive(Resource, Default)]
pub struct Resume {
    previous: Option<std::time::Instant>,
    pending: bool,
    frames: u8,
    stable: u8,
    started: Option<std::time::Instant>,
}

impl Resume {
    pub fn holding(&self) -> bool {
        self.started.is_some()
    }

    fn sample(&mut self, now: std::time::Instant, focused: bool) {
        let Some(last) = self.previous.replace(now) else {
            return;
        };
        let dt = now - last;
        let idle = dt > Duration::from_millis(450);
        if !focused {
            self.pending |= idle || self.holding();
            self.started = None;
            return;
        }
        if let Some(start) = self.started {
            self.frames += 1;
            // Pipelining can hide the cost of the first two submissions.
            if self.frames > 2 && dt < Duration::from_millis(23) {
                self.stable += 1;
            } else {
                self.stable = 0;
            }
            if self.stable >= 3 || now - start > Duration::from_millis(700) {
                self.started = None
            }
        } else if self.pending || idle {
            self.pending = false;
            self.started = Some(now);
            self.stable = 0;
            self.frames = 0;
        }
    }
}

// The loading screen is the ceiling. Hold the pose briefly if outdoor
// shaders are still compiling after the GLB scenes have arrived.
#[derive(Resource, Default, Clone)]
pub struct ShaderWarmup(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl ShaderWarmup {
    pub fn pending(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
}

pub fn install(app: &mut App) {
    app.init_resource::<Resume>()
        .add_systems(First, resume.before(bevy::time::TimeSystems));
    if app
        .world()
        .get_resource::<Walk>()
        .is_some_and(|walk| walk.opening.is_some())
    {
        use bevy::render::{Render, RenderApp, RenderSystems, render_resource::PipelineCache};
        let warmup = ShaderWarmup::default();
        app.insert_resource(warmup.clone());
        app.sub_app_mut(RenderApp).add_systems(
            Render,
            (move |cache: Res<PipelineCache>| {
                warmup.0.store(
                    cache.waiting_pipelines().next().is_some(),
                    std::sync::atomic::Ordering::Relaxed,
                );
            })
            .in_set(RenderSystems::Cleanup),
        );
    }
}

fn resume(
    mut state: ResMut<Resume>,
    mut clock: ResMut<Time<Virtual>>,
    window: Option<Single<&Window>>,
) {
    let held = state.holding();
    state.sample(std::time::Instant::now(), window.is_none_or(|w| w.focused));
    if state.holding() {
        clock.pause()
    } else if held {
        clock.unpause()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_fast_submissions_must_not_release_camera() {
        let mut r = Resume::default();
        let mut t = std::time::Instant::now();
        r.sample(t, true);
        for ms in [4000, 16, 16, 230, 60, 18, 17] {
            t += Duration::from_millis(ms);
            r.sample(t, true);
            assert!(r.holding());
        }
        r.sample(t + Duration::from_millis(16), true);
        assert!(!r.holding());
    }

    #[test]
    fn movement_idle_hide_and_restore() {
        let long = Duration::from_secs(4);
        assert_eq!(
            choose(true, false, Duration::from_millis(640)),
            Mode::Active
        );
        assert_eq!(choose(true, false, long), Mode::Still);
        assert_eq!(choose(false, false, long), Mode::Background);
        assert_eq!(choose(false, true, Duration::ZERO), Mode::Asleep);
        assert_eq!(choose(true, true, Duration::ZERO), Mode::Active);
        assert_eq!(settings(Mode::Active).focused_mode, timed(120));
        assert_eq!(settings(Mode::Still).focused_mode, timed(20));
        assert_eq!(settings(Mode::Background).unfocused_mode, timed(1));
        assert_eq!(
            settings(Mode::Asleep).unfocused_mode,
            UpdateMode::reactive_low_power(Duration::MAX)
        );
    }

    #[cfg(windows)]
    #[test]
    fn fullscreen_on_left_monitor_excludes_normal_maximized_windows() {
        use winsafe::RECT;
        let monitor = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        assert!(covers(monitor, monitor));
        assert!(!covers(
            RECT {
                top: 31,
                bottom: 1040,
                ..monitor
            },
            monitor
        ));
        assert!(!covers(
            RECT {
                left: 0,
                right: 1920,
                ..monitor
            },
            monitor
        ));
    }
}
