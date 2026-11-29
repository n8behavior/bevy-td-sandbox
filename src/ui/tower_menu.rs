use crate::common::shapes::{Shape, ShapeImages};
use crate::enemy::components::{Enemy, EnemyRegistry};
use crate::pile::resources::PileScrap;
use crate::pile::spending::Spending;
use crate::states::{GameMode, GameState, PlayPhase};
use crate::tower::components::{TargetingMode, TowerRegistry};
use crate::tower::placement::SelectedTower;
use crate::ui::CAN_QUIT;
use crate::ui::hud::{HudPanel, HudState};
use crate::wave::resources::WaveManager;
use bevy::prelude::*;

/// The color of a panel's title line.
pub(crate) const LABEL_COLOR: Color = Color::srgb(0.95, 0.85, 0.5);
const HINT_COLOR: Color = Color::srgb(0.7, 0.65, 0.5);
/// The color of a panel's plain lines.
pub(crate) const STAT_COLOR: Color = Color::srgb(0.6, 0.6, 0.55);
/// The red of a cost that a purchase can't pay now, in the palette and the
/// upgrade panel.
pub const UNAFFORDABLE_COLOR: Color = Color::srgb(0.9, 0.3, 0.3);

/// Side of a type's shape icon, in the palette and the wave preview.
const ICON_PX: f32 = 12.0;

/// Index into the tower palette, stored on each tower-selection button.
#[derive(Component)]
pub struct TowerPaletteIndex(pub usize);

/// The cost text of the palette entry at this index, shown in
/// [`UNAFFORDABLE_COLOR`] while a placement can't pay it.
#[derive(Component)]
pub struct PaletteCost(pub usize);

/// Marker for the wave preview panel (right side of screen).
#[derive(Component)]
pub struct WavePreviewPanel;

/// Marker for the tower palette panel (bottom left).
#[derive(Component)]
pub struct TowerPalette;

/// Where a UI panel is anchored on screen.
pub enum PanelAnchor {
    BottomLeft,
    BottomRight,
    /// Below the top HUD bar.
    TopLeft,
    /// Below the top HUD bar.
    TopRight,
}

/// Pixel offset below the top HUD bar (`hud::setup_hud` height = 40).
pub const TOP_HUD_HEIGHT_PX: f32 = 40.0;

/// Builds the common component bundle for an anchored UI panel.
pub fn panel_node(anchor: PanelAnchor) -> (Node, BackgroundColor, DespawnOnExit<GameState>) {
    let mut node = Node {
        position_type: PositionType::Absolute,
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(4.0),
        padding: UiRect::all(Val::Px(10.0)),
        ..default()
    };
    match anchor {
        PanelAnchor::BottomLeft => {
            node.bottom = Val::Px(10.0);
            node.left = Val::Px(10.0);
        }
        PanelAnchor::BottomRight => {
            node.bottom = Val::Px(10.0);
            node.right = Val::Px(10.0);
        }
        PanelAnchor::TopLeft => {
            node.top = Val::Px(TOP_HUD_HEIGHT_PX + 10.0);
            node.left = Val::Px(10.0);
        }
        PanelAnchor::TopRight => {
            node.top = Val::Px(TOP_HUD_HEIGHT_PX + 10.0);
            node.right = Val::Px(10.0);
        }
    }
    (
        node,
        BackgroundColor(Color::srgba(0.12, 0.1, 0.08, 0.85)),
        DespawnOnExit(GameState::Playing),
    )
}

/// A type's shape as a UI icon, tinted with its `ui_color`, so the palette
/// and the wave preview are the legend of the shapes on the field.
fn shape_icon(images: &ShapeImages, shape: Shape, color: Color) -> impl Bundle {
    (
        ImageNode::new(images.get(shape)).with_color(color),
        Node {
            width: Val::Px(ICON_PX),
            height: Val::Px(ICON_PX),
            ..default()
        },
    )
}

/// A panel row: a shape icon, then its text.
fn icon_row() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: Val::Px(6.0),
        ..default()
    }
}

pub fn setup_tower_palette(
    mut commands: Commands,
    registry: Res<TowerRegistry>,
    game_mode: Res<GameMode>,
    shapes: Res<ShapeImages>,
) {
    commands
        .spawn((panel_node(PanelAnchor::BottomLeft), HudPanel, TowerPalette))
        .with_children(|parent| {
            parent.spawn((
                Text::new(format!("TOWERS (1-{})", registry.blueprints.len())),
                TextColor(LABEL_COLOR),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
            ));

            for (i, blueprint) in registry.blueprints.iter().enumerate() {
                let special = if blueprint.special_label.is_empty() {
                    String::new()
                } else {
                    format!("  {}", blueprint.special_label)
                };

                parent
                    .spawn((
                        Node {
                            padding: UiRect::new(
                                Val::Px(4.0),
                                Val::Px(4.0),
                                Val::Px(2.0),
                                Val::Px(2.0),
                            ),
                            ..icon_row()
                        },
                        TowerPaletteIndex(i),
                    ))
                    .with_children(|btn| {
                        btn.spawn(shape_icon(&shapes, blueprint.shape, blueprint.ui_color));
                        let font = TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        };
                        btn.spawn((
                            Text::new(format!("{}: {}  ", i + 1, blueprint.name)),
                            TextColor(blueprint.ui_color),
                            font.clone(),
                        ))
                        .with_children(|text| {
                            text.spawn((
                                TextSpan::new(format_palette_cost(blueprint.cost)),
                                PaletteCost(i),
                                TextColor(blueprint.ui_color),
                                font.clone(),
                            ));
                            if !special.is_empty() {
                                text.spawn((
                                    TextSpan::new(special),
                                    TextColor(blueprint.ui_color),
                                    font,
                                ));
                            }
                        });
                    });
            }

            parent.spawn((
                Text::new(format_targeting_legend()),
                TextColor(HINT_COLOR),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
            ));

            parent.spawn((
                Text::new(format_palette_hints(*game_mode, CAN_QUIT)),
                TextColor(HINT_COLOR),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
            ));
        });

    // Wave preview panel (top-right, content adapts per phase).
    // Anchored below the top HUD bar; doesn't overlap with the upgrade panel
    // anchored bottom-right.
    commands.spawn((
        panel_node(PanelAnchor::TopRight),
        Visibility::Hidden,
        HudPanel,
        WavePreviewPanel,
    ));
}

/// Rewrites the cost text of each palette button from the registry. Runs
/// when the registry changes, as when a reload of a tower's `stats.ron`
/// changes its cost.
pub fn refresh_tower_palette(
    registry: Res<TowerRegistry>,
    mut costs: Query<(&PaletteCost, &mut TextSpan)>,
) {
    for (cost, mut span) in &mut costs {
        if let Some(blueprint) = registry.blueprints.get(cost.0) {
            span.0 = format_palette_cost(blueprint.cost);
        }
    }
}

pub fn highlight_selected_tower(
    selected: Res<SelectedTower>,
    mut buttons: Query<(&TowerPaletteIndex, &mut BackgroundColor)>,
) {
    for (btn, mut bg) in &mut buttons {
        if selected.index == Some(btn.0) {
            *bg = BackgroundColor(Color::srgba(0.5, 0.45, 0.2, 0.6));
        } else {
            *bg = BackgroundColor(Color::NONE);
        }
    }
}

/// Show each palette cost in [`UNAFFORDABLE_COLOR`] while a placement can't
/// pay it, and in the tower's color otherwise.
pub fn tint_palette_costs(
    registry: Res<TowerRegistry>,
    pile_scrap: Res<PileScrap>,
    spending: Spending,
    mut costs: Query<(&PaletteCost, &mut TextColor)>,
) {
    for (cost, mut color) in &mut costs {
        let Some(blueprint) = registry.blueprints.get(cost.0) else {
            continue;
        };
        let target = if spending.can_afford(&pile_scrap, blueprint.cost) {
            blueprint.ui_color
        } else {
            UNAFFORDABLE_COLOR
        };
        color.set_if_neq(TextColor(target));
    }
}

// ---------------------------------------------------------------------------
// Pure formatting helpers (testable without ECS)
// ---------------------------------------------------------------------------

/// Formats the cost of a palette button, for example "125$".
pub(crate) fn format_palette_cost(cost: u32) -> String {
    format!("{cost}$")
}

/// Formats the targeting mode legend for the tower palette.
///
/// Uses [`TargetingMode::label()`] so the legend stays in sync with the
/// single-letter codes shown on tower sprites.
pub(crate) fn format_targeting_legend() -> String {
    format!(
        "\nTARGETING\n{}: Closest    {}: High HP\n{}: Low HP     {}: Furthest",
        TargetingMode::Closest.label(),
        TargetingMode::HighestHp.label(),
        TargetingMode::LowestHp.label(),
        TargetingMode::FurthestAlongPath.label(),
    )
}

/// Formats the key hints at the foot of the tower palette.
///
/// Only Classic starts its waves by hand, and the quit key is named only
/// when quitting exists.
pub(crate) fn format_palette_hints(game_mode: GameMode, can_quit: bool) -> String {
    let mut hints = String::new();
    if game_mode == GameMode::Classic {
        hints.push_str("\nENTER: Start Wave");
    }
    hints.push_str("\nTab: Toggle HUD\nESC: Deselect");
    if can_quit {
        hints.push_str("\nESC ESC: Quit");
    }
    hints
}

/// Formats the condensed enemy status shown during the Defending phase.
pub(crate) fn format_defend_status(alive: usize, queued: usize) -> String {
    format!("Enemies: {alive} alive, {queued} queued")
}

pub fn update_wave_preview(
    mut commands: Commands,
    game_mode: Res<GameMode>,
    wave_mgr: Option<Res<WaveManager>>,
    phase: Option<Res<State<PlayPhase>>>,
    hud_state: Res<HudState>,
    enemies: Query<(), With<Enemy>>,
    registry: Res<EnemyRegistry>,
    shapes: Res<ShapeImages>,
    mut panel_query: Query<(Entity, &mut Visibility), With<WavePreviewPanel>>,
) {
    let Ok((panel_entity, mut vis)) = panel_query.single_mut() else {
        return;
    };

    // Respect HUD toggle.
    if !hud_state.is_visible() {
        return;
    }

    // No wave preview in Endless mode.
    if *game_mode == GameMode::Endless {
        *vis = Visibility::Hidden;
        return;
    }

    let Some(wave_mgr) = wave_mgr else {
        *vis = Visibility::Hidden;
        return;
    };

    let is_building = phase.is_some_and(|p| *p.get() == PlayPhase::Building);

    *vis = Visibility::Inherited;

    // Clear old children and rebuild
    commands.entity(panel_entity).despawn_related::<Children>();

    let wave_idx = wave_mgr.current_wave as usize;

    if !is_building {
        // Defending phase: show condensed enemy status.
        let alive = enemies.iter().count();
        let queued = wave_mgr.spawn_queue.len();
        commands.entity(panel_entity).with_children(|parent| {
            parent.spawn((
                Text::new(format!(
                    "== WAVE {}/{} ==",
                    wave_idx + 1,
                    wave_mgr.waves.len()
                )),
                TextColor(LABEL_COLOR),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
            ));
            parent.spawn((
                Text::new(format_defend_status(alive, queued)),
                TextColor(STAT_COLOR),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
            ));
        });
        return;
    }

    if wave_idx >= wave_mgr.waves.len() {
        commands.entity(panel_entity).with_children(|parent| {
            parent.spawn((
                Text::new("ALL WAVES COMPLETE!"),
                TextColor(LABEL_COLOR),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
            ));
        });
        return;
    }

    let wave = &wave_mgr.waves[wave_idx];

    commands.entity(panel_entity).with_children(|parent| {
        parent.spawn((
            Text::new(format!(
                "== NEXT WAVE ({}/{}) ==",
                wave_idx + 1,
                wave_mgr.waves.len()
            )),
            TextColor(LABEL_COLOR),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
        ));

        for we in &wave.enemies {
            // Look up presentation metadata from the registry; fall back
            // to a neutral label, with no icon, if a blueprint isn't
            // registered yet.
            let blueprint = registry.lookup(we.enemy_blueprint);
            let (color, label) = match blueprint {
                Some(bp) => (bp.ui_color, bp.name),
                None => (STAT_COLOR, we.enemy_blueprint),
            };

            parent.spawn(icon_row()).with_children(|row| {
                if let Some(bp) = blueprint {
                    row.spawn(shape_icon(&shapes, bp.shape, color));
                }
                row.spawn((
                    Text::new(format!("{:>2}x {label}", we.count)),
                    TextColor(color),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                ));
            });
        }

        parent.spawn((
            Text::new(format!("\nSpawn interval: {:.1}s", wave.spawn_interval)),
            TextColor(STAT_COLOR),
            TextFont {
                font_size: FontSize::Px(11.0),
                ..default()
            },
        ));

        parent.spawn((
            Text::new("[ENTER to start]"),
            TextColor(HINT_COLOR),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
        ));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targeting_legend_contains_all_modes() {
        let legend = format_targeting_legend();
        for mode in TargetingMode::ALL {
            assert!(
                legend.contains(mode.label()),
                "legend missing label for {:?}",
                mode,
            );
        }
        assert!(legend.contains("Closest"));
        assert!(legend.contains("High HP"));
        assert!(legend.contains("Low HP"));
        assert!(legend.contains("Furthest"));
    }

    #[test]
    fn palette_hints_name_quit_only_when_quitting_exists() {
        for mode in [GameMode::Classic, GameMode::Endless] {
            for can_quit in [true, false] {
                let hints = format_palette_hints(mode, can_quit);
                assert_eq!(
                    hints.contains("Quit"),
                    can_quit,
                    "{mode:?}, can_quit = {can_quit}: {hints:?}",
                );
                assert!(hints.contains("Tab: Toggle HUD"));
                assert!(hints.contains("ESC: Deselect"));
            }
        }
    }

    #[test]
    fn palette_hints_offer_start_wave_only_in_classic() {
        for can_quit in [true, false] {
            assert!(
                format_palette_hints(GameMode::Classic, can_quit).contains("ENTER: Start Wave")
            );
            assert!(!format_palette_hints(GameMode::Endless, can_quit).contains("ENTER"));
        }
    }

    #[test]
    fn defend_status_formats_counts() {
        assert_eq!(format_defend_status(5, 3), "Enemies: 5 alive, 3 queued");
        assert_eq!(format_defend_status(0, 0), "Enemies: 0 alive, 0 queued");
    }
}
