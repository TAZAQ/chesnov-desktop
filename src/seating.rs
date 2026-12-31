//! Seat positions live in metres in the same frame as the furniture GLBs.
use crate::{
    garden,
    handling::{self, Ball},
    walk::{self, Walk},
    world::{Body, Object, Room},
};
use bevy::prelude::*;
mod ride;
mod standing;
#[cfg(test)]
mod tests;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Office,
    Lounge,
    Sofa,
    Sunbed,
    Bench(i8),
    Fixed(FixedSeat),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum FixedSeat {
    Reading,
    Dining(i8),
    Hall,
    Steam,
}

#[derive(Clone, Copy)]
pub struct Seat {
    pub id: Entity,
    kind: Kind,
    pose: Transform,
    pub scale: f32,
    pub body: Body,
    solids: (usize, usize),
}

pub fn chair_inside(p: Vec2, r: f32) -> bool {
    crate::garden::on_floor(p, Vec2::new(r + 0.09, r))
        && p.y - r > walk::DECK + 0.09
        && ((p.y - walk::WINDOWS).abs() > r + 0.055 || p.x.abs() + r < walk::OPENING)
}

fn angle(d: f32) -> f32 {
    (d + PI).rem_euclid(TAU) - PI
}
fn yaw(v: Vec2) -> f32 {
    (-v.x).atan2(-v.y)
}
fn smooth(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn aisle(x: f32, z: f32) -> Vec2 {
    garden::pavilion().transform_point(Vec3::new(x, 0., z)).xz()
}

impl Seat {
    pub fn chair(
        id: Entity,
        pose: Transform,
        scale: f32,
        body: Body,
        office: bool,
        range: std::ops::Range<usize>,
    ) -> Self {
        Self {
            id,
            kind: if office { Kind::Office } else { Kind::Lounge },
            pose,
            scale,
            body,
            solids: (range.start, range.end),
        }
    }
    pub fn sofa(id: Entity, pose: Transform, body: Body, range: std::ops::Range<usize>) -> Self {
        Self {
            kind: Kind::Sofa,
            ..Self::chair(id, pose, 1., body, false, range)
        }
    }
    pub fn sunbed(id: Entity, pose: Transform, body: Body, range: std::ops::Range<usize>) -> Self {
        Self {
            kind: Kind::Sunbed,
            ..Self::chair(id, pose, 1., body, false, range)
        }
    }
    pub fn swivels(self) -> bool {
        matches!(self.kind, Kind::Office | Kind::Lounge)
    }
    pub(crate) fn fixed(
        id: Entity,
        kind: FixedSeat,
        pose: Transform,
        body: Body,
        index: usize,
    ) -> Self {
        Self {
            kind: Kind::Fixed(kind),
            ..Self::chair(id, pose, 1., body, false, index..index + 1)
        }
    }
    pub fn bench(id: Entity, side: i8) -> Self {
        let pose = garden::pavilion()
            * Transform::from_xyz(0.896 * side as f32, -0.132, -0.08)
                .with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * side as f32));
        Self {
            id,
            kind: Kind::Bench(side),
            pose,
            scale: 1.,
            body: Body::fixed([1.7, 0.396, 0.382]),
            solids: (0, 0),
        }
    }
    pub fn is_sofa(self) -> bool {
        self.kind == Kind::Sofa
    }
    pub fn is_bench(self) -> bool {
        matches!(self.kind, Kind::Bench(_))
    }
    pub fn is_lounge_at(self, p: Vec3) -> bool {
        self.kind == Kind::Lounge && self.pose.translation.distance_squared(p) < 1e-8
    }
    fn skip(self) -> std::ops::Range<usize> {
        self.solids.0..self.solids.1
    }
    fn occupied(self, w: &Walk) -> bool {
        let near = |p: Vec3| {
            let d = self.pose.rotation.inverse() * (p - self.pose.translation) / self.scale;
            if self.kind == Kind::Sunbed {
                return (0.32..1.15).contains(&d.y) && d.x.abs() < 0.38 && d.z.abs() < 0.99;
            }
            (0.32..1.02).contains(&d.y) && d.x.abs() < 0.40 && d.z.abs() < 0.39
        };
        near(w.ball_at) || w.room.targets.iter().any(|t| near(t.pose.translation))
    }
    fn can_reach(self, room: &Room, start: Vec2, dest: Vec2) -> bool {
        let steps = (start.distance(dest) / 0.045).ceil().max(1.) as usize;
        (1..=steps)
            .all(|i| room.clear_except(start.lerp(dest, i as f32 / steps as f32), self.skip()))
    }
    // Probe a fan of swept paths, preferring the current facing. Check the
    // whole corridor, including the final clearance from our own chair.
    fn exit(self, room: &Room, center: Vec2, look: f32) -> Option<(Vec2, f32)> {
        for i in 0..32 {
            let a = look + ((i + 1) / 2) as f32 * TAU / 32. * if i % 2 == 0 { 1. } else { -1. };
            let dir = Vec2::new(-a.sin(), -a.cos());
            let to = center + dir * (self.body.half().z + walk::RADIUS + 0.11);
            if self.can_reach(room, center, to) && room.clear(to) {
                return Some((to, a));
            }
        }
        None
    }
    // A round base fits in less space than the corners of the arm pads.
    fn can_swivel(self, room: &Room, rotation: Quat) -> bool {
        let turn = rotation * self.pose.rotation.inverse();
        let center = self.pose.translation;
        for i in self.skip() {
            let (part, at) = room.solids[i];
            let next = Transform {
                rotation: turn * at.rotation,
                translation: center + turn * (at.translation - center),
                ..at
            };
            let h = part.half();
            for x in [-h.x, h.x] {
                for z in [-h.z, h.z] {
                    if !chair_inside(next.transform_point(Vec3::new(x, 0., z)).xz(), 0.005) {
                        return false;
                    }
                }
            }
            if room.solids.iter().enumerate().any(|(j, &(b, t))| {
                !self.skip().contains(&j) && part.overlaps(next, b, t) && !part.overlaps(at, b, t)
            }) {
                return false;
            }
        }
        true
    }
}

#[derive(Clone, Copy)]
pub enum Action {
    Bed,
    Sit(Seat),
    Occupied,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct View {
    pos: Vec2,
    eye: f32,
    heading: f32,
    pitch: f32,
    zoom: f32,
}
impl View {
    fn read(w: &Walk) -> Self {
        Self {
            pos: w.position,
            eye: w.eye,
            heading: w.yaw,
            pitch: w.pitch,
            zoom: w.zoom,
        }
    }
    fn mix(self, b: Self, t: f32) -> Self {
        let k = smooth(t);
        Self {
            pos: self.pos.lerp(b.pos, k),
            eye: self.eye.lerp(b.eye, k),
            heading: self.heading + angle(b.heading - self.heading) * k,
            pitch: self.pitch.lerp(b.pitch, k),
            zoom: self.zoom.lerp(b.zoom, k),
        }
    }
    fn apply(self, w: &mut Walk) {
        w.position = self.pos;
        w.eye = self.eye;
        w.yaw = self.heading;
        w.pitch = self.pitch;
        w.zoom = self.zoom;
    }
}

#[derive(Clone, Copy)]
enum Phase {
    Standing(standing::Station),
    StepAway,
    Entering,
    Seated,
    Leaving {
        exit: Vec2,
        heading: f32,
        back: Transform,
    },
    Bed,
}
#[derive(Clone)]
pub struct Rest {
    ride: ride::Ride,
    chair: Option<Seat>,
    start: View,
    elapsed: f32,
    phase: Phase,
    destination: Option<Transform>,
    head: Vec2,
    speed: f32,
    leave: bool,
    stuck: bool,
}

impl Walk {
    pub fn action(&self) -> Option<Action> {
        if self.rest.is_some() || self.opening.is_some() || self.focus > 0. {
            return None;
        }
        let camera = self.camera();
        let eye = camera.translation;
        let ray = Ray3d::new(eye, camera.forward());
        let mut closest = 2.80;
        let mut action = None;
        let bed = self.room.bed;
        if self.indoors()
            && let Some(t) = Body::fixed([1.52, 0.72, 2.2]).hit(bed, ray)
            && t < 2.28
            && handling::within_reach(self.position, bed.translation.xz(), 0.05)
            && !self.room.solids.iter().any(|(b, p)| {
                p.translation != bed.translation && b.hit(*p, ray).is_some_and(|d| d < t - 0.015)
            })
        {
            closest = t;
            action = Some(Action::Bed);
        }
        for &s in &self.room.seats {
            if s.is_bench() {
                let p =
                    garden::pavilion().rotation.inverse() * (eye - garden::pavilion().translation);
                if p.z < 0.65 || p.z > 2.15 || p.x.abs() > 0.85 {
                    continue;
                }
            }
            let mut size = s.body.size;
            if s.is_bench() {
                size[1] = 0.60
            } else if s.is_sofa() {
                size[1] = 1.01
            }
            let hit = if matches!(s.kind, Kind::Sunbed | Kind::Fixed(_)) {
                self.room.solids[s.skip()]
                    .iter()
                    .filter_map(|(b, p)| b.hit(*p, ray))
                    .min_by(f32::total_cmp)
            } else {
                Body::fixed(size).hit(s.pose, ray)
            };
            let Some(t) = hit else {
                continue;
            };
            if t >= closest
                || (!s.is_sofa() && t >= 2.28)
                || !handling::within_reach(self.position, ray.get_point(t).xz(), 0.04)
            {
                continue;
            }
            if !s.is_bench()
                && (!s.can_reach(&self.room, self.position, s.pose.translation.xz())
                    || self.room.solids.iter().enumerate().any(|(i, (b, p))| {
                        !s.skip().contains(&i) && b.hit(*p, ray).is_some_and(|d| d < t - 0.02)
                    }))
            {
                continue;
            }
            closest = t;
            action = Some(if s.occupied(self) {
                Action::Occupied
            } else {
                Action::Sit(s)
            });
        }
        action
    }

    pub(crate) fn office_chair(&self) -> Option<Entity> {
        let r = self.rest.as_ref()?;
        r.chair
            .filter(|s| matches!(r.phase, Phase::Seated) && s.kind == Kind::Office)
            .map(|s| s.id)
    }

    pub fn furniture_hint(&self) -> Option<&'static str> {
        if self.lift_blocked {
            return Some("Стол остановлен   ·   Убери препятствие");
        }
        if self.work_blocked && self.can_work_standing() {
            return Some("Освободи место перед столом    ·    E   Повторить");
        }
        if self.rest.is_none() && self.can_work_standing() {
            return Some(
                "E   Работать стоя    ·    Удерживай E, чтобы переместить    ·    PgUp / PgDn   Высота    ·    M + 1 / 2 / 3   Запомнить",
            );
        }
        if let Some(r) = &self.rest {
            return Some(match r.phase {
                Phase::Standing(_) => {
                    "Стоя    ·    ПКМ   Осмотр    ·    PgUp / PgDn   Высота    ·    E / WASD   Отойти"
                }
                Phase::StepAway => "Отходим от стола…",
                Phase::Bed => "Ложимся спать    ·    R   Отменить",
                Phase::Leaving { .. } => "Встаём…",
                Phase::Entering if r.chair.is_some_and(|s| s.kind == Kind::Sunbed) => "Ложимся…",
                Phase::Entering => "Садимся…",
                Phase::Seated if r.stuck => {
                    "Проход занят    ·    E   Попробовать снова    ·    R   Вернуться"
                }
                Phase::Seated if r.chair.is_some_and(|s| s.kind == Kind::Sunbed) => {
                    "Шезлонг    ·    ПКМ   Осмотреться    ·    E   Встать"
                }
                Phase::Seated if r.chair.is_some_and(Seat::is_bench) => {
                    "Беседка    ·    ПКМ   Осмотреться    ·    E   Выйти к пляжу"
                }
                Phase::Seated if r.chair.is_some_and(|s| matches!(s.kind, Kind::Fixed(_))) => {
                    "ПКМ   Осмотреться    ·    E   Встать"
                }
                Phase::Seated if r.chair.is_some_and(|s| s.kind == Kind::Sofa) => {
                    "Диван    ·    ПКМ   Осмотреться    ·    E   Встать"
                }
                Phase::Seated if r.ride.blocked => {
                    "Проезд занят    ·    WASD   Маневрировать    ·    Удерживай E, чтобы подъехать    ·    E   Встать"
                }
                Phase::Seated if r.destination.is_some() => {
                    "W / S   Ехать    ·    A / D   Поворот    ·    PgUp / PgDn   Высота    ·    M + 1 / 2 / 3   Запомнить    ·    E   Встать"
                }
                Phase::Seated if r.chair.is_some_and(|s| s.kind == Kind::Office) => {
                    "W / S   Ехать    ·    A / D   Поворот    ·    Shift + A / D   Вбок    ·    Удерживай E, чтобы подъехать к столу    ·    E   Встать"
                }
                Phase::Seated => "A / D   Вращать кресло    ·    ПКМ   Осмотр    ·    E   Встать",
            });
        }
        match self.action() {
            Some(Action::Bed) => Some(if shell_owner() {
                "E   Лечь и перевести компьютер в сон"
            } else {
                "E   Лечь и закрыть демо"
            }),
            Some(Action::Occupied) => {
                Some("Сиденье занято    ·    Наведи на предмет и удерживай E")
            }
            Some(Action::Sit(s)) if s.kind == Kind::Sofa => {
                Some("E   Сесть на диван    ·    Удерживай E, чтобы передвинуть")
            }
            Some(Action::Sit(s)) if s.kind == Kind::Sunbed => Some("E   Лечь на шезлонг"),
            Some(Action::Sit(s)) if s.is_bench() => Some("E   Сесть на лавку"),
            Some(Action::Sit(Seat {
                kind: Kind::Fixed(place),
                ..
            })) => Some(match place {
                FixedSeat::Reading => "E   Сесть в кресло",
                FixedSeat::Hall => "E   Сесть на лавку",
                FixedSeat::Steam => "E   Сесть на полок",
                FixedSeat::Dining(_) => "E   Сесть за стол",
            }),
            Some(Action::Sit(s)) if s.kind == Kind::Office => {
                Some("E   Сесть в рабочее кресло    ·    Удерживай E, чтобы переставить")
            }
            Some(Action::Sit(_)) => {
                Some("E   Сесть в кресло    ·    Удерживай E, чтобы переставить")
            }
            _ => None,
        }
    }

    pub fn take_seat(&mut self, action: Action) {
        let chair = match action {
            Action::Bed => None,
            Action::Sit(s) => Some(s),
            Action::Occupied => return,
        };
        let phase = if chair.is_some() {
            Phase::Entering
        } else {
            Phase::Bed
        };
        self.rest = Some(Rest::new(chair, phase, self));
    }

    pub fn cancel_bed(&mut self) -> bool {
        if let Some(r) = &self.rest
            && matches!(r.phase, Phase::Bed)
        {
            r.start.apply(self);
            self.roll = 0.;
            self.rest = None;
            return true;
        }
        false
    }

    pub fn seated_input(&mut self, turn: Vec2, up: bool) {
        if let Some(r) = &mut self.rest
            && matches!(r.phase, Phase::Seated | Phase::Standing(_))
        {
            r.head = (r.head - turn).clamp(Vec2::new(-1.32, -1.03), Vec2::new(1.32, 0.86));
            r.leave |= up;
        }
    }

    pub fn lens(&self, aspect: f32) -> f32 {
        let normal = 66_f32.to_radians();
        let Some(desk) = self.room.desk.filter(|_| self.zoom > 0.) else {
            return normal;
        };
        let corners = desk.framing(self.camera().translation);
        let frame = (corners.y / 0.84).max(corners.x / (0.86 * aspect.max(0.1)));
        normal.lerp((2. * frame.atan()).min(normal), self.zoom)
    }
}

fn seated(s: Seat, at: Transform, head: Vec2, dock: bool, w: &Walk) -> View {
    let forward = (at.rotation * Vec3::Z).xz();
    let mut v = View {
        pos: at.translation.xz()
            + forward
                * if s.kind == Kind::Sunbed {
                    -0.67
                } else if dock {
                    0.14
                } else {
                    0.046
                },
        eye: at.translation.y
            + match s.kind {
                Kind::Bench(_) => 1.063,
                Kind::Sofa => 1.115,
                Kind::Sunbed => 0.98,
                Kind::Fixed(FixedSeat::Steam) => 1.54,
                Kind::Fixed(FixedSeat::Hall) => 1.11,
                Kind::Fixed(FixedSeat::Dining(_)) => 1.18,
                Kind::Fixed(FixedSeat::Reading) => 1.04,
                Kind::Lounge => 0.657 + 0.525 * s.scale,
                Kind::Office => 0.692 + 0.489 * s.scale,
            },
        heading: yaw(forward) + head.x,
        pitch: match s.kind {
            Kind::Sofa => 0.075,
            Kind::Sunbed => 0.03,
            Kind::Fixed(FixedSeat::Dining(_)) => -0.32,
            Kind::Fixed(FixedSeat::Steam) => -0.31,
            _ => -0.12,
        } + head.y,
        zoom: 0.,
    };
    v.eye -= garden::level(v.pos);
    if dock && let Some(desk) = w.room.desk.filter(|d| d.screen.is_some()) {
        let d = desk.monitor() - Vec3::new(v.pos.x, v.eye, v.pos.y);
        let tilt = d.y.atan2(d.xz().length());
        let separation = head.x.abs() + head.y.abs();
        v.heading = yaw(d.xz()) + head.x;
        v.zoom = 1. - smooth((separation - 0.045) / 0.62);
        v.pitch = tilt * v.zoom + head.y;
    }
    v
}

fn bench_view(side: i8, from: View, to: View, u: f32, leaving: bool) -> View {
    let sign = side as f32;
    let edge = aisle(0.86 * sign, 0.86);
    let pivot = aisle(0., 0.95);
    let target = View {
        pos: edge,
        heading: yaw(aisle(0., 0.78) - edge),
        pitch: -0.16,
        eye: 1.16,
        zoom: 0.,
    };
    let door = View {
        pos: pivot,
        heading: to.heading,
        eye: walk::EYE,
        pitch: -0.12,
        zoom: 0.,
    };
    if leaving {
        if u < 0.44 {
            from.mix(target, u / 0.44)
        } else if u < 0.74 {
            target.mix(door, (u - 0.44) / 0.30)
        } else {
            door.mix(to, (u - 0.74) / 0.26)
        }
    } else {
        let door = View {
            heading: from.heading,
            ..door
        };
        if u < 0.2 {
            from.mix(door, u / 0.2)
        } else if u < 0.58 {
            door.mix(target, (u - 0.2) / 0.38)
        } else {
            target.mix(to, (u - 0.58) / 0.42)
        }
    }
}

fn blend_pose(from: Transform, to: Transform, k: f32) -> Transform {
    Transform {
        translation: from.translation.lerp(to.translation, k),
        rotation: from.rotation.slerp(to.rotation, k),
        ..from
    }
}

impl Rest {
    fn new(chair: Option<Seat>, phase: Phase, w: &Walk) -> Self {
        Self {
            chair,
            phase,
            start: View::read(w),
            elapsed: 0.,
            destination: None,
            ride: default(),
            head: Vec2::ZERO,
            speed: 0.,
            leave: false,
            stuck: false,
        }
    }

    fn ask_exit(&mut self, seat: Seat, w: &Walk) {
        self.leave = false;
        let (exit, heading) = if seat.is_bench() {
            let exit = aisle(0., 1.61);
            if !w.room.clear(exit) {
                self.stuck = true;
                return;
            }
            // The path onto the sand is on the pavilion's local -X side.
            (exit, yaw((garden::pavilion().rotation * Vec3::NEG_X).xz()))
        } else if matches!(seat.kind, Kind::Sunbed | Kind::Fixed(_))
            && w.room.clear(self.start.pos)
            && seat.can_reach(&w.room, seat.pose.translation.xz(), self.start.pos)
        {
            (self.start.pos, w.yaw)
        } else {
            let Some(v) = seat.exit(&w.room, seat.pose.translation.xz(), w.yaw) else {
                self.stuck = true;
                return;
            };
            v
        };
        self.phase = Phase::Leaving {
            exit,
            heading,
            back: seat.pose,
        };
        self.start = View::read(w);
        self.elapsed = 0.;
    }

    fn move_chair(
        &mut self,
        w: &Walk,
        s: Seat,
        turn: f32,
        drive: Vec2,
        dt: f32,
    ) -> (View, Transform, bool) {
        let mut pose = s.pose;
        let dock = self.destination.is_some();
        let t = self.elapsed;
        let mut done = false;
        let view = match self.phase {
            Phase::Entering => {
                let duration = match s.kind {
                    Kind::Bench(_) => 1.62,
                    Kind::Sunbed => 1.15,
                    _ => 0.87,
                };
                let u = t / duration;
                if u >= 1. {
                    self.phase = Phase::Seated
                }
                if let Kind::Bench(side) = s.kind {
                    bench_view(
                        side,
                        self.start,
                        seated(s, pose, Vec2::ZERO, false, w),
                        u,
                        false,
                    )
                } else {
                    self.start.mix(seated(s, pose, Vec2::ZERO, false, w), u)
                }
            }
            Phase::Seated => {
                if self.leave {
                    self.ask_exit(s, w);
                    return (View::read(w), pose, false);
                }
                if s.swivels() {
                    let torque = if s.kind == Kind::Lounge { 4.2 } else { 12. };
                    let rate = if s.kind == Kind::Lounge { 0.72 } else { 1.92 };
                    let accel = torque / (s.body.yaw_inertia() + 1.65);
                    self.speed += (-turn * rate - self.speed).clamp(-accel * dt, accel * dt);
                    if self.speed != 0. {
                        let next = Quat::from_rotation_y(self.speed * dt) * pose.rotation;
                        if s.can_swivel(&w.room, next) {
                            pose.rotation = next;
                        } else {
                            self.speed = 0.;
                        }
                    }
                }
                if s.kind == Kind::Office {
                    self.roll(w, s, &mut pose, drive, turn, dt);
                }
                let view = seated(s, pose, self.head, false, w);
                if self.ride.focus > 0. {
                    view.mix(seated(s, pose, self.head, true, w), self.ride.focus)
                } else {
                    view
                }
            }
            Phase::Leaving {
                exit,
                heading,
                back,
            } => {
                let end = View {
                    pos: exit,
                    heading,
                    pitch: -0.105,
                    eye: walk::EYE,
                    zoom: 0.,
                };
                if let Kind::Bench(side) = s.kind {
                    let u = t / 1.94;
                    done = u >= 1.;
                    bench_view(side, self.start, end, u, true)
                } else if matches!(s.kind, Kind::Sunbed | Kind::Fixed(_)) {
                    let u = t / 1.05;
                    done = u >= 1.;
                    self.start.mix(end, u)
                } else {
                    // Allow more time to swivel a loaded armchair away from a wall.
                    let swivel = angle(heading - yaw((back.rotation * Vec3::Z).xz())).abs();
                    let duration = if s.kind == Kind::Lounge {
                        1.12 + 0.55 * swivel
                    } else if dock {
                        1.54
                    } else {
                        1.04
                    };
                    let u = t / duration;
                    done = u >= 1.;
                    let turn = smooth(u / 0.64);
                    pose = blend_pose(
                        back,
                        Transform::from_rotation(Quat::from_rotation_y(heading + PI)),
                        turn,
                    );
                    pose.translation = back.translation;
                    let mut v = self
                        .start
                        .mix(seated(s, pose, Vec2::ZERO, false, w), u / 0.42);
                    v.pos = pose.translation.xz()
                        + (v.pos - self.start.pos) * (1. - turn) * 0.1
                        + (self.start.pos - back.translation.xz())
                            .lerp((pose.rotation * Vec3::Z).xz() * 0.046, turn);
                    v.mix(end, (u - 0.4) / 0.6)
                }
            }
            Phase::Bed | Phase::Standing(_) | Phase::StepAway => unreachable!(),
        };
        (view, pose, done)
    }
}

pub fn animate(
    (time, keys, window): (Res<Time>, Res<ButtonInput<KeyCode>>, Single<&Window>),
    mut w: ResMut<Walk>,
    mut objects: Query<&mut Transform, With<Object>>,
    ball: Single<&Transform, (With<Ball>, Without<Object>)>,
    mut exit: MessageWriter<AppExit>,
) {
    w.bypass_change_detection().ball_at = ball.translation;
    let Some(mut r) = w.rest.clone() else { return };
    if !window.focused || time.delta().is_zero() {
        return;
    }
    let dt = time.delta_secs().min(0.05);
    r.elapsed += dt;
    if w.working() {
        standing::animate(&mut w, r, &mut objects, keys.just_pressed(KeyCode::F5));
        return;
    }
    let Some(initial) = r.chair else {
        let bed = w.room.bed;
        let pos = |x, z| bed.transform_point(Vec3::new(x, 0., z)).xz();
        let start = Vec3::new(r.start.pos.x, 0., r.start.pos.y);
        let sign = if (bed.rotation.inverse() * (start - bed.translation)).x >= 0. {
            1.
        } else {
            -1.
        };
        let heading = bed.rotation.to_euler(EulerRot::YXZ).0;
        let side = View {
            pos: pos(sign * 0.49, 0.12),
            heading: heading - sign * 0.31,
            eye: 1.115,
            pitch: -0.31,
            zoom: 0.,
        };
        let end = View {
            pos: pos(0.225, 0.60),
            heading: heading - 0.14,
            eye: 0.834,
            pitch: 1.485,
            zoom: 0.,
        };
        let mut v = if r.elapsed < 0.92 {
            r.start.mix(side, r.elapsed / 0.92)
        } else {
            side.mix(end, (r.elapsed - 0.92) / 1.44)
        };
        if r.elapsed > 1.3 {
            v.heading = end.heading
                + angle(v.heading - end.heading) * (1. - smooth((r.elapsed - 1.3) / 1.06))
        }
        v.apply(&mut w);
        w.roll = 0.077 * smooth((r.elapsed - 1.) / 1.1);
        if r.elapsed < 2.74 {
            w.rest = Some(r);
        } else {
            w.rest = None;
            if shell_owner() {
                suspend();
                w.rise(0.);
            } else {
                exit.write(AppExit::Success);
            }
        }
        return;
    };
    let Some(seat) = w
        .room
        .seats
        .iter()
        .find(|s| s.id == initial.id && s.kind == initial.kind)
        .copied()
        .filter(|_| !keys.just_pressed(KeyCode::F5))
    else {
        w.rest = None;
        w.zoom = 0.;
        w.eye = walk::EYE;
        w.position = if w.room.clear(r.start.pos) {
            r.start.pos
        } else {
            Vec2::new(0., 3.24)
        };
        return;
    };
    let axis = f32::from(keys.pressed(KeyCode::KeyD)) - f32::from(keys.pressed(KeyCode::KeyA));
    let side =
        seat.kind == Kind::Office && keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let drive = Vec2::new(
        if side { axis } else { 0. },
        f32::from(keys.pressed(KeyCode::KeyW)) - f32::from(keys.pressed(KeyCode::KeyS)),
    );
    if matches!(r.phase, Phase::Seated)
        && !r.leave
        && r.speed == 0.
        && axis == 0.
        && drive == Vec2::ZERO
        && !r.cruising()
    {
        // The worktop can move between two simulated frames. A paused
        // render can consume Bevy's change tick without advancing the head.
        let target = seated(seat, seat.pose, r.head, r.destination.is_some(), &w);
        if target != View::read(&w) {
            target.apply(&mut w);
        }
        return;
    }
    let (view, pose, done) = r.move_chair(&w, seat, if side { 0. } else { axis }, drive, dt);
    if seat.swivels()
        && let Ok(mut root) = objects.get_mut(seat.id)
    {
        root.set_if_neq(pose);
    }
    view.apply(&mut w);
    w.rest = (!done).then_some(r);
}

// An ordinary window, even one in fullscreen, can only request AppExit.
// An absent Explorer is not evidence that we are the registered shell.
fn shell_owner() -> bool {
    #[cfg(all(windows, not(test)))]
    {
        winsafe::HWND::GetShellWindow()
            .is_some_and(|hwnd| hwnd.GetWindowThreadProcessId().1 == std::process::id())
    }
    #[cfg(any(not(windows), test))]
    {
        false
    }
}

fn suspend() {
    #[cfg(all(windows, not(test)))]
    {
        use std::{os::windows::process::CommandExt, process::Command};
        let Some(root) = std::env::var_os("SystemRoot") else {
            return;
        };
        let exe =
            std::path::PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let ok=Command::new(exe).creation_flags(0x0800_0000)
            .args(["-NonInteractive","-NoProfile","-Command",
                "Add-Type -AssemblyName System.Windows.Forms; if (-not [System.Windows.Forms.Application]::SetSuspendState('Suspend',$false,$false)) { exit 1 }"])
            .status().is_ok_and(|s|s.success());
        if !ok {
            warn!("Windows declined the sleep request");
        }
    }
}
