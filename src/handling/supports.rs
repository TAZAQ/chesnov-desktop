//! A resting load follows its support, including during sudden turns.
//! Only a real loss of balance or a direct interaction can dislodge it.
use super::{Body, Mode, Motion, Object};
use bevy::prelude::*;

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

type Payloads<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static ChildOf, &'static Body, &'static Transform),
    (With<Object>, Without<Motion>),
>;

pub(super) fn balance(
    mut commands: Commands,
    walk: Res<crate::walk::Walk>,
    roots: Query<&Body, Without<Motion>>,
    items: Payloads,
) {
    for (id, parent, b, local) in &items {
        let base = parent.parent();
        let Ok(surface) = roots.get(base) else {
            continue;
        };
        if b.mode != Mode::Carry
            || !surface.surface
            || walk.room.clamp == Some(id) && walk.room.desk.is_some_and(|d| d.id == base)
        {
            continue;
        }
        // Both the contact patch and the combined centre of mass are local.
        // Translating the furniture cannot change the result.
        let shape = walk.room.face(base, *surface);
        let mass = local.transform_point(walk.room.center_of_mass(id)).xz();
        if shape.overhang(mass).length() > 0.0005 {
            commands.entity(id).insert(Motion::default());
        }
    }
}
