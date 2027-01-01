//! Offline site plan. Only the game evaluates the player footprint.
use super::BAKED;
use crate::{garden, walk::RADIUS};
use bevy::prelude::*;
use std::io::Write;
use std::process::{Command, Stdio};

#[test]
#[ignore = "cargo plan writes an interactive site plan without starting the renderer"]
fn site_plan() {
    // The elevated pavilion overlaps the beach grid. Its rails close that
    // overlap, but seats, furniture and door leaves don't define the perimeter.
    let pavilion = &BAKED.0["forest-pavilion"];
    let rails: Vec<_> = pavilion
        .boards()
        .filter(|(b, _)| !b.surface && b.half().max_element() > 0.9)
        .map(|(b, local)| (b, pavilion.pose() * local))
        .collect();
    assert_eq!(rails.len(), 3);

    // One byte per centimetre at cell centres. X runs left, Z runs up.
    let mut mask = Vec::with_capacity(3500 * 4000);
    for j in 0..4000 {
        for i in 0..3500 {
            let p = vec2(
                14.1 - (i as f32 + 0.5) * 0.01,
                13.7 - (j as f32 + 0.5) * 0.01,
            );
            let cell = if !garden::clear(p, RADIUS) {
                0
            } else if garden::upper_clear(p, RADIUS) {
                2
            } else if (p - garden::GAZEBO).abs().max_element() < 2.
                && rails.iter().any(|(b, at)| b.blocks(*at, p, RADIUS))
            {
                3
            } else if garden::shelter(p) {
                2
            } else {
                1
            };
            mask.push(cell);
        }
    }
    let mut child = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args(["-B", "scripts/plan.py"])
        .stdin(Stdio::piped())
        .spawn()
        .expect("install Python with NumPy and Pillow to run cargo plan");
    let sent = child.stdin.take().unwrap().write_all(&mask);
    let status = child.wait().unwrap();
    assert!(status.success(), "plan.py failed with {status}");
    sent.unwrap();
}
