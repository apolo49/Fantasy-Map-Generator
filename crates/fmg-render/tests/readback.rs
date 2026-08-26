//! Offscreen wgpu pipeline proof (Milestone P3-R1).

use fmg_render::{Renderer, Scene};

#[test]
fn clear_pass_readback_roundtrips() {
    let renderer = Renderer::new_offscreen(64, 48);
    assert_eq!(renderer.size(), (64, 48));

    let frame = renderer.render_clear([10, 20, 30, 255]);
    assert_eq!(frame.width(), 64);
    assert_eq!(frame.height(), 48);
    // Every pixel is the clear color.
    for p in frame.pixels() {
        assert_eq!(p.0, [10, 20, 30, 255]);
    }
}

#[test]
fn scene_fill_and_stroke_render() {
    use delaunator::Point;
    use fmg_render::{Renderer, Scene};

    let renderer = Renderer::new_offscreen(64, 48);
    let mut scene = Scene::default();
    {
        let bg = scene.layer("bg");
        bg.fill(
            &[
                Point { x: 0.0, y: 0.0 },
                Point { x: 64.0, y: 0.0 },
                Point { x: 64.0, y: 48.0 },
                Point { x: 0.0, y: 48.0 },
            ],
            [255, 255, 255, 255],
        );
        let fg = scene.layer("fg");
        fg.fill(
            &[
                Point { x: 16.0, y: 12.0 },
                Point { x: 48.0, y: 12.0 },
                Point { x: 48.0, y: 36.0 },
                Point { x: 16.0, y: 36.0 },
            ],
            [220, 30, 30, 255],
        );
        fg.stroke(
            &[Point { x: 10.0, y: 6.0 }, Point { x: 54.0, y: 6.0 }],
            2.0,
            [20, 20, 200, 255],
        );
    }
    let frame = renderer.render_scene(&scene);
    assert_eq!(frame.width(), 64);

    // Corner stays background.
    assert!(
        frame.get_pixel(1, 1).0[0] > 240,
        "corner {:?}",
        frame.get_pixel(1, 1).0
    );
    // Center of red square is red-dominant.
    let center = frame.get_pixel(32, 24).0;
    assert!(center[0] > 150 && center[1] < 100, "center {center:?}");
    // Stroke pixel is blue-dominant.
    let stroke = frame.get_pixel(32, 6).0;
    assert!(stroke[2] > 120 && stroke[0] < 100, "stroke {stroke:?}");
}

#[test]
fn empty_scene_renders_transparent() {
    let renderer = Renderer::new_offscreen(32, 32);
    let frame = renderer.render_scene(&Scene::default());
    for p in frame.pixels() {
        assert_eq!(p.0[3], 0, "expected fully transparent");
    }
}
