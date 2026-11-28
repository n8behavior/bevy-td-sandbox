use bevy::prelude::*;

/// Triggered when the pile grows. `cells` are the cells it took, so a tower
/// on one of them can be sold.
#[derive(Event)]
pub struct PileGrew {
    pub cells: Vec<UVec3>,
}
