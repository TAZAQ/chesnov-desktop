use bevy::prelude::*;

pub fn heater(eye: Transform, stones: Vec3) -> bool {
    let delta = stones - eye.translation;
    delta.length() < 1.95 && eye.forward().dot(delta.normalize_or_zero()) > 0.91
}
