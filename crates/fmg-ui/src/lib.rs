#![recursion_limit = "256"]

//! fmg-ui: egui-based interactive UI for the Fantasy Map Generator.
//!
//! Depends on `fmg-render` for retained GPU map rendering and `fmg-core` for
//! simulation data. Uses `eframe` for the windowed application framework.

use std::sync::{Arc, RwLock};

use eframe::egui;
use eframe::egui_wgpu::wgpu;
use fmg_core::app::App;

/// Run the interactive UI. Blocks until the window is closed.
///
/// `app` must already have `generate()` called. The UI displays the generated
/// map and allows interactive exploration.
///
/// # Panics
///
/// Panics if the eframe native runner cannot be created.
pub fn run(app: App) {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 720.0])
            .with_title("Fantasy Map Generator"),
        ..Default::default()
    };
    eframe::run_native(
        "Fantasy Map Generator",
        options,
        Box::new(move |cc| Ok(Box::new(FmgApp::new(cc, app)))),
    )
    .expect("failed to start eframe");
}

/// Layer names matching the scene layer names from `fmg_render::layers`.
const LAYER_NAMES: &[&str] = &[
    "ocean",
    "terrs",
    "lakes",
    "statesBody",
    "stateBorders",
    "rivers",
    "routes",
    "labels",
    "burgIcons",
];

/// The eframe application state.
struct FmgApp {
    app: App,
    renderer: fmg_render::Renderer,
    gpu_scene: Arc<RwLock<fmg_render::GpuScene>>,
    camera: Arc<RwLock<fmg_render::CameraState>>,
    layer_visible: Vec<(&'static str, bool)>,
    needs_rebuild: bool,
    device: wgpu::Device,
    target_format: wgpu::TextureFormat,
}

impl FmgApp {
    fn new(cc: &eframe::CreationContext<'_>, app: App) -> Self {
        let gw = app.state.grid.graph_width;
        let gh = app.state.grid.graph_height;

        let render_state = cc
            .wgpu_render_state
            .as_ref()
            .expect("eframe must be built with wgpu support");

        let device = render_state.device.clone();
        let queue = render_state.queue.clone();
        let target_format = render_state.target_format;

        // Offscreen renderer for PNG export (shares eframe's device/queue).
        let renderer = fmg_render::Renderer::new_with_device(device.clone(), queue, gw, gh);

        // Build the initial scene and tessellate to GPU.
        let mut scene = fmg_render::layers::build_map_scene(&app.state.grid, &app.state.pack);
        let visible_names: Vec<&str> = LAYER_NAMES.to_vec();
        scene.layers.retain(|layer| visible_names.contains(&layer.name));
        let gpu_scene = fmg_render::GpuScene::new(&device, &scene);
        let gpu_scene = Arc::new(RwLock::new(gpu_scene));

        let camera = Arc::new(RwLock::new(fmg_render::CameraState::default()));

        let layer_visible = LAYER_NAMES.iter().map(|&name| (name, true)).collect();
        Self {
            app,
            renderer,
            gpu_scene,
            camera,
            layer_visible,
            needs_rebuild: false,
            device,
            target_format,
        }
    }

    fn rebuild_gpu_scene(&mut self) {
        let mut scene =
            fmg_render::layers::build_map_scene(&self.app.state.grid, &self.app.state.pack);

        let visible_names: Vec<&str> = self
            .layer_visible
            .iter()
            .filter(|(_, vis)| *vis)
            .map(|(name, _)| *name)
            .collect();
        scene.layers.retain(|layer| visible_names.contains(&layer.name));

        let mut gpu = self.gpu_scene.write().expect("gpu_scene lock poisoned");
        gpu.rebuild(&self.device, &scene);
        self.needs_rebuild = false;
    }
}

impl eframe::App for FmgApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.needs_rebuild {
            self.rebuild_gpu_scene();
        }

        let burgs = self.app.state.pack.burgs.len().saturating_sub(1);
        let states = self.app.state.pack.states.len().saturating_sub(1);
        let cultures = self.app.state.pack.cultures.len().saturating_sub(1);

        egui::Panel::top("menu_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Export PNG...").clicked() {
                        let mut scene = fmg_render::layers::build_map_scene(
                            &self.app.state.grid,
                            &self.app.state.pack,
                        );
                        let visible: Vec<&str> = self
                            .layer_visible
                            .iter()
                            .filter(|(_, vis)| *vis)
                            .map(|(name, _)| *name)
                            .collect();
                        scene.layers.retain(|l| visible.contains(&l.name));
                        let frame = self.renderer.render_scene(&scene);
                        let png = fmg_render::Renderer::encode_png(&frame);
                        let path = rfd::FileDialog::new()
                            .add_filter("PNG", &["png"])
                            .set_file_name("map.png")
                            .save_file();
                        if let Some(path) = path {
                            if let Err(e) = std::fs::write(&path, &png) {
                                log::error!("failed to write PNG: {e}");
                            } else {
                                log::info!("exported PNG to {}", path.display());
                            }
                        }
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Exit").clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button("View", |ui| {
                    if ui.button("Zoom to Fit").clicked() {
                        let mut cam = self.camera.write().expect("camera lock poisoned");
                        cam.pan = [0.0, 0.0];
                        cam.zoom = 1.0;
                        ui.close();
                    }
                });
                ui.menu_button("Help", |ui| {
                    ui.label("Fantasy Map Generator - Rust");
                    ui.label("Phase 4 (fmg-ui)");
                });
            });
        });

        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} cells | {} burgs | {} states | {} cultures",
                    self.app.state.pack.cells.len(),
                    burgs,
                    states,
                    cultures,
                ));
            });
        });

        egui::Panel::left("layers").show(ui, |ui| {
            ui.heading("Layers");
            ui.separator();
            for (name, visible) in &mut self.layer_visible {
                if ui.checkbox(visible, *name).changed() {
                    self.needs_rebuild = true;
                }
            }
        });

        egui::CentralPanel::default().show(ui, |ui| {
            let avail = ui.available_size();
            let map_w = self.app.state.grid.graph_width as f32;
            let map_h = self.app.state.grid.graph_height as f32;
            let base_scale = (avail.x / map_w).min(avail.y / map_h);

            let (rect, response) = ui.allocate_exact_size(
                egui::vec2(map_w * base_scale, map_h * base_scale),
                egui::Sense::drag(),
            );

            // Pan via drag.
            if response.dragged() {
                let drag = response.drag_delta();
                let mut cam = self.camera.write().expect("camera lock poisoned");
                let effective_scale = base_scale * cam.zoom;
                if effective_scale > 0.0 {
                    cam.pan[0] += drag.x / effective_scale;
                    cam.pan[1] += drag.y / effective_scale;
                }
            }

            // Zoom via scroll.
            if response.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll != 0.0 {
                    let factor = 1.0 + scroll * 0.001;
                    let mut cam = self.camera.write().expect("camera lock poisoned");
                    cam.zoom = (cam.zoom * factor).clamp(0.1, 10.0);
                }
            }

            // Submit the paint callback.
            let callback = eframe::egui_wgpu::Callback::new_paint_callback(
                rect,
                fmg_render::MapCallback::new(
                    &self.device,
                    self.target_format,
                    self.gpu_scene.clone(),
                    self.camera.clone(),
                    self.app.state.grid.graph_width,
                    self.app.state.grid.graph_height,
                    [rect.width(), rect.height()],
                ),
            );
            ui.painter().add(callback);

            // Cursor info.
            if let Some(hover_pos) = response.hover_pos() {
                let cam = self.camera.read().expect("camera lock poisoned");
                let effective_scale = base_scale * cam.zoom;
                let map_x = (hover_pos.x - rect.left_top().x) / effective_scale - cam.pan[0];
                let map_y = (hover_pos.y - rect.left_top().y) / effective_scale - cam.pan[1];

                let mut cell_info = String::new();
                if map_x >= 0.0 && map_y >= 0.0 {
                    let cx = map_x as usize;
                    let cy = map_y as usize;
                    let pack = &self.app.state.pack;
                    if cx < pack.cells.len() && cy < pack.cells.len() {
                        let h = pack.cells.heights[cx];
                        cell_info = format!(" | cell {cx}, h={h:.1}");
                    }
                }
                ui.label(format!("Map pos: ({map_x:.0}, {map_y:.0}){cell_info}"));
            }
        });
    }
}
