//! Preferences → Buttons. The overview keeps all four assignments visible.
//! A subpage edits one binding and updates its summary as changes are saved.
use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;
use nv_process::ImageType;

use super::{Save, Window, combo, dpi_label, spin, switch};
use crate::i18n::tr;
use crate::prefs::buttons::{Action, ButtonProfile, Slot, WINDOWS};
use crate::window::{FILM_TYPE_SHORT_LABELS, scan_settings::MAX_PASSES_DPI};

const ACTIONS: [Action; 4] = [Action::Scan, Action::Preview, Action::Raw, Action::Disabled];
const FILMS: [ImageType; 4] = [ImageType::ColourNegative, ImageType::BwNegative, ImageType::Positive, ImageType::Kodachrome];

fn action_name(action: Action) -> &'static str {
    match action {
        Action::Scan => tr("Final scan"),
        Action::Preview => tr("Preview"),
        Action::Raw => tr("RAW Only"),
        Action::Disabled => tr("Disabled"),
    }
}

fn summary(p: &ButtonProfile) -> String {
    let mut parts = vec![action_name(p.action).to_owned()];
    if p.action == Action::Disabled {
        return parts[0].clone();
    }
    if !p.custom {
        if p.action != Action::Preview {
            parts.push(tr("Roll settings").into());
        }
    } else {
        let film = p.film.and_then(|film| FILMS.iter().position(|f| *f == film));
        parts.push(film.map_or(tr("Roll film"), |i| tr(FILM_TYPE_SHORT_LABELS[i])).into());
        if p.action != Action::Preview {
            parts.push(if p.infrared { tr("IR if available") } else { tr("No IR") }.into());
        }
        if p.dpi > 0 {
            parts.push(dpi_label(p.dpi));
        }
    }
    parts.join(" · ")
}

fn suffix(label: &str) -> gtk::Button {
    gtk::Button::builder().label(label).valign(gtk::Align::Center).build()
}

impl Window {
    pub(super) fn buttons_page(&self, prefs: &adw::PreferencesWindow, save: &Save) -> adw::PreferencesPage {
        let imp = self.imp();
        let settings = imp.prefs.borrow().buttons.clone();
        let page = adw::PreferencesPage::builder().name("buttons").title(tr("Buttons")).icon_name("input-keyboard-symbolic").build();
        let panel = adw::PreferencesGroup::new();
        let enabled = switch(
            tr("Use Scanner Buttons"),
            tr("Test the buttons here without scanning. Close Preferences and keep the main window active to scan."),
            settings.enabled,
            save,
            |p, v| p.buttons.enabled = v,
        );
        panel.add(&enabled);
        let at = WINDOWS.iter().position(|&n| n == settings.double_ms).unwrap_or(1);
        let interval = combo(tr("Time Between Presses"), "", &WINDOWS.map(|n| format!("{n} ms")), at, save, |p, i| p.buttons.double_ms = WINDOWS[i]);
        panel.add(&interval);
        let status = adw::ActionRow::builder().title(tr("Button Test")).build();
        let retry = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text(tr("Try Again")).valign(gtk::Align::Center).css_classes(["flat"]).build();
        status.add_suffix(&retry);
        panel.add(&status);
        page.add(&panel);
        imp.button_preferences.set(Some(prefs));
        imp.button_status.set(Some(&status));
        imp.button_count.set(0);
        let weak = self.downgrade();
        let refresh = move || {
            if let Some(win) = weak.upgrade() {
                win.refresh_button_watch();
            }
        };
        let rearm = refresh.clone();
        enabled.connect_active_notify(move |_| rearm());
        let rearm = refresh.clone();
        interval.connect_selected_notify(move |_| rearm());
        let rearm = refresh.clone();
        retry.connect_clicked(move |_| rearm());
        let rearm = refresh.clone();
        prefs.connect_visible_page_notify(move |_| rearm());
        prefs.connect_is_active_notify(move |_| refresh());

        for pair in Slot::ALL.as_chunks::<2>().0 {
            let group = adw::PreferencesGroup::builder().title(pair[0].button_name()).build();
            for &slot in pair {
                let row = adw::ActionRow::builder().title(slot.press_name()).subtitle(summary(&settings.profiles[slot.index()])).use_markup(false).activatable(true).build();
                row.set_widget_name(&format!("scanner-button-{}", slot.index()));
                let count = gtk::Label::builder().label(if slot.index() % 2 == 0 { "1×" } else { "2×" }).css_classes(["heading", "accent"]).build();
                row.add_prefix(&count);
                row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
                let (win, parent, save) = (self.downgrade(), prefs.downgrade(), save.clone());
                row.connect_activated(move |row| {
                    let Some(parent) = parent.upgrade() else { return };
                    let view = adw::ToolbarView::new();
                    view.add_top_bar(&adw::HeaderBar::new());
                    let editor = Editor { win: win.clone(), view: view.downgrade(), row: row.downgrade(), slot, save: save.clone() };
                    editor.populate();
                    parent.push_subpage(&adw::NavigationPage::new(&view, &slot.title()));
                });
                group.add(&row);
            }
            page.add(&group);
        }
        page
    }
}

#[derive(Clone)]
struct Editor {
    win: glib::WeakRef<Window>,
    view: glib::WeakRef<adw::ToolbarView>,
    row: glib::WeakRef<adw::ActionRow>,
    slot: Slot,
    save: Save,
}

impl Editor {
    fn save_and_summarise(&self) -> Save {
        let editor = self.clone();
        Rc::new(move |change| {
            (editor.save)(change);
            if let (Some(row), Some(win)) = (editor.row.upgrade(), editor.win.upgrade()) {
                row.set_subtitle(&summary(&win.imp().prefs.borrow().buttons.profiles[editor.slot.index()]));
            }
        })
    }

    fn replace(&self, profile: &ButtonProfile) {
        self.save_and_summarise()(&|p| p.buttons.profiles[self.slot.index()] = profile.clone());
        self.populate();
    }

    fn populate(&self) {
        let (Some(win), Some(view)) = (self.win.upgrade(), self.view.upgrade()) else { return };
        let page = adw::PreferencesPage::new();
        let index = self.slot.index();
        let profile = win.imp().prefs.borrow().buttons.profiles[index].clone();
        let save = self.save_and_summarise();
        let action = combo(tr("On Press"), "", &ACTIONS.map(|a| action_name(a).into()), ACTIONS.iter().position(|a| *a == profile.action).unwrap(), &save, move |p, i| {
            p.buttons.profiles[index].action = ACTIONS[i]
        });
        let custom =
            switch(tr("Customise Capture"), tr("Apply these settings only to the frame you capture."), profile.custom, &save, move |p, on| p.buttons.profiles[index].custom = on);
        let choice = adw::PreferencesGroup::new();
        choice.add(&action);
        choice.add(&custom);
        page.add(&choice);

        let details = adw::PreferencesGroup::builder().title(tr("Capture")).build();
        let mut steps = win.resolutions();
        if !win.device_ready() {
            // Both native OpticFilm steps must also be selectable offline.
            steps.extend([900, 1800]);
            steps.sort_unstable();
            steps.dedup();
        }
        if profile.dpi != 0 && !steps.contains(&profile.dpi) {
            steps.push(profile.dpi);
            steps.sort_unstable();
        }
        steps.insert(0, 0);
        let at = steps.iter().position(|d| *d == profile.dpi).unwrap_or(0);
        let labels: Vec<_> = steps.iter().map(|d| if *d == 0 { tr("Automatic").to_owned() } else { dpi_label(*d) }).collect();
        let dpi = combo(tr("Resolution"), "", &labels, at, &save, move |p, i| p.buttons.profiles[index].dpi = steps[i]);
        details.add(&dpi);
        let labels: Vec<_> = std::iter::once(tr("Roll film")).chain(FILM_TYPE_SHORT_LABELS.map(tr)).map(String::from).collect();
        let at = FILMS.iter().position(|&f| Some(f) == profile.film).map_or(0, |i| i + 1);
        let film = combo(tr("Film Type"), "", &labels, at, &save, move |p, i| {
            let binding = &mut p.buttons.profiles[index];
            binding.film = i.checked_sub(1).map(|i| FILMS[i]);
            binding.stock.clear();
        });
        details.add(&film);
        let stock = adw::ComboRow::builder().title(tr("Film Profile")).use_markup(false).build();
        details.add(&stock);
        let ir = switch(tr("Capture Infrared"), "", profile.infrared, &save, move |p, on| p.buttons.profiles[index].infrared = on);
        details.add(&ir);
        let samples = spin(tr("Samples"), "", profile.samples as f64, (1., 8., 1.), &save, move |p, n| p.buttons.profiles[index].samples = n as u8);
        details.add(&samples);
        let me = switch(tr("Multi-Exposure"), "", profile.long_exposure.is_some(), &save, move |p, on| p.buttons.profiles[index].long_exposure = on.then_some(2.5));
        details.add(&me);
        let long = adw::SpinRow::builder()
            .title(tr("Long Exposure"))
            .subtitle(tr("Times the normal exposure"))
            .digits(1)
            .adjustment(&gtk::Adjustment::new(f64::from(profile.long_exposure.unwrap_or(2.5)), 1.5, 4., 0.1, 0.5, 0.))
            .build();
        let write = save.clone();
        long.connect_value_notify(move |row| {
            write(&|p| {
                if let Some(value) = &mut p.buttons.profiles[index].long_exposure {
                    *value = row.value() as f32;
                }
            });
        });
        details.add(&long);
        page.add(&details);

        // Rebuild only the list of compatible emulsions when film changes.
        // Signals from replacing that list must never overwrite a saved id.
        let updating = Rc::new(Cell::new(false));
        let ids = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let update_stock = {
            let (ids, updating, profiles) = (ids.clone(), updating.clone(), win.film_profile_list());
            let weak = stock.downgrade();
            move |film: Option<ImageType>, selected: &str| {
                let Some(row) = weak.upgrade() else { return };
                row.set_visible(film.is_some());
                let Some(film) = film else { return };
                let names = gtk::StringList::new(&[tr("Generic")]);
                let mut options = vec![String::new()];
                for p in profiles.iter().filter(|p| p.vendor != "Generic" && ButtonProfile::matches(film, p)) {
                    names.append(&format!("{} {}", p.vendor, p.name));
                    options.push(p.id.clone());
                }
                let at = options.iter().position(|id| id == selected).unwrap_or(0);
                updating.set(true);
                ids.replace(options);
                row.set_model(Some(&names));
                row.set_selected(at as u32);
                updating.set(false);
            }
        };
        update_stock(profile.film, &profile.stock);
        let write = save.clone();
        stock.connect_selected_notify(move |row| {
            if !updating.get()
                && let Some(id) = ids.borrow().get(row.selected() as usize)
            {
                write(&|p| p.buttons.profiles[index].stock.clone_from(id));
            }
        });
        film.connect_selected_notify(move |row| {
            update_stock(row.selected().checked_sub(1).and_then(|i| FILMS.get(i as usize).copied()), "");
        });

        let refresh = glib::clone!(
            #[weak]
            win,
            #[weak]
            action,
            #[weak]
            custom,
            #[weak]
            details,
            #[weak]
            ir,
            #[weak]
            samples,
            #[weak]
            me,
            #[weak]
            long,
            #[weak]
            dpi,
            move || {
                let imp = win.imp();
                let p = imp.prefs.borrow().buttons.profiles[index].clone();
                let enabled = p.action != Action::Disabled;
                let final_scan = p.action != Action::Preview;
                action.set_subtitle(match p.action {
                    Action::Scan | Action::Raw => tr("Completes the current preview or adds a new frame to the roll."),
                    Action::Preview => tr("Check the crop before scanning this frame."),
                    Action::Disabled => "",
                });
                custom.set_visible(enabled);
                details.set_visible(enabled && p.custom);
                let resolution =
                    if p.dpi == 0 { if final_scan { win.scan_dpi() } else { win.preview_dpi() } } else { crate::window::guided_ui::fit_dpi(&win.resolutions(), p.dpi) };
                let automatic = if final_scan { tr("Roll resolution") } else { tr("Preview Resolution") };
                if p.dpi == 0 {
                    dpi.set_subtitle(&format!("{automatic} · {}", dpi_label(resolution)));
                } else if win.device_ready() && resolution != p.dpi {
                    dpi.set_subtitle(&format!("{} · {}", tr("On this scanner"), dpi_label(resolution)));
                } else {
                    dpi.set_subtitle("");
                }
                let allowed = p.film.is_none_or(|film| film.supports_infrared());
                ir.set_visible(final_scan);
                ir.set_sensitive(allowed);
                ir.set_active(allowed && p.infrared);
                ir.set_subtitle(if !allowed {
                    tr("Infrared is off for this film type")
                } else if win.device_ready() && !imp.device_ir.get() {
                    tr("Unavailable on this scanner")
                } else {
                    tr("For colour negatives on compatible scanners")
                });
                let multi = resolution <= MAX_PASSES_DPI;
                samples.set_visible(final_scan);
                samples.set_sensitive(multi);
                samples.set_subtitle(if multi { "" } else { tr("Above 3600 ppi the scanner makes one pass") });
                me.set_visible(final_scan && (!win.device_ready() || imp.device_exposure.get() || p.long_exposure.is_some()));
                me.set_sensitive(multi);
                me.set_subtitle(if win.device_ready() && !imp.device_exposure.get() { tr("Unavailable on this scanner") } else { "" });
                long.set_visible(me.is_visible() && multi && p.long_exposure.is_some());
                if let Some(exposure) = p.long_exposure {
                    long.set_value(f64::from(exposure));
                }
            }
        );
        refresh();
        for row in [&action, &film, &dpi] {
            let update = refresh.clone();
            row.connect_selected_notify(move |_| update());
        }
        for row in [&custom, &me] {
            let update = refresh.clone();
            row.connect_active_notify(move |_| update());
        }
        self.add_profiles(&page, &win);
        view.set_content(Some(&page));
        crate::window::chrome::label_icon_buttons(page.upcast_ref());
    }

    fn add_profiles(&self, page: &adw::PreferencesPage, win: &Window) {
        let group = adw::PreferencesGroup::builder().title(tr("Profiles")).build();
        let tools = gtk::Box::builder().spacing(8).homogeneous(true).build();
        let copy = suffix(tr("Copy from Current Roll"));
        copy.set_sensitive(win.imp().roll.borrow().is_some());
        let editor = self.clone();
        copy.connect_clicked(move |_| {
            let Some(win) = editor.win.upgrade() else { return };
            let action = win.imp().prefs.borrow().buttons.profiles[editor.slot.index()].action;
            let action = if action == Action::Disabled { Action::Scan } else { action };
            editor.replace(&win.roll_button_profile(action));
        });
        let reset = suffix(tr("Reset This Press"));
        let editor = self.clone();
        reset.connect_clicked(move |_| editor.replace(&editor.slot.initial()));
        tools.append(&copy);
        tools.append(&reset);
        crate::window::chrome::let_buttons_shrink(&tools);
        group.add(&tools);
        page.add(&group);

        let saved = adw::PreferencesGroup::builder().title(tr("Saved Profiles")).description(tr("Apply a copy to this press. Each assignment keeps its own settings.")).build();
        let entry = adw::EntryRow::builder().title(tr("New Profile Name")).build();
        let save = suffix(tr("Save"));
        save.set_sensitive(false);
        entry.add_suffix(&save);
        let update = glib::clone!(
            #[weak]
            save,
            #[weak]
            win,
            move |row: &adw::EntryRow| {
                let name = row.text();
                let name = name.trim();
                let used = win.imp().prefs.borrow().buttons.saved.contains_key(name);
                save.set_sensitive(!name.is_empty() && name.chars().count() <= 60 && !used);
                save.set_tooltip_text(used.then(|| tr("Choose a different name")));
            }
        );
        entry.connect_changed(update);
        let editor = self.clone();
        save.connect_clicked(glib::clone!(
            #[weak]
            entry,
            move |_| {
                let name = entry.text().trim().to_owned();
                (editor.save)(&|p| {
                    let b = &mut p.buttons;
                    b.saved.entry(name.clone()).or_insert_with(|| b.profiles[editor.slot.index()].clone());
                });
                editor.populate();
            }
        ));
        saved.add(&entry);
        for (name, p) in &win.imp().prefs.borrow().buttons.saved {
            let row = adw::ActionRow::builder().title(name).title_lines(1).use_markup(false).subtitle(summary(p)).build();
            let apply = suffix(tr("Apply"));
            let (editor, profile) = (self.clone(), p.clone());
            apply.connect_clicked(move |_| editor.replace(&profile));
            let delete = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text(tr("Delete")).valign(gtk::Align::Center).css_classes(["flat"]).build();
            let (editor, name) = (self.clone(), name.clone());
            delete.connect_clicked(move |button| {
                let Some(parent) = button.root().and_downcast::<gtk::Window>() else { return };
                let dialog = adw::MessageDialog::builder().transient_for(&parent).modal(true).heading(tr("Delete Saved Profile?")).body(&name).build();
                dialog.add_responses(&[("cancel", tr("Cancel")), ("delete", tr("Delete"))]);
                dialog.set_close_response("cancel");
                dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
                let (editor, name) = (editor.clone(), name.clone());
                dialog.connect_response(Some("delete"), move |_, _| {
                    (editor.save)(&|p| {
                        p.buttons.saved.remove(&name);
                    });
                    editor.populate();
                });
                dialog.present();
            });
            row.add_suffix(&apply);
            row.add_suffix(&delete);
            saved.add(&row);
        }
        page.add(&saved);
    }
}
