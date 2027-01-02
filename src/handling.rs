//! Small object sandbox. Held bodies have one kinematic driver. The ball
//! integrates in FixedUpdate, independent of input and render frequency.
use crate::{
    garden::object_clear as prop_space,
    walk::{RADIUS, WINDOWS, Walk},
    world::{Body, Mode, Object},
};
use bevy::{
    input::mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
};

pub(crate) mod ball;
mod context;
pub(crate) use context::Action;
mod impact;
mod supports;
pub(crate) use impact::Target;
pub(crate) use supports::unload;
pub(crate) mod stand;
pub(crate) use ball::Ball;

#[derive(Resource, Default)]
pub struct Hands {
    pub enabled: bool,
    pub(crate) focus: Option<Action>,
    pub(crate) fired: Option<Action>,
    pub(crate) keyboard: bool,
    gesture: context::Gesture,
    pub can_recall: bool,
    pub book: Option<Entity>,
    book_yaw: f32,
    slide: Vec3,
    held: Option<Grip>,
}

struct Grip {
    entity: Entity,
    offset: Vec3,
    // Remaining angle requested by the wheel on heavy furniture.
    turn_left: f32,
    ball: bool,
    // The preview and release share the same horizontal position.
    support: Option<Entity>,
}

// Active velocity in world space. A free prop falls until it finds support.
#[derive(Component, Default)]
pub(crate) struct Motion(Vec3);

impl Hands {
    pub(crate) fn put_back(&mut self, id: Entity) {
        if self.held.as_ref().is_some_and(|g| g.entity == id) {
            self.held = None;
        }
        self.book = None;
    }

    pub(crate) fn busy(&self) -> bool {
        self.held.is_some()
    }
    pub fn holding_ball(&self) -> bool {
        self.held.as_ref().is_some_and(|g| g.ball)
    }
}

pub fn install(app: &mut App) {
    app.init_resource::<Hands>()
        .add_systems(Startup, (stand::spawn, ball::spawn))
        .add_systems(
            Update,
            (
                toggle,
                drag.run_if(|lib: Option<Res<crate::library::Library>>| {
                    !lib.is_some_and(|l| l.confirming())
                }),
                crate::library::update,
                crate::lift::drive,
                crate::seating::animate,
            )
                .chain()
                .run_if(|lib: Option<Res<crate::library::Library>>| {
                    !lib.is_some_and(|l| l.reading())
                })
                .after(crate::input)
                .before(crate::present),
        )
        .add_systems(FixedUpdate, impact::simulate)
        .add_systems(
            PostUpdate,
            crate::lift::align.before(TransformSystems::Propagate),
        )
        .add_systems(
            PostUpdate,
            supports::balance.before(TransformSystems::Propagate),
        )
        .add_systems(
            PostUpdate,
            impact::pin_mount.before(TransformSystems::Propagate),
        );
}

fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    (mut hands, walk): (ResMut<Hands>, Res<Walk>),
    window: Single<&Window>,
) {
    if window.focused
        && keys.just_pressed(KeyCode::F2)
        && walk.opening.is_none()
        && walk.focus <= 0.
        && walk.rest.is_none()
    {
        hands.enabled = !hands.enabled;
    }
}

// The player and carried objects share the same wall and door openings.
pub(crate) fn open_space(p: Vec2, r: f32) -> bool {
    crate::garden::clear(p, r)
}

// Endpoints can both be clear on opposite sides of a closed window.
pub(crate) fn within_reach(from: Vec2, to: Vec2, radius: f32) -> bool {
    let count = (from.distance(to) / 0.05).ceil().max(1.) as usize;
    (1..=count).all(|i| open_space(from.lerp(to, i as f32 / count as f32), radius))
}

fn prop_reach(from: Vec2, to: Vec2, r: f32) -> bool {
    let count = (from.distance(to) / 0.05).ceil().max(1.) as usize;
    (1..=count).all(|i| prop_space(from.lerp(to, i as f32 / count as f32), r))
}

impl Body {
    // Inertia about the vertical centre line, homogeneous box or cylinder.
    pub(crate) fn yaw_inertia(self) -> f32 {
        if self.round {
            0.5 * self.kg * self.half().x.powi(2)
        } else {
            self.kg * (self.size[0].powi(2) + self.size[2].powi(2)) / 12.
        }
    }
    fn extent(self, pose: Transform, n: Vec3) -> f32 {
        if self.round {
            self.half().x
        } else {
            (pose.rotation.inverse() * n).abs().dot(self.half())
        }
    }
    pub(crate) fn overlaps(self, a: Transform, other: Self, b: Transform) -> bool {
        if a.translation.y + self.size[1] <= b.translation.y + other.gap + 0.001
            || b.translation.y + other.size[1] <= a.translation.y + self.gap + 0.001
        {
            return false;
        }
        let delta = b.translation - a.translation;
        let axes = [
            a.rotation * Vec3::X,
            a.rotation * Vec3::Z,
            b.rotation * Vec3::X,
            b.rotation * Vec3::Z,
        ];
        if self.round && other.round {
            return delta.xz().length() < self.half().x + other.half().x;
        }
        if self.round || other.round {
            let (rect, cylinder, d) = if self.round {
                (other, self, b.rotation.inverse() * delta)
            } else {
                (self, other, a.rotation.inverse() * delta)
            };
            return (d.xz().abs() - rect.half().xz()).max(Vec2::ZERO).length() < cylinder.half().x;
        }
        axes.into_iter()
            .all(|n| delta.dot(n).abs() < self.extent(a, n) + other.extent(b, n))
    }
    pub(crate) fn overhang(self, center: Vec2) -> Vec2 {
        if self.round {
            center - center.clamp_length_max(self.half().x)
        } else {
            center - center.clamp(-self.half().xz(), self.half().xz())
        }
    }
    fn limits(self, pose: Transform, support: Self, base: Transform) -> Vec2 {
        support.half().xz()
            - Vec2::new(
                self.extent(pose, base.rotation * Vec3::X),
                self.extent(pose, base.rotation * Vec3::Z),
            )
    }
    pub(crate) fn hit(self, t: Transform, ray: Ray3d) -> Option<f32> {
        let local = t.rotation.inverse() * (ray.origin - t.translation);
        let d = t.rotation.inverse() * ray.direction.as_vec3();
        let mut h = self.half();
        h.y -= self.gap * 0.5;
        let mut enter = 0_f32;
        let mut exit = 3.0_f32;
        for i in 0..3 {
            let p = local[i] - if i == 1 { h.y + self.gap } else { 0. };
            if d[i].abs() < 1e-6 {
                if p.abs() > h[i] {
                    return None;
                }
                continue;
            }
            let a = (-h[i] - p) / d[i];
            let b = (h[i] - p) / d[i];
            enter = enter.max(a.min(b));
            exit = exit.min(a.max(b));
        }
        (enter <= exit).then_some(enter)
    }
}

pub(crate) type Bodies<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Body,
        &'static GlobalTransform,
        Option<&'static ChildOf>,
    ),
>;

fn pick(ray: Ray3d, bodies: &Bodies, ball: Entity, center: Vec3) -> Option<Grip> {
    let hit = bodies
        .iter()
        .filter_map(|(id, body, global, parent)| {
            let pose = global.compute_transform();
            let d = body.hit(pose, ray)?;
            Some((d, id, body.mode, pose, parent.map(ChildOf::parent)))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let to = center - ray.origin;
    let along = to.dot(*ray.direction);
    let chord = ball::RADIUS.powi(2) - (to - *ray.direction * along).length_squared();
    if chord >= 0.
        && (0.0..=3.0).contains(&along)
        && hit.is_none_or(|h| along - chord.sqrt() < h.0)
        && within_reach(ray.origin.xz(), center.xz(), ball::RADIUS)
    {
        return Some(Grip {
            entity: ball,
            ball: true,
            offset: Vec3::ZERO,
            turn_left: 0.,
            support: None,
        });
    }
    let (d, entity, mode, pose, parent) = hit?;
    let point = ray.get_point(d);
    if d > 3.2 || !prop_reach(ray.origin.xz(), point.xz(), 0.05) {
        return None;
    }
    if mode == Mode::Fixed {
        let (_, board, _, _) = bodies.get(entity).ok()?;
        // A lamp's shade and a chair's arm pads share their owner's grip.
        if let Some(owner) = parent
            && let Ok((_, seat, global, _)) = bodies.get(owner)
            && (seat.mode == Mode::Carry || seat.mode == Mode::Slide && seat.surface)
            && !board.surface
            && board.kg == 0.
        {
            return Some(Grip {
                entity: owner,
                ball: false,
                offset: point - global.translation(),
                turn_left: 0.,
                support: None,
            });
        }
        // A phone can disappear behind the lip of an overhead shelf.
        // Reach only items directly above the targeted part of that board.
        if !board.surface || pose.translation.y <= ray.origin.y {
            return None;
        }
        let along = pose.rotation
            * if board.size[2] > board.size[0] {
                Vec3::Z
            } else {
                Vec3::X
            };
        let (_, id) = bodies
            .iter()
            .filter_map(|(id, b, t, p)| {
                if b.mode != Mode::Carry || p?.parent() != entity {
                    return None;
                }
                let distance = (t.translation() - point).dot(along).abs();
                (distance <= b.extent(t.compute_transform(), along) + 0.015)
                    .then_some((distance, id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        return Some(Grip {
            entity: id,
            ball: false,
            offset: Vec3::ZERO,
            turn_left: 0.,
            support: Some(entity),
        });
    }
    Some(Grip {
        entity,
        ball: false,
        offset: point - pose.translation,
        turn_left: 0.,
        support: parent,
    })
}

pub(crate) fn carried_by(mut e: Entity, base: Entity, bodies: &Bodies) -> bool {
    while let Ok((_, _, _, Some(p))) = bodies.get(e) {
        e = p.parent();
        if e == base {
            return true;
        }
    }
    false
}

fn free(id: Entity, b: Body, pose: Transform, bodies: &Bodies) -> bool {
    bodies.iter().all(|(other, shape, g, parent)| {
        other == id
            || parent.is_some() && carried_by(other, id, bodies)
            || !b.overlaps(pose, *shape, g.compute_transform())
    })
}

// Project the grip onto the nearest available surface. A partial overhang
// is allowed here. The contact solver decides whether the load is stable.
fn landing(
    id: Entity,
    b: Body,
    rotation: Quat,
    ray: Ray3d,
    offset: Vec3,
    bodies: &Bodies,
    room: &crate::world::Room,
) -> Option<(Transform, Option<Entity>)> {
    let hand = ray.get_point(1.05) - offset;
    let mut pose = Transform::from_translation(hand).with_rotation(rotation);
    let mut surface = None;
    let mut nearest = f32::INFINITY;
    for (base, other, g, _) in bodies {
        let other = &room.face(base, *other);
        if !other.surface || base == id || carried_by(base, id, bodies) {
            continue;
        }
        let desk = g.compute_transform();
        let local = |point: Vec3| (desk.rotation.inverse() * (point - desk.translation)).xz();
        let inside = |point: Vec3| other.overhang(local(point)) == Vec2::ZERO;
        let project = |height| {
            let t = (height - ray.origin.y) / ray.direction.y;
            (ray.direction.y.abs() > 0.01 && (0.0..=3.0).contains(&t)).then(|| ray.get_point(t))
        };
        let top = room.top(*other, desk, b, pose);
        let aimed = project(top + offset.y).map(|p| p - offset);
        let cursor = project(top);
        // From below eye level the upper shelf presents only its front edge.
        let edge = (top > ray.origin.y).then(|| other.hit(desk, ray)).flatten();
        let point = if let Some(p) = aimed.filter(|&p| inside(p)) {
            p
        } else if let Some(p) = cursor.filter(|&p| inside(p)) {
            aimed
                .filter(|&q| other.overhang(local(q)).length() < b.half().xz().min_element())
                .unwrap_or(p)
        } else if let Some(distance) = edge {
            ray.get_point(distance)
        } else if hand.y >= top
            && (local(hand).abs() - other.half().xz())
                .max(Vec2::ZERO)
                .length()
                < b.half().xz().min_element().min(0.12)
        {
            hand
        } else {
            continue;
        };
        let distance = point.distance_squared(ray.origin);
        if distance < nearest {
            nearest = distance;
            surface = Some((base, desk, *other, local(point), top));
        }
    }

    let radius = b.extent(pose, Vec3::X).max(b.extent(pose, Vec3::Z));
    let clear = |p: Vec3| {
        prop_space(p.xz(), radius)
            && p.y >= room.floor(p.xz()) - 0.001
            && p.y + b.size[1] + 0.045 <= crate::garden::ceiling(p.xz(), radius)
            && prop_reach(ray.origin.xz(), p.xz(), radius.min(0.18))
            && !bodies.iter().any(|(e, wall, g, _)| {
                e != id
                    && wall.mode == Mode::Fixed
                    && wall.size[1] > 2.0
                    && wall
                        .hit(
                            g.compute_transform(),
                            Ray3d::new(
                                ray.origin,
                                Dir3::new(p - ray.origin).unwrap_or(ray.direction),
                            ),
                        )
                        .is_some_and(|t| t + 0.01 < p.distance(ray.origin))
            })
    };
    let Some((base, desk, table, center, top)) = surface else {
        pose.translation.y = room.floor(hand.xz());
        return (clear(pose.translation) && free(id, b, pose, bodies)).then_some((pose, None));
    };

    // A small base can carry a larger article. Keep the grabbed point
    // under the cursor. A release with an offset grip may be unstable.
    let bounds = b.limits(pose, table, desk).max(Vec2::ZERO);
    let center = if offset.xz().length_squared() < 1e-8 && table.mode != Mode::Carry {
        center.clamp(-bounds, bounds)
    } else {
        center
    };
    // Reserve the entire descent from the held pose. A high grip can put
    // the lid of a laptop inside an articulated arm even if its base fits.
    let drop_height = (hand.y - top).max(0.045);
    let sweep = Body {
        size: [b.size[0], b.size[1] + drop_height, b.size[2]],
        ..b
    };
    let obstacles = bodies
        .iter()
        .filter(|(e, _, _, _)| *e != id && *e != base && !carried_by(*e, id, bodies))
        .map(|(_, shape, g, _)| (*shape, g.compute_transform()))
        .chain(room.desk_parts.iter().copied())
        .filter(|(shape, t)| {
            t.translation.y + shape.size[1] > top + 0.001
                && t.translation.y < top + sweep.size[1] + 0.05
        })
        .collect::<Vec<_>>();
    let place = |p: Vec2| {
        let mut candidate = pose;
        candidate.translation = desk.transform_point(Vec3::new(p.x, table.size[1], p.y));
        candidate.translation.y = room.top(table, desk, b, candidate);
        if obstacles
            .iter()
            .any(|&(shape, t)| sweep.overlaps(candidate, shape, t))
            || !clear(candidate.translation)
        {
            return None;
        }
        Some((candidate, Some(base)))
    };
    if let Some(spot) = place(center) {
        return Some(spot);
    }
    // A clamp, mouse or neighbouring prop can block the exact drop. Search
    // the same tabletop locally, never the floor behind it.
    for ring in 1..=12 {
        for i in 0..16 {
            let step = Vec2::from_angle(i as f32 * std::f32::consts::TAU / 16.);
            let p = center + step * (ring as f32 * 0.025);
            if p.abs().cmple(bounds).all()
                && let Some(spot) = place(p)
            {
                return Some(spot);
            }
        }
    }
    None
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct DragInput<'w, 's> {
    objects: Query<'w, 's, &'static Object>,
    wheel: Res<'w, AccumulatedMouseScroll>,
    rules: Res<'w, crate::RoomRules>,
    window: Single<'w, 's, &'static Window>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    buttons: Res<'w, ButtonInput<MouseButton>>,
    time: Res<'w, Time>,
    books: Query<'w, 's, &'static crate::library::Book>,
    panel: Query<
        'w,
        's,
        (
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static InheritedVisibility,
        ),
        With<crate::library::Action>,
    >,
}

fn wheel_angle(scroll: &AccumulatedMouseScroll, fine: bool) -> f32 {
    // Scroll events already carry displacement, not a velocity.
    let ticks = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 40.,
    };
    (ticks * if fine { 3. } else { 15. }).to_radians()
}

pub(crate) fn drag(
    mut commands: Commands,
    camera: Single<(&Camera, &GlobalTransform), With<IsDefaultUiCamera>>,
    input: DragInput,
    (mut hands, mut walk): (ResMut<Hands>, ResMut<Walk>),
    bodies: Bodies,
    mut transforms: Query<&mut Transform, With<Object>>,
    mut ball: Single<(Entity, &mut Ball, &mut Transform), Without<Object>>,
) {
    let DragInput {
        wheel,
        rules,
        objects,
        window,
        keys,
        buttons,
        time,
        books,
        panel,
    } = input;
    let (ball_id, physics, bt) = &mut *ball;
    hands.can_recall = walk.rest.is_none()
        && window.focused
        && hands.held.is_none()
        && bt.translation.distance_squared(ball::HOME) > 0.001
        && stand::in_sight(&walk);
    let active = window.focused && !keys.any_just_pressed([KeyCode::KeyR, KeyCode::F5]);
    let camera_pose = walk.camera();
    let aim = Ray3d::new(camera_pose.translation, camera_pose.forward());
    let aimed = (active
        && !hands.busy()
        && walk.opening.is_none()
        && walk.rest.is_none()
        && !walk.inspecting
        && walk.focus <= 0.)
        .then(|| pick(aim, &bodies, *ball_id, bt.translation))
        .flatten();
    let focus = active
        .then(|| hands.resolve(&walk, &rules, aimed.as_ref(), &objects, &bodies, &books))
        .flatten();
    let secondary = match focus {
        Some(Action::Leave) => walk.office_chair(),
        _ => aimed.as_ref().map(|g| g.entity),
    };
    hands.focus = focus;
    hands.fired = hands
        .gesture
        .poll(&keys, &rules.lamp, time.delta_secs(), focus, secondary);
    if window.focused && keys.just_pressed(KeyCode::F5) || hands.fired == Some(Action::Recall) {
        **physics = default();
        **bt = ball::home_pose();
        hands.can_recall = false;
    }
    match hands.fired {
        Some(Action::Furniture) => {
            if let Some(action) = walk.action() {
                walk.take_seat(action);
            }
        }
        Some(Action::Leave) => walk.seated_input(Vec2::ZERO, true),
        Some(Action::Work) => walk.work_at_desk(),
        Some(Action::Laptop) => walk.interact(&rules.lamp),
        Some(Action::Light) => walk.lit = (rules.lamp.toggle)(walk.lit),
        _ => {}
    }
    let grab = hands.fired == Some(Action::Move);
    if !hands.busy() {
        hands.keyboard = grab;
    }
    let looking = buttons.pressed(MouseButton::Right);
    let cursor = if looking {
        Some(window.resolution.size() * 0.5)
    } else {
        window.cursor_position()
    };
    let ray = if hands.keyboard {
        Some(aim)
    } else {
        cursor.and_then(|p| camera.0.viewport_to_world(camera.1, p).ok())
    };
    let click = grab
        || !hands.keyboard
            && buttons.just_pressed(MouseButton::Left)
            && !hands.busy()
            && hands.fired.is_none();
    let allow_books = !books.is_empty() && walk.opening.is_none() && walk.focus <= 0.;
    let hit = if hands.keyboard {
        aimed
    } else {
        ray.filter(|_| {
            active
                && !hands.busy()
                && (allow_books || hands.enabled && click)
                && (looking
                    || !panel.iter().any(|(node, t, v)| {
                        v.get()
                            && window
                                .physical_cursor_position()
                                .is_some_and(|p| node.contains_point(*t, p))
                    }))
        })
        .and_then(|r| pick(r, &bodies, *ball_id, bt.translation))
    };
    hands.book = hands
        .held
        .as_ref()
        .or(hit.as_ref())
        .map(|g| g.entity)
        .filter(|&id| books.contains(id));
    if focus == Some(Action::Read) && !click {
        hands.book = secondary;
    }
    let down = if hands.keyboard {
        keys.pressed(KeyCode::KeyE)
    } else {
        buttons.pressed(MouseButton::Left)
            && walk.rest.is_none()
            && (hands.enabled || allow_books && hands.book.is_some())
    };
    if !active || !down {
        hands.keyboard = false;
        if let Some(grip) = hands.held.take()
            && let Ok((_, body, _, _)) = bodies.get(grip.entity)
            && body.mode == Mode::Carry
            && let Ok(mut t) = transforms.get_mut(grip.entity)
        {
            if let Some(base) = grip.support
                && let Ok((_, _, g, _)) = bodies.get(base)
            {
                *t = GlobalTransform::from(*t).reparented_to(g);
                commands.entity(grip.entity).insert(ChildOf(base));
            }
            commands.entity(grip.entity).insert(Motion(Vec3::ZERO));
        }
        return;
    }
    let Some(ray) = ray else {
        return;
    };
    if click {
        hands.slide = Vec3::ZERO;
        hands.held = hit;
        hands.book_yaw = walk.yaw;
        if let Some(held) = &mut hands.held
            && !held.ball
        {
            if bodies
                .get(held.entity)
                .is_ok_and(|(_, b, _, _)| b.mode == Mode::Carry)
            {
                unload(&mut commands, held.entity);
            }
            commands.entity(held.entity).remove::<Motion>();
            if let Ok(book) = books.get(held.entity)
                && book.shelved
            {
                held.offset = Vec3::ZERO;
                held.support = None;
                book.take(&mut commands, held.entity, ray, walk.yaw);
                return;
            }
        }
    }
    // Keep the title facing the reader through a turn, preserving wheel rotation.
    let follow = if hands.book.is_some() {
        walk.yaw - hands.book_yaw
    } else {
        0.
    };
    let Some(grip) = hands.held.as_mut() else {
        return;
    };
    let dt = time.delta_secs().min(1. / 30.);
    let turn = wheel_angle(
        &wheel,
        keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]),
    );
    if grip.ball {
        physics.carry(&mut bt.translation, ray.get_point(0.85), dt, &walk.room);
        bt.rotate_y(turn);
        if keys.just_pressed(KeyCode::KeyG) {
            physics.launch(*ray.direction);
            hands.held = None;
        }
        return;
    }
    let Ok((id, b, global, old_parent)) = bodies.get(grip.entity) else {
        hands.held = None;
        return;
    };
    let Ok(mut transform) = transforms.get_mut(id) else {
        return;
    };
    let chair = walk.room.seats.iter().find(|s| s.id == id && s.swivels());
    let mass = chair.map_or(*b, |s| s.body);
    let mut desired = global.compute_transform();
    let rotation = if b.mode == Mode::Carry {
        turn + follow
    } else {
        // A wheel notch has the same final angle at any frame rate. A
        // massive piece takes longer to cover it and stops on release.
        grip.turn_left += turn;
        let rate = (16. * grip.turn_left.abs() / mass.yaw_inertia())
            .sqrt()
            .min(2.35);
        let step = grip.turn_left.clamp(-rate * dt, rate * dt);
        grip.turn_left -= step;
        step
    };
    desired.rotate_y(rotation);
    if b.mode == Mode::Carry {
        if old_parent.is_some() {
            commands.entity(id).remove::<ChildOf>();
        }
        let offset = Quat::from_rotation_y(rotation) * grip.offset;
        if let Some((mut place, support)) =
            landing(id, *b, desired.rotation, ray, offset, &bodies, &walk.room)
        {
            grip.offset = offset;
            grip.support = support;
            let hand_height = ray.get_point(1.05).y - offset.y;
            let radius = b.extent(place, Vec3::X).max(b.extent(place, Vec3::Z));
            let cap = crate::garden::ceiling(place.translation.xz(), radius) - b.size[1];
            place.translation.y = (place.translation.y + 0.045).max(hand_height).min(cap);
            if let Some(mut item) = walk.room.targets.iter().find(|p| p.id == id).copied() {
                item.pose = global.compute_transform();
                physics.sweep(&mut bt.translation, &mut item, place, dt, &walk.room);
                place.translation.y = item.pose.translation.y;
            }
            transform.set_if_neq(place);
            hands.book_yaw = walk.yaw;
        } else if old_parent.is_some() {
            *transform = global.compute_transform();
        }
        return;
    }
    if ray.direction.y >= -0.01 || !(walk.indoors() || chair.is_some() && walk.on_deck()) {
        return;
    }
    let t = (desired.translation.y + grip.offset.y - ray.origin.y) / ray.direction.y;
    let delta = ray.get_point(t) - grip.offset - desired.translation;
    let speed = (8. / mass.kg.sqrt()).min(2.5);
    let aim = (delta / dt.max(0.001)).clamp_length_max(speed);
    let accel = (500. / mass.kg).min(18.);
    let slide = hands.slide + (aim - hands.slide).clamp_length_max(accel * dt);
    hands.slide = slide;
    desired.translation += slide * dt;
    let pos = desired.translation;
    let mut mass = mass;
    if walk.room.desk.is_some_and(|d| d.id == id) {
        // Keep the lift extension while dragging. Sweep the entire frame.
        mass.gap = 0.;
        let outlet = crate::lift::cable_end(desired);
        let worst = outlet.with_y(0.68 + 0.394);
        if worst.distance(crate::lift::OUTLET) > 1.19
            || desired.rotation.angle_between(Quat::IDENTITY) > 0.26
        {
            return;
        }
    } else {
        desired.translation.y = walk.room.floor(pos.xz());
    }
    let dx = mass.extent(desired, Vec3::X);
    let dz = mass.extent(desired, Vec3::Z);
    let blocked = if chair.is_some() {
        !crate::seating::chair_inside(pos.xz(), dx)
    } else {
        pos.z - dz < WINDOWS || !crate::garden::on_floor(pos.xz(), Vec2::new(dx, dz))
    };
    if blocked
        || pos.distance(ray.origin) > 3.2
        || mass.blocks(desired, walk.position, RADIUS)
        || !free(id, mass, desired, &bodies)
    {
        return;
    }
    // The ball is simulated in world space. A resting ball follows the
    // support's rigid motion, even on a stack. Never catch a passing throw.
    if physics.velocity.length_squared() < 0.01
        && bodies.iter().any(|(base, shape, frame, _)| {
            if !shape.surface || !(base == id || carried_by(base, id, &bodies)) {
                return false;
            }
            let local = frame.rotation().inverse() * (bt.translation - frame.translation());
            let shape = walk.room.face(base, *shape);
            let patch = Body {
                round: true,
                ..Body::fixed([0.11, 0.12, 0.11])
            };
            let top = walk.room.top(shape, frame.compute_transform(), patch, **bt);
            shape.overhang(local.xz()) == Vec2::ZERO
                && (bt.translation.y - ball::RADIUS - top).abs() < 0.004
        })
    {
        let turn = desired.rotation * global.rotation().inverse();
        bt.translation = desired.translation + turn * (bt.translation - global.translation());
        bt.rotation = turn * bt.rotation;
        **physics = default();
    }
    transform.set_if_neq(desired);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn object(kg: f32, size: [f32; 3]) -> Body {
        Body {
            kg,
            gap: 0.,
            size,
            mode: Mode::Slide,
            surface: false,
            round: false,
        }
    }
    #[test]
    fn reach_needs_a_door() {
        for x in [0., 2.] {
            assert_eq!(
                within_reach(Vec2::new(x, -1.), Vec2::new(x, -3.), 0.12),
                x == 0.
            );
        }
    }

    #[test]
    fn carry_uses_doorways_and_the_floor_at_the_destination() {
        use crate::garden;
        use bevy::ecs::system::RunSystemOnce;
        for (door, wall_z) in [(garden::KITCHEN, -4.7), (garden::BATH, -4.58)] {
            for dx in [-0.5, 0.5] {
                let across = |p: Vec2| prop_reach(p - Vec2::X * dx, p + Vec2::X * dx, 0.12);
                assert!(across(door));
                assert!(!across(Vec2::new(door.x, wall_z)));
            }
        }
        let room = crate::world::Room::initial();
        let mut world = World::new();
        world
            .run_system_once(move |q: Bodies| {
                let item = Body {
                    mode: Mode::Carry,
                    round: true,
                    kg: 0.57,
                    ..Body::fixed([0.07, 0.296, 0.07])
                };
                for (x, z) in [
                    (-13.45, -5.5),
                    (-12.55, -5.5),
                    (6.25, -3.72),
                    (6.85, -3.72),
                    (-8.35, -3.95),
                    (-10.75, -6.31),
                    (-10.75, -8.),
                    (-10.75, -9.8),
                    (-14.19, -12.7),
                    (-2.5, -17.23),
                ] {
                    let floor = garden::level(Vec2::new(x, z));
                    let ray = Ray3d::new(Vec3::new(x, floor + 1.55, z), Dir3::NEG_Y);
                    let (pose, support) = landing(
                        Entity::PLACEHOLDER,
                        item,
                        Quat::IDENTITY,
                        ray,
                        Vec3::ZERO,
                        &q,
                        &room,
                    )
                    .unwrap();
                    assert!(support.is_none());
                    assert_eq!(pose.translation.y, floor, "at {x}, {z}");
                }
            })
            .unwrap();
    }

    #[test]
    fn mass_and_shape_affect_turning() {
        let one = object(1., [0.1, 0.2, 0.3]);
        let mut heavy = one;
        heavy.kg *= 3.;
        assert!((heavy.yaw_inertia() / one.yaw_inertia() - 3.).abs() < 1e-5);
        let mut wide = one;
        wide.size[0] *= 2.;
        wide.size[2] *= 2.;
        assert!((wide.yaw_inertia() / one.yaw_inertia() - 4.).abs() < 1e-5);
    }
    #[test]
    fn rotated_contact_and_support() {
        let table = object(24., [0.94, 0.4641, 1.64]);
        let chair = object(14., [0.70, 0.9, 0.7]);
        let pose = Transform::from_xyz(0.94, 0., 0.);
        assert!(!chair.overlaps(pose, table, Transform::IDENTITY));
        assert!(chair.overlaps(
            pose,
            table,
            Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2))
        ));
        assert!(pose.translation.x > chair.limits(pose, table, Transform::IDENTITY).x);
    }

    #[test]
    fn aiming_by_a_rotated_desk_edge_keeps_support() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let base = Transform::from_xyz(0., 0., 2.2).with_rotation(Quat::from_rotation_y(0.43));
        let table = Body {
            surface: true,
            ..object(43., [2.37, 0.806, 1.05])
        };
        let support = world.spawn((table, GlobalTransform::from(base))).id();
        let item = object(1.72, [0.382, 0.252, 0.32]);
        let rotation = Quat::from_rotation_y(-0.26);
        let eye = base.transform_point(Vec3::new(0.88, 1.55, 1.28));
        let room = crate::world::Room::initial();
        for height in [0.806, 1.17] {
            let at = base.transform_point(Vec3::new(1.14, height, 0.16));
            let ray = Ray3d::new(eye, Dir3::new(at - eye).unwrap());
            let room = room.clone();
            let (place, parent) = world
                .run_system_once(move |q: Bodies| {
                    landing(
                        Entity::PLACEHOLDER,
                        item,
                        rotation,
                        ray,
                        Vec3::ZERO,
                        &q,
                        &room,
                    )
                })
                .unwrap()
                .unwrap();
            assert_eq!(parent, Some(support));
            assert!((place.translation.y - 0.806).abs() < 0.001);
            let center = base.rotation.inverse() * (place.translation - base.translation);
            assert!(
                center
                    .xz()
                    .abs()
                    .cmple(item.limits(place, table, base) + Vec2::splat(1e-5))
                    .all()
            );
        }
    }

    #[test]
    fn wheel_rotation_counts_ticks_in_both_directions() {
        let mut wheel = AccumulatedMouseScroll {
            unit: MouseScrollUnit::Line,
            delta: Vec2::new(0., 2.),
        };
        assert!((wheel_angle(&wheel, false).to_degrees() - 30.).abs() < 0.001);
        assert!((wheel_angle(&wheel, true).to_degrees() - 6.).abs() < 0.001);
        wheel.unit = MouseScrollUnit::Pixel;
        wheel.delta = Vec2::new(1., -40.);
        assert!((wheel_angle(&wheel, false).to_degrees() + 15.).abs() < 0.001);
        wheel.delta = Vec2::X;
        assert_eq!(wheel_angle(&wheel, false), 0.);
    }

    #[test]
    #[ignore = "short press and hold on the lamp in the loaded house"]
    fn check_desk_lamp() {
        use bevy::ecs::system::RunSystemOnce;

        let (mut app, _) = crate::preview::loaded_offscreen();
        app.world_mut().spawn(crate::preview::window());
        for _ in 0..5 {
            app.update();
        }
        let w = app.world_mut();
        let (lamp, _, pose) = w
            .query::<(Entity, &Object, &GlobalTransform)>()
            .iter(w)
            .find(|(_, object, _)| object.0 == "lamp")
            .unwrap();
        let target = pose.transform_point(Vec3::Y * 0.055);
        let mut walk = w.resource_mut::<Walk>();
        walk.position = Vec2::new(-1.68, 1.30);
        let dir = target - walk.camera().translation;
        walk.yaw = (-dir.x).atan2(-dir.z);
        walk.pitch = dir.y.atan2(dir.xz().length());
        let press = |w: &mut World, ms| {
            w.resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::KeyE);
            w.run_system_once(drag).unwrap();
            assert_eq!(w.resource::<Hands>().focus, Some(Action::Light));
            w.resource_mut::<ButtonInput<KeyCode>>().clear();
            w.resource_mut::<Time>()
                .advance_by(std::time::Duration::from_millis(ms));
            w.run_system_once(drag).unwrap();
        };
        let release = |w: &mut World| {
            w.resource_mut::<ButtonInput<KeyCode>>()
                .release(KeyCode::KeyE);
            w.run_system_once(drag).unwrap();
            w.resource_mut::<ButtonInput<KeyCode>>().clear();
            w.run_system_once(crate::scene::switch_light).unwrap();
            w.query::<&SpotLight>().single(w).unwrap().intensity
        };
        let original = *w.resource::<crate::RoomRules>();
        let mut alternate = original;
        alternate.lamp.held = |seconds| seconds >= 0.28;
        alternate.lamp.intensity = |lit| if lit { 5600. } else { 0. };
        w.insert_resource(alternate);
        press(w, 250);
        assert!(!w.resource::<Hands>().busy());
        assert_eq!(release(w), 5600.);
        assert!(w.resource::<Walk>().lit);
        press(w, 100);
        assert_eq!(release(w), 0.);
        w.insert_resource(original);
        press(w, 100);
        assert_eq!(release(w), 11200.);
        press(w, 250);
        assert_eq!(
            w.resource::<Hands>().held.as_ref().map(|g| g.entity),
            Some(lamp)
        );
        assert_eq!(release(w), 11200.);
        assert!(!w.resource::<Hands>().busy());
    }

    #[test]
    #[ignore = "reticle, loaded sofa, pillows and scroll wheel in the cottage"]
    fn check_context() {
        use bevy::ecs::system::RunSystemOnce;
        let (mut app, _) = crate::preview::loaded_offscreen();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1. / 30.),
        ));
        app.world_mut().spawn(crate::preview::window());
        for _ in 0..5 {
            app.update();
        }
        let w = app.world_mut();
        let ids = w
            .query::<(Entity, &Object)>()
            .iter(w)
            .map(|(e, o)| (o.0.clone(), e))
            .collect::<std::collections::HashMap<_, _>>();
        let sofa = ids["sofa"];
        let pillow = ids["pillow-rust"];
        let local = *w.get::<Transform>(pillow).unwrap();
        let other = ids["pillow-ivory"];
        let start = *w.get::<Transform>(sofa).unwrap();
        let ball = w.query_filtered::<Entity, With<Ball>>().single(w).unwrap();
        let on_seat = Vec3::new(0.35, 0.463 + ball::RADIUS, 0.13);
        *w.get_mut::<Transform>(ball).unwrap() =
            Transform::from_translation(start.transform_point(on_seat));
        *w.get_mut::<Ball>(ball).unwrap() = default();
        fn aim(w: &mut World, from: Vec2, target: Vec3) {
            let mut walk = w.resource_mut::<Walk>();
            walk.position = from;
            let d = target - walk.camera().translation;
            walk.yaw = (-d.x).atan2(-d.z);
            walk.pitch = d.y.atan2(d.xz().length());
        }
        let from = Vec2::new(0., 6.57);
        aim(w, from, start.translation + Vec3::Y * 0.49);
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyE);
        w.run_system_once(drag).unwrap();
        assert_eq!(w.resource::<Hands>().focus, Some(Action::Furniture));
        for _ in 0..10 {
            app.update();
        }
        let w = app.world_mut();
        assert_eq!(
            w.resource::<Hands>().held.as_ref().map(|g| g.entity),
            Some(sofa)
        );
        aim(w, from, start.translation + Vec3::new(0.22, 0.49, 0.));
        w.resource_mut::<AccumulatedMouseScroll>().delta.y = 1.;
        w.run_system_once(drag).unwrap();
        w.resource_mut::<AccumulatedMouseScroll>().delta.y = 0.;
        for _ in 0..13 {
            app.update();
        }
        let w = app.world_mut();
        w.resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyE);
        w.run_system_once(drag).unwrap();
        let end = *w.get::<Transform>(sofa).unwrap();
        assert!(
            start.translation.distance(end.translation) > 0.08
                && end.rotation.angle_between(start.rotation) > 0.05,
            "{start:?} -> {end:?}"
        );
        assert!(w.resource::<Walk>().rest.is_none() && !w.resource::<Hands>().busy());
        assert_eq!(*w.get::<Transform>(pillow).unwrap(), local);
        assert!(
            w.get::<Transform>(ball)
                .unwrap()
                .translation
                .distance(end.transform_point(on_seat))
                < 0.01
        );
        assert_eq!(w.get::<ChildOf>(other).unwrap().parent(), sofa);
        for (name, from) in [
            ("pillow-rust", from),
            ("pillow-ivory", from),
            ("bed-pillow-left", Vec2::new(-1.99, 7.1)),
            ("bed-pillow-right", Vec2::new(-3.92, 6.01)),
        ] {
            let w = app.world_mut();
            let id = ids[name];
            let t = w.get::<GlobalTransform>(id).unwrap().compute_transform();
            let center = t.translation + Vec3::Y * w.get::<Body>(id).unwrap().half().y;
            aim(w, from, center);
            w.resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::KeyE);
            w.run_system_once(drag).unwrap();
            let h = w.resource::<Hands>();
            assert_eq!(
                h.held.as_ref().map(|g| g.entity),
                Some(id),
                "{name} {:?}",
                h.focus
            );
            assert!(w.get::<ChildOf>(id).is_none());
            for _ in 0..2 {
                app.update();
            }
            let w = app.world_mut();
            let prev = w.get::<Transform>(id).unwrap().rotation;
            w.resource_mut::<AccumulatedMouseScroll>().delta.y = -1.;
            w.run_system_once(drag).unwrap();
            let turn = w.get::<Transform>(id).unwrap().rotation.angle_between(prev);
            assert!((turn.to_degrees() - 15.).abs() < 0.01, "{name} turn {turn}");
            w.resource_mut::<AccumulatedMouseScroll>().delta.y = 0.;
            w.resource_mut::<ButtonInput<KeyCode>>()
                .release(KeyCode::KeyE);
            w.run_system_once(drag).unwrap();
            assert!(!w.resource::<Hands>().busy());
            wait_for_rest(&mut app, id);
        }
    }

    fn wait_for_rest(app: &mut App, item: Entity) {
        for _ in 0..120 {
            if app.world().get::<Motion>(item).is_none() {
                return;
            }
            app.update();
        }
        panic!("item did not settle");
    }

    #[test]
    #[ignore = "real chair colliders and cursor dragging across the terrace threshold"]
    fn check_chairs() {
        use bevy::{ecs::system::RunSystemOnce, time::TimeUpdateStrategy};
        let (mut app, _) = crate::preview::loaded_offscreen();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1. / 30.),
        ));
        app.world_mut().spawn(crate::preview::window());
        for _ in 0..8 {
            app.update();
        }
        app.world_mut()
            .run_system_once(
                |bodies: Bodies, w: Res<Walk>, objects: Query<(Entity, &Object)>| {
                    let phone = objects.iter().find(|(_, o)| o.0 == "phone").unwrap().0;
                    let item = *bodies.get(phone).unwrap().1;
                    let mut count = 0;
                    for (id, b, t, parent) in &bodies {
                        if !b.surface
                            || !w.room.seats.iter().any(|s| {
                                s.id == id
                                    || (s.is_bench()
                                        && parent.is_some_and(|p| p.parent() == s.id)
                                        && b.size[2] > 1.5)
                            })
                        {
                            continue;
                        }
                        let at = t.translation() + Vec3::Y * b.size[1];
                        let ray = Ray3d::new(at + Vec3::Y, Dir3::NEG_Y);
                        let Some((pose, base)) = landing(
                            phone,
                            item,
                            Quat::IDENTITY,
                            ray,
                            Vec3::ZERO,
                            &bodies,
                            &w.room,
                        ) else {
                            panic!("no support at {at:?}")
                        };
                        assert_eq!(base, Some(id), "{at:?}");
                        assert!((pose.translation.y - at.y).abs() < 0.05);
                        count += 1;
                    }
                    assert_eq!(count, 6);
                },
            )
            .unwrap();
        for name in ["office-chair", "chair-a", "chair-b"] {
            let w = app.world_mut();
            let id = w
                .query::<(Entity, &Object)>()
                .iter(w)
                .find(|(_, o)| o.0 == name)
                .unwrap()
                .0;
            let original = *w.get::<Transform>(id).unwrap();
            *w.get_mut::<Transform>(id).unwrap() = Transform::from_xyz(0., 0., 0.1);
            w.resource_mut::<Hands>().enabled = true;
            let mut walk = w.resource_mut::<Walk>();
            walk.position = Vec2::new(0., 1.4);
            walk.yaw = 0.;
            walk.pitch = -0.71;
            for _ in 0..4 {
                app.update();
            }
            let w = app.world_mut();
            let mut keys = w.resource_mut::<ButtonInput<MouseButton>>();
            keys.press(MouseButton::Right);
            keys.press(MouseButton::Left);
            w.run_system_once(drag).unwrap();
            assert_eq!(
                w.resource::<Hands>().held.as_ref().map(|g| g.entity),
                Some(id),
                "{name}"
            );
            for _ in 0..92 {
                app.world_mut().resource_mut::<Walk>().position.y -= 0.037;
                app.update();
            }
            let w = app.world_mut();
            let z = w.get::<Transform>(id).unwrap().translation.z;
            assert!(z < -3.1, "{name} blocked at z={z}");
            w.resource_mut::<ButtonInput<MouseButton>>().release_all();
            w.resource_mut::<Hands>().enabled = false;
            app.update();
            let mut walk = app.world_mut().resource_mut::<Walk>();
            let Some(seat @ crate::seating::Action::Sit(_)) = walk.action() else {
                panic!("{name} cannot be used on deck");
            };
            walk.take_seat(seat);
            for _ in 0..36 {
                app.update();
            }
            let mut walk = app.world_mut().resource_mut::<Walk>();
            assert!(walk.on_deck() && walk.zoom == 0. && walk.rest.is_some());
            walk.seated_input(Vec2::ZERO, true);
            for _ in 0..52 {
                app.update();
            }
            let w = app.world_mut();
            let walk = w.resource::<Walk>();
            assert!(walk.rest.is_none() && walk.on_deck() && walk.room.clear(walk.position));
            *w.get_mut::<Transform>(id).unwrap() = original;
            app.update();
        }
    }

    #[test]
    #[ignore = "drive the actual cursor ray, light and ball on the GPU"]
    fn check_hands() {
        use bevy::ecs::system::RunSystemOnce;
        let (mut app, handle) = crate::preview::loaded_offscreen();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1. / 30.),
        ));
        let win = app.world_mut().spawn(crate::preview::window()).id();
        *app.world_mut().resource_mut::<Walk>() = Walk {
            // Stand between the loungers so the open lid does not hide the phone.
            position: Vec2::new(3.08, -0.04),
            yaw: std::f32::consts::FRAC_PI_2,
            pitch: -0.80,
            hud: false,
            ..default()
        };
        for _ in 0..18 {
            app.update();
        }
        fn pose(w: &mut World, id: &str) -> Transform {
            w.query::<(&Object, &GlobalTransform)>()
                .iter(w)
                .find(|(k, _)| k.0 == id)
                .unwrap()
                .1
                .compute_transform()
        }
        let w = app.world_mut();
        let phone = pose(w, "phone");
        let laptop = pose(w, "laptop");
        w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F2);
        w.run_system_once(toggle).unwrap();
        assert!(w.resource::<Hands>().enabled);
        let view = |w: &mut World, position: Vec3| {
            let (camera, t) = w
                .query_filtered::<(&Camera, &GlobalTransform), With<IsDefaultUiCamera>>()
                .single(w)
                .unwrap();
            let pt = camera.world_to_viewport(t, position).unwrap();
            w.get_mut::<Window>(win)
                .unwrap()
                .set_cursor_position(Some(pt));
        };
        view(w, phone.translation + Vec3::Y * 0.01);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        w.run_system_once(drag).unwrap();
        let target = w.resource::<Hands>().held.as_ref().unwrap().entity;
        assert_eq!(w.get::<Object>(target).unwrap().0, "phone");
        view(w, phone.translation + Vec3::new(0.09, 0.01, -0.05));
        w.write_message(bevy::input::mouse::MouseWheel {
            x: 0.,
            y: 1.,
            unit: MouseScrollUnit::Line,
            window: win,
            phase: bevy::input::touch::TouchPhase::Moved,
        });
        for _ in 0..26 {
            app.update();
        }
        let w = app.world_mut();
        let moved = pose(w, "phone");
        let angle = moved.rotation.angle_between(phone.rotation).to_degrees();
        assert!(
            (angle - 15.).abs() < 0.01,
            "phone rotated by {angle} degrees"
        );
        assert!(moved.translation.distance(phone.translation) > 0.06);
        assert_eq!(pose(w, "laptop"), laptop);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();
        let w = app.world_mut();
        assert!(w.resource::<Hands>().held.is_none());
        assert!(pose(w, "phone").rotation.angle_between(moved.rotation) < 0.001);
        view(w, laptop.translation + Vec3::Y * 0.08);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        w.run_system_once(drag).unwrap();
        let id = w.resource::<Hands>().held.as_ref().unwrap().entity;
        assert_eq!(w.get::<Object>(id).unwrap().0, "laptop");
        view(w, laptop.translation + Vec3::new(-0.15, 0.08, 0.08));
        for _ in 0..5 {
            app.update();
        }
        let w = app.world_mut();
        let shifted = pose(w, "laptop");
        assert!(shifted.translation.distance(laptop.translation) > 0.06);
        assert!(
            w.resource::<Walk>()
                .room
                .display
                .translation
                .distance(shifted.transform_point(Vec3::new(0., 0.137, -0.156)))
                < 1e-4
        );
        w.resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();

        // Move two actual pieces of furniture with the same cursor ray.
        for (id, position, yaw, pick, dx) in [
            (
                "chair-a",
                Vec2::new(3.17, 0.02),
                -0.62,
                Vec3::new(0., 0.86, -0.409),
                -0.20,
            ),
            (
                "workbench",
                Vec2::new(-1.48, 1.64),
                0.50,
                Vec3::new(0.65, 0.806, 0.3),
                0.16,
            ),
        ] {
            let w = app.world_mut();
            *w.resource_mut::<Walk>() = Walk {
                position,
                yaw,
                pitch: -0.62,
                hud: false,
                ..default()
            };
            for _ in 0..5 {
                app.update();
            }
            let w = app.world_mut();
            let initial = pose(w, id);
            let start = initial.translation;
            let grip = initial.transform_point(pick);
            let lamp = pose(w, "lamp").translation;
            view(w, grip);
            w.resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            w.run_system_once(drag).unwrap();
            let held = w.resource::<Hands>().held.as_ref().unwrap().entity;
            assert_eq!(w.get::<Object>(held).unwrap().0, id);
            view(w, grip + Vec3::X * dx);
            for _ in 0..22 {
                app.update();
            }
            let w = app.world_mut();
            let delta = pose(w, id).translation - start;
            assert!(delta.x * dx.signum() > 0.08, "{id} had delta {delta:?}");
            if id == "workbench" {
                assert!((pose(w, "lamp").translation - lamp).distance(delta) < 0.001);
                let monitor = pose(w, "monitor");
                let room = &w.resource::<Walk>().room;
                assert!(
                    room.targets
                        .iter()
                        .any(|t| t.pose.translation.distance(monitor.translation) < 0.001)
                );
                let screen = monitor.transform_point(Vec3::new(0., 0.396, 0.));
                assert!(room.desk.unwrap().monitor().distance(screen) < 0.001);
                assert!(
                    w.resource::<Walk>()
                        .room
                        .lamp
                        .distance(pose(w, "lamp").transform_point(Vec3::new(0., 0.692, -0.177)))
                        < 0.001
                );
            }
            w.resource_mut::<ButtonInput<MouseButton>>()
                .release(MouseButton::Left);
            app.update();
        }

        let frame = |app: &mut App, p: Vec2, yaw, pitch, name: &str| {
            *app.world_mut().resource_mut::<Walk>() = Walk {
                position: p,
                yaw,
                pitch,
                hud: false,
                wind: false,
                ..default()
            };
            for _ in 0..32 {
                app.update();
            }
            let im = crate::preview::snapshot(app, &handle)
                .try_into_dynamic()
                .unwrap()
                .into_rgb8();
            assert_eq!(im.dimensions(), crate::preview::SIZE.into());
            im.save(format!("target/preview/{name}.png")).unwrap();
        };
        // The small objects must intercept the ray before the tabletop.
        for key in [
            "planter",
            "vase-c",
            "notebook",
            "notebook-closed",
            "succulent",
            "books",
            "monitor",
            "keyboard",
            "mouse",
            "headset",
            "plant-2",
            "plant-5",
            "lantern-1",
            "lantern-3",
            "table-1",
        ] {
            let w = app.world_mut();
            let at = pose(w, key).translation;
            let ray = Ray3d::new(at + Vec3::Y * 1.25, Dir3::NEG_Y);
            let held = w
                .run_system_once(move |q: Bodies| pick(ray, &q, Entity::PLACEHOLDER, ball::HOME))
                .unwrap()
                .unwrap()
                .entity;
            assert_eq!(w.get::<Object>(held).unwrap().0, key);
        }
        let w = app.world_mut();
        let office = w
            .query::<(Entity, &Object)>()
            .iter(w)
            .find(|(_, id)| id.0 == "office-chair")
            .unwrap()
            .0;
        w.entity_mut(office).insert(
            Transform::from_xyz(-3.29, 0., 1.65).with_rotation(Quat::from_rotation_y(2.84)),
        );
        frame(&mut app, Vec2::new(-1.32, 2.1), 1.36, -0.49, "oak-chair");
        frame(
            &mut app,
            Vec2::new(0.89, -1.36),
            -2.68,
            -0.76,
            "table-props",
        );
        let w = app.world_mut();
        let table = pose(w, "table");
        let at = pose(w, "planter").translation + Vec3::Y * 0.16;
        view(w, at);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        w.run_system_once(drag).unwrap();
        let held = w.resource::<Hands>().held.as_ref().unwrap().entity;
        assert_eq!(w.get::<Object>(held).unwrap().0, "planter");
        view(w, Vec3::new(0.62, 0.16, 0.32));
        for _ in 0..14 {
            app.update();
        }
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();
        wait_for_rest(&mut app, held);
        let w = app.world_mut();
        assert_eq!(pose(w, "table"), table);
        let landed = pose(w, "planter").translation;
        assert!(landed.x < 1.1 && landed.y.abs() < 0.001, "pot {landed:?}");
        assert!(w.get::<ChildOf>(held).is_none());

        // Re-grab from the floor, walk to another table, and release.
        view(w, landed + Vec3::Y * 0.1);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        w.run_system_once(drag).unwrap();
        let grip = w.resource::<Hands>().held.as_ref().unwrap();
        assert_eq!(grip.entity, held);
        // Keep the grabbed point under the cursor, including the pot's near rim.
        let offset = grip.offset;
        let workbench = pose(w, "workbench");
        let target = workbench.translation + Vec3::new(0.98, 0.806, 0.412);
        *w.resource_mut::<Walk>() = Walk {
            position: Vec2::new(-1.36, 1.67),
            yaw: 0.35,
            pitch: -0.55,
            hud: false,
            ..default()
        };
        for _ in 0..4 {
            app.update();
        }
        view(app.world_mut(), target + offset);
        for _ in 0..18 {
            app.update();
        }
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();
        wait_for_rest(&mut app, held);
        let w = app.world_mut();
        let placed = pose(w, "planter").translation;
        let base = w
            .get::<ChildOf>(held)
            .unwrap_or_else(|| panic!("pot at {placed:?}, desk target {target:?}, grip {offset:?}"))
            .parent();
        assert_eq!(w.get::<Object>(base).unwrap().0, "workbench");
        assert_eq!(pose(w, "workbench"), workbench);
        assert!(
            placed.distance(target) < 0.01,
            "pot {placed:?} vs {target:?}"
        );
        frame(
            &mut app,
            ball::HOME.xz() + Vec2::new(1.23, 0.25),
            1.37,
            -0.76,
            "basketball",
        );
        let w = app.world_mut();
        let entity = w.query_filtered::<Entity, With<Ball>>().single(w).unwrap();
        view(w, ball::HOME);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        w.run_system_once(drag).unwrap();
        assert!(w.resource::<Hands>().holding_ball());
        view(w, ball::HOME + Vec3::new(0.20, 0.46, 0.12));
        assert!(w.get::<Window>(win).unwrap().cursor_position().is_some());
        for _ in 0..22 {
            app.update();
        }
        let w = app.world_mut();
        let picked = w.get::<Transform>(entity).unwrap().translation;
        assert!(picked.y > 1., "basketball {picked:?}");
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyG);
        w.run_system_once(drag).unwrap();
        assert!(!w.resource::<Hands>().holding_ball());
        assert!(w.get::<Ball>(entity).is_some());
        w.resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        w.resource_mut::<ButtonInput<KeyCode>>()
            .reset(KeyCode::KeyG);
        w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F2);
        w.run_system_once(toggle).unwrap();
        for _ in 0..18 {
            app.update();
        }
        let w = app.world_mut();
        assert_eq!(
            w.query_filtered::<Entity, With<Ball>>().single(w).unwrap(),
            entity
        );
        assert!(
            w.get::<Transform>(entity)
                .unwrap()
                .translation
                .distance(ball::HOME)
                > 0.1
        );
        assert!(w.resource::<Hands>().can_recall);
        let angle = w.resource::<Walk>().yaw;
        w.resource_mut::<Walk>().yaw += std::f32::consts::PI;
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyE);
        w.run_system_once(drag).unwrap();
        assert!(!w.resource::<Hands>().can_recall);
        assert!(
            w.get::<Transform>(entity)
                .unwrap()
                .translation
                .distance(ball::HOME)
                > 0.1
        );
        w.resource_mut::<ButtonInput<KeyCode>>()
            .reset(KeyCode::KeyE);
        w.resource_mut::<Walk>().yaw = angle;
        let desk = pose(w, "workbench");
        let planter = pose(w, "planter");
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyE);
        w.run_system_once(drag).unwrap();
        assert_eq!(*w.get::<Transform>(entity).unwrap(), ball::home_pose());
        assert!(!w.resource::<Hands>().can_recall);
        w.resource_mut::<ButtonInput<KeyCode>>()
            .reset(KeyCode::KeyE);
        for _ in 0..12 {
            app.update();
        }
        let w = app.world_mut();
        assert_eq!(pose(w, "workbench"), desk);
        assert_eq!(pose(w, "planter"), planter);
        assert_eq!(*w.get::<Transform>(entity).unwrap(), ball::home_pose());

        // Reproduce both releases by the desk lamp: once aiming over the
        // rear edge and once aiming directly at the clamp.
        w.resource_mut::<Hands>().enabled = true;
        w.entity_mut(held)
            .remove::<ChildOf>()
            .insert(Transform::from_xyz(0.75, 0., 1.26));
        let floor =
            Transform::from_xyz(-1.04, 0., -1.08).with_rotation(Quat::from_rotation_y(-0.65));
        let visitor = Vec2::new(desk.translation.x + 0.88, 1.25);
        for high in [true, false] {
            let w = app.world_mut();
            w.entity_mut(id).remove::<ChildOf>().insert(floor);
            *w.resource_mut::<Walk>() = Walk {
                position: visitor,
                yaw: 0.,
                pitch: -0.5,
                hud: false,
                ..default()
            };
            for _ in 0..5 {
                app.update();
            }
            let w = app.world_mut();
            view(w, floor.transform_point(Vec3::new(0.14, 0.035, 0.07)));
            w.resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            w.run_system_once(drag).unwrap();
            assert_eq!(
                w.resource::<Hands>().held.as_ref().map(|g| g.entity),
                Some(id)
            );
            view(
                w,
                desk.translation
                    + if high {
                        Vec3::new(0.95, 1.19, 0.)
                    } else {
                        Vec3::new(1.13, 0.806, 0.105)
                    },
            );
            for _ in 0..6 {
                app.update();
            }
            let w = app.world_mut();
            let preview = pose(w, "laptop").translation;
            assert!(preview.y > 0.81, "held at {preview:?}");
            w.resource_mut::<ButtonInput<MouseButton>>()
                .release(MouseButton::Left);
            app.update();
            let w = app.world_mut();
            assert_eq!(
                w.get::<ChildOf>(id)
                    .map(|p| &w.get::<Object>(p.parent()).unwrap().0[..]),
                Some("workbench"),
                "high={high}, preview {preview:?}"
            );
            assert!(pose(w, "laptop").translation.distance(preview) < 0.002);
            wait_for_rest(&mut app, id);
            let w = app.world_mut();
            let landed = pose(w, "laptop");
            assert!(landed.translation.xz().distance(preview.xz()) < 0.001);
            assert!(
                (landed.translation.y - 0.806).abs() < 0.001,
                "high={high}, held {preview:?}, laptop {landed:?}"
            );
            assert_eq!(pose(w, "workbench"), desk);
            assert!(
                w.resource::<Walk>()
                    .room
                    .desk_parts
                    .iter()
                    .all(|&(other, t)| !w.get::<Body>(id).unwrap().overlaps(landed, other, t))
            );
            println!(
                "desk high={high}, held {preview:?}, settled {:?}",
                landed.translation
            );
        }
        frame(&mut app, visitor, 0.15, -0.41, "laptop-on-desk");

        let w = app.world_mut();
        let before = pose(w, "laptop").translation;
        let desk_id = w.get::<ChildOf>(id).unwrap().parent();
        let delta = -0.09 * Vec3::X;
        // Nudge the table without shaking the computer off it.
        for _ in 0..30 {
            app.world_mut()
                .get_mut::<Transform>(desk_id)
                .unwrap()
                .translation += delta / 30.;
            app.update();
        }
        let w = app.world_mut();
        assert!(pose(w, "laptop").translation.distance(before + delta) < 0.001);

        // A second grab interrupts the descent. No gravity system may
        // continue writing the transform while the item is held.
        view(w, before + delta + Vec3::Y * 0.1);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        w.run_system_once(drag).unwrap();
        assert_eq!(w.resource::<Hands>().held.as_ref().unwrap().entity, id);
        view(w, Vec3::new(-1.72, 1.34, 0.0));
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();
        let w = app.world_mut();
        assert!(w.get::<Motion>(id).is_some());
        let falling = pose(w, "laptop").translation;
        view(w, falling + Vec3::Y * 0.1);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        w.run_system_once(drag).unwrap();
        assert_eq!(w.resource::<Hands>().held.as_ref().unwrap().entity, id);
        assert!(w.get::<Motion>(id).is_none());
        assert!(w.get::<ChildOf>(id).is_none());
    }
}
