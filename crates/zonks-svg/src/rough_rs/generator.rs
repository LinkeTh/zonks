use crate::rough_rs::core::{Config, Drawable, FillStyle, OpSet, OpSetType, Options, ResolvedOptions, ShapeType};
use crate::rough_rs::geometry::Point;
use crate::rough_rs::math::RngHelper;
use crate::rough_rs::renderer;

/// Public rough.js-style shape generator.
#[derive(Debug, Clone)]
pub struct Generator {
    default_options: ResolvedOptions,
}

impl Generator {
    pub fn new(config: Config) -> Self {
        let default_options = config.options.as_ref().map(ResolvedOptions::from_options).unwrap_or_default();
        Self { default_options }
    }

    pub fn resolve_options(&self, options: Option<&Options>) -> ResolvedOptions {
        options
            .map(|options| self.default_options.clone().merge(options))
            .unwrap_or_else(|| self.default_options.clone())
    }

    pub fn line(&self, x1: f64, y1: f64, x2: f64, y2: f64, options: Option<Options>) -> Drawable {
        let resolved = self.resolve_options(options.as_ref());
        self.drawable(
            ShapeType::Line,
            vec![renderer::line(x1, y1, x2, y2, &resolved, &mut RngHelper::new(resolved.seed))],
            resolved,
        )
    }

    pub fn rectangle(&self, x: f64, y: f64, width: f64, height: f64, options: Option<Options>) -> Drawable {
        let resolved = self.resolve_options(options.as_ref());
        let mut sets = Vec::new();
        let mut rng = RngHelper::new(resolved.seed);
        let outline = renderer::rectangle_with_rng(x, y, width, height, &resolved, &mut rng);
        if resolved.fill.is_some() {
            let points = vec![[x, y], [x + width, y], [x + width, y + height], [x, y + height]];
            sets.push(renderer::pattern_fill_polygons(&[points], &resolved, &mut rng));
        }
        if resolved.stroke != "none" {
            sets.push(outline);
        }
        self.drawable(ShapeType::Rectangle, sets, resolved)
    }

    pub fn ellipse(&self, x: f64, y: f64, width: f64, height: f64, options: Option<Options>) -> Drawable {
        let resolved = self.resolve_options(options.as_ref());
        let mut sets = Vec::new();
        let mut rng = RngHelper::new(resolved.seed);
        let ellipse_params = renderer::generate_ellipse_params(width, height, &resolved, &mut rng);
        let ellipse = renderer::ellipse_with_params(x, y, &resolved, ellipse_params, &mut rng);
        if resolved.fill.is_some() {
            if resolved.fill_style == FillStyle::Solid {
                let mut shape = renderer::ellipse_with_params(x, y, &resolved, ellipse_params, &mut rng).opset;
                shape.set_type = OpSetType::FillPath;
                sets.push(shape);
            } else {
                sets.push(renderer::pattern_fill_polygons(
                    std::slice::from_ref(&ellipse.estimated_points),
                    &resolved,
                    &mut rng,
                ));
            }
        }
        if resolved.stroke != "none" {
            sets.push(ellipse.opset);
        }
        self.drawable(ShapeType::Ellipse, sets, resolved)
    }

    pub fn circle(&self, x: f64, y: f64, diameter: f64, options: Option<Options>) -> Drawable {
        let mut drawable = self.ellipse(x, y, diameter, diameter, options);
        drawable.shape = ShapeType::Circle;
        drawable
    }

    pub fn polygon(&self, points: &[Point], options: Option<Options>) -> Drawable {
        let resolved = self.resolve_options(options.as_ref());
        let mut rng = RngHelper::new(resolved.seed);
        let outline = renderer::linear_path_with_rng(points, true, &resolved, &mut rng);
        let mut sets = Vec::new();
        if resolved.fill.is_some() {
            sets.push(renderer::pattern_fill_polygons(&[points.to_vec()], &resolved, &mut rng));
        }
        if resolved.stroke != "none" {
            sets.push(outline);
        }
        self.drawable(ShapeType::Polygon, sets, resolved)
    }

    pub fn path(&self, d: &str, options: Option<Options>) -> Drawable {
        let resolved = self.resolve_options(options.as_ref());
        let mut sets = Vec::new();
        if d.is_empty() {
            return self.drawable(ShapeType::Path, sets, resolved);
        }

        let path = normalize_path_input(d);
        let mut rng = RngHelper::new(resolved.seed);
        let shape = renderer::svg_path_with_rng(&path, &resolved, &mut rng);
        let simplified = resolved.simplification.is_some_and(|simplification| simplification < 1.0);
        let distance = if simplified {
            4.0 - 4.0 * resolved.simplification.unwrap_or(1.0)
        } else {
            (1.0 + resolved.roughness) / 2.0
        };
        let has_fill = path_fills(resolved.fill.as_deref());
        // zonks: only fills, simplified strokes and the emptiness test
        // of a path without drawn segments read the flattened points.
        let path_sets = if has_fill || simplified || shape.ops.is_empty() {
            renderer::points_on_path(&path, 1.0, Some(distance))
        } else {
            Vec::new()
        };
        if shape.ops.is_empty() && path_sets.is_empty() {
            return self.drawable(ShapeType::Path, sets, resolved);
        }
        let has_stroke = resolved.stroke != "none";

        if has_fill {
            if resolved.fill_style == crate::rough_rs::core::FillStyle::Solid {
                if path_sets.len() == 1 {
                    let mut fill_options = resolved.clone();
                    fill_options.disable_multi_stroke = true;
                    fill_options.roughness = if resolved.roughness != 0.0 {
                        resolved.roughness + resolved.fill_shape_roughness_gain
                    } else {
                        0.0
                    };
                    let fill_shape = renderer::svg_path_with_rng(&path, &fill_options, &mut rng);
                    sets.push(crate::rough_rs::core::OpSet::new(
                        crate::rough_rs::core::OpSetType::FillPath,
                        merged_shape(fill_shape.ops),
                    ));
                } else {
                    sets.push(renderer::solid_fill_polygon(&path_sets, &resolved, &mut rng));
                }
            } else {
                sets.push(renderer::pattern_fill_polygons(&path_sets, &resolved, &mut rng));
            }
        }

        if has_stroke {
            if simplified {
                for set in path_sets {
                    sets.push(renderer::linear_path_with_rng(&set, false, &resolved, &mut rng));
                }
            } else {
                sets.push(shape);
            }
        }

        self.drawable(ShapeType::Path, sets, resolved)
    }

    fn drawable(&self, shape: ShapeType, sets: Vec<OpSet>, options: ResolvedOptions) -> Drawable {
        Drawable { shape, options, sets }
    }
}

/// zonks: [`renderer::normalized_within`] for the path data
/// [`Generator::path`] draws.
pub(crate) fn path_within(d: &str, bound: f64) -> bool {
    renderer::normalized_within(&normalize_path_input(d), bound)
}

/// Whether [`Generator::path`] fills (and so flattens) with `fill`.
pub(crate) fn path_fills(fill: Option<&str>) -> bool {
    fill.is_some_and(|fill| fill != "transparent" && fill != "none")
}

/// zonks: [`renderer::flattens_within`] for the path data
/// [`Generator::path`] draws.
pub(crate) fn path_flattens_within(d: &str, limit: usize) -> bool {
    renderer::flattens_within(&normalize_path_input(d), 1.0, limit)
}

fn normalize_path_input(d: &str) -> String {
    d.replace('\n', " ").replace("- ", "-").replace("  ", " ")
}

fn merged_shape(input: Vec<crate::rough_rs::core::Op>) -> Vec<crate::rough_rs::core::Op> {
    input
        .into_iter()
        .enumerate()
        .filter_map(|(index, op)| {
            if index == 0 || op.op != crate::rough_rs::core::OpType::Move {
                Some(op)
            } else {
                None
            }
        })
        .collect()
}

impl Default for Generator {
    fn default() -> Self {
        Self::new(Config::default())
    }
}
