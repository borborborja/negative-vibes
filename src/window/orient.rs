//! Rotating and flipping the picture of the selected frame. The scan is
//! never touched: the frame keeps an orientation, and the canvas, the
//! thumbnails and exports show the picture through it.

use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;
use nv_process::{DisplayOp, ImageType, Orientation, Proxy, upright};

use super::{
    Window,
    frames::Source,
    history::{History, Scope},
};
use crate::i18n::tr;

pub(super) fn scan_rotation(buf: &nv_image::FrameBuf, film: ImageType) -> Option<u8> {
    let proxy = Proxy::from_raw(buf, upright::PROXY_PIXELS);
    upright::estimate(&proxy, film)
}

/// Read a saved frame with the same reduction as the capture worker. For
/// several pictures on one strip, only use the selected frame's rectangle.
fn source_rotation(src: &Source, film: ImageType) -> nv_store::Result<Option<u8>> {
    let (mut proxy, (w, h)) = nv_store::RawReader::proxy(&src.path, upright::PROXY_PIXELS)?;
    if let Some(crop) = src.crop.filter(|_| src.is_preview) {
        let Some([x0, y0, x1, y1]) = crate::canvas_geom::crop_to_rect(crop, w, h) else { return Ok(None) };
        let (pw, ph) = (proxy.width as f64, proxy.height as f64);
        proxy = proxy.cropped((pw * x0) as usize, (ph * y0) as usize, (pw * (x1 - x0)).round() as usize, (ph * (y1 - y0)).round() as usize);
    }
    Ok(upright::estimate(&proxy, film))
}

/// A decided turn is absolute, relative to the stored pixels. Applying it
/// twice is a no-op. Retain the handedness of a mirrored negative.
fn upright_orientation(old: Orientation, rotation: u8) -> Orientation {
    let target = Orientation { rotation, ..Orientation::IDENTITY };
    if old.flip_h != old.flip_v { target.then(DisplayOp::FlipHorizontal).canonical() } else { target }
}

impl Window {
    /// The orientation of frame `idx`.
    pub(super) fn orientation_of(&self, idx: u32) -> Orientation {
        self.imp()
            .roll
            .borrow()
            .as_ref()
            .and_then(|r| r.frame(idx))
            .map(|f| Orientation { rotation: f.geometry.rotation % 4, flip_h: f.geometry.flip_h, flip_v: f.geometry.flip_v })
            .unwrap_or_default()
    }

    /// The orientation of the picture on the canvas: the selected frame's, or
    /// the one a loose file (opened without a roll) was given.
    pub(super) fn orientation(&self) -> Orientation {
        match *self.imp().selected_frame.borrow() {
            Some(idx) if self.imp().roll.borrow().as_ref().is_some_and(|r| r.frame(idx).is_some()) => self.orientation_of(idx),
            _ => self.imp().loose_orientation.get(),
        }
    }

    /// The fine straightening of frame `idx`, in degrees clockwise.
    pub(super) fn angle_of(&self, idx: u32) -> f32 {
        self.imp().roll.borrow().as_ref().and_then(|r| r.frame(idx)).map_or(0.0, |f| f.geometry.angle)
    }

    /// The straightening of the picture on the canvas.
    pub(super) fn angle(&self) -> f32 {
        match *self.imp().selected_frame.borrow() {
            Some(idx) if self.imp().roll.borrow().as_ref().is_some_and(|r| r.frame(idx).is_some()) => self.angle_of(idx),
            _ => self.imp().loose_angle.get(),
        }
    }

    pub(super) fn set_angle(&self, degrees: f32) {
        let imp = self.imp();
        let degrees = degrees.clamp(-nv_process::straighten::MAX_ANGLE, nv_process::straighten::MAX_ANGLE);
        let indices = self.selected_indices();
        if indices.is_empty() {
            imp.loose_angle.set(degrees);
        } else {
            self.remember_group();
            if let Some(roll) = imp.roll.borrow_mut().as_mut() {
                for &idx in &indices {
                    if let Some(f) = roll.frame_mut(idx) {
                        f.geometry.angle = degrees;
                    }
                }
            }
            self.schedule_autosave();
            self.spawn_thumbnails(indices);
        }
        self.refresh_canvas();
        self.schedule_hq();
    }

    /// A point of the picture as shown, as a point of the oriented scan.
    pub(super) fn unstraighten(&self, fx: f64, fy: f64) -> (f64, f64) {
        match self.canvas_image_size() {
            Some(size) => nv_process::straighten::display_to_picture(self.angle(), size, fx, fy),
            None => (fx, fy),
        }
    }

    /// The inverse of [`unstraighten`](Self::unstraighten).
    pub(super) fn straighten_point(&self, px: f64, py: f64) -> (f64, f64) {
        match self.canvas_image_size() {
            Some(size) => nv_process::straighten::picture_to_display(self.angle(), size, px, py),
            None => (px, py),
        }
    }

    /// Whether there is a picture on the canvas.
    pub(super) fn has_image(&self) -> bool {
        self.imp().scan_buf.borrow().is_some() || self.imp().scan_dims.get().is_some()
    }

    /// Size of the scan on the canvas, in scan pixels.
    pub(super) fn scan_image_size(&self) -> Option<(f64, f64)> {
        if let Some(buf) = self.imp().scan_buf.borrow().as_ref() {
            let h = buf.effective_height();
            return (buf.width > 0 && h > 0).then_some((buf.width as f64, h as f64));
        }
        self.imp().scan_dims.get().map(|(w, h)| (w as f64, h as f64))
    }

    /// Only the first definitive scan can set an orientation. Checking
    /// again on completion also protects a manual turn during acquisition.
    pub(super) fn rotation_film_type(&self, idx: u32) -> Option<ImageType> {
        let imp = self.imp();
        if !imp.prefs.borrow().auto_rotate || imp.calibrate_after_scan.get() || !self.orientation_of(idx).is_identity() {
            return None;
        }
        let touched = if imp.history_key.get() == idx { imp.history.borrow().has_turn() } else { imp.histories.borrow().get(&idx).is_some_and(History::has_turn) };
        let fresh = imp.roll.borrow().as_ref().and_then(|r| r.frame(idx)).is_some_and(|f| f.raw.is_none() && f.geometry.angle == 0.0);
        (fresh && !touched).then(|| self.effective_params(idx).image_type)
    }

    fn set_orientation(&self, idx: u32, next: Orientation, remember: bool) -> bool {
        let before = self.orientation_of(idx);
        if before.canonical() == next.canonical() {
            return false;
        }
        let imp = self.imp();
        if let Some(f) = imp.roll.borrow_mut().as_mut().and_then(|r| r.frame_mut(idx)) {
            f.geometry.rotation = next.rotation;
            f.geometry.flip_h = next.flip_h;
            f.geometry.flip_v = next.flip_v;
        } else {
            return false;
        }
        if remember {
            let record = |history: &mut History| {
                if history.is_empty() {
                    *history = History::new(self.effective_params(idx), Scope::Frame);
                }
                history.push_turn(before, next);
            };
            if imp.history_key.get() == idx {
                record(&mut imp.history.borrow_mut());
            } else {
                record(imp.histories.borrow_mut().entry(idx).or_default());
            }
        }
        true
    }

    /// The caller saves the whole new frame, refreshes the thumbnail and
    /// loads the canvas if it still has focus.
    pub(super) fn apply_initial_rotation(&self, idx: u32, rotation: u8) -> bool {
        self.set_orientation(idx, Orientation { rotation, ..Orientation::IDENTITY }, true)
    }

    pub(super) fn restore_orientation(&self, orientation: Orientation) {
        if let Some(idx) = self.selected() {
            self.set_orientation(idx, orientation, false);
            self.schedule_autosave();
            self.spawn_thumbnails(vec![idx]);
            self.refresh_orientation();
        }
    }

    fn turn(&self, op: DisplayOp) {
        let imp = self.imp();
        let indices = self.selected_indices();
        if indices.is_empty() {
            imp.loose_orientation.set(self.orientation().then(op).canonical());
        } else {
            self.remember_group();
            for &idx in &indices {
                let next = self.orientation_of(idx).then(op).canonical();
                self.set_orientation(idx, next, indices.len() == 1);
            }
            self.schedule_autosave();
            self.spawn_thumbnails(indices);
        }
        self.refresh_orientation();
    }

    fn refresh_orientation(&self) {
        // The picture changes shape: redraw, resize the canvas and the rectangle.
        self.refresh_canvas();
        self.apply_zoom();
        if let Some(a) = self.imp().frame_overlay.borrow().as_ref() {
            a.queue_draw();
        }
        self.update_info_label();
    }

    /// One-off command for an existing selection. It works independently
    /// of the preference and never reapplies itself when opening a roll.
    fn rotate_automatically(&self) {
        if !self.can_change_roll() {
            return;
        }
        let selection = self.selected_indices();
        let jobs: Vec<_> = selection.iter().filter_map(|&idx| Some((idx, self.frame_id(idx)?, self.frame_source(idx)?, self.effective_params(idx).image_type))).collect();
        if jobs.is_empty() {
            self.show_toast(tr("Preview the film first"));
            return;
        }
        self.imp().analysing.set(true);
        self.refresh_button_watch();
        self.show_toast(tr("Checking orientation…"));
        let weak = self.downgrade();
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || {
                jobs.into_iter()
                    .map(|(idx, id, src, film)| {
                        let rotation = source_rotation(&src, film)?;
                        Ok((idx, id, src, film, rotation))
                    })
                    .collect::<nv_store::Result<Vec<_>>>()
            })
            .await;
            let Some(win) = weak.upgrade() else { return };
            win.imp().analysing.set(false);
            win.refresh_button_watch();
            let Ok(Ok(results)) = result else {
                win.show_toast(tr("Could not read the photos to check their orientation"));
                return;
            };
            // A user edit, new scan or change of selection during analysis
            // takes precedence over a delayed answer.
            if win.selected_indices() != selection
                || win.imp().busy.get()
                || results.iter().any(|(idx, id, src, film, _)| {
                    win.frame_id(*idx).as_ref() != Some(id) || win.frame_source(*idx).as_ref() != Some(src) || win.effective_params(*idx).image_type != *film
                })
            {
                win.show_toast(tr("The selection changed. No photos were rotated."));
                return;
            }
            let total = results.len();
            let mut unsure = false;
            let mut edits = Vec::new();
            for (idx, _, src, _, rotation) in results {
                let Some(rotation) = rotation else {
                    unsure = true;
                    continue;
                };
                let target = upright_orientation(src.orientation, rotation);
                if target.canonical() != src.orientation.canonical() {
                    edits.push((idx, target));
                }
            }
            if edits.is_empty() {
                win.show_toast(if unsure { tr("Orientation unclear. No photos were rotated.") } else { tr("No rotation needed") });
                return;
            }
            win.remember_group();
            for &(idx, target) in &edits {
                win.set_orientation(idx, target, selection.len() == 1);
            }
            win.schedule_autosave();
            win.refresh_orientation();
            win.spawn_thumbnails(edits.iter().map(|&(idx, _)| idx).collect());
            win.show_toast(&if total == 1 {
                tr("Photo rotated · Undo with Ctrl+Z").to_owned()
            } else {
                tr_format!("Rotated {count} of {total} photos · Undo with Ctrl+Z", count = edits.len(), total = total)
            });
        });
    }

    pub(super) fn setup_orientation(&self) {
        let automatic = gio::SimpleAction::new("auto-rotate", None);
        let weak = self.downgrade();
        automatic.connect_activate(move |_, _| {
            if let Some(win) = weak.upgrade() {
                win.rotate_automatically();
            }
        });
        self.add_action(&automatic);
        let actions: [(&str, DisplayOp); 4] = [
            ("rotate-left", DisplayOp::RotateCcw),
            ("rotate-right", DisplayOp::RotateCw),
            ("flip-horizontal", DisplayOp::FlipHorizontal),
            ("flip-vertical", DisplayOp::FlipVertical),
        ];
        for (name, op) in actions {
            let action = gio::SimpleAction::new(name, None);
            let weak = self.downgrade();
            action.connect_activate(move |_, _| {
                if let Some(win) = weak.upgrade() {
                    win.turn(op);
                }
            });
            self.add_action(&action);
        }
    }
}
