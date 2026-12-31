//! Approach a raised desk on foot or rise from the office chair.
//! Plan the chair and player sweeps together before moving either one.
use super::*;
use crate::lift::Desk;

#[derive(Clone, Copy)]
struct Push {
    id: Entity,
    from: Vec2,
    to: Vec2,
}

#[derive(Clone, Copy)]
pub(super) struct Station {
    desk: Entity,
    spot: Vec2,
    push: Option<Push>,
}

fn spot(desk: Desk) -> Vec2 {
    desk.pose
        .transform_point(Vec3::new(0.005 * desk.scale, 0., 0.525 * desk.scale + 0.36))
        .xz()
}

fn clear_path(a: Vec2, b: Vec2, clear: impl Fn(Vec2) -> bool) -> bool {
    let n = (a.distance(b) / 0.035).ceil().max(1.) as usize;
    (0..=n).all(|i| clear(a.lerp(b, i as f32 / n as f32)))
}

impl Station {
    fn plan(w: &Walk, desk: Desk, seated: Option<Entity>) -> Option<Self> {
        let room = &w.room;
        let goal = spot(desk);
        let mut station = Self {
            desk: desk.id,
            spot: goal,
            push: None,
        };
        if seated.is_none() && clear_path(w.position, goal, |p| room.clear(p)) {
            return Some(station);
        }

        let s = room.seats.iter().find(|s| {
            s.kind == Kind::Office
                && seated.is_none_or(|id| id == s.id)
                && s.can_reach(room, w.position, goal)
        })?;
        if s.occupied(w) {
            return None;
        }
        let from = s.pose.translation.xz();
        let outside_chair = |p: Vec2| {
            room.solids[s.skip()]
                .iter()
                .all(|(body, at)| !body.blocks(*at, p, walk::RADIUS))
        };
        // Roll away from the worktop first. If the player is behind the
        // chair, try either side instead, without pushing through the player.
        for (x, z) in [(0., 0.93), (-0.69, 0.36), (0.99, 0.18)] {
            let to = goal + (desk.pose.rotation * Vec3::new(x, 0., z)).xz();
            let delta = to - from;
            if s.passage(w, from, to)
                && (seated.is_some()
                    || clear_path(from, to, |p| outside_chair(w.position - (p - from))))
                && clear_path(w.position, goal, |p| outside_chair(p - delta))
            {
                station.push = Some(Push { id: s.id, from, to });
                return Some(station);
            }
        }
        None
    }
}

impl Walk {
    pub fn working(&self) -> bool {
        self.rest
            .as_ref()
            .is_some_and(|r| matches!(r.phase, Phase::Standing(_) | Phase::StepAway))
    }

    pub fn can_work_standing(&self) -> bool {
        let Some(desk) = self.room.desk else {
            return false;
        };
        if desk.screen.is_none()
            || desk.height() <= 1.10
            || !self.near_desk()
            || self.focus > 0.
            || self.inspecting
        {
            return false;
        }
        if let Some(r) = &self.rest {
            return matches!(r.phase, Phase::Seated)
                && r.chair.is_some_and(|s| s.kind == Kind::Office)
                && self.position.distance(spot(desk)) < 0.55;
        }
        let d = self.position - desk.pose.translation.xz();
        d.dot((desk.pose.rotation * Vec3::Z).xz()) > 0.525 * desk.scale
    }

    pub fn work_at_desk(&mut self) {
        if self.working() {
            self.seated_input(Vec2::ZERO, true);
            return;
        }
        if !self.can_work_standing() {
            self.drive_to_desk();
            return;
        }
        let chair = self.rest.as_ref().and_then(|r| r.chair);
        let desk = self.room.desk.unwrap();
        let Some(station) = Station::plan(self, desk, chair.map(|s| s.id)) else {
            self.work_blocked = true;
            return;
        };
        self.work_blocked = false;
        self.rest = Some(Rest::new(chair, Phase::Standing(station), self));
    }
}

fn monitor_view(w: &Walk, desk: Desk, point: Vec2, head: Vec2) -> View {
    let y = w.room.floor(point) + walk::EYE;
    let d = desk.monitor() - Vec3::new(point.x, y, point.y);
    View {
        pos: point,
        eye: y - garden::level(point),
        heading: yaw(d.xz()) + head.x,
        pitch: d.y.atan2(d.xz().length()) + head.y,
        zoom: 1. - smooth((head.x.abs() + head.y.abs() - 0.045) / 0.62),
    }
}

pub(super) fn animate(
    w: &mut Walk,
    mut r: Rest,
    objects: &mut Query<&mut Transform, With<Object>>,
    reset: bool,
) {
    if matches!(r.phase, Phase::StepAway) {
        let end = View {
            eye: walk::EYE,
            zoom: 0.,
            ..r.start
        };
        let u = r.elapsed / 0.32;
        r.start.mix(end, u).apply(w);
        w.rest = (u < 1.).then_some(r);
        return;
    }
    let Phase::Standing(station) = r.phase else {
        unreachable!()
    };
    let desk = w
        .room
        .desk
        .filter(|d| d.id == station.desk && spot(*d).distance(station.spot) < 0.001);
    if reset || desk.is_none() {
        w.rest = None;
        w.zoom = 0.;
        w.eye = walk::EYE;
        if !w.room.clear(w.position) {
            w.position = Vec2::new(0., 3.24);
        }
        return;
    }
    let desk = desk.unwrap();
    let t = r.elapsed;
    let rising = r.chair.is_some();
    // Complete a transfer out of a seat before handing movement back.
    r.leave |= desk.height() <= 1.10;
    if r.leave && !rising {
        w.rest = Some(Rest::new(None, Phase::StepAway, w));
        return;
    }
    if let Some(push) = station.push {
        let duration = 0.36 + push.from.distance(push.to) / 1.8;
        let progress = t / duration;
        let next = push.from.lerp(push.to, smooth(progress));
        let chair = w.room.seats.iter().find(|s| s.id == push.id);
        if let Some(s) = chair
            && s.passage(w, s.pose.translation.xz(), next)
            && let Ok(mut root) = objects.get_mut(s.id)
        {
            root.translation = Vec3::new(next.x, w.room.floor(next), next.y);
        } else {
            // A ball can roll into an already planned path.
            if rising && let Some(s) = chair {
                w.rest = Some(Rest::new(Some(*s), Phase::Entering, w));
            } else {
                w.rest = None;
                w.zoom = 0.;
            }
            w.work_blocked = true;
            return;
        }
        let point = if rising { station.spot } else { r.start.pos };
        let ready = View {
            zoom: 0.,
            ..monitor_view(w, desk, point, r.head)
        };
        r.start.mix(ready, progress).apply(w);
        if progress >= 1. {
            r.phase = Phase::Standing(Station {
                push: None,
                ..station
            });
            r.start = View::read(w);
            r.elapsed = 0.;
            r.chair = None;
        }
        w.rest = Some(r);
        return;
    }
    let duration = 0.44 + r.start.pos.distance(station.spot) / 1.8;
    let u = t / duration;
    let pos = r.start.pos.lerp(station.spot, smooth(u));
    let target = monitor_view(w, desk, pos, r.head);
    let mut view = r.start.mix(target, u);
    view.pos = pos;
    view.zoom = target.zoom * smooth((u - 0.28) / 0.72);
    if view != View::read(w) {
        view.apply(w);
    }
    // A stationary reader should let the app return to idle frame pacing.
    if u < 1. || w.rest.as_ref().is_some_and(|prev| prev.elapsed < duration) {
        w.rest = Some(r);
    }
}
