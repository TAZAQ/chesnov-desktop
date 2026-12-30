//! Office casters move independently of the swivel. Pathfinding runs only
//! when F is pressed. Check the actual swept circle again as the chair rolls.
use super::*;
use std::collections::VecDeque;

impl Seat {
    fn clear_at(self, w: &Walk, p: Vec2) -> bool {
        let r = self.body.half().x;
        if !chair_inside(p, r) {
            return false;
        }
        let floor = w.room.floor(p);
        let at = Transform::from_xyz(p.x, floor, p.y);
        !(w.ball_at.y < floor + 0.6 && w.ball_at.xz().distance(p) < r + handling::ball::RADIUS
            || w.room
                .solids
                .iter()
                .enumerate()
                .any(|(i, (b, t))| !self.skip().contains(&i) && self.body.overlaps(at, *b, *t))
            || w.room.targets.iter().any(|t| {
                t.pose.translation.y < floor + 0.6 && p.distance(t.pose.translation.xz()) < r + 0.12
            }))
    }

    pub(super) fn passage(self, w: &Walk, a: Vec2, b: Vec2) -> bool {
        let steps = (a.distance(b) / 0.035).ceil().max(1.) as usize;
        (1..=steps).all(|i| self.clear_at(w, a.lerp(b, i as f32 / steps as f32)))
    }

    pub(super) fn dock(self, w: &Walk) -> Option<Transform> {
        let desk = w.room.desk?;
        if self.kind != Kind::Office {
            return None;
        }
        let mut to = desk.pose
            * Transform::from_xyz(
                0.005 * desk.scale,
                0.,
                0.525 * desk.scale + self.body.half().x + 0.045,
            );
        to.translation.y = w.room.floor(to.translation.xz());
        to.rotation *= Quat::from_rotation_y(PI);
        self.clear_at(w, to.translation.xz()).then_some(to)
    }

    // Breadth first through the room and terrace, then string-pull the
    // corridor so the rider doesn't trace a staircase around furniture.
    pub(super) fn route(self, w: &Walk, goal: Vec2) -> Option<Vec<Vec2>> {
        let origin = self.pose.translation.xz();
        if self.passage(w, origin, goal) {
            return Some(vec![goal]);
        }
        const CELL: f32 = 0.16;
        let mut queue = VecDeque::from([IVec2::ZERO]);
        let mut prev = std::collections::HashMap::from([(IVec2::ZERO, IVec2::ZERO)]);
        let at = |i: IVec2| origin + i.as_vec2() * CELL;
        while let Some(mut i) = queue.pop_front() {
            if at(i).distance(goal) < CELL * 1.5 && self.passage(w, at(i), goal) {
                let mut path = vec![goal];
                let mut last = goal;
                while i != IVec2::ZERO {
                    let p = prev[&i];
                    if !self.passage(w, last, at(p)) {
                        last = at(i);
                        path.push(last);
                    }
                    i = p;
                }
                return Some(path);
            }
            for d in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                let j = i + d;
                if !prev.contains_key(&j) && self.passage(w, at(i), at(j)) {
                    prev.insert(j, i);
                    queue.push_back(j);
                }
            }
        }
        None
    }
}

#[derive(Default, Clone)]
pub(super) struct Ride {
    path: Vec<Vec2>,
    velocity: Vec2,
    pub(super) focus: f32,
    pub(super) blocked: bool,
}

impl Walk {
    pub fn drive_to_desk(&mut self) {
        let Some(r) = &self.rest else { return };
        if !matches!(r.phase, Phase::Seated) || r.leave {
            return;
        }
        let Some(id) = r.chair.filter(|s| s.kind == Kind::Office).map(|s| s.id) else {
            return;
        };
        let Some(s) = self.room.seats.iter().find(|s| s.id == id) else {
            return;
        };
        let route = s
            .dock(self)
            .and_then(|to| Some((to, s.route(self, to.translation.xz())?)));
        let r = self.rest.as_mut().unwrap();
        r.speed = 0.;
        r.stuck = false;
        r.ride.velocity = Vec2::ZERO;
        if let Some((to, path)) = route {
            r.destination = Some(to);
            r.ride.path = path;
            r.ride.blocked = false;
        } else {
            r.stop_ride();
        }
    }
}

impl Rest {
    pub(super) fn cruising(&self) -> bool {
        self.ride.velocity != Vec2::ZERO
            || !self.ride.path.is_empty()
            || self.ride.focus != f32::from(self.destination.is_some())
    }

    fn stop_ride(&mut self) {
        self.ride.path.clear();
        self.ride.velocity = Vec2::ZERO;
        self.ride.blocked = true;
        self.destination = None;
    }

    pub(super) fn roll(
        &mut self,
        w: &Walk,
        s: Seat,
        pose: &mut Transform,
        drive: Vec2,
        turn: f32,
        dt: f32,
    ) {
        let p = pose.translation.xz();
        if drive != Vec2::ZERO || turn != 0. {
            self.destination = None;
            self.ride.path.clear();
            self.ride.blocked = false;
            self.stuck = false;
        }
        let mut next = p;
        let mut focusing = false;
        if let Some(to) = self.destination {
            if let Some(&via) = self.ride.path.last() {
                let delta = via - p;
                let speed = (self.ride.velocity.length() + 3.2 * dt)
                    .min(1.65)
                    .min((6.4 * delta.length()).sqrt());
                self.ride.velocity = delta.normalize_or_zero() * speed;
                next += delta.clamp_length_max(speed * dt);
                if !s.passage(w, p, next) {
                    self.stop_ride();
                    return;
                }
                let k = 2.4 * dt;
                let a =
                    angle(yaw((to.rotation * Vec3::Z).xz()) - yaw((pose.rotation * Vec3::Z).xz()));
                let swivel = Quat::from_rotation_y(a.clamp(-k, k)) * pose.rotation;
                if s.can_swivel(&w.room, swivel) {
                    pose.rotation = swivel;
                } else if delta.length() < 0.0001 && self.ride.path.len() == 1 {
                    self.stop_ride();
                    return;
                }
                self.head = self.head.move_towards(Vec2::ZERO, k);
                if next.distance(via) < 0.0001 {
                    next = via;
                    self.ride.velocity = Vec2::ZERO;
                    if self.ride.path.len() > 1 || (a.abs() <= k && self.head == Vec2::ZERO) {
                        if self.ride.path.len() == 1 {
                            if !s.can_swivel(&w.room, to.rotation) {
                                self.stop_ride();
                                return;
                            }
                            pose.rotation = to.rotation;
                        }
                        self.ride.path.pop();
                    }
                }
            }
            focusing = self.ride.path.is_empty();
        } else {
            let dir = (pose.rotation * Vec3::new(-drive.x, 0., drive.y)).xz();
            let speed = dir.clamp_length_max(1.) * 1.38;
            self.ride.velocity = self.ride.velocity.move_towards(speed, 3.6 * dt);
            // Resolve axes separately to allow rolling alongside a wall.
            for axis in 0..2 {
                let mut candidate = next;
                candidate[axis] += self.ride.velocity[axis] * dt;
                if s.passage(w, next, candidate) {
                    next = candidate;
                } else {
                    self.ride.velocity[axis] = 0.;
                }
            }
        }
        self.ride.focus =
            (self.ride.focus + if focusing { dt / 0.64 } else { -dt / 0.34 }).clamp(0., 1.);
        pose.translation = Vec3::new(next.x, w.room.floor(next), next.y);
    }
}
