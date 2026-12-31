//! The worktop is the moving root. Items resting on it, the monitor, the
//! light and their colliders share its transform. Only the legs telescope.
use crate::{
    handling::{Ball, Bodies, Hands, ball},
    walk::Walk,
    world::{Body, Object},
};
use bevy::{prelude::*, world_serialization::WorldInstanceReady};

pub mod panel;

#[derive(Clone, Copy)]
pub struct Desk {
    pub id: Entity,
    pub pose: Transform,
    pub base: f32,
    pub screen: Option<Transform>,
    pub scale: f32,
}
impl Desk {
    pub fn extension(self) -> f32 {
        self.pose.translation.y - self.base
    }
    pub fn height(self) -> f32 {
        self.extension() + TOP * self.scale
    }
    pub fn monitor(self) -> Vec3 {
        self.screen_pose().translation
    }
    pub fn screen_pose(self) -> Transform {
        self.pose
            * self
                .screen
                .unwrap_or(Transform::from_xyz(0.005, 0.806, -0.210))
            * Transform::from_xyz(0., 0.396, 0.)
    }
    // Project the curved corners and the centre of both long edges.
    // The rim sits 44.7 mm nearer to the eye than the panel centre.
    pub fn framing(self, eye: Vec3) -> Vec2 {
        let at = self.screen_pose();
        let view = Transform::from_translation(eye).looking_at(at.translation, Vec3::Y);
        let mut slope = Vec2::ZERO;
        for x in [-0.39861, 0., 0.39861] {
            for y in [-0.16686, 0.16686] {
                let p = at.transform_point(Vec3::new(x, y, if x == 0. { 0. } else { 0.0447 }));
                let local = view.rotation.inverse() * (p - eye);
                slope = slope.max(local.xy().abs() / (-local.z).max(0.001));
            }
        }
        slope
    }
    pub fn near(self, at: Vec2) -> bool {
        let d = self.pose.rotation.inverse() * (Vec3::new(at.x, 0., at.y) - self.pose.translation);
        (d.xz().abs() - Vec2::new(1.185, 0.525) * self.scale)
            .max(Vec2::ZERO)
            .length()
            < 1.15
    }
    pub fn frame(self) -> impl Iterator<Item = (Body, Transform)> {
        let rise = self.extension() / self.scale;
        [-0.99, 0.99].into_iter().flat_map(move |x| {
            [
                ([0.126, 0.076, 0.892], -rise),
                ([0.124, 0.65 + rise, 0.162], -rise),
                ([0.134, 0.082, 0.81], 0.652),
            ]
            .map(|(size, y)| {
                (
                    Body::fixed(size.map(|v| v * self.scale)),
                    self.pose * Transform::from_translation(Vec3::new(x, y, 0.) * self.scale),
                )
            })
        })
    }
}

#[derive(Component)]
pub struct Joint {
    owner: Entity,
    travel: f32,
    rest: Quat,
}

pub fn link_parts(
    event: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    names: Query<&Name, Without<Mesh3d>>,
    roots: Query<&Transform, With<Object>>,
) {
    let Ok(parent) = parents.get(event.entity) else {
        return;
    };
    let owner = parent.parent();
    let Ok(root) = roots.get(owner) else { return };
    for id in children.iter_descendants(event.entity) {
        let Ok(name) = names.get(id) else { continue };
        let travel = if name.starts_with("Level shoe ") {
            1.
        } else if name.starts_with("Level sleeve ") {
            0.5
        } else if name.starts_with("Caster base ") {
            0.
        } else {
            continue;
        };
        commands.entity(id).insert(Joint {
            owner,
            travel,
            rest: root.rotation,
        });
    }
}

pub fn align(
    walk: Res<Walk>,
    roots: Query<&Transform, (With<Object>, Without<Joint>)>,
    mut pieces: Query<(&Joint, &mut Transform)>,
) {
    for (joint, mut t) in &mut pieces {
        let Ok(root) = roots.get(joint.owner) else {
            continue;
        };
        if joint.travel == 0. {
            t.set_if_neq(Transform::from_rotation(
                root.rotation.inverse() * joint.rest,
            ));
        } else if let Some(desk) = walk.room.desk.filter(|d| d.id == joint.owner) {
            let height = (root.translation.y - desk.base) / desk.scale;
            t.set_if_neq(Transform::from_xyz(0., -height * joint.travel, 0.));
        }
    }
}

pub fn cable_end(t: Transform) -> Vec3 {
    t.transform_point(Vec3::new(-1.18, 0.68, -0.36))
}
pub const OUTLET: Vec3 = Vec3::new(-4.42, 0.48, -0.36);
const MIN: f32 = 0.600;
const MAX: f32 = 1.200;
const TOP: f32 = 0.806;
const SLOTS: [u16; 3] = [60, 81, 120];

fn centimetres(height: f32) -> u16 {
    (height.clamp(MIN, MAX) * 100.).round() as u16
}

impl Walk {
    pub fn near_desk(&self) -> bool {
        self.opening.is_none()
            && self.indoors()
            && self.room.desk.is_some_and(|d| d.near(self.position))
    }
}

#[derive(Resource)]
pub struct Controller {
    motor: Motor,
    // Keep the panel, stored presets and recall targets in whole centimetres.
    slots: [u16; 3],
    path: Option<std::path::PathBuf>,
    target: Option<usize>,
    pending_m: bool,
    armed: bool,
    held: Option<usize>,
    saved: Option<(usize, bool, f32)>,
}
impl Default for Controller {
    fn default() -> Self {
        let path = if cfg!(test) {
            None
        } else {
            std::env::current_exe()
                .ok()
                .map(|p| p.with_file_name("desk-memory.json"))
        };
        Self::load(path)
    }
}
impl Controller {
    fn load(path: Option<std::path::PathBuf>) -> Self {
        let slots = path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|data| serde_json::from_slice::<[u16; 3]>(&data).ok())
            .filter(|s| s.iter().all(|cm| (60..=120).contains(cm)))
            .unwrap_or(SLOTS);
        Self {
            motor: default(),
            slots,
            path,
            target: None,
            pending_m: false,
            armed: false,
            held: None,
            saved: None,
        }
    }
    fn stop(&mut self) {
        self.target = None;
        self.motor.0 = 0.;
    }
    fn select(&mut self, slot: usize, save: bool, height: f32) {
        self.armed = false;
        self.pending_m = false;
        self.saved = None;
        if save {
            self.stop();
            self.slots[slot] = centimetres(height);
            let stored = self.path.as_ref().is_some_and(|path| {
                std::fs::write(path, serde_json::to_vec(&self.slots).unwrap()).is_ok()
            });
            self.saved = Some((slot, stored, 1.5));
        } else {
            self.target = Some(slot);
        }
    }

    pub fn notice(&self) -> Option<&'static str> {
        if let Some((i, stored, _)) = self.saved {
            return Some(if !stored {
                "Высота сохранена только до выхода    ·    Нет доступа к файлу памяти"
            } else {
                [
                    "Высота записана    ·    1",
                    "Высота записана    ·    2",
                    "Высота записана    ·    3",
                ][i]
            });
        }
        (self.pending_m || self.armed)
            .then_some("Память стола    ·    Выбери 1, 2 или 3 для записи высоты")
    }
    fn buttons(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        clicked: Option<usize>,
        height: f32,
        muted: &mut bool,
    ) {
        use KeyCode::*;
        if keys.just_pressed(KeyM) {
            self.pending_m = true;
        }
        if clicked == Some(2) {
            self.armed = !self.armed;
            self.saved = None;
        }
        let number = [[Digit1, Numpad1], [Digit2, Numpad2], [Digit3, Numpad3]]
            .into_iter()
            .position(|pair| keys.any_just_pressed(pair))
            .or_else(|| clicked.and_then(|n| n.checked_sub(3)));
        if let Some(slot) = number {
            self.select(
                slot,
                self.armed || keys.pressed(KeyM) || self.pending_m,
                height,
            );
        }
        // Only a solitary M tap controls sound. A chord consumes it once.
        if keys.just_released(KeyM) && std::mem::take(&mut self.pending_m) {
            *muted = !*muted;
        }
    }
    fn step(&mut self, dir: f32, h: f32, dt: f32) -> f32 {
        if dir != 0. {
            self.target = None;
            self.armed = false;
            self.saved = None;
        }
        let Some(i) = self.target else {
            return self.motor.step(dir, h, dt);
        };
        let left = self.slots[i] as f32 / 100. - h;
        let axis = left.signum() * (2. * 0.45 * left.abs()).sqrt().min(0.08) / 0.08;
        let step = self.motor.step(axis, h, dt);
        if left.abs() <= 1e-6 || step * left.signum() >= left.abs() {
            self.stop();
            return left;
        }
        step
    }
}

#[derive(Default)]
struct Motor(f32);
impl Motor {
    fn step(&mut self, axis: f32, height: f32, dt: f32) -> f32 {
        // A three-stage drive with a short start/stop ramp and hard limits.
        self.0 += (0.08 * axis - self.0).clamp(-0.45 * dt, 0.45 * dt);
        (height + dt * self.0).clamp(MIN, MAX) - height
    }
}

fn obstructed(
    desk: Desk,
    step: f32,
    bodies: &Bodies,
    parts: &[(Body, Transform)],
    sphere: Vec3,
) -> bool {
    let moving = |id: Entity, parent: Option<&ChildOf>| {
        id == desk.id || parent.is_some() && crate::handling::carried_by(id, desk.id, bodies)
    };
    let collision = |shape: Body, pose: Transform| {
        let mut next = pose;
        // A short probe compensates for the 1 mm tolerance on shared edges.
        next.translation.y += step + step.signum() * 0.0015;
        let closer =
            |at: Transform| ball::overlap(sphere, shape, at).map_or(0., |(_, depth)| depth);
        let riding = sphere.y >= pose.translation.y + shape.size[1] + ball::RADIUS - 0.002;
        next.translation.y + shape.size[1] > 3.39
            || (!riding && closer(next) > closer(pose) + 0.00001)
            || bodies.iter().any(|(id, b, t, parent)| {
                if moving(id, parent) {
                    return false;
                }
                let other = t.compute_transform();
                shape.overlaps(next, *b, other) && !shape.overlaps(pose, *b, other)
            })
    };
    // Both feet and the telescoping posts are anchored at floor height.
    // The brackets, display and keyboard travel with the worktop.
    let top_blocked = parts
        .iter()
        .any(|&(b, pose)| pose.translation.y > desk.base + 0.001 && collision(b, pose));
    top_blocked
        || bodies
            .iter()
            .any(|(id, b, t, parent)| moving(id, parent) && collision(*b, t.compute_transform()))
}

pub fn drive(
    (keys, mouse): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>),
    (time, window, hands): (Res<Time>, Single<&Window>, Res<Hands>),
    (mut walk, mut ctrl): (ResMut<Walk>, ResMut<Controller>),
    bodies: Bodies,
    mut roots: Query<&mut Transform, With<Object>>,
    mut sphere: Single<&mut Transform, (With<Ball>, Without<Object>)>,
    camera: Query<(&Camera, &GlobalTransform), With<IsDefaultUiCamera>>,
) {
    let active =
        window.focused && !hands.busy() && !keys.just_pressed(KeyCode::F5) && walk.near_desk();
    if !active {
        ctrl.stop();
        ctrl.held = None;
        ctrl.armed = false;
        ctrl.pending_m = false;
        ctrl.saved = None;
        if walk.lift_blocked {
            walk.lift_blocked = false
        }
        return;
    }
    let desk = walk.room.desk.unwrap();
    let dt = time.delta_secs().min(0.05);
    if let Some((i, ok, t)) = ctrl.saved {
        ctrl.saved = (t > dt).then_some((i, ok, t - dt));
    }
    let click = mouse.just_pressed(MouseButton::Left)
        && !mouse.pressed(MouseButton::Right)
        && !hands.enabled;
    if click {
        ctrl.held = window.cursor_position().and_then(|cursor| {
            panel::button(cursor, &window, walk.hud, desk, camera.single().ok())
        });
    } else if !mouse.pressed(MouseButton::Left) {
        ctrl.held = None;
    }
    let clicked = ctrl.held.filter(|_| click);
    let mut muted = walk.muted;
    ctrl.buttons(&keys, clicked, desk.height(), &mut muted);
    if muted != walk.muted {
        walk.muted = muted;
    }
    let dir = f32::from(keys.pressed(KeyCode::PageUp) || ctrl.held == Some(0))
        - f32::from(keys.pressed(KeyCode::PageDown) || ctrl.held == Some(1));
    if dir == 0. && ctrl.motor.0 == 0. && ctrl.target.is_none() {
        if walk.lift_blocked {
            walk.lift_blocked = false;
        }
        return;
    }
    let dy = ctrl.step(dir, desk.height(), dt);
    if dy.abs() < 1e-7 {
        return;
    }
    let blocked = obstructed(desk, dy, &bodies, &walk.room.desk_parts, sphere.translation);
    if walk.lift_blocked != blocked {
        walk.lift_blocked = blocked
    }
    if blocked {
        ctrl.stop();
        return;
    }
    let Ok(mut root) = roots.get_mut(desk.id) else {
        return;
    };
    let local = desk.pose.rotation.inverse() * (sphere.translation - desk.pose.translation);
    if local.x.abs() < 1.185 * desk.scale
        && local.z.abs() < 0.525 * desk.scale
        && (local.y - TOP * desk.scale - ball::RADIUS).abs() < 0.002
    {
        sphere.translation.y += dy;
    }
    root.translation.y += dy;
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn memory_roundtrips_all_three_heights_and_leaves_sound_alone() {
        use KeyCode::*;
        let path =
            std::env::temp_dir().join(format!("chesnov-{}-desk-test.json", std::process::id()));
        let mut keys = ButtonInput::default();
        let mut ctrl = Controller::load(Some(path.clone()));
        let mut muted = false;
        for (i, key) in [Digit1, Numpad2, Digit3].into_iter().enumerate() {
            keys.press(KeyM);
            ctrl.buttons(&keys, None, TOP, &mut muted);
            keys.clear();
            keys.press(key);
            ctrl.buttons(&keys, None, 0.64 + i as f32 * 0.26, &mut muted);
            keys.clear();
            keys.release(key);
            keys.release(KeyM);
            ctrl.buttons(&keys, None, TOP, &mut muted);
            keys.clear();
            assert!(!muted);
        }
        let mut reload = Controller::load(Some(path.clone()));
        assert_eq!(reload.slots, [64, 90, 116]);
        let mut h = TOP;
        for (i, key) in [Numpad1, Digit2, Numpad3].into_iter().enumerate() {
            keys.press(key);
            reload.buttons(&keys, None, h, &mut muted);
            keys.release(key);
            keys.clear();
            for _ in 0..400 {
                h += reload.step(0., h, 1. / 60.);
                assert!((MIN..=MAX).contains(&h));
            }
            assert!(reload.target.is_none() && (100. * h - reload.slots[i] as f32).abs() < 0.001);
        }
        keys.press(KeyM);
        reload.buttons(&keys, None, h, &mut muted);
        keys.clear();
        keys.release(KeyM);
        reload.buttons(&keys, None, h, &mut muted);
        assert!(muted);
        std::fs::write(&path, "[100,130,62]").unwrap();
        assert_eq!(Controller::load(Some(path.clone())).slots, SLOTS);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn panel_arms_once_and_manual_motion_interrupts_recall() {
        assert_eq!(centimetres(TOP), 81);
        assert_eq!(centimetres(0.744), 74);
        assert_eq!(centimetres(0.746), 75);
        let mut c = Controller::default();
        let keys = ButtonInput::default();
        let mut muted = false;
        for button in [2, 3, 5] {
            c.buttons(&keys, Some(button), 0.893, &mut muted);
        }
        assert_eq!(c.slots, [89, 81, 120]);
        assert!(c.step(0., 0.893, 0.03) > 0.);
        c.step(-1., 0.893, 0.03);
        assert!(c.target.is_none() && !c.armed && !muted);
    }

    #[test]
    fn motor_respects_both_limits_and_coasts_to_a_stop() {
        let mut motor = Motor::default();
        let dt = 1. / 60.;
        let mut h = MIN + motor.step(1., MIN, dt);
        assert!(h > MIN && h < MIN + 0.08 * dt);
        for _ in 0..21 {
            h += motor.step(1., h, dt);
        }
        let old = h;
        for _ in 0..18 {
            h += motor.step(0., h, dt);
        }
        assert!(h > old && h - old < 0.01 && motor.0 == 0.);
        for _ in 0..500 {
            h += motor.step(1., h, dt);
        }
        assert!((h - MAX).abs() < 1e-6);
        for _ in 0..480 {
            h += motor.step(-1., h, dt);
        }
        assert!((h - MIN).abs() < 1e-6);
    }

    #[test]
    fn an_obstruction_stops_only_the_unsafe_direction() {
        let mut world = World::new();
        let id = world
            .spawn((
                Body {
                    gap: 0.732,
                    ..Body::fixed([2.37, 0.806, 1.05])
                },
                GlobalTransform::IDENTITY,
            ))
            .id();
        let desk = Desk {
            id,
            pose: Transform::IDENTITY,
            base: 0.,
            screen: None,
            scale: 1.,
        };
        world
            .run_system_once(move |bodies: Bodies| {
                let parts = desk.frame().collect::<Vec<_>>();
                let stop = |dy, center| obstructed(desk, dy, &bodies, &parts, center);
                let under = Vec3::Y * (0.732 - ball::RADIUS);
                let rider = Vec3::Y * (0.806 + ball::RADIUS);
                assert!(stop(-0.002, under));
                assert!(!stop(0.002, under));
                assert!(!stop(0.002, rider));
                assert!(!stop(-0.002, rider));
                assert!(stop(-0.002, Vec3::new(0.99, 0.652 - ball::RADIUS, 0.31)));
            })
            .unwrap();
        world.spawn((Body::fixed([0.2, 0.732, 0.2]), GlobalTransform::IDENTITY));
        world
            .run_system_once(move |bodies: Bodies| {
                assert!(obstructed(desk, -0.002, &bodies, &[], Vec3::ZERO));
                assert!(!obstructed(desk, 0.002, &bodies, &[], Vec3::ZERO));
            })
            .unwrap();
    }
}
