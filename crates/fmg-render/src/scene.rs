//! Scene description: ordered layers of fill/stroke draw operations.
//!
//! A [`Scene`] is a flat, ordered list of ops — painter's algorithm. The
//! renderer tessellates every op into colored triangles and draws them in
//! insertion order with no depth test.

use delaunator::Point;

/// One drawable operation.
#[derive(Debug, Clone)]
pub enum DrawOp {
    /// Closed polygon filled with `color`.
    Fill { points: Vec<Point>, color: [u8; 4] },
    /// Open polyline stroked at `width` (map units) with `color`.
    Stroke {
        points: Vec<Point>,
        width: f32,
        color: [u8; 4],
    },
    /// Text label placeholder: position, content, size. Glyph rasterization
    /// is a Phase 4 concern.
    Text {
        x: f64,
        y: f64,
        content: String,
        size: f32,
        color: [u8; 4],
    },
}

/// A named group of ops (z-order bucket, mirroring JS SVG groups).
#[derive(Debug, Clone)]
pub struct Layer {
    /// Layer name for debugging (JS group id).
    pub name: &'static str,
    /// Ops drawn in order.
    pub ops: Vec<DrawOp>,
}

impl Layer {
    /// Empty layer with a name.
    #[must_use]
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            ops: Vec::new(),
        }
    }

    /// Push a filled closed polygon.
    pub fn fill(&mut self, points: &[Point], color: [u8; 4]) {
        self.ops.push(DrawOp::Fill {
            points: points.to_vec(),
            color,
        });
    }

    /// Push a stroked polyline.
    pub fn stroke(&mut self, points: &[Point], width: f32, color: [u8; 4]) {
        self.ops.push(DrawOp::Stroke {
            points: points.to_vec(),
            width,
            color,
        });
    }

    /// Push a text label at a position.
    pub fn text(&mut self, x: f64, y: f64, content: &str, size: f32, color: [u8; 4]) {
        self.ops.push(DrawOp::Text {
            x,
            y,
            content: content.to_string(),
            size,
            color,
        });
    }
}

/// Ordered scene of layers.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    /// Layers in paint order (first = bottom).
    pub layers: Vec<Layer>,
}

impl Scene {
    /// Push a new empty layer and return it by name.
    pub fn layer(&mut self, name: &'static str) -> &mut Layer {
        self.layers.push(Layer::new(name));
        self.layers.last_mut().expect("just pushed")
    }
}
