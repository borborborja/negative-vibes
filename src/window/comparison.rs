//! The comparison buttons control the view only. The check button is the
//! one that edits the saved dust mode, using the normal scope and undo path.

use std::cell::Cell;

use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;
use nv_process::{DustMethod, DustMode, ProcessParams};

use super::{Window, history::Scope};
use crate::i18n::tr;

pub struct Comparison {
    bar: gtk::Box,
    views: [(DustMode, gtk::ToggleButton); 3],
    apply: gtk::CheckButton,
    syncing: Cell<bool>,
    // Reset the view on changing frame, method or saved mode, including undo.
    saved: Cell<Option<(Option<u32>, DustMethod, DustMode)>>,
    view: Cell<DustMode>,
}

impl Window {
    pub(super) fn build_comparison(&self) -> gtk::Box {
        let bar = gtk::Box::builder().halign(gtk::Align::Center).spacing(16).margin_top(6).margin_bottom(6).visible(false).build();
        let buttons = gtk::Box::builder().halign(gtk::Align::Center).css_classes(["linked"]).build();
        let views = [
            (DustMode::Off, tr("Before"), tr("Preview without dust removal (Ctrl+B)")),
            (DustMode::Correct, tr("After"), tr("Preview with dust removal (Ctrl+B)")),
            (DustMode::Mark, tr("Mask"), tr("Highlight the areas to repair without changing the export")),
        ]
        .map(|(mode, label, tip)| {
            let button = gtk::ToggleButton::builder().label(label).tooltip_text(tip).build();
            buttons.append(&button);
            let weak = self.downgrade();
            button.connect_toggled(move |b| {
                if b.is_active()
                    && let Some(win) = weak.upgrade()
                {
                    win.preview_dust(mode);
                }
            });
            (mode, button)
        });
        for (_, button) in &views[1..] {
            button.set_group(Some(&views[0].1));
        }
        let apply =
            gtk::CheckButton::builder().halign(gtk::Align::Center).tooltip_text(tr("Save this choice for future exports. The original scan and mask are kept either way.")).build();
        let weak = self.downgrade();
        apply.connect_toggled(move |b| {
            let Some(win) = weak.upgrade() else { return };
            let Some(c) = win.imp().comparison.get() else { return };
            if c.syncing.get() || c.saved.get().is_none() {
                return;
            }
            let Some(mut params) = win.imp().proc_params.borrow().clone() else { return };
            params.dust.mode = if b.is_active() { DustMode::Correct } else { DustMode::Off };
            win.commit_params(params);
        });
        bar.append(&buttons);
        bar.append(&apply);
        let _ = self.imp().comparison.set(Comparison { bar: bar.clone(), views, apply, syncing: Cell::new(false), saved: Cell::new(None), view: Cell::new(DustMode::Off) });
        bar
    }

    pub(super) fn sync_comparison(&self) {
        let imp = self.imp();
        let Some(c) = imp.comparison.get() else { return };
        let params = imp.proc_params.borrow();
        let proxy = imp.proxy.borrow();
        let usable = params.as_ref().filter(|p| proxy.as_ref().is_some_and(|px| p.can_detect_dust(px.ir.is_some())));
        let Some(p) = usable else {
            if c.saved.take().is_some() && proxy.is_some() {
                self.invalidate_comparison();
            }
            c.bar.set_visible(false);
            return;
        };
        let key = (self.selected(), p.dust.method, p.dust.mode);
        if c.saved.replace(Some(key)) != Some(key) {
            c.view.set(p.dust.mode);
            self.invalidate_comparison();
        }
        c.syncing.set(true);
        for (mode, button) in &c.views {
            if *mode == c.view.get() {
                button.set_active(true);
            }
        }
        let active = p.dust.mode == DustMode::Correct;
        let selection = self.selected_indices();
        let multi = selection.len() > 1;
        let label = if imp.scope.get() == Scope::Roll {
            tr("Correct the roll")
        } else if multi {
            tr("Correct selection")
        } else if p.uses_infrared() && proxy.as_ref().is_some_and(|px| px.ir.is_some()) {
            tr("Apply IR correction")
        } else {
            tr("Apply dust removal")
        };
        c.apply.set_label(Some(label));
        c.apply.set_sensitive(p.dust.method != DustMethod::Infrared || !p.dust.include.is_empty() || self.selection_allows_ir());
        c.apply.set_active(active);
        c.apply.set_inconsistent(
            multi
                && imp.roll.borrow().as_ref().is_some_and(|r| {
                    selection.iter().filter_map(|&i| r.frame(i)).any(|f| {
                        let mode = f.overrides.dust_mode.or(r.settings.process.dust_mode).unwrap_or_default();
                        (mode == DustMode::Correct) != active
                    })
                }),
        );
        c.bar.set_visible(true);
        c.syncing.set(false);
    }

    pub(super) fn toggle_comparison(&self) {
        if let Some(c) = self.imp().comparison.get() {
            self.preview_dust(if c.view.get() == DustMode::Off { DustMode::Correct } else { DustMode::Off });
        }
    }

    fn preview_dust(&self, mode: DustMode) {
        let Some(c) = self.imp().comparison.get() else { return };
        if c.syncing.get() || c.saved.get().is_none() || c.view.replace(mode) == mode {
            return;
        }
        self.invalidate_comparison();
        self.refresh_canvas();
    }

    fn invalidate_comparison(&self) {
        let imp = self.imp();
        // A late full-resolution result must not hide a change on the canvas.
        imp.hq_gen.set(imp.hq_gen.get().wrapping_add(1));
        imp.loupe_gen.set(imp.loupe_gen.get().wrapping_add(1));
        if let Some(pic) = imp.hq_picture.borrow().as_ref() {
            pic.set_visible(false);
        }
        if let Some(pic) = imp.loupe_picture.borrow().as_ref() {
            pic.set_paintable(None::<&gtk::gdk::Paintable>);
        }
        if let Some(spinner) = imp.loading_picture.borrow().as_ref() {
            spinner.start();
        }
    }

    /// Keep a temporary comparison out of history, copied edits and exports.
    /// The main view, full-quality overlay and loupe all use these parameters.
    pub(super) fn display_params(&self) -> Option<ProcessParams> {
        let mut p = self.imp().proc_params.borrow().clone()?;
        if let Some(c) = self.imp().comparison.get().filter(|c| c.saved.get().is_some()) {
            p.dust.mode = c.view.get();
        }
        Some(p)
    }
}
