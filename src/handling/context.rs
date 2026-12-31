//! Resolve one target under the reticle. The prompt, press and release
//! share this decision, even with the legacy mouse tool enabled.
use super::{Bodies, Grip, Hands, Object, Walk};
use bevy::prelude::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Action {
    Door,
    Steam,
    Picture,
    Read,
    Add,
    Light,
    Laptop,
    Furniture,
    Work,
    Leave,
    Recall,
    Move,
}

#[derive(Default)]
pub(super) struct Gesture {
    pending: Option<(Action, Entity, f32)>,
}

impl Gesture {
    // A hold never generates a second action when the key is released.
    pub(super) fn poll(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        dt: f32,
        action: Option<Action>,
        secondary: Option<Entity>,
    ) -> Option<Action> {
        let start = keys.just_pressed(KeyCode::KeyE);
        let down = keys.pressed(KeyCode::KeyE);
        if start {
            self.pending = None;
            let action = action?;
            if !down || action == Action::Move || secondary.is_none() {
                return Some(action);
            }
            self.pending = Some((action, secondary?, 0.));
            return None;
        }
        let (first, target, elapsed) = self.pending.take()?;
        if action != Some(first) || secondary != Some(target) {
            return None;
        }
        if !down {
            return keys.just_released(KeyCode::KeyE).then_some(first);
        }
        if elapsed + dt >= 0.23 {
            return Some(if first == Action::Leave {
                Action::Work
            } else {
                Action::Move
            });
        }
        self.pending = Some((first, target, elapsed + dt));
        None
    }
}

impl Hands {
    pub(super) fn resolve(
        &self,
        walk: &Walk,
        hit: Option<&Grip>,
        objects: &Query<&Object>,
        bodies: &Bodies,
        books: &Query<&crate::library::Book>,
    ) -> Option<Action> {
        use Action::*;
        if walk.opening.is_some() || self.busy() {
            return None;
        }
        if walk.rest.is_some() {
            return Some(Leave);
        }
        if walk.inspecting {
            return Some(Laptop);
        }
        if walk.focus > 0. {
            return None;
        }
        if self.can_recall {
            return Some(Recall);
        }
        if let Some(grip) = hit {
            let id = grip.entity;
            if books.contains(id) {
                return Some(Read);
            }
            let name = objects.get(id).map(|o| o.0.as_str()).unwrap_or_default();
            if name == "lamp" {
                return Some(Light);
            }
            if name == "laptop" && walk.can_read_screen() {
                return Some(Laptop);
            }
            if name == "cabinet"
                && let Ok((_, body, pose, _)) = bodies.get(id)
                && crate::library::nearby(walk, pose.transform_point(crate::library::row(body)))
            {
                return Some(Add);
            }
            if matches!(name, "monitor" | "workbench") && walk.can_work_standing() {
                return Some(Work);
            }
            if walk.room.seats.iter().any(|s| s.id == id) && walk.action().is_some() {
                return Some(Furniture);
            }
            return Some(Move);
        }
        if crate::home::frame(walk).is_some() {
            return Some(Picture);
        }
        if crate::sauna::aimed(walk) {
            return Some(Steam);
        }
        if walk.action().is_some() {
            return Some(Furniture);
        }
        if walk.can_reach_lamp() {
            return Some(Light);
        }
        if crate::home::near(walk).is_some() {
            return Some(Door);
        }
        if walk.can_work_standing() {
            return Some(Work);
        }
        walk.can_read_screen().then_some(Laptop)
    }

    pub(crate) fn prompt(&self, walk: &Walk) -> Option<&'static str> {
        use Action::*;
        if self.holding_ball() {
            return Some(if self.keyboard {
                "G   Бросить    ·    Отпусти E, чтобы уронить мяч"
            } else {
                "G   Бросить    ·    Отпусти ЛКМ, чтобы уронить мяч"
            });
        }
        if self.busy() {
            if self.book.is_some() {
                return None;
            }
            return Some(if self.keyboard {
                "Отпусти E, чтобы поставить    ·    Колесо   Повернуть"
            } else {
                "Отпусти ЛКМ, чтобы поставить    ·    Колесо   Повернуть"
            });
        }
        Some(match self.focus? {
            Furniture | Leave | Work => return walk.furniture_hint(),
            Recall => "E   Вернуть мяч на стойку",
            Steam if walk.steam > 0. => "Парная    ·    Камни прогреваются",
            Steam => "E   Поддать пару",
            Light if walk.lit => "E   Выключить лампу    ·    Удерживай E, чтобы перенести",
            Light => "E   Включить лампу    ·    Удерживай E, чтобы перенести",
            Laptop if walk.inspecting => "E   Отойти от ноутбука",
            Laptop => "E   Рассмотреть ноутбук    ·    Удерживай E, чтобы перенести",
            Add => "E   Добавить книгу    ·    Удерживай E, чтобы передвинуть комод",
            Move => "Удерживай E, чтобы переместить    ·    Колесо   Повернуть",
            Picture | Read | Door => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tap_and_hold_are_exclusive_and_cannot_switch_targets() {
        let mut g = Gesture::default();
        let mut k = ButtonInput::default();
        let chair = Some(Entity::PLACEHOLDER);
        let use_chair = Some(Action::Furniture);
        for duration in [0.1, 0.3] {
            k.press(KeyCode::KeyE);
            assert_eq!(g.poll(&k, 0.01, use_chair, chair), None);
            k.clear();
            assert_eq!(
                g.poll(&k, duration, use_chair, chair),
                (duration > 0.23).then_some(Action::Move)
            );
            k.release(KeyCode::KeyE);
            assert_eq!(
                g.poll(&k, 0.01, use_chair, chair),
                (duration < 0.23).then_some(Action::Furniture)
            );
            k.clear();
        }
        k.press(KeyCode::KeyE);
        g.poll(&k, 0.01, use_chair, chair);
        k.clear();
        k.release(KeyCode::KeyE);
        assert_eq!(g.poll(&k, 0.1, Some(Action::Door), None), None);
    }
}
