//! A drop shadow around a window that draws no frame, as GTK draws for
//! client-side decorated windows.
//!
//! Compositors without server-side decorations (Mutter, Muffin) leave the
//! shadow to the client.  The window's contents are rendered by EGL into
//! the main surface, so rather than enlarging that surface the shadow is
//! drawn into four subsurfaces around it.  They take no input, and the
//! window geometry excludes them.

use smithay_client_toolkit::compositor::{CompositorState, Region, SurfaceData};
use smithay_client_toolkit::shm::slot::{Buffer, SlotPool};
use smithay_client_toolkit::shm::Shm;
use smithay_client_toolkit::subcompositor::{SubcompositorState, SubsurfaceData};
use wayland_client::protocol::wl_shm;
use wayland_client::protocol::wl_subsurface::WlSubsurface;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Dispatch, QueueHandle};

/// One `box-shadow` layer, in logical pixels.
struct Layer {
    y: f64,
    blur: f64,
    spread: f64,
    alpha: f64,
}

/// libadwaita's window shadow.
const FOCUSED: &[Layer] = &[
    Layer {
        y: 2.,
        blur: 8.,
        spread: 2.,
        alpha: 0.13,
    },
    Layer {
        y: 3.,
        blur: 20.,
        spread: 10.,
        alpha: 0.09,
    },
    Layer {
        y: 6.,
        blur: 32.,
        spread: 16.,
        alpha: 0.04,
    },
];

/// libadwaita's window shadow while the window is in the backdrop.
const BACKDROP: &[Layer] = &[
    Layer {
        y: 2.,
        blur: 14.,
        spread: 5.,
        alpha: 0.05,
    },
    Layer {
        y: 4.,
        blur: 28.,
        spread: 12.,
        alpha: 0.03,
    },
];

/// A 1px outline that keeps the window's edge visible on dark backgrounds.
const OUTLINE_ALPHA: f64 = 0.2;

/// Room around the window for the largest layer, in logical pixels.
const MARGIN: i32 = 54;

struct Part {
    surface: WlSurface,
    subsurface: WlSubsurface,
    buffer: Option<Buffer>,
}

#[derive(Clone, Copy, PartialEq)]
struct Key {
    width: i32,
    height: i32,
    scale: i32,
    focused: bool,
}

pub(super) struct Shadow {
    /// Top, bottom, left, right.
    parts: Vec<Part>,
    pool: SlotPool,
    drawn: Option<Key>,
}

impl Shadow {
    pub(super) fn new<State>(
        parent: &WlSurface,
        compositor: &CompositorState,
        subcompositor: &SubcompositorState,
        shm: &Shm,
        qh: &QueueHandle<State>,
    ) -> anyhow::Result<Self>
    where
        State: Dispatch<WlSurface, SurfaceData> + Dispatch<WlSubsurface, SubsurfaceData> + 'static,
    {
        let no_input = Region::new(compositor)?;
        let parts = (0..4)
            .map(|_| {
                let (subsurface, surface) = subcompositor.create_subsurface(parent.clone(), qh);
                subsurface.place_below(parent);
                surface.set_input_region(Some(no_input.wl_region()));
                Part {
                    surface,
                    subsurface,
                    buffer: None,
                }
            })
            .collect();
        Ok(Self {
            parts,
            pool: SlotPool::new(4096, shm)?,
            drawn: None,
        })
    }

    /// Takes effect with the parent's next commit. Returns whether
    /// anything changed.
    pub(super) fn hide(&mut self) -> bool {
        if self.drawn.take().is_none() {
            return false;
        }
        for part in &mut self.parts {
            part.surface.attach(None, 0, 0);
            part.surface.commit();
            part.buffer.take();
        }
        true
    }

    /// Draws the shadow for a window of `width` x `height` logical pixels.
    /// Takes effect with the parent's next commit. Returns whether
    /// anything changed.
    pub(super) fn show(&mut self, width: i32, height: i32, scale: i32, focused: bool) -> bool {
        let key = Key {
            width,
            height,
            scale,
            focused,
        };
        if width <= 0 || height <= 0 || scale <= 0 || self.drawn == Some(key) {
            return false;
        }
        let m = MARGIN;
        // (x, y, width, height) of each part relative to the window
        let rects = [
            (-m, -m, width + 2 * m, m),
            (-m, height, width + 2 * m, m),
            (-m, 0, m, height),
            (width, 0, m, height),
        ];
        let layers = if focused { FOCUSED } else { BACKDROP };
        for (part, &(x, y, w, h)) in self.parts.iter_mut().zip(rects.iter()) {
            let (pw, ph) = (w * scale, h * scale);
            let (buffer, canvas) =
                match self
                    .pool
                    .create_buffer(pw, ph, pw * 4, wl_shm::Format::Argb8888)
                {
                    Ok(b) => b,
                    Err(err) => {
                        log::error!("shadow buffer: {err:#}");
                        return false;
                    }
                };
            paint(
                canvas,
                (x * scale, y * scale, pw, ph),
                (width * scale, height * scale),
                scale as f64,
                layers,
            );
            part.subsurface.set_position(x, y);
            part.surface.set_buffer_scale(scale);
            if let Err(err) = buffer.attach_to(&part.surface) {
                log::error!("shadow attach: {err:#}");
                return false;
            }
            part.surface.damage_buffer(0, 0, pw, ph);
            part.surface.commit();
            part.buffer.replace(buffer);
        }
        self.drawn = Some(key);
        true
    }
}

impl Drop for Shadow {
    fn drop(&mut self) {
        for part in &self.parts {
            part.subsurface.destroy();
            part.surface.destroy();
        }
    }
}

/// Paints the region `rect` (buffer pixels, relative to the window's top
/// left) of the shadow cast by a window of `window` buffer pixels.
fn paint(
    canvas: &mut [u8],
    rect: (i32, i32, i32, i32),
    window: (i32, i32),
    scale: f64,
    layers: &[Layer],
) {
    let (rx, ry, rw, rh) = rect;
    let (ww, wh) = (window.0 as f64, window.1 as f64);

    // Each layer is a box blurred by a gaussian, which is separable:
    // its coverage at (x, y) is profile_x(x) * profile_y(y).
    let profiles: Vec<(f64, Vec<f64>, Vec<f64>)> = layers
        .iter()
        .map(|l| {
            let sigma = l.blur * scale / 2.;
            let spread = l.spread * scale;
            let dy = l.y * scale;
            let xs = (0..rw)
                .map(|i| coverage((rx + i) as f64 + 0.5, -spread, ww + spread, sigma))
                .collect();
            let ys = (0..rh)
                .map(|j| coverage((ry + j) as f64 + 0.5, dy - spread, wh + dy + spread, sigma))
                .collect();
            (l.alpha, xs, ys)
        })
        .collect();

    let outline = scale.round().max(1.) as i32;
    let (wi, hi) = window;
    for j in 0..rh {
        let y = ry + j;
        for i in 0..rw {
            let x = rx + i;
            // Black layers composite to 1 - product of (1 - alpha)
            let mut clear = 1.;
            for (alpha, xs, ys) in &profiles {
                clear *= 1. - alpha * xs[i as usize] * ys[j as usize];
            }
            if x >= -outline && x < wi + outline && y >= -outline && y < hi + outline {
                clear *= 1. - OUTLINE_ALPHA;
            }
            let a = ((1. - clear) * 255.).round() as u8;
            let o = ((j * rw + i) * 4) as usize;
            // Premultiplied ARGB, little endian: black is all zero but alpha
            canvas[o..o + 4].copy_from_slice(&[0, 0, 0, a]);
        }
    }
}

/// How much of [lo, hi] a gaussian of `sigma` centered at `x` covers.
fn coverage(x: f64, lo: f64, hi: f64, sigma: f64) -> f64 {
    if sigma <= 0. {
        return if x >= lo && x < hi { 1. } else { 0. };
    }
    let k = std::f64::consts::SQRT_2 * sigma;
    0.5 * (erf((hi - x) / k) - erf((lo - x) / k))
}

/// Abramowitz and Stegun 7.1.26, good to 1.5e-7.
fn erf(x: f64) -> f64 {
    let t = 1. / (1. + 0.3275911 * x.abs());
    let y = 1.
        - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t
            + 0.254829592)
            * t
            * (-x * x).exp();
    y.copysign(x)
}
