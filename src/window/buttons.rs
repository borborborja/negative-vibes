//! A scanner gesture belongs to the window and the roll that were active
//! when the worker was armed. Preferences is a read-only panel tester.
use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;
use nv_acquire::event::{ButtonPress, ButtonWatch, ScanButton};
use nv_process::ImageType;

use super::{Window, batch::AdvanceSelection, guided_ui, imp::ScanUiState};
use crate::i18n::tr;
use crate::prefs::buttons::{Action, ButtonProfile, Slot};

impl Slot {
    pub fn button_name(self) -> &'static str {
        match self.0 {
            ScanButton::Scan => "QuickScan",
            ScanButton::IntelliScan => "IntelliScan",
        }
    }

    pub fn press_name(self) -> &'static str {
        match self.1 {
            ButtonPress::Single => tr("Single Press"),
            ButtonPress::Double => tr("Double Press"),
        }
    }

    pub fn title(self) -> String {
        format!("{} · {}", self.button_name(), self.press_name())
    }
}

#[derive(PartialEq, Eq)]
enum Mode {
    Off,
    Test,
    Scan,
}

impl Window {
    fn button_mode(&self) -> Mode {
        let imp = self.imp();
        if imp.busy.get() || !imp.prefs.borrow().buttons.enabled || imp.device_buttons.get().is_none() || !self.device_ready() {
            return Mode::Off;
        }
        if let Some(prefs) = imp.button_preferences.upgrade().filter(|w| w.is_visible()) {
            return if prefs.is_active() && prefs.visible_page_name().as_deref() == Some("buttons") { Mode::Test } else { Mode::Off };
        }
        if self.is_active()
            && self.is_visible()
            && !imp.analysing.get()
            && !imp.calibrate_after_scan.get()
            && !gtk::Window::list_toplevels().iter().filter_map(|w| w.downcast_ref::<gtk::Window>()).any(|w| w.is_modal() && w.is_visible())
        {
            Mode::Scan
        } else {
            Mode::Off
        }
    }

    /// Keep a scanner available to other programs while we are in the
    /// background. A mode change also cancels a pending first press.
    pub(crate) fn refresh_button_watch(&self) {
        let imp = self.imp();
        let generation = imp.button_generation.get().wrapping_add(1);
        imp.button_generation.set(generation);
        let mode = self.button_mode();
        let settings = &imp.prefs.borrow().buttons;
        if let Some(status) = imp.button_status.upgrade() {
            status.set_subtitle(if !settings.enabled {
                tr("Scanner buttons are off")
            } else if imp.busy.get() {
                tr("Wait for the current scan to finish")
            } else if !self.device_ready() {
                tr("Connect a scanner to test its buttons")
            } else if imp.device_buttons.get().is_none() {
                tr("This scanner reports no supported buttons")
            } else if mode == Mode::Test {
                tr("Connecting to the buttons…")
            } else {
                tr("Button test paused")
            });
        }
        let Some(app) = self.application().and_downcast::<crate::application::Application>() else { return };
        let Some(worker) = app.imp().worker.get() else { return };
        if mode != Mode::Off
            && let Some(source) = imp.device_buttons.get()
            && let ScanUiState::Ready { device_name } = &*imp.scan_state.borrow()
        {
            worker.watch_buttons(ButtonWatch { device_name: device_name.clone(), source, double_ms: settings.double_ms, generation });
        } else {
            worker.stop_watching();
        }
    }

    pub(super) fn button_watch_status(&self, generation: u64, ready: bool) {
        if generation == self.imp().button_generation.get()
            && self.button_mode() == Mode::Test
            && let Some(row) = self.imp().button_status.upgrade()
        {
            row.set_subtitle(if ready { tr("Press and release a scanner button") } else { tr("Could not read the buttons. Check the connection and try again.") });
        }
    }

    pub(super) fn on_button_pressed(&self, slot: Slot, generation: u64) {
        let imp = self.imp();
        if generation != imp.button_generation.get() {
            return;
        }
        match self.button_mode() {
            Mode::Off => {}
            Mode::Test => {
                if let Some(row) = imp.button_status.upgrade() {
                    let count = imp.button_count.get().saturating_add(1);
                    imp.button_count.set(count);
                    row.set_subtitle(&format!("{}  ·  #{}", slot.title(), count));
                }
            }
            Mode::Scan => self.start_button_capture(slot),
        }
    }

    pub(super) fn capture_selection(&self) -> AdvanceSelection {
        AdvanceSelection { focus: self.selected(), frames: self.selected_indices(), banner: self.advancing() }
    }

    fn start_button_capture(&self, slot: Slot) {
        let imp = self.imp();
        let profile = imp.prefs.borrow().buttons.profiles[slot.index()].clone();
        let action = profile.action;
        if action == Action::Disabled || imp.busy.get() || !self.device_ready() {
            return;
        }
        let previous = self.capture_selection();
        if !previous.banner && previous.frames.len() > 1 {
            self.show_toast(tr("Select one frame to use the scanner buttons"));
            return;
        }
        let (raw, preview, empty) = {
            let roll = imp.roll.borrow();
            let frame = previous.focus.and_then(|idx| roll.as_ref()?.frame(idx));
            (frame.is_some_and(|f| f.raw.is_some()), frame.is_some_and(|f| f.preview.is_some()), frame.is_some_and(|f| f.raw.is_none() && f.preview.is_none()))
        };
        // A preview which is still loading does not yet have a reliable crop.
        if !previous.banner && !raw && preview && !imp.preview_ready.get() && action != Action::Preview {
            self.show_toast(tr("Wait for the preview to load"));
            return;
        }
        self.outside_guide();
        imp.button_capture.replace(Some(profile));
        if action == Action::Preview {
            self.start_preview();
        } else if previous.banner || (!raw && preview) {
            // Complete the current preview with its crop, or honour the
            // manual-advance banner even if an older photo is selected.
            let before = imp.batch_raw_only.replace(action == Action::Raw);
            self.start_final_scan();
            imp.batch_raw_only.set(before);
        } else if self.save_before_switch()
            && let Some(idx) = self.ensure_roll_and_frame(!empty)
        {
            // Direct scan without a preview. Never overwrite a finished raw.
            if !empty {
                imp.advance_from.replace(Some(previous));
            }
            imp.raw_only.set(action == Action::Raw);
            self.start_final_scan_of(idx, None);
        }
        if !imp.busy.get() {
            imp.button_capture.take();
        } else if action == Action::Preview {
            self.show_toast(&format!("{} · {}", slot.title(), tr("Preview")));
        } else if let Some(idx) = imp.scan_target.get() {
            let film = self.capture_film().unwrap_or_else(|| self.effective_params(idx).image_type);
            let kind = match film {
                ImageType::ColourNegative => tr("Colour Negative"),
                ImageType::BwNegative => tr("B&W Negative"),
                ImageType::Positive => tr("Slide"),
                ImageType::Kodachrome => "Kodachrome",
            };
            let infrared = if self.scan_with_ir() { "IR" } else { tr("No IR") };
            let raw = if action == Action::Raw { format!(" · {}", tr("RAW Only")) } else { String::new() };
            self.show_toast(&format!("{} · {kind} · {infrared}{raw}", slot.title()));
        }
    }

    pub(super) fn capture_dpi(&self, fallback: u32) -> u32 {
        self.imp().button_capture.borrow().as_ref().filter(|p| p.custom && p.dpi > 0).map_or(fallback, |p| guided_ui::fit_dpi(&self.resolutions(), p.dpi))
    }

    pub(super) fn capture_film(&self) -> Option<ImageType> {
        self.imp().button_capture.borrow().as_ref().filter(|p| p.custom).and_then(|p| p.film)
    }

    /// Commit only after the TIFF was written, before rendering or exporting.
    /// The user may be editing an entirely different photo at this point.
    pub(super) fn apply_button_film(&self, idx: u32) {
        let imp = self.imp();
        let Some((film, stock)) = imp.button_capture.borrow().as_ref().and_then(|p| p.film_override(&self.film_profile_list())) else { return };
        if let Some(frame) = imp.roll.borrow_mut().as_mut().and_then(|r| r.frame_mut(idx)) {
            frame.overrides.image_type = Some(film);
            frame.overrides.profile = Some(stock);
        }
    }

    pub(super) fn roll_button_profile(&self, action: Action) -> ButtonProfile {
        let imp = self.imp();
        let roll = imp.roll.borrow();
        let film = roll.as_ref().and_then(|r| r.settings.process.image_type).unwrap_or(ImageType::ColourNegative);
        let stock = roll.as_ref().and_then(|r| r.settings.process.profile.clone()).unwrap_or_default();
        let infrared = roll.as_ref().and_then(|r| r.settings.with_ir).unwrap_or_else(|| imp.with_ir.get()) && film.supports_infrared();
        let samples = roll.as_ref().and_then(|r| r.settings.samples).unwrap_or_else(|| imp.samples.get());
        let long_exposure = roll.as_ref().map_or_else(|| imp.long_exposure.get(), |r| r.settings.long_exposure);
        ButtonProfile {
            action,
            custom: true,
            dpi: if action == Action::Preview { self.preview_dpi() } else { self.scan_dpi() },
            film: Some(film),
            stock,
            infrared,
            samples,
            long_exposure,
        }
    }
}
