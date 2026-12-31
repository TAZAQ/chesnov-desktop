//! Support contacts at rest move with their parent. Sample the velocity at
//! each point of contact, including the lever arm during a rotation.
use super::{Body, Mode, Motion, Object};
use bevy::prelude::*;
use std::collections::HashMap;

// A book may be returned or deleted while it supports another object.
// Detach the payload before Bevy recursively removes the visual children.
pub(crate) fn unload(commands: &mut Commands, base: Entity) {
    commands.queue(move |world: &mut World| {
        let Some(kids) = world.get::<Children>(base) else {
            return;
        };
        let props: Vec<_> = kids
            .iter()
            .filter(|&id| world.get::<Body>(id).is_some_and(|b| b.mode == Mode::Carry))
            .filter_map(|id| Some((id, world.get::<GlobalTransform>(id)?.compute_transform())))
            .collect();
        for (id, pose) in props {
            world
                .entity_mut(id)
                .remove::<ChildOf>()
                .insert((pose, Motion(Vec3::ZERO)));
        }
    });
}

#[derive(Default)]
pub(super) struct Contact {
    parent: Option<Entity>,
    velocity: Vec3,
}
impl Contact {
    fn slip(&mut self, parent: Entity, v: Vec3, dt: f32, b: Body, polished: bool) -> bool {
        let speed_change = (v - self.velocity).length();
        let same = self.parent == Some(parent);
        self.parent = Some(parent);
        self.velocity = v;
        // Coulomb friction and a lower tipping threshold for slender vases.
        let friction = if polished { 0.30_f32 } else { 0.46 };
        let threshold = friction.min(b.size[0].min(b.size[2]) / b.size[1]);
        same && speed_change > 0.012_f32.max(9.81 * threshold * dt)
    }
}

type Payloads<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static ChildOf,
        &'static Body,
        &'static Transform,
        &'static GlobalTransform,
        Option<&'static crate::library::Book>,
    ),
    (With<Object>, Without<Motion>),
>;

pub(super) fn inertia(
    mut commands: Commands,
    time: Res<Time>,
    walk: Res<crate::walk::Walk>,
    mut contacts: Local<HashMap<Entity, Contact>>,
    roots: Query<(&Transform, &GlobalTransform, &Body, Option<&ChildOf>), Without<Motion>>,
    items: Payloads,
) {
    let dt = time.delta_secs().clamp(0.001, 0.06);
    contacts.retain(|id, _| items.contains(*id));
    for (id, parent, b, local, global, book) in &items {
        if b.mode != Mode::Carry {
            continue;
        }
        let base = parent.parent();
        let Ok((_, _, surface, _)) = roots.get(base) else {
            continue;
        };
        // The desk clamp must be released by hand.
        if walk.room.clamp == Some(id) && walk.room.desk.is_some_and(|d| d.id == base) {
            continue;
        }
        let shape = walk.room.face(base, *surface);
        let mass = local.transform_point(walk.room.center_of_mass(id)).xz();
        if shape.surface && shape.overhang(mass).length() > 0.0005 {
            commands.entity(id).insert(Motion::default());
            continue;
        }
        let mut point = local.translation;
        let mut root = base;
        let (pose, old) = loop {
            let Ok((pose, old, body, up)) = roots.get(root) else {
                break (None, None);
            };
            if body.mode == Mode::Slide {
                break (Some(pose), Some(old));
            }
            let Some(up) = up.filter(|_| body.mode == Mode::Carry) else {
                break (None, None);
            };
            point = pose.transform_point(point);
            root = up.parent();
        };
        let (Some(pose), Some(old)) = (pose, old) else {
            continue;
        };
        let before = old.transform_point(point);
        let now = pose.transform_point(point);
        let v = ((now - before).with_y(0.) / dt).clamp_length_max(3.);
        let c = contacts.entry(id).or_default();
        let previous = c.velocity;
        if !c.slip(root, v, dt, *b, walk.room.polished == Some(root))
            || previous.length().max(v.length()) < 0.24
        {
            continue;
        }
        let mut at = global.compute_transform();
        let mut e = commands.entity(id);
        if let Some(book) = book.filter(|book| book.shelved) {
            // Tip the row onto successive leaves without embedding them in one another.
            let (loose, shape, height) = book.spilled();
            at.translation.y += height;
            e.insert((loose, shape));
        }
        e.remove::<ChildOf>().insert((at, Motion(previous)));
    }
}

#[test]
fn slowly_carried_loads_stick_but_a_reversal_breaks_contact() {
    let mut c = Contact::default();
    let b = Body::fixed([0.11, 0.36, 0.11]);
    for i in 0..24 {
        assert!(!c.slip(
            Entity::PLACEHOLDER,
            Vec3::X * (i as f32 * 0.02),
            1. / 60.,
            b,
            false
        ));
    }
    assert!(c.slip(Entity::PLACEHOLDER, Vec3::NEG_X * 0.42, 1. / 60., b, false));
}
#[test]
fn cabinet_acceleration_can_displace_a_pot_at_each_frame_rate() {
    let pot = Body::fixed([0.27, 0.43, 0.27]);
    for hz in [30, 60, 144] {
        let mut c = Contact::default();
        let dt = 1. / hz as f32;
        let mut slipped = false;
        for i in 0..hz {
            let v = Vec3::X * (i as f32 * dt * 500. / 132.).min(8. / 132_f32.sqrt());
            slipped |= c.slip(Entity::PLACEHOLDER, v, dt, pot, true) && v.length() > 0.24;
        }
        assert!(slipped, "{hz} Hz");
    }
}
