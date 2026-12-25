//! Scanning more than one frame: Scan Selected, Scan All, Scan Raw Only, and
//! Stop. A batch is a list of frames, each scanned in turn inside its own
//! rectangle of the preview. On a manual-advance scanner there is only ever
//! one frame in the window, so a batch there is a loop: scan, ask the user to
//! move the holder, scan again, until they stop (DESIGN.md §5.7).

use crate::i18n::tr;
use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;

use super::{Window, scan_settings::dpi_label};
use crate::canvas_geom as geom;

fn preview_label(dpi: u32) -> String {
    format!("{} · {}", tr("Preview only"), dpi_label(dpi))
}

fn scan_label(dpi: u32, ir: bool) -> String {
    format!("{} · {}{}", tr("Final scan"), dpi_label(dpi), if ir { " + IR" } else { "" })
}

pub struct AdvanceBanner {
    bar: gtk::Revealer,
    preview: gtk::Button,
    scan: gtk::Button,
}

pub struct AdvanceSelection {
    pub(super) focus: Option<u32>,
    pub(super) frames: Vec<u32>,
    pub(super) banner: bool,
}

impl Window {
    pub(super) fn build_advance_banner(&self) -> gtk::Revealer {
        let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(5).css_classes(["toolbar", "background"]).build();
        let title = gtk::Label::builder().label(tr("Move the holder to the next frame")).wrap(true).justify(gtk::Justification::Center).build();
        body.append(&title);
        let actions = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).build();
        let preview = gtk::Button::new();
        let scan = gtk::Button::new();
        scan.add_css_class("suggested-action");
        for (button, full) in [(&preview, false), (&scan, true)] {
            actions.append(button);
            let weak = self.downgrade();
            button.connect_clicked(move |_| {
                let Some(win) = weak.upgrade() else { return };
                let imp = win.imp();
                if imp.busy.get() || !win.device_ready() || !win.advancing() {
                    return;
                }
                imp.batch_raw_only.set(false);
                if full {
                    win.start_final_scan();
                } else {
                    win.start_preview();
                }
            });
        }
        body.append(&actions);
        let bar = gtk::Revealer::builder().child(&body).build();
        self.imp().advance_banner.replace(Some(AdvanceBanner { bar: bar.clone(), preview, scan }));
        bar
    }

    pub(super) fn show_advance_banner(&self) {
        if self.imp().manual_advance.get()
            && let Some(banner) = self.imp().advance_banner.borrow().as_ref()
        {
            banner.bar.set_reveal_child(true);
            self.update_scan_size();
            self.update_scan_controls();
        }
    }

    pub(super) fn refresh_advance_banner(&self) {
        let banner = self.imp().advance_banner.borrow();
        let Some(banner) = banner.as_ref().filter(|b| b.bar.reveals_child()) else { return };
        let full = scan_label(self.scan_dpi(), self.new_frame_with_ir());
        banner.preview.set_visible(!self.imp().batch_loop.get());
        for (button, text) in [(&banner.preview, preview_label(self.preview_dpi())), (&banner.scan, full.clone())] {
            button.set_label(&text);
            if let Some(label) = button.child().and_downcast::<gtk::Label>() {
                label.set_wrap(true);
                label.set_justify(gtk::Justification::Center);
            }
        }
        if let Some(scan) = self.imp().scan_btn.borrow().as_ref() {
            scan.set_tooltip_text(Some(&format!("{} · {full}", tr("Next Frame"))));
        }
    }

    pub(super) fn advancing(&self) -> bool {
        self.imp().advance_banner.borrow().as_ref().is_some_and(|b| b.bar.reveals_child())
    }

    /// Only roll back the temporary, untouched row. Never discard edits or
    /// move the focus away from a different negative the user is editing.
    pub(super) fn cancel_advance(&self, idx: u32, mut previous: AdvanceSelection) {
        let imp = self.imp();
        let mut roll = imp.roll.borrow_mut();
        let Some(r) = roll.as_mut() else { return };
        if r.frame(idx).is_some_and(|f| {
            f.raw.is_none() && f.preview.is_none() && f.rating.is_none() && f.label.is_none() && f.overrides.is_empty() && f.metadata.is_empty() && f.geometry == Default::default()
        }) {
            r.delete_frame(idx);
            previous.frames.retain(|&i| r.frame(i).is_some());
            let back = previous.focus.filter(|i| previous.frames.contains(i)).or_else(|| previous.frames.first().copied());
            drop(roll);
            imp.histories.borrow_mut().remove(&idx);
            if imp.history_key.get() == idx {
                imp.history.replace(Default::default());
                imp.history_key.set(0);
            }
            let focused = self.selected() == Some(idx);
            if focused {
                self.set_selection(previous.frames, back);
            } else if self.selected_indices().contains(&idx) {
                self.set_selection(self.selected_indices().into_iter().filter(|&i| i != idx).collect(), self.selected());
            }
            self.rebuild_frame_list();
            if focused && let Some(back) = back {
                self.load_selected_frame(back);
            }
            self.save_roll();
        } else {
            drop(roll);
        }
        if previous.banner {
            self.show_advance_banner();
        }
    }

    // Both the banner and the header must reserve a fresh frame, even when
    // an earlier preview is selected for editing.
    pub(super) fn take_advance(&self) -> bool {
        let banner = self.imp().advance_banner.borrow();
        let Some(banner) = banner.as_ref().filter(|b| b.bar.reveals_child()) else { return false };
        banner.bar.set_reveal_child(false);
        if let Some(scan) = self.imp().scan_btn.borrow().as_ref() {
            scan.set_tooltip_text(Some(tr("Scan the current frame (Ctrl+Return)")));
        }
        true
    }

    pub(super) fn preview_status(&self) -> String {
        let dpi = self.imp().acquisition_dpi.get();
        if self.imp().calibrate_after_scan.get() {
            format!("{} {} → {} {}", tr("Preview"), dpi_label(dpi), tr("Final scan"), dpi_label(self.final_scan_dpi()))
        } else {
            preview_label(dpi)
        }
    }

    /// Register the scan actions: the Scan button's menu and its shortcuts.
    pub(super) fn setup_batch(&self) {
        let actions: [(&str, fn(&Window)); 4] =
            [("scan-selected", |w| w.scan_selected(false)), ("scan-all", |w| w.scan_all()), ("scan-raw-only", |w| w.scan_selected(true)), ("stop", |w| w.stop())];
        for (name, f) in actions {
            let action = gio::SimpleAction::new(name, None);
            let weak = self.downgrade();
            action.connect_activate(move |_, _| {
                if let Some(win) = weak.upgrade() {
                    f(&win);
                }
            });
            self.add_action(&action);
        }
    }

    /// Scan the frame on the canvas, inside the rectangle drawn on it.
    /// `raw_only` keeps the raw scan and skips the export that would follow.
    pub(super) fn scan_selected(&self, raw_only: bool) {
        let imp = self.imp();
        if imp.busy.get() {
            return;
        }
        self.outside_guide();
        let selection = self.selected_indices();
        if selection.len() > 1 && !self.advancing() {
            if imp.manual_advance.get() {
                self.show_toast(tr("This scanner takes one frame at a time. Select the frame in the holder."));
                return;
            }
            if !self.device_ready() {
                self.show_toast(tr("No scanner is ready"));
                return;
            }
            let frames: Vec<_> = imp.roll.borrow().as_ref().map(|r| r.frames_to_scan()).unwrap_or_default().into_iter().filter(|idx| selection.contains(idx)).collect();
            if frames.is_empty() {
                self.show_toast(tr("No previewed frames left to scan"));
                return;
            }
            imp.batch_loop.set(false);
            imp.batch_raw_only.set(raw_only);
            imp.raw_only.set(raw_only);
            imp.batch_total.set(frames.len() as u32);
            imp.batch_done.set(0);
            *imp.batch.borrow_mut() = frames.into();
            self.scan_next_in_batch();
            return;
        }
        if !(imp.preview_ready.get() || self.advancing()) || !self.device_ready() {
            self.show_toast(tr("Preview the film first"));
            return;
        }
        imp.batch.borrow_mut().clear();
        if !self.advancing() {
            imp.batch_loop.set(false);
        }
        imp.batch_raw_only.set(raw_only);
        self.start_final_scan();
    }

    /// Scan every previewed frame that has no scan yet; on a manual-advance
    /// scanner, scan this one and keep going as the user advances the holder.
    pub(super) fn scan_all(&self) {
        let imp = self.imp();
        if imp.busy.get() {
            return;
        }
        self.outside_guide();
        if !self.device_ready() {
            self.show_toast(tr("No scanner is ready"));
            return;
        }
        imp.batch_raw_only.set(false);
        imp.raw_only.set(false);
        if imp.manual_advance.get() {
            if !(imp.preview_ready.get() || self.advancing()) {
                self.show_toast(tr("Preview the film first"));
                return;
            }
            imp.batch_loop.set(true);
            imp.batch_done.set(0);
            self.start_final_scan();
            return;
        }

        let frames = imp.roll.borrow().as_ref().map(|r| r.frames_to_scan()).unwrap_or_default();
        if frames.is_empty() {
            self.show_toast(tr("No previewed frames left to scan"));
            return;
        }
        imp.batch_loop.set(false);
        imp.batch_total.set(frames.len() as u32);
        imp.batch_done.set(0);
        *imp.batch.borrow_mut() = frames.into();
        self.scan_next_in_batch();
    }

    /// Scan the next frame of the batch inside its own rectangle.
    fn scan_next_in_batch(&self) {
        let imp = self.imp();
        let Some(idx) = imp.batch.borrow_mut().pop_front() else { return };

        // The crop is in preview pixels; the scanner wants fractions of its window.
        let area = imp.roll.borrow().as_ref().and_then(|r| r.frame(idx)).and_then(|f| {
            let [w, h] = f.preview_size?;
            let r = geom::crop_to_rect(f.geometry.crop?, w, h)?;
            Some(r)
        });
        let n = imp.batch_done.get() + 1;
        self.show_toast(&tr_format!("Scanning frame {idx} ({n} of {})", imp.batch_total.get(), idx = idx, n = n));
        self.start_final_scan_of(idx, area);
    }

    /// A frame has been scanned and saved: the next step of the batch, if any.
    /// Called once the scanner is free again.
    pub(super) fn continue_batch(&self) {
        let imp = self.imp();
        imp.batch_done.set(imp.batch_done.get() + 1);
        if !imp.batch.borrow().is_empty() {
            self.scan_next_in_batch();
        } else if imp.batch_total.get() > 0 {
            let n = imp.batch_total.replace(0);
            imp.batch_done.set(0);
            self.show_toast(&tr_format!("Scanned {n} frames", n = n));
        }
        // A manual-advance loop waits for the user: the banner is already up.
    }

    /// The batch is over, because of an error or a stop.
    pub(super) fn end_batch(&self) {
        let imp = self.imp();
        imp.batch.borrow_mut().clear();
        if imp.batch_loop.replace(false) {
            self.refresh_advance_banner();
        }
        imp.batch_total.set(0);
        imp.calibrate_after_scan.set(false);
    }

    /// Stop whatever the scanner is doing, and the batch with it.
    pub(super) fn stop(&self) {
        self.end_batch();
        self.imp().raw_only.set(false);
        if let Some(app) = self.application() {
            app.activate_action("cancel-scan", None);
        }
    }
}

#[cfg(test)]
pub(super) fn check_advance_buttons(win: &Window) {
    use super::imp::ScanKind;
    use super::workflow_tests::{feed_image, snapshot, wait_for};
    use nv_acquire::ScanEvent;

    let imp = win.imp();
    let actions = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    for action in ["preview", "scan"] {
        let log = actions.clone();
        win.application().unwrap().lookup_action(action).and_downcast::<gio::SimpleAction>().unwrap().connect_activate(move |_, _| log.borrow_mut().push(action));
    }
    let (preview, scan) = {
        let binding = imp.advance_banner.borrow();
        let banner = binding.as_ref().unwrap();
        (banner.preview.clone(), banner.scan.clone())
    };
    imp.roll.borrow_mut().as_mut().unwrap().settings.export.after_scan = false;
    win.set_scan_dpi(1800);
    win.show_advance_banner();
    wait_for(|| imp.advance_banner.borrow().as_ref().unwrap().bar.is_child_revealed());
    assert!(preview.is_visible() && scan.is_visible());
    assert!(scan.label().unwrap().contains(&dpi_label(1800)));
    win.set_scan_dpi(3600);
    assert_eq!(scan.label().as_deref(), Some(scan_label(3600, true).as_str()));
    imp.roll.borrow_mut().as_mut().unwrap().settings.with_ir = Some(false);
    win.update_scan_size();
    assert_eq!(scan.label().as_deref(), Some(scan_label(3600, false).as_str()));
    imp.roll.borrow_mut().as_mut().unwrap().settings.with_ir = Some(true);
    win.update_scan_size();
    snapshot(win, "next-frame");

    preview.emit_clicked();
    assert_eq!(imp.scan_target.get(), Some(3));
    assert!(!imp.next_frame_btn.borrow().as_ref().unwrap().is_sensitive());
    assert_eq!(imp.scan_kind.get(), ScanKind::Preview);
    assert_eq!(imp.acquisition_dpi.get(), 900);
    assert_eq!(*actions.borrow(), ["preview"]);
    feed_image(win, 65);
    win.handle_scan_event(ScanEvent::ScanDone);
    wait_for(|| !imp.busy.get() || imp.scan_kind.get() == ScanKind::Final);
    assert!(imp.preview_ready.get() && !imp.busy.get());
    assert_eq!(imp.roll.borrow().as_ref().unwrap().frame(3).unwrap().preview_dpi, Some(900));

    // Neither the crop nor a film override on the old preview applies to
    // a new frame. The label must already reflect the new roll settings.
    win.set_frame_rect(Some([0.1, 0.1, 0.9, 0.9]));
    imp.roll.borrow_mut().as_mut().unwrap().frame_mut(3).unwrap().overrides.image_type = Some(nv_process::ImageType::BwNegative);
    win.load_params_for(Some(3));
    win.show_advance_banner();
    assert_eq!(scan.label().as_deref(), Some(scan_label(3600, true).as_str()));
    let old = win.frame_source(1).unwrap();
    imp.batch_raw_only.set(true);
    scan.emit_clicked();
    assert_eq!(imp.scan_target.get(), Some(4));
    assert_eq!(*actions.borrow(), ["preview", "scan"]);
    assert_eq!(imp.scan_kind.get(), ScanKind::Final);
    assert!(win.scan_area().is_none() && win.scan_with_ir() && !imp.raw_only.get());
    assert!(win.frame_rect().is_none() && imp.loading_picture.borrow().as_ref().unwrap().is_spinning());
    assert_eq!(imp.acquisition_dpi.get(), 3600);
    assert!(imp.progress_label.borrow().as_ref().unwrap().text().contains(&dpi_label(3600)));
    feed_image(win, 95);
    win.select_frame(1);
    wait_for(|| win.has_image());
    win.handle_scan_event(ScanEvent::ColorFrameDone);
    win.handle_scan_event(ScanEvent::IrFrameStarted { width_px: 96, height_px: Some(64), bytes_per_line: 96, depth: 8 });
    win.handle_scan_event(ScanEvent::DataChunk { offset: 0, data: vec![181; 96 * 64] });
    win.handle_scan_event(ScanEvent::IrFrameDone);
    win.handle_scan_event(ScanEvent::ScanDone);
    wait_for(|| !imp.busy.get());
    assert_eq!(*actions.borrow(), ["preview", "scan"]);
    assert_eq!(win.selected(), Some(1));
    assert!(win.frame_source(1).unwrap() == old);
    {
        let roll = imp.roll.borrow();
        let next = roll.as_ref().unwrap().frame(4).unwrap();
        let raw = next.raw.as_ref().unwrap();
        assert!(next.preview.is_none() && next.preview_dpi.is_none() && next.geometry.crop.is_none());
        assert!(raw.has_ir && raw.scan.channels == 4 && raw.scan.resolution_dpi == 3600);
    }

    // The main Scan action also advances safely while an older scan is on screen.
    assert!(win.advancing() && imp.scan_btn.borrow().as_ref().unwrap().is_sensitive());
    gio::prelude::ActionGroupExt::activate_action(win, "scan-selected", None);
    assert_eq!(imp.scan_target.get(), Some(5));
    assert_eq!(imp.scan_kind.get(), ScanKind::Final);
    assert_eq!(*actions.borrow(), ["preview", "scan", "scan"]);
    win.handle_scan_event(ScanEvent::Cancelled);
    assert!(win.advancing() && !imp.busy.get());
    assert_eq!(win.selected(), Some(1));
    assert_eq!(imp.roll.borrow().as_ref().unwrap().frames.len(), 4);

    imp.batch_loop.set(true);
    win.show_advance_banner();
    wait_for(|| imp.advance_banner.borrow().as_ref().unwrap().bar.is_child_revealed());
    assert!(!preview.is_visible() && scan.is_visible());
    scan.emit_clicked();
    assert_eq!(imp.scan_target.get(), Some(5));
    assert_eq!(imp.scan_kind.get(), ScanKind::Final);
    win.scanner_not_ready();
    assert!(!imp.batch_loop.get() && imp.advance_from.borrow().is_none());
    assert_eq!(imp.roll.borrow().as_ref().unwrap().frames.len(), 4);

    win.show_advance_banner();
    let root = imp.roll_root.borrow().clone().unwrap();
    assert!(win.create_named_roll(root.parent().unwrap(), "Next", false));
    assert!(!win.advancing());
    // The Next Frame control can also be used before the first capture.
    win.show_advance_banner();
    scan.emit_clicked();
    assert_eq!(imp.scan_kind.get(), ScanKind::Final);
    assert_eq!(imp.scan_target.get(), Some(1));
    win.handle_scan_event(ScanEvent::Cancelled);
    assert!(win.advancing() && win.selected().is_none() && win.all_frame_indices().is_empty());
    imp.roll.borrow_mut().as_mut().unwrap().settings.process.image_type = Some(nv_process::ImageType::BwNegative);
    win.update_scan_size();
    assert_eq!(scan.label().as_deref(), Some(scan_label(win.scan_dpi(), false).as_str()));
    gio::prelude::ActionGroupExt::activate_action(win, "scan-raw-only", None);
    assert_eq!(imp.scan_kind.get(), ScanKind::Final);
    assert!(imp.raw_only.get() && !win.scan_with_ir());
    win.handle_scan_event(ScanEvent::Cancelled);
    imp.roll.borrow_mut().as_mut().unwrap().settings.process.image_type = None;
    win.take_advance();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_and_final_scan_are_independent_even_at_equal_resolution() {
        let preview = preview_label(900);
        assert!(preview.contains(tr("Preview only")) && preview.contains(&dpi_label(900)));
        assert!(!preview.contains(tr("Final scan")));
        let full = scan_label(3600, true);
        assert!(full.contains(tr("Final scan")) && full.contains(&dpi_label(3600)));
        assert!(full.ends_with(" + IR") && !full.contains(&dpi_label(900)));
        assert_ne!(preview, scan_label(900, false));
    }
}
