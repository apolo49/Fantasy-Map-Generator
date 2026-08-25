//! Offscreen wgpu pipeline proof (Milestone P3-R1).

use fmg_render::Renderer;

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
