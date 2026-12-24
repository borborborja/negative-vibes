//! Rendering the canvas from the editing proxy, off the UI thread, and the
//! histogram of what was rendered.

use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;
use gtk::gdk;
use nv_process::{Histogram, ProcessParams, Rendered};

use super::Window;

/// Keep the last result of each dust view for this picture, including its
/// histogram. Swapping between them should not re-register the infrared.
#[derive(Default)]
pub struct ComparisonCache(Vec<(u64, ProcessParams, Rendered, Histogram)>);

impl Window {
    /// Render the proxy with the current parameters. Only one render runs at
    /// a time; changes that arrive meanwhile collapse into one more render.
    pub(super) fn request_render(&self) {
        let imp = self.imp();
        let (Some(proxy), Some(params)) = (imp.proxy.borrow().clone(), self.display_params()) else {
            return;
        };
        // A cached view can replace the one on screen immediately, even
        // while a different view is being computed.
        if imp.render_busy.get() {
            imp.render_dirty.set(true);
        }
        let (w, h) = (proxy.width, proxy.height);
        if let Some((_, _, out, hist)) = imp.comparison_cache.borrow().0.iter().find(|(id, p, ..)| *id == proxy.id && p == &params) {
            self.present_render(w, h, out, hist);
            return;
        }
        if imp.render_busy.get() {
            return;
        }
        imp.render_busy.set(true);
        imp.render_dirty.set(false);
        let cache = imp.render_cache.clone();
        let generation = imp.load_gen.get();
        let proxy_id = proxy.id;

        let weak = self.downgrade();
        glib::MainContext::default().spawn_local(async move {
            let done = gio::spawn_blocking(move || {
                let out = nv_process::render_cached(&proxy, &params, &cache);
                let hist = Histogram::from_rgb8(&out.rgb);
                (params, out, hist)
            })
            .await;
            let Some(win) = weak.upgrade() else { return };
            let imp = win.imp();
            imp.render_busy.set(false);
            let dirty = imp.render_dirty.replace(false);
            if imp.load_gen.get() == generation {
                if let Ok((params, out, hist)) = done {
                    // Sliders may show intermediate values, but never paint a
                    // late mask over the Before or After view the user chose.
                    if !dirty || win.display_params().is_some_and(|p| p.dust.mode == params.dust.mode) {
                        win.present_render(w, h, &out, &hist);
                    }
                    let mut previews = imp.comparison_cache.borrow_mut();
                    previews.0.retain(|(id, p, ..)| *id == proxy_id && p.dust.mode != params.dust.mode);
                    previews.0.push((proxy_id, params, out, hist));
                } else if let Some(loading) = imp.loading_picture.borrow().as_ref() {
                    loading.stop();
                }
            }
            if dirty {
                win.request_render();
            }
        });
    }

    fn present_render(&self, w: usize, h: usize, out: &Rendered, hist: &Histogram) {
        let imp = self.imp();
        if let Some(loading) = imp.loading_picture.borrow().as_ref() {
            loading.stop();
        }
        self.show_rgb8(w, h, &out.rgb);
        *imp.histogram.borrow_mut() = Some(hist.clone());
        *imp.levels.borrow_mut() = Some(out.levels);
        for area in [imp.levels_area.borrow(), imp.curve_area.borrow(), imp.wheel_area.borrow(), imp.histogram_area.borrow()] {
            if let Some(a) = area.as_ref() {
                a.queue_draw();
            }
        }
    }

    /// Put 8-bit RGB pixels on the canvas.
    pub(super) fn show_rgb8(&self, w: usize, h: usize, rgb: &[u8]) {
        if w == 0 || h == 0 || rgb.len() < w * h * 3 {
            return;
        }
        *self.imp().last_rgb.borrow_mut() = (w, h, rgb[..w * h * 3].to_vec());
        // Show the picture through the frame's rotation and flips.
        let oriented;
        let (w, h, rgb) = {
            let o = self.orientation();
            if o.is_identity() {
                (w, h, rgb)
            } else {
                let (ow, oh, px) = o.apply(&rgb[..w * h * 3], w, h, 3);
                oriented = px;
                (ow, oh, &oriented[..])
            }
        };
        let straightened;
        let rgb = if self.angle().abs() >= 0.005 {
            straightened = nv_process::straighten::straighten_u8(&rgb[..w * h * 3], w, h, 3, self.angle());
            &straightened[..]
        } else {
            rgb
        };
        // R8G8B8 (3-byte packed) is not natively supported by most GPU
        // drivers, and GTK's conversion corrupts it on Wayland/Vulkan; R8G8B8A8
        // is universally supported.
        let rgba: Vec<u8> = rgb[..w * h * 3].as_chunks::<3>().0.iter().flat_map(|px| [px[0], px[1], px[2], 255u8]).collect();
        let texture = gdk::MemoryTexture::new(w as i32, h as i32, gdk::MemoryFormat::R8g8b8a8, &glib::Bytes::from_owned(rgba), w * 4);
        if let Some(pic) = self.imp().canvas_picture.borrow().as_ref() {
            pic.set_paintable(Some(texture.upcast_ref::<gdk::Paintable>()));
        }
    }

    /// The histogram strip at the top of the inspector.
    pub(super) fn build_histogram(&self) -> gtk::DrawingArea {
        let area = gtk::DrawingArea::builder().content_height(110).margin_start(12).margin_end(12).margin_bottom(6).build();
        area.add_css_class("card");

        let weak = self.downgrade();
        area.set_draw_func(move |area, cr, w, h| {
            let Some(win) = weak.upgrade() else { return };
            let hist = win.imp().histogram.borrow();
            let Some(hist) = hist.as_ref() else { return };
            let (w, h) = (w as f64, h as f64);
            let peak = hist.peak().max(1) as f64;
            let bar = w / 256.0;

            for (chan, rgb) in [(&hist.r, (0.9, 0.2, 0.2)), (&hist.g, (0.2, 0.7, 0.3)), (&hist.b, (0.25, 0.4, 0.95))] {
                cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 0.45);
                cr.move_to(0.0, h);
                for (i, n) in chan.iter().enumerate() {
                    // A square root keeps a few tall bins from hiding the rest.
                    let y = h - (*n as f64 / peak).sqrt().min(1.0) * (h - 4.0);
                    cr.line_to(i as f64 * bar, y);
                    cr.line_to((i + 1) as f64 * bar, y);
                }
                cr.line_to(w, h);
                cr.close_path();
                let _ = cr.fill();
            }

            let c = area.color();
            cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, 0.8);
            cr.set_line_width(1.0);
            for (i, n) in hist.luma.iter().enumerate() {
                let y = h - (*n as f64 / peak).sqrt().min(1.0) * (h - 4.0);
                if i == 0 { cr.move_to(0.0, y) } else { cr.line_to(i as f64 * bar, y) }
            }
            let _ = cr.stroke();
        });
        area
    }
}
