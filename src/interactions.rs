mod banya;
mod kitchen;
mod lamp;

pub const RULES: crate::RoomRules = crate::RoomRules {
    lamp: lamp::RULES,
    kitchen_door: kitchen::door,
    heater: banya::heater,
};
