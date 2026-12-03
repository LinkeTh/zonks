use super::*;

/// [`draw_weighted`] at `fillWeight` 1.5.
fn draw(shape: Shape<'_>, paint: &Paint) -> Result<Drawable> {
    draw_weighted(shape, paint, 1.5)
}

/// Checks the cases of a Rough.js 4.6.6 capture (a slice, captured once).
fn check_capture(capture: &str) -> (usize, usize) {
    use serde_json::Value;
    let capture: Value = serde_json::from_str(capture).unwrap();
    let mut count = 0;
    let mut scalars = 0;
    let mut inexact = 0;
    for case in capture["cases"].as_array().unwrap() {
        if case["options"]["roughness"] == 0 {
            continue;
        }
        let expected = &case["expected"];
        let args = &case["args"];
        let value = |i: usize| args[i].as_f64().unwrap();
        let polygon: Vec<[f64; 2]> = if case["shape"] == "polygon" {
            serde_json::from_value(args[0].clone()).unwrap()
        } else {
            vec![]
        };
        let shape = match case["shape"].as_str().unwrap() {
            "line" => Shape::Line([value(0), value(1), value(2), value(3)]),
            "rectangle" => Shape::Rectangle([value(0), value(1), value(2), value(3)]),
            "ellipse" => Shape::Ellipse([value(0), value(1), value(2), value(3)]),
            "circle" => Shape::Circle([value(0), value(1), value(2)]),
            "polygon" => Shape::Polygon(&polygon),
            "path" => Shape::Path(args[0].as_str().unwrap()),
            _ => panic!(),
        };
        // rough.js's options, its defaults where unset.
        let o = &case["options"];
        let number = |key: &str, default: f64| o.get(key).map_or(default, |v| v.as_f64().unwrap());
        let dash = |key: &str| o.get(key).map(|v| serde_json::from_value::<Vec<f64>>(v.clone()).unwrap());
        let paint = Paint {
            seed: o["seed"].as_u64().unwrap() as u32,
            roughness: number("roughness", 1.0),
            fill: o.get("fill").map_or("", |v| v.as_str().unwrap()).into(),
            fill_style: match o.get("fillStyle").map_or("hachure", |v| v.as_str().unwrap()) {
                "hachure" => FillStyle::Hachure,
                "solid" => FillStyle::Solid,
                "cross-hatch" => FillStyle::CrossHatch,
                _ => panic!(),
            },
            stroke: o.get("stroke").map_or("#000", |v| v.as_str().unwrap()).into(),
            width: number("strokeWidth", 1.0),
            stroke_line_dash: dash("strokeLineDash"),
            fill_line_dash: dash("fillLineDash"),
            hachure_angle: number("hachureAngle", -41.0),
            hachure_gap: number("hachureGap", -1.0),
        };
        let fill_weight = number("fillWeight", -1.0);
        let actual = draw_weighted(shape, &paint, fill_weight).unwrap_or_else(|e| panic!("{}: {e}", case["name"]));
        assert_eq!(actual.sets.len(), expected["sets"].as_array().unwrap().len());
        for (set, e) in actual.sets.iter().zip(expected["sets"].as_array().unwrap()) {
            assert_eq!(
                match set.set_type {
                    OpSetType::Path => "path",
                    OpSetType::FillPath => "fillPath",
                    OpSetType::FillSketch => "fillSketch",
                },
                e["type"]
            );
            assert_eq!(set.ops.len(), e["ops"].as_array().unwrap().len());
            for (op, e) in set.ops.iter().zip(e["ops"].as_array().unwrap()) {
                assert_eq!(
                    match op.op {
                        OpType::Move => "move",
                        OpType::LineTo => "lineTo",
                        OpType::BCurveTo => "bcurveTo",
                    },
                    e["op"]
                );
                assert_eq!(op.data.len(), e["data"].as_array().unwrap().len());
                for (a, b) in op.data.iter().zip(e["data"].as_array().unwrap()) {
                    // serde_json's default float parsing may miss the last bit.
                    let b = b.as_f64().unwrap();
                    assert!((a - b).abs() <= 1e-12 * b.abs().max(1.0), "{} operation: {a} != {b}", case["name"]);
                    scalars += 1;
                }
            }
        }
        // The path data as rough.js writes it (`toPaths`), its numbers
        // `written` to two decimals: its text, except that a number may
        // differ in its last bits (`libm` against V8's transcendental
        // functions in ellipses), which may move it by a hundredth.
        let expected_paths = expected["paths"].as_array().unwrap();
        assert_eq!(paths(&actual).len(), expected_paths.len());
        // The bounds measured from the operations are those of the text.
        for (b, d) in path_bounds(&actual, &svg_paths(&actual)).into_iter().zip(paths(&actual)) {
            assert_eq!(b.unwrap(), crate::path::path(&d).unwrap(), "{} path bounds", case["name"]);
        }
        for (d, e) in paths(&actual).iter().zip(expected_paths) {
            let e = e["d"].as_str().unwrap();
            let tokens = |d: &str| d.split([' ', ',']).map(str::to_owned).collect::<Vec<_>>();
            let (a, b) = (tokens(d), tokens(e));
            assert_eq!(a.len(), b.len(), "{} path data differs", case["name"]);
            for (a, b) in a.iter().zip(&b) {
                let command = |t: &str| t.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>();
                assert_eq!(command(a), command(b), "{} path data differs: {a} != {b}", case["name"]);
                if b.is_empty() {
                    assert!(a.is_empty(), "{} path data differs: {a} != {b}", case["name"]);
                    continue;
                }
                let strip = |t: &str| t.trim_start_matches(['M', 'L', 'C']).parse::<f64>().unwrap();
                let (x, y) = (strip(a), written(strip(b)));
                let mut text = String::new();
                zonks_num::number::push_finite(&mut text, y);
                if a.trim_start_matches(['M', 'L', 'C']) == text {
                    continue;
                }
                assert!(
                    (x - y).abs() <= 0.01 + 1e-9 && matches!(case["shape"].as_str(), Some("ellipse" | "circle")),
                    "{} path data differs: {a} != {b}",
                    case["name"]
                );
                inexact += 1;
            }
        }
        let actual = format!("<svg xmlns=\"http://www.w3.org/2000/svg\">{}</svg>", svg(&actual));
        let expected = format!("<svg xmlns=\"http://www.w3.org/2000/svg\">{}</svg>", expected["svg"].as_str().unwrap());
        // Path data has already been checked above with the floating-point tolerance.
        let expected = roxmltree::Document::parse(&expected).unwrap();
        let actual = roxmltree::Document::parse(&actual).unwrap();
        let elements = |doc: &roxmltree::Document| {
            doc.descendants()
                .filter(|n| n.is_element())
                .map(|n| {
                    let attrs: std::collections::BTreeMap<_, _> = n
                        .attributes()
                        .filter(|a| a.name() != "d")
                        .map(|a| (a.name().to_owned(), a.value().to_owned()))
                        .collect();
                    (n.tag_name().name().to_owned(), attrs)
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(elements(&actual), elements(&expected), "{}", case["name"]);
        count += 1;
    }
    eprintln!("{count} cases, {inexact} numbers off in their last bits");
    (count, scalars)
}
#[test]
fn sketch_scope_rejects_unseeded_zero_roughness_and_invalid_paths() {
    let mut paint = Paint {
        seed: 1,
        roughness: 0.7,
        fill: "none".into(),
        fill_style: FillStyle::Hachure,
        stroke: "#333".into(),
        width: 1.3,
        stroke_line_dash: Some(vec![0.0, 0.0]),
        fill_line_dash: Some(vec![0.0, 0.0]),
        hachure_angle: -41.0,
        hachure_gap: 1.5,
    };
    for source in ["", "M 0,0 garbage", "M 1e100,0 L 1,1", "M0,0 L NaN,1"] {
        assert!(draw(Shape::Path(source), &paint).is_err());
    }
    paint.seed = 0;
    assert!(draw(Shape::Line([0., 0., 10., 20.]), &paint).is_err());
    paint.seed = 1;
    paint.roughness = 0.;
    assert!(draw(Shape::Ellipse([0., 0., 44., 92.]), &paint).is_err());
}

#[test]
fn independently_captured_seeded_sketch_primitives() {
    let (count, scalars) = check_capture(include_str!("../../fixtures/rough-primitives.json"));
    assert_eq!(count, 9);
    assert!(scalars > 1000, "{scalars}");
}
#[test]
fn independently_captured_sketch_fill_options() {
    assert_eq!(check_capture(include_str!("../../fixtures/rough-fill-options.json")).0, 13);
}
#[test]
fn sketch_bounds_admit_large_shapes_and_refuse_beyond() {
    let mut paint = Paint {
        seed: 1,
        roughness: 0.7,
        fill: String::new(),
        fill_style: FillStyle::Hachure,
        stroke: "#333".into(),
        width: 1.3,
        stroke_line_dash: Some(vec![0.0, 0.0]),
        fill_line_dash: Some(vec![0.0, 0.0]),
        hachure_angle: -41.0,
        hachure_gap: 1.5,
    };
    let path = |d: &str, paint: &Paint| draw(Shape::Path(d), paint);
    assert!(path("M-1000000,0 L1000000,1000000 Z", &paint).is_ok());
    assert!(path("M-1000000.001,0 L1,1", &paint).is_err());
    assert!(draw(Shape::Line([0., 0., 0., 1e6]), &paint).is_ok());
    assert!(draw(Shape::Line([0., 0., 0., 1.000_001e6]), &paint).is_err());
    // Stroke widths only set attributes: 0 and wide ones draw the same
    // operations; widths past the coordinate bound or negative are refused.
    let circle = |paint: &Paint| draw(Shape::Circle([0., 0., 40.]), paint);
    let ops = |paint: &Paint| circle(paint).map(|d| format!("{:?}", d.sets));
    let reference = ops(&paint).unwrap();
    for width in [0.0, 200.0, MAX_COORDINATE] {
        let wide = Paint { width, ..paint.clone() };
        assert_eq!(ops(&wide).unwrap(), reference, "width {width}");
    }
    for width in [-1.0, MAX_COORDINATE * 2.0, f64::NAN] {
        let bad = Paint { width, ..paint.clone() };
        assert!(circle(&bad).is_err(), "width {width}");
    }
    // At width 0 rough.js's default hachure gap (four widths) is under 2 px.
    let gap_default = Paint {
        width: 0.0,
        fill: "#fff".into(),
        hachure_gap: -1.0,
        ..paint.clone()
    };
    assert!(circle(&gap_default).is_err());
    let commands = |n: usize| format!("M0 0{}", " L1 1".repeat(n - 1));
    assert!(path(&commands(MAX_PATH_COMMANDS), &paint).is_ok());
    assert!(path(&commands(MAX_PATH_COMMANDS + 1), &paint).is_err());
    let padded = |n: usize| format!("M0 0 L1 1{}", " ".repeat(n - 9));
    assert!(path(&padded(MAX_PATH_LEN), &paint).is_ok());
    assert!(path(&padded(MAX_PATH_LEN + 1), &paint).is_err());
    assert!(stroke_path(&padded(MAX_PATH_LEN), 1, 0.7).is_ok());
    assert!(stroke_path(&padded(MAX_PATH_LEN + 1), 1, 0.7).is_err());
    // The geometry roughjs flattens is bounded too: relative moves, arcs
    // after their radius correction, degenerate arc radii, edge strokes.
    let escaped = format!("M0 0L1 0L1 1Z{}l1 0l0 1z", "m0 1e6".repeat(500));
    for d in [
        escaped.as_str(),
        "M0 0 A1000000 0.000001 0 0 1 0 1000000",
        "M0 0 A1000000 1e-200 0 0 1 0 1000000",
    ] {
        assert!(path(d, &paint).is_err(), "{d}");
    }
    assert!(stroke_path("M1e100 0 C1e100 0 1e100 0 1e100 0", 1, 0.7).is_err());
    assert!(stroke_path("M0 0 C0 1e40 1e40 1e40 1e40 0", 1, 0.7).is_err());
    assert!(stroke_path("M0 0 C0 1e6 1e6 1e6 1e6 0", 1, 0.7).is_ok());
    // Flattening large curves stays linear in their points.
    let arcs: String = (0..200)
        .map(|i| format!(" A500000 500000 0 1 1 {} 0", if i % 2 == 0 { 1e6 } else { 0.0 }))
        .collect();
    assert!(path(&format!("M0 0{arcs}"), &paint).is_ok());
    // Hachure fills: a tall subgraph fits, a fill beyond `MAX_OPS` stops
    // early and is refused.
    paint.fill = "#ffffde".into();
    let ops = |d: &Drawable| d.sets.iter().map(|s| s.ops.len()).sum::<usize>();
    let tall = draw(Shape::Rectangle([0., 0., 2838., 27365.]), &paint).unwrap();
    assert!((20_000..MAX_OPS).contains(&ops(&tall)), "{}", ops(&tall));
    let error = draw(Shape::Rectangle([-1e6, -1e6, 1e6, 1e6]), &paint).unwrap_err();
    assert_eq!(error.to_string(), "bounded finite sketch operations required");
}
#[test]
fn sketch_path_flattening_is_bounded() {
    // Repeated degenerate smooth quadratics flatten into about 2,000
    // points each, and simplifying them is quadratic: a stroke does not
    // flatten at all, a fill refuses past `MAX_FLATTENED_POINTS`.
    let attack = |n: usize| "M0 0Q1e6 0 0 0T0 0".to_owned() + &" 0 0".repeat(n);
    let start = std::time::Instant::now();
    assert!(stroke_path(&attack(2043), 1, 0.7).is_ok());
    let mut paint = Paint {
        seed: 1,
        roughness: 0.7,
        fill: "#fff".into(),
        fill_style: FillStyle::Hachure,
        stroke: "#333".into(),
        width: 1.3,
        stroke_line_dash: Some(vec![0.0, 0.0]),
        fill_line_dash: Some(vec![0.0, 0.0]),
        hachure_angle: -41.0,
        hachure_gap: 1.5,
    };
    let error = draw(Shape::Path(&attack(500)), &paint).unwrap_err();
    assert_eq!(error.to_string(), "sketch path flattening bound");
    // Fills roughjs does not draw do not flatten either.
    for fill in ["", "none", "transparent"] {
        paint.fill = fill.into();
        assert!(draw(Shape::Path(&attack(500)), &paint).is_ok(), "{fill:?}");
    }
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    let d = attack(2);
    assert!(crate::rough_rs::generator::path_flattens_within(&d, MAX_FLATTENED_POINTS));
    assert!(!crate::rough_rs::generator::path_flattens_within(&d, 1000));
}
#[test]
fn independently_captured_mermaid_options() {
    // Mermaid's further roughness values (0.2, 0.5, 1, 1.5), rough.js's
    // default options, fill weights 2 and 2.5, hachure gaps 5, 6 and 8 and
    // cross-hatch fills.
    let (count, scalars) = check_capture(include_str!("../../fixtures/rough-mermaid-options.json"));
    assert_eq!(count, 59);
    assert!(scalars > 1000, "{scalars}");
}
/// The whole capture the checked-in slice comes from, when present.
#[test]
fn whole_mermaid_options_capture() {
    let Ok(path) = std::env::var("ROUGH_MERMAID_CAPTURE") else {
        return;
    };
    let (count, _) = check_capture(&std::fs::read_to_string(path).unwrap());
    assert_eq!(count, 400);
}
