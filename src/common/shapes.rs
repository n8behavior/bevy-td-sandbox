//! Placeholder silhouettes: one shape for each tower and enemy type, and a
//! circle for projectiles, so types read apart at a glance.
//!
//! Each [`Shape`] is a white-on-transparent mask, drawn in code at startup
//! into [`ShapeImages`]. Inserting a `Shape` on an entity sets its
//! `Sprite.image` to that mask, and the sprite's color tints it. So every
//! system that writes `Sprite.color` (tier, damage, rubble, the placement
//! tint, flashes, death particles) keeps working, and the shape carries the
//! type.
//!
//! Tower and enemy blueprints declare their shape (`TowerBlueprint::shape`,
//! `EnemyBlueprint::shape`); no two types share one. Shapes face +X, the
//! forward direction of [`rotate_toward`](super::math::rotate_toward).

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// A placeholder silhouette, shown by the `Sprite` of the same entity.
///
/// Insert it together with the `Sprite`, or after it: an insert of a whole
/// new `Sprite` replaces the image, so insert the `Shape` again with it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    /// ScrapGun.
    Square,
    /// TarPit: the hole says "passable".
    Ring,
    /// Explosive: a blast.
    Plus,
    /// Railgun: a long barrel that turns to aim.
    Pill,
    /// Magnet: the usual magnet icon, open at the top.
    Horseshoe,
    /// Chain Lightning: a spark.
    Diamond,
    /// Mortar: a squat tube seen from above.
    Hexagon,
    /// Shambler, and every projectile.
    Circle,
    /// Runner: a notched triangle that points where it runs.
    Arrowhead,
    /// Brute: a wedge pushing forward.
    Triangle,
    /// Boss: unique and spiky.
    Star,
    /// Raider: a claw, open forward, where it walks to the tower it hunts.
    Crescent,
}

/// Inner radius of [`Shape::Ring`] (the outer radius is 0.5).
const RING_INNER: f32 = 0.3;
/// Half-width of each arm of [`Shape::Plus`].
const PLUS_ARM: f32 = 0.27;
/// Radius of the round ends of [`Shape::Pill`], so half its width.
const PILL_RADIUS: f32 = 0.27;
/// Inner radius of [`Shape::Horseshoe`]: the half-width of its gap.
const HORSESHOE_INNER: f32 = 0.2;
/// Inner radius of [`Shape::Star`], between its points.
const STAR_INNER: f32 = 0.22;
/// [`Shape::Hexagon`]: the distance from the center to each side, for a
/// hexagon whose corners are 0.5 from the center.
const HEXAGON_APOTHEM: f32 = 0.433;
/// [`Shape::Crescent`]: the center and the radius of the disc cut out of
/// its front.
const CRESCENT_CUT: Vec2 = Vec2::new(0.3, 0.0);
const CRESCENT_CUT_RADIUS: f32 = 0.38;

/// [`Shape::Arrowhead`]: the tip, a back corner, the notch, the other back
/// corner.
const ARROWHEAD: [Vec2; 4] = [
    Vec2::new(0.5, 0.0),
    Vec2::new(-0.5, 0.42),
    Vec2::new(-0.2, 0.0),
    Vec2::new(-0.5, -0.42),
];
/// [`Shape::Triangle`]: the tip and the two back corners.
const TRIANGLE: [Vec2; 3] = [
    Vec2::new(0.5, 0.0),
    Vec2::new(-0.5, 0.5),
    Vec2::new(-0.5, -0.5),
];

/// Side of a shape image, in pixels. Its smaller mip levels follow.
const IMAGE_SIZE: u32 = 64;
/// Samples along each side of a pixel when a mask is drawn (4 × 4).
const SUPERSAMPLES: u32 = 4;

impl Shape {
    /// Every shape, each once.
    pub const ALL: [Shape; 12] = [
        Shape::Square,
        Shape::Ring,
        Shape::Plus,
        Shape::Pill,
        Shape::Horseshoe,
        Shape::Diamond,
        Shape::Hexagon,
        Shape::Circle,
        Shape::Arrowhead,
        Shape::Triangle,
        Shape::Star,
        Shape::Crescent,
    ];

    /// Whether the point `p` of the unit square is inside the shape. The
    /// square is centered on the shape: `x` and `y` run from -0.5 to 0.5,
    /// with +X forward and +Y up.
    pub fn contains(self, p: Vec2) -> bool {
        let a = p.abs();
        if a.max_element() > 0.5 {
            return false;
        }
        let r = p.length();
        match self {
            Shape::Square => true,
            Shape::Ring => (RING_INNER..=0.5).contains(&r),
            Shape::Plus => a.min_element() <= PLUS_ARM,
            Shape::Pill => {
                Vec2::new((a.x - (0.5 - PILL_RADIUS)).max(0.0), a.y).length() <= PILL_RADIUS
            }
            Shape::Horseshoe => {
                // A half ring below the center, and two straight legs above.
                let leg = if p.y > 0.0 { a.x } else { r };
                (HORSESHOE_INNER..=0.5).contains(&leg)
            }
            Shape::Diamond => a.x + a.y <= 0.5,
            // Flat sides facing ±X, and the other four facing ±60° from them.
            Shape::Hexagon => a.x <= HEXAGON_APOTHEM && a.x * 0.5 + a.y * 0.866 <= HEXAGON_APOTHEM,
            Shape::Circle => r <= 0.5,
            Shape::Arrowhead => in_polygon(p, &ARROWHEAD),
            Shape::Triangle => in_polygon(p, &TRIANGLE),
            Shape::Star => in_polygon(p, &star()),
            Shape::Crescent => r <= 0.5 && p.distance(CRESCENT_CUT) > CRESCENT_CUT_RADIUS,
        }
    }

    /// The shape's coverage of each pixel of a `size` × `size` mask, row by
    /// row from the top: 0.0 outside, 1.0 inside, and the fraction covered
    /// on an edge.
    pub fn mask(self, size: u32) -> Vec<f32> {
        let samples = size * SUPERSAMPLES;
        let mut mask = vec![0.0; (size * size) as usize];
        for sy in 0..samples {
            for sx in 0..samples {
                let p = Vec2::new(
                    (sx as f32 + 0.5) / samples as f32 - 0.5,
                    0.5 - (sy as f32 + 0.5) / samples as f32,
                );
                if self.contains(p) {
                    let pixel = sy / SUPERSAMPLES * size + sx / SUPERSAMPLES;
                    mask[pixel as usize] += 1.0 / (SUPERSAMPLES * SUPERSAMPLES) as f32;
                }
            }
        }
        mask
    }
}

/// The 10 corners of [`Shape::Star`]: 5 points, the first one forward.
fn star() -> [Vec2; 10] {
    std::array::from_fn(|i| {
        let radius = if i % 2 == 0 { 0.5 } else { STAR_INNER };
        Vec2::from_angle(i as f32 * std::f32::consts::PI / 5.0) * radius
    })
}

/// Whether `p` is inside the polygon with these corners (even-odd rule).
fn in_polygon(p: Vec2, corners: &[Vec2]) -> bool {
    let mut inside = false;
    let mut j = corners.len() - 1;
    for i in 0..corners.len() {
        let (a, b) = (corners[i], corners[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// The image of a shape: white, with the mask as alpha, and every mip
/// level drawn from the shape itself. Linear filtering and the mip levels
/// keep its edges smooth when it turns or the camera zooms; the app's
/// default sampler is nearest.
fn shape_image(shape: Shape) -> Image {
    let levels = IMAGE_SIZE.ilog2() + 1;
    let mut data = Vec::new();
    for level in 0..levels {
        for coverage in shape.mask(IMAGE_SIZE >> level) {
            data.extend([255, 255, 255, (coverage * 255.0).round() as u8]);
        }
    }
    let mut image = Image::new_uninit(
        Extent3d {
            width: IMAGE_SIZE,
            height: IMAGE_SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::linear();
    image
}

/// The image of each [`Shape`], built at startup.
#[derive(Resource)]
pub struct ShapeImages(HashMap<Shape, Handle<Image>>);

impl ShapeImages {
    /// The image of `shape`: for a `Sprite`, or a UI `ImageNode` icon.
    pub fn get(&self, shape: Shape) -> Handle<Image> {
        self.0[&shape].clone()
    }
}

impl FromWorld for ShapeImages {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        Self(
            Shape::ALL
                .into_iter()
                .map(|shape| (shape, images.add(shape_image(shape))))
                .collect(),
        )
    }
}

/// When a `Shape` is inserted on an entity with a `Sprite`, show the
/// shape's image.
fn show_shape(
    insert: On<Insert<Shape>>,
    mut sprites: Query<(&Shape, &mut Sprite)>,
    images: Res<ShapeImages>,
) {
    if let Ok((shape, mut sprite)) = sprites.get_mut(insert.entity) {
        sprite.image = images.get(*shape);
    }
}

/// Builds [`ShapeImages`], and shows the shape of each entity that gets a
/// [`Shape`]. Add it after `ImagePlugin` (in `DefaultPlugins`): it needs
/// `Assets<Image>`.
pub struct ShapesPlugin;

impl Plugin for ShapesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShapeImages>().add_observer(show_shape);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy::components::EnemyRegistry;
    use crate::test_helpers::{enemy_app, spawn_tower, tower_app};
    use crate::tower::components::{TargetingMode, TowerRegistry};

    /// Side of the masks the tests compare.
    const TEST_SIZE: u32 = 32;

    /// How far the targeting letter of a tower reaches from its center, in
    /// the unit square of its shape: about 6 × 7 px of the 10 px font, on an
    /// 18 px tower. The tower turns under the upright letter, so the shape
    /// needs a solid disc there.
    const LETTER_RADIUS: f32 = 0.26;

    /// A grid of points within `radius` of the center.
    fn disc(radius: f32) -> impl Iterator<Item = Vec2> {
        let steps = 40;
        (0..=steps)
            .flat_map(move |i| (0..=steps).map(move |j| Vec2::new(i as f32, j as f32)))
            .map(move |ij| ij / steps as f32 * 2.0 * radius - Vec2::splat(radius))
            .filter(move |p| p.length() <= radius)
    }

    #[test]
    fn all_lists_each_shape_once() {
        for (i, a) in Shape::ALL.iter().enumerate() {
            for b in &Shape::ALL[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn each_mask_differs_from_every_other() {
        let masks: Vec<_> = Shape::ALL.map(|s| (s, s.mask(TEST_SIZE))).into();
        for (i, (a, mask_a)) in masks.iter().enumerate() {
            for (b, mask_b) in &masks[i + 1..] {
                let differ = mask_a
                    .iter()
                    .zip(mask_b)
                    .filter(|(x, y)| (*x - *y).abs() > 0.5)
                    .count();
                let share = differ as f32 / mask_a.len() as f32;
                assert!(
                    share >= 0.05,
                    "{a:?} and {b:?} differ in only {:.1}% of their pixels",
                    share * 100.0
                );
            }
        }
    }

    #[test]
    fn each_mask_is_drawn_and_fits_its_square() {
        for shape in Shape::ALL {
            let mask = shape.mask(TEST_SIZE);
            let area = mask.iter().sum::<f32>() / mask.len() as f32;
            assert!(
                (0.2..=1.0).contains(&area),
                "{shape:?} covers {area} of its square"
            );
            assert!(mask.iter().all(|c| (0.0..=1.0 + 1e-4).contains(c)));
            assert!(!shape.contains(Vec2::new(0.51, 0.0)));
            assert!(!shape.contains(Vec2::new(0.0, -0.51)));
        }
    }

    #[test]
    fn ring_and_horseshoe_have_an_empty_center() {
        for shape in [Shape::Ring, Shape::Horseshoe] {
            assert!(
                disc(0.15).all(|p| !shape.contains(p)),
                "{shape:?} has a filled center"
            );
        }
    }

    #[test]
    fn horseshoe_is_open_at_the_top_and_closed_below() {
        assert!(!Shape::Horseshoe.contains(Vec2::new(0.0, 0.4)));
        assert!(Shape::Horseshoe.contains(Vec2::new(0.0, -0.4)));
        assert!(Shape::Ring.contains(Vec2::new(0.0, 0.4)));
    }

    #[test]
    fn each_tower_with_a_targeting_letter_covers_it() {
        let mut app = tower_app();
        let towers: Vec<_> = app
            .world()
            .resource::<TowerRegistry>()
            .blueprints
            .iter()
            .map(|b| (b.name, b.shape))
            .collect();
        let mut with_letter = 0;
        for (name, shape) in towers {
            let tower = spawn_tower(&mut app, name);
            if app.world().get::<TargetingMode>(tower).is_some() {
                with_letter += 1;
                assert!(
                    disc(LETTER_RADIUS).all(|p| shape.contains(p)),
                    "{name}'s {shape:?} does not cover its letter"
                );
            }
        }
        assert_eq!(with_letter, 5, "five towers have a targeting letter");
    }

    #[test]
    fn no_two_tower_or_enemy_types_share_a_shape() {
        let towers = tower_app();
        let enemies = enemy_app();
        let tower_shapes = towers
            .world()
            .resource::<TowerRegistry>()
            .blueprints
            .iter()
            .map(|b| (b.name, b.shape));
        let enemy_shapes = enemies
            .world()
            .resource::<EnemyRegistry>()
            .blueprints
            .iter()
            .map(|b| (b.name, b.shape));
        let types: Vec<_> = tower_shapes.chain(enemy_shapes).collect();
        assert_eq!(types.len(), 7 + 5, "7 towers and 5 enemies: {types:?}");

        let mut owners = HashMap::new();
        for (name, shape) in types {
            if let Some(other) = owners.insert(shape, name) {
                panic!("{other} and {name} share the {shape:?}");
            }
        }
    }

    #[test]
    fn pointed_shapes_point_forward() {
        for shape in [Shape::Arrowhead, Shape::Triangle, Shape::Star] {
            assert!(shape.contains(Vec2::new(0.45, 0.0)), "{shape:?}");
            assert!(!shape.contains(Vec2::new(0.45, 0.2)), "{shape:?}");
        }
        // The notch: the arrowhead is open at the back center, the wedge is not.
        assert!(!Shape::Arrowhead.contains(Vec2::new(-0.4, 0.0)));
        assert!(Shape::Triangle.contains(Vec2::new(-0.4, 0.0)));
    }

    #[test]
    fn crescent_is_open_forward() {
        assert!(Shape::Crescent.contains(Vec2::new(-0.4, 0.0)), "its back");
        assert!(!Shape::Crescent.contains(Vec2::new(0.4, 0.0)), "its mouth");
        assert!(!Shape::Crescent.contains(Vec2::ZERO), "its mouth");
        for horn in [Vec2::new(0.2, 0.4), Vec2::new(0.2, -0.4)] {
            assert!(Shape::Crescent.contains(horn), "a horn at {horn}");
        }
    }

    #[test]
    fn pill_is_long_along_its_aim() {
        assert!(Shape::Pill.contains(Vec2::new(0.45, 0.0)));
        assert!(!Shape::Pill.contains(Vec2::new(0.0, 0.45)));
    }

    #[test]
    fn image_has_every_mip_level_of_the_mask() {
        let image = shape_image(Shape::Circle);
        let levels = image.texture_descriptor.mip_level_count;
        assert_eq!(levels, 7, "64, 32, 16, 8, 4, 2 and 1 pixels");
        let pixels: u32 = (0..levels).map(|l| (IMAGE_SIZE >> l).pow(2)).sum();
        let data = image.data.as_ref().unwrap();
        assert_eq!(data.len(), pixels as usize * 4);
        // The center pixel is opaque white, the corner pixel transparent.
        let center = ((IMAGE_SIZE / 2 * IMAGE_SIZE + IMAGE_SIZE / 2) * 4) as usize;
        assert_eq!(&data[center..center + 4], &[255, 255, 255, 255]);
        assert_eq!(&data[0..4], &[255, 255, 255, 0]);
        assert_eq!(image.sampler, ImageSampler::linear());
    }
}
