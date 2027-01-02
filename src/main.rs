#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod interactions;
use chesnov_desktop::{LampRules, RoomRules};

fn main() -> bevy::app::AppExit {
    chesnov_desktop::run(interactions::RULES)
}
