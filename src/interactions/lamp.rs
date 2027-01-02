use crate::LampRules;

pub const RULES: LampRules = LampRules {
    held: |seconds| seconds >= 0.23,
    reachable: |indoors, eye, position| {
        let to_lamp = position - eye.translation;
        indoors && to_lamp.length() <= 2.25 && eye.forward().dot(to_lamp.normalize()) > 0.955
    },
    toggle: |lit| !lit,
    intensity: |lit| if lit { 11200. } else { 0. },
};
