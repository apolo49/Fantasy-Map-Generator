# Rendering (fmg-render)

Phase 3 replaces FMG's SVG stack with a **wgpu offscreen renderer** that
reproduces the same layered z-order. Every stage renders to a texture and
can be exported to PNG; windowed presentation arrives with Phase 4.

## Layer z-order (JS main.js → fmg-render draw order)

ocean → oceanLayers → oceanPattern → lakes → landmass → coastline → ice →
terrs → biomes → cells → gridOverlay → prec/population → relig → cults →
regions(statesBody, statesHalo) → provs → zones → borders(state/province) →
routes(roads/trails/searoutes) → rivers → terrain(relief) → emblems →
labels → icons(burgs/anchors) → armies → markers → ruler/legend/debug.

## Pipeline

1. **Scene model**: ordered `Layer`s of draw ops —
   `Fill { path, color }`, `Stroke { path, width, color, dash }`,
   later `Text` and `Image`.
2. **Tessellation**: lyon converts paths to triangle lists per layer
   (fills) and to ribbons (strokes).
3. **Passes**: one render pass per layer group sharing an orthographic
   camera over `[0..graph_width] × [0..graph_height]`.
4. **Readback**: copy texture-to-buffer (256-byte row stride), wrap in
   `image::RgbaImage`, encode PNG.

## Determinism policy

Same device + driver + seed ⇒ byte-identical PNG. Cross-vendor parity is
NOT guaranteed (AA/precision differences); golden hashes are regenerated
only when rendering code changes intentionally.

## Dependencies

`wgpu`, `pollster` (sync), `lyon` (tessellation), `image` (PNG encode),
later `ab_glyph` for the text atlas.
