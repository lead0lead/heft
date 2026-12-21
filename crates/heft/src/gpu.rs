//! Draws the map's cells with vello into a texture that egui shows. vello
//! and egui share eframe's wgpu device. vello writes sRGB-encoded values
//! into an Rgba8Unorm texture, which is what egui expects of a texture
//! (it decodes them itself), so colors come through unchanged.

use eframe::egui::{self, Color32};
use eframe::egui_wgpu::{self, wgpu};
use vello::kurbo::{Affine, BezPath, Circle, Stroke};
use vello::peniko::{Color, Fill, Mix};
use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, Scene};

use crate::scene::{Cell, Screen};

pub struct MapGpu {
    renderer: Renderer,
    scene: Scene,
    target: Option<Target>,
}

struct Target {
    size: [u32; 2],
    view: wgpu::TextureView,
    id: egui::TextureId,
}

/// Outlines drawn on top of the cells: the one under the crosshair and the hovered one.
pub struct Outline<'a> {
    pub cell: &'a Cell,
    pub width: f32,
    pub color: Color32,
}

fn color(c: Color32) -> Color {
    Color::from_rgba8(c.r(), c.g(), c.b(), c.a())
}

fn path(points: &[[f32; 2]]) -> BezPath {
    let mut p = BezPath::new();
    let mut it = points.iter();
    if let Some(first) = it.next() {
        p.move_to((first[0] as f64, first[1] as f64));
        for q in it {
            p.line_to((q[0] as f64, q[1] as f64));
        }
        p.close_path();
    }
    p
}

/// Cells drawn together at one opacity: the map fades in and out over the picker.
pub struct Layer<'a> {
    pub cells: &'a [Cell],
    pub alpha: f32,
}

pub struct Frame<'a> {
    pub size: [u32; 2],
    pub screen: Screen,
    pub background: Color32,
    pub disk: Color32,
    pub rim: Color32,
    pub gap: Color32,
    pub layers: &'a [Layer<'a>],
    pub outlines: &'a [Outline<'a>],
    /// Physical pixels per egui point, for line widths.
    pub pixels_per_point: f32,
}

impl MapGpu {
    pub fn new(render_state: &egui_wgpu::RenderState) -> MapGpu {
        let renderer = Renderer::new(
            &render_state.device,
            RendererOptions {
                antialiasing_support: AaSupport::area_only(),
                ..Default::default()
            },
        )
        .expect("vello needs a GPU it can run compute shaders on");
        MapGpu {
            renderer,
            scene: Scene::new(),
            target: None,
        }
    }

    /// Draws one small shape off screen. The GPU driver builds vello's
    /// pipelines on first use, which takes 150 to 200 ms; done here, on a
    /// background thread, it doesn't hold up the first frame of the map.
    pub fn warm_up(&mut self, rs: &egui_wgpu::RenderState) {
        let texture = rs.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("heft warm-up"),
            size: wgpu::Extent3d {
                width: 16,
                height: 16,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.scene.reset();
        let shape = Circle::new((8.0, 8.0), 6.0);
        self.scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            Color::from_rgba8(0, 0, 0, 255),
            None,
            &shape,
        );
        let params = RenderParams {
            base_color: Color::from_rgba8(255, 255, 255, 255),
            width: 16,
            height: 16,
            antialiasing_method: AaConfig::Area,
        };
        let _ = self
            .renderer
            .render_to_texture(&rs.device, &rs.queue, &self.scene, &view, &params);
    }

    /// Renders the frame and returns the texture egui should show.
    pub fn render(&mut self, rs: &egui_wgpu::RenderState, frame: &Frame) -> egui::TextureId {
        let scene = &mut self.scene;
        scene.reset();
        let s = frame.screen;
        let disk = Circle::new((s.cx as f64, s.cy as f64), s.r as f64);
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            color(frame.disk),
            None,
            &disk,
        );
        let gap = Stroke::new(frame.pixels_per_point as f64);
        for layer in frame.layers {
            if layer.alpha <= 0.0 {
                continue;
            }
            let faded = layer.alpha < 1.0;
            if faded {
                scene.push_layer(
                    Fill::NonZero,
                    Mix::Normal,
                    layer.alpha,
                    Affine::IDENTITY,
                    &disk,
                );
            }
            for cell in layer.cells {
                let shape = path(&cell.outline);
                scene.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    color(cell.fill),
                    None,
                    &shape,
                );
                if cell.gap {
                    scene.stroke(&gap, Affine::IDENTITY, color(frame.gap), None, &shape);
                }
            }
            if faded {
                scene.pop_layer();
            }
        }
        for o in frame.outlines {
            let stroke = Stroke::new((o.width * frame.pixels_per_point) as f64);
            scene.stroke(
                &stroke,
                Affine::IDENTITY,
                color(o.color),
                None,
                &path(&o.cell.outline),
            );
        }
        scene.stroke(&gap, Affine::IDENTITY, color(frame.rim), None, &disk);

        self.ensure_target(rs, frame.size);
        let target = self.target.as_ref().unwrap();
        self.renderer
            .render_to_texture(
                &rs.device,
                &rs.queue,
                &self.scene,
                &target.view,
                &RenderParams {
                    base_color: color(frame.background),
                    width: frame.size[0],
                    height: frame.size[1],
                    antialiasing_method: AaConfig::Area,
                },
            )
            .expect("vello failed to render the map");
        target.id
    }

    /// The texture to draw into, made again when the size changes.
    fn ensure_target(&mut self, rs: &egui_wgpu::RenderState, size: [u32; 2]) {
        if self.target.as_ref().is_none_or(|t| t.size != size) {
            let texture = rs.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("heft map"),
                size: wgpu::Extent3d {
                    width: size[0].max(1),
                    height: size[1].max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let mut renderer = rs.renderer.write();
            let id = match &self.target {
                Some(old) => {
                    renderer.update_egui_texture_from_wgpu_texture(
                        &rs.device,
                        &view,
                        wgpu::FilterMode::Linear,
                        old.id,
                    );
                    old.id
                }
                None => {
                    renderer.register_native_texture(&rs.device, &view, wgpu::FilterMode::Linear)
                }
            };
            self.target = Some(Target { size, view, id });
        }
    }
}
