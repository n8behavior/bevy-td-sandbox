//! Spending scrap from the pile, which is also the wallet (#69).
//!
//! A Classic run is lost when a wave ends with an empty pile
//! (`wave::systems::on_wave_complete`). So while a Classic wave runs, a
//! purchase must leave [`WAVE_RESERVE`] scrap in the pile: spending alone
//! never loses the run, only enemies can empty the pile. Building and
//! Endless keep no reserve.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::states::{GameMode, PlayPhase};

use super::resources::PileScrap;

/// Scrap a purchase must leave in the pile while a Classic wave runs.
const WAVE_RESERVE: u32 = 1;

/// The scrap a purchase must leave in the pile in `mode` and `phase`.
fn reserve(mode: GameMode, phase: Option<&PlayPhase>) -> u32 {
    if mode == GameMode::Classic && phase == Some(&PlayPhase::Defending) {
        WAVE_RESERVE
    } else {
        0
    }
}

/// What a purchase may spend from the pile now. Each purchase (placement,
/// upgrade, repair) asks it before it spends, and each cost display asks it
/// before it colors a cost, so a refused purchase also looks unaffordable.
#[derive(SystemParam)]
pub struct Spending<'w> {
    mode: Res<'w, GameMode>,
    phase: Option<Res<'w, State<PlayPhase>>>,
}

impl Spending<'_> {
    /// The scrap a purchase may spend from `pile` now.
    pub fn spendable(&self, pile: &PileScrap) -> u32 {
        let phase = self.phase.as_deref().map(State::get);
        pile.amount.saturating_sub(reserve(*self.mode, phase))
    }

    /// Whether a purchase of `cost` may be paid from `pile` now.
    pub fn can_afford(&self, pile: &PileScrap, cost: u32) -> bool {
        cost <= self.spendable(pile)
    }

    /// Whether the mode or the phase changed since the system last ran, so
    /// the spendable scrap may differ for the same pile.
    pub fn is_changed(&self) -> bool {
        self.mode.is_changed() || self.phase.as_ref().is_some_and(|phase| phase.is_changed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_wave_keeps_the_last_scrap() {
        assert_eq!(
            reserve(GameMode::Classic, Some(&PlayPhase::Defending)),
            WAVE_RESERVE
        );
    }

    #[test]
    fn building_endless_and_menus_keep_no_reserve() {
        assert_eq!(reserve(GameMode::Classic, Some(&PlayPhase::Building)), 0);
        assert_eq!(reserve(GameMode::Classic, None), 0);
        assert_eq!(reserve(GameMode::Endless, Some(&PlayPhase::Defending)), 0);
        assert_eq!(reserve(GameMode::Endless, Some(&PlayPhase::Building)), 0);
    }
}
