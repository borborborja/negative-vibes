//! GTK integration test. The app here has no worker; synthetic SANE events
//! exercise the real UI, TIFF writers and asynchronous frame loader.
use super::*;
use std::time::{Duration, Instant};

#[track_caller]
pub(super) fn wait_for(ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(45), "UI did not settle");
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

pub(super) fn snapshot(widget: &impl IsA<gtk::Window>, name: &str) {
    let Some(dir) = std::env::var_os("NV_UI_SNAPSHOTS") else { return };
    let widget = widget.upcast_ref::<gtk::Window>();
    let start = Instant::now();
    wait_for(|| start.elapsed() > Duration::from_millis(220));
    let image = gtk::WidgetPaintable::new(Some(widget));
    let shot = gtk::Snapshot::new();
    image.snapshot(&shot, f64::from(widget.width()), f64::from(widget.height()));
    if let Some(node) = shot.to_node() {
        let texture = widget.renderer().unwrap().render_texture(&node, None);
        texture.save_to_png(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
    }
}

pub(super) fn feed_image(win: &Window, value: u8) {
    win.handle_scan_event(ScanEvent::ScanStarted { width_px: 96, height_px: Some(64), bytes_per_line: 96 * 3, depth: 8, channels: 3 });
    win.handle_scan_event(ScanEvent::DataChunk { offset: 0, data: vec![value; 96 * 64 * 3] });
}

#[test]
#[ignore = "Needs a GTK display: run with xvfb-run and dbus-run-session"]
fn edit_selection_during_scan_and_switch_rolls() {
    adw::init().unwrap();
    let app = gtk::Application::builder().application_id("io.github.cschalle.NegativeVibes.UITest").flags(gio::ApplicationFlags::NON_UNIQUE).build();
    app.register(None::<&gio::Cancellable>).unwrap();
    for name in ["preview", "scan", "cancel-scan"] {
        app.add_action(&gio::SimpleAction::new(name, None));
    }
    let dir = std::env::temp_dir().join(format!("nv-window-{}", glib::uuid_string_random()));
    crate::prefs::TEST_PATH.set(dir.join("preferences.json")).unwrap();
    let win = Window::new(&app);
    let imp = win.imp();
    imp.scan_state.replace(imp::ScanUiState::Ready { device_name: "test:0".into() });
    imp.prefs.borrow_mut().completion_sound = false;
    imp.google_token_checked.set(true);
    assert!(win.create_named_roll(&dir, "Estiu", false));
    let old = imp.roll_root.borrow().clone().unwrap();
    imp.roll.borrow_mut().as_mut().unwrap().settings.export.after_scan = false;
    win.present();
    // Let libadwaita apply its responsive breakpoints before the test
    // starts toggling sidebars or feeding synthetic acquisition events.
    let ticks = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = ticks.clone();
    win.add_tick_callback(move |_, _| {
        count.set(count.get() + 1);
        if count.get() >= 2 { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
    });
    wait_for(|| ticks.get() >= 2);
    imp.scanner_name.replace("Plustek OpticFilm 8200i".into());
    snapshot(&win, "start");
    imp.image_type_row.borrow().as_ref().unwrap().set_selected(1);
    assert_eq!(win.effective_params(1).image_type, nv_process::params::ImageType::BwNegative);
    for idx in 1..=3 {
        win.start_preview();
        assert_eq!(imp.scan_target.get(), Some(idx));
        feed_image(&win, 20 * idx as u8);
        if idx == 3 {
            win.select_frame(1);
            wait_for(|| win.has_image());
        }
        win.handle_scan_event(ScanEvent::ScanDone);
        wait_for(|| !imp.busy.get());
        if idx == 3 {
            assert_eq!(win.selected(), Some(1));
            win.select_frame(3);
            wait_for(|| win.has_image());
        }
        assert!(imp.preview_ready.get());
        win.start_final_scan();
        assert_eq!(imp.scan_target.get(), Some(idx));
        feed_image(&win, 30 * idx as u8);
        if idx == 3 {
            let list = imp.frame_list.borrow().clone().unwrap();
            assert!(list.is_sensitive());
            assert!(!list.activates_on_single_click());
            win.select_frame(1);
            wait_for(|| win.has_image());
            assert_eq!(win.selected_indices(), [1]);
            let mut first = imp.proc_params.borrow().clone().unwrap();
            first.conversion.exposure = 0.5;
            win.commit_params(first);
            win.handle_scan_event(ScanEvent::Progress(0.75));
            assert_eq!(win.effective_params(1).conversion.exposure, 0.5);
            assert_ne!(win.effective_params(3).conversion.exposure, 0.5);
            assert_eq!(imp.scan_target.get(), Some(3));
            list.select_row(Some(&list.row_at_index(1).unwrap()));
            assert_eq!(win.selected_indices(), [1, 2]);
            wait_for(|| win.has_image());
            assert!(!win.create_named_roll(&dir, "Busy", false));
            rotate_from_context_menu(&win);
            assert_eq!([win.orientation_of(1).rotation, win.orientation_of(2).rotation, win.orientation_of(3).rotation], [1, 1, 0]);
            let mut params = imp.proc_params.borrow().clone().unwrap();
            params.conversion.exposure = 1.25;
            win.commit_params(params);
            for i in [1, 2] {
                assert_eq!(win.effective_params(i).conversion.exposure, 1.25);
            }
            assert_ne!(win.effective_params(3).conversion.exposure, 1.25);
            win.do_undo();
            assert_eq!(win.effective_params(1).conversion.exposure, 0.5);
            assert_ne!(win.effective_params(2).conversion.exposure, 1.25);
            win.do_undo();
            assert_eq!(win.orientation_of(1).rotation, 0);
            win.do_redo();
            win.do_redo();
            assert_eq!(win.orientation_of(2).rotation, 1);
            assert_eq!(win.effective_params(1).conversion.exposure, 1.25);
            snapshot(&win, "scanning");
        }
        let first = imp.thumb_widgets.borrow()[&1].0.clone();
        win.handle_scan_event(ScanEvent::ScanDone);
        wait_for(|| !imp.busy.get());
        if idx == 3 {
            assert_eq!(imp.thumb_widgets.borrow()[&1].0, first);
            assert_eq!(imp.scan_target.get(), None);
        }
    }
    assert_eq!(win.selected_indices(), [1, 2]);
    assert_eq!(imp.frame_list.borrow().as_ref().unwrap().selected_rows().len(), 2);
    assert!(!imp.preview_ready.get());
    check_metadata(&win);
    check_mixed_locations(&win);
    imp.roll.borrow_mut().as_mut().unwrap().settings.export.folder = Some(dir.join("exports"));
    imp.prefs.borrow_mut().open_after_export = false;
    win.queue_export(&[1, 2]);
    let source = win.frame_source(1).unwrap().path;
    assert_ne!(win.capture_path(source.clone(), 1), source, "a re-scan cannot replace a queued original");
    assert!(win.create_named_roll(&dir, "Estiu", false));
    wait_for(|| imp.export_jobs.borrow().iter().all(|job| matches!(job.state, super::export::JobState::Done(_))));
    assert_eq!(RollStore::open(&old).unwrap().exports().len(), 2);
    assert!(RollStore::open(imp.roll_root.borrow().as_ref().unwrap()).unwrap().exports().is_empty());
    assert_ne!(imp.roll_root.borrow().as_ref(), Some(&old));
    assert!(!win.has_image());
    assert!(win.selected_indices().is_empty());
    assert!(imp.roll.borrow().as_ref().unwrap().frames.is_empty());
    let saved = RollStore::open(&old).unwrap();
    for f in &saved.roll.frames {
        let buf = nv_store::RawReader::read(&saved.raw_path(&f.raw.as_ref().unwrap().filename)).unwrap();
        assert_eq!(buf.as_bytes()[0], f.index as u8 * 30);
    }
    win.open_roll_at(&old);
    wait_for(|| win.has_image());
    assert_eq!(win.orientation_of(1).rotation, 1);
    assert_eq!(win.effective_params(2).conversion.exposure, 1.25);
    assert_eq!(win.orientation_of(3).rotation, 0);
    assert_eq!(win.frame_metadata(1, &win.export_settings()).1.scanner, "Plustek OpticFilm 8200i");
    gio::prelude::ActionGroupExt::activate_action(&win, "copy-look", None);
    win.select_frame(3);
    wait_for(|| win.has_image());
    gio::prelude::ActionGroupExt::activate_action(&win, "paste-look", None);
    assert_eq!(win.effective_params(3).conversion.exposure, 1.25);
    assert_eq!(win.orientation_of(3).rotation, 0);
    gio::prelude::ActionGroupExt::activate_action(&win, "lock-film-base", None);
    assert!(win.effective_params(2).conversion.film_base.is_some());
    check_immich_queue(&win);
    if let Some(split) = imp.inner_split.borrow().as_ref() {
        split.set_show_sidebar(true);
    }
    snapshot(&win, "editing");
    for name in ["immich", "new-roll", "rename-roll", "rename-frame", "selection-metadata", "metadata", "export", "preferences"] {
        gio::prelude::ActionGroupExt::activate_action(&win, name, None);
        let dialogs = gtk::Window::list_toplevels();
        for dialog in dialogs.iter().filter_map(|w| w.downcast_ref::<gtk::Window>()) {
            if dialog.transient_for().is_some() && dialog.is_visible() {
                snapshot(dialog, name);
                dialog.close();
            }
        }
    }
    check_shared_raw(&win);
    check_scanner_picker(&win);
    // Two actual Plustek negatives supplied with the project, in a fresh
    // named roll. This also covers importing into a just-created directory.
    assert!(win.create_named_roll(&dir, "Tulipes", false));
    let samples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/plustek8200i");
    win.import_raw_files(vec![samples.join("tulip-600.pnm"), samples.join("tulip-600-repeat.pnm")]);
    wait_for(|| !imp.busy.get() && win.has_image() && imp.thumbs.borrow().len() == 2);
    assert_eq!(win.roll_name(), "Tulipes");
    gio::prelude::ActionGroupExt::activate_action(&win, "select-all-frames", None);
    assert_eq!(win.selected_indices(), [1, 2]);
    assert!(win.frame_metadata(2, &win.export_settings()).0.scanner.is_empty());
    assert_eq!(win.effective_params(1).image_type, nv_process::params::ImageType::ColourNegative);
    wait_for(|| imp.histogram.borrow().is_some() && !imp.render_busy.get());
    assert!(imp.canvas_picture.borrow().as_ref().unwrap().paintable().is_some());
    assert!(imp.last_rgb.borrow().2.len() > 300_000);
    snapshot(&win, "tulipes");
    check_dust_pair_export(&win);
    check_dust_comparison(&win, &dir);
    super::batch::check_advance_buttons(&win);
    check_infrared_guard(&win);
    check_ir_scan_default(&win, &dir);
    check_automatic_rotation(&win, &dir);
    check_immich_credentials(&win);
    check_scanner_buttons(&win, &dir);
    win.close();
    std::fs::remove_dir_all(dir).unwrap();
}

fn check_dust_pair_export(win: &Window) {
    let imp = win.imp();
    let dir = imp.roll_root.borrow().clone().unwrap().join("retouch");
    imp.roll.borrow_mut().as_mut().unwrap().settings.export.folder = Some(dir.clone());
    let settings = win.export_settings();
    let switch = |dialog: &gtk::Window, name: &str| find(dialog, &|r: &adw::SwitchRow| r.title() == tr(name)).unwrap();
    let button = |dialog: &gtk::Window| find(dialog, &|b: &gtk::Button| b.label().as_deref() == Some(tr("Export"))).unwrap();
    // Only the first input has a matching infrared file. Never substitute
    // software silently for the second member of a mixed selection.
    let dialog = show_dialog(win, "export");
    switch(&dialog, "Photo and dust mask").set_active(true);
    assert!(!button(&dialog).is_sensitive());
    dialog.close();

    imp.roll.borrow_mut().as_mut().unwrap().frame_mut(2).unwrap().overrides.dust_method = Some(nv_process::DustMethod::Software);
    let dialog = show_dialog(win, "export");
    switch(&dialog, "Send to Google Photos").set_active(true);
    switch(&dialog, "Send this export to Immich").set_active(true);
    set_field(&dialog, "File Name", "photo-{frame}");
    switch(&dialog, "Photo and dust mask").set_active(true);
    assert!(button(&dialog).is_sensitive());
    snapshot(&dialog, "dust-pair");
    let first = imp.export_jobs.borrow().len();
    button(&dialog).emit_clicked();
    assert_eq!(win.export_settings(), settings);
    assert_eq!(imp.export_jobs.borrow().len(), first + 2);
    wait_for(|| !win.exports_active());
    for job in &imp.export_jobs.borrow()[first..] {
        assert!(job.spec.is_none() && job.immich.is_none() && !job.settings.google_photos);
        let super::export::JobState::Done(photo) = &job.state else { panic!("{:?}", job.state) };
        assert!(photo.starts_with(&dir) && photo.is_file());
        assert!(photo.with_file_name(format!("photo-{}-dust-mask.png", job.frame)).is_file());
    }
    imp.roll.borrow_mut().as_mut().unwrap().frame_mut(2).unwrap().overrides.dust_method = None;
}

/// A scanner and an imported four-channel file both offer IR. Film type
/// must still gate acquisition and detection independently of the editor.
fn check_infrared_guard(win: &Window) {
    use nv_process::{DustMethod, params::ImageType};
    let imp = win.imp();
    assert_eq!(win.ensure_roll_and_frame(false), Some(1));
    win.set_scope(history::Scope::Frame);
    let mut buf = nv_image::FrameBuf::new(96, Some(64), 8, 4);
    buf.append(&[150; 96 * 64 * 4]);
    win.load_frame_buf_for_test(buf);
    let film = imp.image_type_row.borrow().clone().unwrap();
    let ir = imp.ir_row.borrow().clone().unwrap();
    let method = imp.dust_method_row.borrow().clone().unwrap();
    let mode = imp.dust_mode_row.borrow().clone().unwrap();
    let note = imp.dust_note_row.borrow().clone().unwrap();
    let toast = || imp.notification.borrow().as_ref().unwrap().title().unwrap();
    ir.set_active(true);
    assert!(win.scan_with_ir() && ir.is_sensitive() && mode.is_sensitive());
    for (index, kind) in [(1, ImageType::BwNegative), (2, ImageType::Positive), (3, ImageType::Kodachrome)] {
        film.set_selected(index);
        assert_eq!(win.effective_params(1).image_type, kind);
        assert_eq!(toast(), scan_settings::infrared_warning());
        assert!(!win.scan_with_ir() && !ir.is_active() && !ir.is_sensitive());
        assert!(!method.is_sensitive() && !mode.is_sensitive());
        assert!(note.property::<bool>("visible"));
        assert_eq!(note.subtitle().as_deref(), Some(scan_settings::infrared_warning()));
        ir.set_active(true);
        assert!(!ir.is_active() && !win.scan_with_ir());
        win.start_final_scan_of(1, None);
        assert!(!win.scan_with_ir());
        assert_eq!(toast(), tr("Scanning without infrared. Only colour negatives support infrared."));
        win.handle_scan_event(ScanEvent::Cancelled);
    }
    // Blocking IR does not edit the preference or silently run another filter.
    assert_eq!(win.effective_params(1).dust.method, DustMethod::Infrared);
    film.set_selected(0);
    assert!(ir.is_active() && win.scan_with_ir() && mode.is_sensitive());
    win.do_undo();
    assert!(!ir.is_active() && !mode.is_sensitive());
    note.activatable_widget().and_downcast::<gtk::Button>().unwrap().emit_clicked();
    assert_eq!(win.effective_params(1).dust.method, DustMethod::Software);
    assert!(mode.is_sensitive() && !method.is_sensitive());
    method.set_selected(0);
    assert_eq!(method.selected(), 1);
    assert_eq!(win.effective_params(1).dust.method, DustMethod::Software);

    // The preview being scanned may belong to a different film type.
    imp.roll.borrow_mut().as_mut().unwrap().add_frame();
    win.start_final_scan_of(2, None);
    assert!(win.scan_with_ir() && !ir.is_active());
    win.handle_scan_event(ScanEvent::Cancelled);
    film.set_selected(0);
    imp.roll.borrow_mut().as_mut().unwrap().frame_mut(2).unwrap().overrides.image_type = Some(ImageType::Positive);
    win.set_selection(vec![1, 2], Some(1));
    assert!(!ir.is_sensitive() && !method.is_sensitive());
    win.select_only(Some(1));
    assert!(ir.is_active() && method.is_sensitive());
    win.start_final_scan_of(2, None);
    assert!(!win.scan_with_ir() && ir.is_active());
    win.handle_scan_event(ScanEvent::Cancelled);

    // Choosing B&W before the next preview must apply to the empty frame,
    // even on a roll which already contains colour images.
    win.start_preview();
    feed_image(win, 120);
    win.handle_scan_event(ScanEvent::ScanDone);
    wait_for(|| !imp.busy.get());
    win.add_frame();
    let blank = win.selected().unwrap();
    film.set_selected(1);
    assert_eq!(win.effective_params(blank).image_type, ImageType::BwNegative);
    assert_eq!(win.effective_params(1).image_type, ImageType::ColourNegative);
    win.start_preview();
    assert_eq!(imp.scan_target.get(), Some(blank));
    assert!(!win.scan_with_ir() && !ir.is_sensitive());
    win.handle_scan_event(ScanEvent::Cancelled);
}

#[path = "../../tests/support/immich.rs"]
mod mock_immich;

fn find<T: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>, predicate: &impl Fn(&T) -> bool) -> Option<T> {
    let widget = root.upcast_ref::<gtk::Widget>();
    if let Some(result) = widget.clone().downcast::<T>().ok().filter(predicate) {
        return Some(result);
    }
    let mut child = widget.first_child();
    while let Some(w) = child {
        if let Some(result) = find(&w, predicate) {
            return Some(result);
        }
        child = w.next_sibling();
    }
    None
}

fn show_dialog(win: &Window, action: &str) -> gtk::Window {
    gio::prelude::ActionGroupExt::activate_action(win, action, None);
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.transient_for().as_ref() == Some(win.upcast_ref()) && w.is_visible())
        .unwrap()
}

fn set_field(dialog: &gtk::Window, name: &str, text: &str) {
    find(dialog, &|r: &adw::EntryRow| r.title() == tr(name)).unwrap_or_else(|| panic!("missing field {name}")).set_text(text);
}

fn apply(dialog: &gtk::Window) {
    find(dialog, &|b: &gtk::Button| b.label().as_deref() == Some(tr("Apply"))).unwrap().emit_clicked();
}

fn check_metadata(win: &Window) {
    let dialog = show_dialog(win, "metadata");
    set_field(&dialog, "Description", "El primer carrete");
    set_field(&dialog, "Date Taken", "1987/02/29");
    apply(&dialog);
    assert!(dialog.is_visible());
    set_field(&dialog, "Date Taken", "1987/06");
    set_field(&dialog, "Place or address", "Pont de Pedra");
    set_field(&dialog, "Latitude, longitude", "https://www.openstreetmap.org/?mlat=41.98&mlon=2.82#map=12/41.9/2.5");
    let share = find(&dialog, &|r: &adw::SwitchRow| r.title() == tr("Include location in exports")).unwrap();
    assert!(!share.is_active());
    share.set_active(true);
    apply(&dialog);
    assert!(!dialog.is_visible());
    let dialog = show_dialog(win, "selection-metadata");
    assert_eq!(find(&dialog, &|r: &adw::ComboRow| r.title() == tr("Apply to")).unwrap().selected(), 1);
    set_field(&dialog, "Date Taken", "1990");
    set_field(&dialog, "Description", "La selecció");
    set_field(&dialog, "Latitude, longitude", "40,5; -2,25");
    set_field(&dialog, "Place or address", "Local");
    find(&dialog, &|r: &adw::SwitchRow| r.title() == tr("Include location in exports")).unwrap().set_active(false);
    apply(&dialog);
    assert!(!dialog.is_visible());
    let settings = win.export_settings();
    for i in [1, 2] {
        let (m, info) = win.frame_metadata(i, &settings);
        assert!(m.gps.is_empty() && m.place.is_empty());
        assert_eq!(m.caption, "La selecció");
        assert_eq!(m.date_taken, "1990");
        assert_eq!(info.scanner, "Plustek OpticFilm 8200i");
    }
    assert!(win.upload_description(1, &settings).contains("La selecció"));
    let disabled = nv_export::ExportSettings { embed_metadata: false, ..settings.clone() };
    assert!(win.upload_description(1, &disabled).is_empty());
    let general = win.frame_metadata(3, &settings).0;
    assert_eq!(general.place, "Pont de Pedra");
    assert_eq!(general.coordinates(), Some([41.98, 2.82]));
    assert_eq!(general.date_taken, "1987-06");
    assert_eq!(general.caption, "El primer carrete");
    let roll = win.imp().roll_root.borrow().clone().unwrap();
    let saved = RollStore::open(&roll).unwrap();
    assert_eq!(saved.roll.frame(2).unwrap().metadata.gps.as_deref(), Some("40.5, -2.25"));
}

fn check_mixed_locations(win: &Window) {
    // The first location is private. The third follows a public roll default.
    let saved = win.imp().roll.borrow().as_ref().unwrap().frames.clone();
    let focus = win.selected();
    win.set_selection(vec![1, 3], Some(1));
    win.sync_list_selection();
    let change = |mode: u32| {
        let d = show_dialog(win, "selection-metadata");
        let choices = find(&d, &|r: &adw::ComboRow| r.title() == tr("Location in exports")).unwrap();
        assert!(choices.is_visible());
        assert_eq!(choices.selected(), 0);
        choices.set_selected(mode);
        set_field(&d, "Photographer", "Test");
        apply(&d);
    };
    let exported = |i| win.frame_metadata(i, &win.export_settings()).0;
    change(0);
    assert!(exported(1).gps.is_empty());
    assert_eq!(exported(3).coordinates(), Some([41.98, 2.82]));
    change(1);
    assert!(exported(1).gps.is_empty() && exported(3).gps.is_empty());
    change(2);
    assert_eq!(exported(1).coordinates(), Some([40.5, -2.25]));
    assert_eq!(exported(3).coordinates(), Some([41.98, 2.82]));
    let d = show_dialog(win, "selection-metadata");
    find(&d, &|r: &adw::ActionRow| r.title() == tr("Clear location")).unwrap().emit_by_name::<()>("activated", &[]);
    apply(&d);
    for idx in [1, 3] {
        assert!(exported(idx).gps.is_empty());
        assert_eq!(exported(idx).creator, "Test");
        assert_eq!(win.imp().roll.borrow().as_ref().unwrap().frame(idx).unwrap().metadata.gps.as_deref(), Some(""));
    }
    assert_eq!(exported(1).date_taken, "1990");
    assert_eq!(exported(3).date_taken, "1987-06");
    win.imp().roll.borrow_mut().as_mut().unwrap().frames = saved;
    win.set_selection(vec![1, 2], focus);
    win.sync_list_selection();
    win.save_roll().unwrap();
}

fn check_immich_queue(win: &Window) {
    use crate::immich::State;
    use mock_immich::{ALBUM, ASSET, ME, server};
    let (url, requests) = server(vec![(200, r#"{"major":3}"#), (200, ME), (201, ASSET), (200, r#"[{"success":true,"id":"photo-1"}]"#), (503, "{}"), (200, "{}")]);
    let client = nv_immich::Client::connect(&url, nv_immich::SignIn::ApiKey("only-a-test-key".into())).unwrap();
    let imp = win.imp();
    imp.immich_client.replace(Some(client));
    imp.immich_album.replace(Some(serde_json::from_str(ALBUM).unwrap()));
    let destination = win.immich_destination(true, false).unwrap();
    win.queue_destinations(&[3], Some(destination), true, crate::export_queue::BatchFiles { original: true, ..Default::default() });
    assert!(win.exports_active());
    let state = || imp.export_jobs.borrow().last().unwrap().immich.as_ref().unwrap().state.clone();
    wait_for(|| matches!(state(), State::Failed(_)));
    assert!(matches!(state(), State::Failed(nv_immich::Error::Http(503))));
    let list = imp.queue_list.borrow().clone().unwrap();
    find(&list, &|b: &gtk::Button| b.tooltip_text().as_deref() == Some(tr("Retry Immich upload"))).unwrap().emit_clicked();
    wait_for(|| !win.exports_active());
    assert!(matches!(state(), State::Done { duplicate: false }));
    assert_eq!(imp.export_jobs.borrow().last().unwrap().extras.len(), 1);
    let requests = requests.join().unwrap();
    assert_eq!(requests.iter().filter(|r| r.starts_with("POST /photos/api/assets ")).count(), 1);
    assert!(!requests[2].contains("-original.tif"));
    assert!(requests[2].contains("El primer carrete") && requests[2].contains("1987-06"));
    assert!(requests[2].contains("Plustek OpticFilm 8200i"));
    assert!(!requests[2].contains("Pont de Pedra") && !requests[2].contains("GPSLatitude"));
    assert!(requests[3].starts_with("PUT /photos/api/albums/album-1/assets "));
    for request in &requests[4..] {
        assert!(request.starts_with("PUT /photos/api/assets/photo-1 "));
        assert!(!request.contains("latitude") && !request.contains("dateTimeOriginal"));
    }
    assert_eq!(win.frame_metadata(3, &win.export_settings()).0.coordinates(), Some([41.98, 2.82]));
    imp.immich_client.take();
    imp.immich_album.take();
}

fn rotate_from_context_menu(win: &Window) {
    let imp = win.imp();
    let split = imp.outer_split.borrow().clone().unwrap();
    let was_visible = split.shows_sidebar();
    split.set_show_sidebar(true);
    let list = imp.frame_list.borrow().clone().unwrap();
    // Let the split view finish opening on small displays. A pending
    // thumbnail update may replace the row before its first allocation.
    wait_for(|| list.row_at_index(0).is_some_and(|row| row.is_mapped() && row.height() > 0));
    let row = list.row_at_index(0).unwrap();
    // A mapped row can still have a stale allocation after the sidebar opens.
    // Wait until GTK hit-tests the actual point used by the secondary click.
    let center = || row.allocation().y() + row.height() / 2;
    wait_for(|| row.is_mapped() && row.height() > 0 && list.row_at_y(center()).as_ref() == Some(&row));
    let click = list
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|obj| obj.downcast::<gtk::GestureClick>().ok())
        .find(|c| c.button() == gtk::gdk::BUTTON_SECONDARY)
        .unwrap();
    let y = f64::from(center());
    click.emit_by_name::<()>("pressed", &[&1i32, &12.0f64, &y]);
    let popup = find(&split.sidebar().unwrap(), &|w: &gtk::PopoverMenu| w.is_visible()).unwrap();
    assert_eq!(win.selected_indices(), [1, 2]);
    assert!(popup.menu_model().is_some_and(|m| m.n_items() >= 3));
    // GTK closes the popover before asking its ancestor for the action.
    popup.popdown();
    popup.activate_action("win.rotate-right", None).unwrap();
    wait_for(|| popup.parent().is_none());
    split.set_show_sidebar(was_visible);
}

fn check_shared_raw(win: &Window) {
    win.select_frame(1);
    wait_for(|| win.has_image());
    let original = win.frame_source(1).unwrap().path;
    gio::prelude::ActionGroupExt::activate_action(win, "duplicate-frame", None);
    let copy = win.selected().unwrap();
    assert_ne!(copy, 1);
    assert_eq!(win.frame_source(copy).unwrap().path, original);
    let dialog = show_dialog(win, "delete-frame").downcast::<adw::MessageDialog>().unwrap();
    dialog.response("delete");
    dialog.close();
    assert!(win.frame_source(copy).is_none());
    assert!(original.is_file());
    assert_eq!(win.frame_source(1).unwrap().path, original);
}

fn check_scanner_picker(win: &Window) {
    use nv_device::{DeviceCapabilities, HolderKind, IrStyle};
    let plustek = DeviceCapabilities {
        device_name: "genesys:libusb:001:002".into(),
        vendor: "Plustek".into(),
        model: "OpticFilm 8200i".into(),
        has_film_source: true,
        film_source_value: Some("Transparency Adapter".into()),
        ir_source_value: Some("Transparency Adapter Infrared".into()),
        ir: IrStyle::SeparateScan,
        ir_registered: false,
        depths: vec![16],
        resolutions: vec![900, 1800, 3600, 7200],
        scan_area_mm: None,
        film_window_mm: Some([36.33, 25.]),
        has_preview_option: false,
        exposure_option: None,
        holder: HolderKind::ManualAdvance,
        streaming_progress: false,
        recommended_dpi: Some(3600),
        neutralise: vec![],
        buttons: vec![],
    };
    let other = DeviceCapabilities { device_name: "test:1".into(), vendor: "Test".into(), model: "Other".into(), ..plustek.clone() };
    win.imp().choose_requested.set(true);
    win.handle_scan_event(ScanEvent::DeviceList(vec![other, plustek]));
    assert_eq!(*win.imp().scanner_name.borrow(), "Plustek OpticFilm 8200i");
    #[cfg(target_os = "linux")]
    assert_eq!(win.imp().device_buttons.get(), Some(nv_acquire::event::ButtonSource::Gl845));
    let dialog = gtk::Window::list_toplevels().into_iter().filter_map(|w| w.downcast::<adw::MessageDialog>().ok()).find(|w| w.is_visible()).unwrap();
    assert_eq!(find(&dialog, &|_: &gtk::DropDown| true).unwrap().selected(), 1);
    find(&dialog, &|_: &gtk::CheckButton| true).unwrap().set_active(true);
    snapshot(&dialog, "scanner");
    dialog.response("use");
    dialog.close();
    assert_eq!(win.scan_dpi(), 3600);
    assert_eq!(win.preview_dpi(), 900);
    assert!(win.imp().manual_advance.get() && win.imp().device_ir.get());
}

fn check_dust_comparison(win: &Window, dir: &std::path::Path) {
    use nv_process::DustMode;
    let imp = win.imp();
    let settled = || win.has_image() && !imp.render_busy.get() && !imp.last_rgb.borrow().2.is_empty();
    win.select_frame(1);
    wait_for(settled);
    let path = win.frame_source(1).unwrap().path;
    let raw = std::fs::read(&path).unwrap();
    let view = |key| find(win, &|b: &gtk::ToggleButton| b.label().as_deref() == Some(tr(key))).unwrap();
    let (before, after, mask) = (view("Before"), view("After"), view("Mask"));
    let apply = find(win, &|b: &gtk::CheckButton| b.label().as_deref() == Some(tr("Apply IR correction"))).unwrap();
    assert!(after.is_mapped() && after.is_active() && apply.is_active());
    // Extending a selection without changing focus must still enforce
    // the same film guard as the inspector, and restore the individual choice.
    imp.roll.borrow_mut().as_mut().unwrap().frame_mut(2).unwrap().overrides.image_type = Some(nv_process::params::ImageType::Positive);
    win.set_selection(vec![1, 2], Some(1));
    assert!(!apply.is_sensitive());
    assert_eq!(apply.label().as_deref(), Some(tr("Correct selection")));
    win.select_only(Some(1));
    assert!(apply.is_sensitive());
    imp.roll.borrow_mut().as_mut().unwrap().frame_mut(2).unwrap().overrides.image_type = None;
    win.set_scope(history::Scope::Roll);
    assert_eq!(apply.label().as_deref(), Some(tr("Correct the roll")));
    win.set_scope(history::Scope::Frame);
    assert_eq!(apply.label().as_deref(), Some(tr("Apply IR correction")));
    let corrected = imp.last_rgb.borrow().2.clone();
    let history = imp.history.borrow().clone();
    snapshot(win, "ir-after");
    win.set_zoom(Some(1.0));
    gio::prelude::ActionGroupExt::activate_action(win, "compare-dust", None);
    wait_for(settled);
    assert!(before.is_active());
    let original = imp.last_rgb.borrow().2.clone();
    assert_ne!(original.iter().zip(&corrected).filter(|(a, b)| a != b).count(), 0);
    snapshot(win, "ir-before");
    mask.set_active(true);
    wait_for(settled);
    assert_eq!(win.display_params().unwrap().dust.mode, DustMode::Mark);
    assert!(imp.last_rgb.borrow().2.as_chunks::<3>().0.contains(&[255, 0, 255]));
    snapshot(win, "ir-mask");
    assert_eq!(imp.zoom.get(), Some(1.0));
    assert_eq!(*imp.history.borrow(), history);
    assert_eq!(win.effective_params(1).dust.mode, DustMode::Correct);
    if std::env::var_os("NV_UI_SNAPSHOTS").is_some() {
        let size = win.default_size();
        win.set_default_size(420, 720);
        snapshot(win, "ir-narrow");
        let check = apply.compute_bounds(win).unwrap();
        assert!(check.y() > mask.compute_bounds(win).unwrap().y());
        assert!(check.x() >= 0.0 && check.x() + check.width() <= win.width() as f32);
        win.set_default_size(size.0, size.1);
    }
    after.set_active(true);
    assert!(imp.last_rgb.borrow().2 == corrected, "return to a cached comparison");
    apply.set_active(false);
    assert!(before.is_active() && imp.last_rgb.borrow().2 == original);
    assert_eq!(win.effective_params(1).dust.mode, DustMode::Off);
    assert_eq!(win.effective_params(2).dust.mode, DustMode::Correct);
    win.do_undo();
    assert!(apply.is_active() && after.is_active());
    win.do_redo();
    assert!(!apply.is_active() && before.is_active());
    win.set_zoom(None);
    mask.set_active(true);
    win.select_frame(2);
    wait_for(settled);
    assert!(!mask.is_mapped());
    assert_eq!(win.display_params().unwrap().dust.mode, DustMode::Correct);
    let root = imp.roll_root.borrow().clone().unwrap();
    win.open_roll_at(&root);
    wait_for(settled);
    assert_eq!(win.selected(), Some(1));
    assert!(before.is_active() && !apply.is_active());
    assert_eq!(win.effective_params(1).dust.mode, DustMode::Off);
    mask.set_active(true);
    let folder = dir.join("ir-exports");
    imp.roll.borrow_mut().as_mut().unwrap().settings.export.folder = Some(folder.clone());
    let dialog = show_dialog(win, "export");
    let switch = |key| find(&dialog, &|r: &adw::SwitchRow| r.title() == tr(key)).unwrap();
    let version = find(&dialog, &|r: &adw::ComboRow| r.title() == tr("Photo version")).unwrap();
    assert_eq!(version.selected(), 0);
    assert_eq!(version.subtitle().as_deref(), Some(tr("Dust correction off")));
    version.set_selected(3);
    switch("Save original scan").set_active(true);
    switch("Save dust mask").set_active(true);
    snapshot(&dialog, "ir-export");
    find(&dialog, &|b: &gtk::Button| b.label().as_deref() == Some(tr("Export"))).unwrap().emit_clicked();
    wait_for(|| !win.exports_active());
    let jobs = imp.export_jobs.borrow();
    let job = jobs.last().unwrap();
    assert!(matches!(job.state, super::export::JobState::Done(_)), "{:?}", job.state);
    assert_eq!(job.extras.len(), 3);
    assert!(folder.join("Tulipes-01-before.tif").is_file() && folder.join("Tulipes-01-mask.png").is_file());
    assert!(std::fs::read(folder.join("Tulipes-01-original.tif")).unwrap() == raw);
    assert!(std::fs::read(path).unwrap() == raw);
    assert_eq!(win.effective_params(1).dust.mode, DustMode::Off);
    drop(jobs);
    let dialog = show_dialog(win, "export");
    assert!(!find(&dialog, &|r: &adw::SwitchRow| r.title() == tr("Save dust mask")).unwrap().is_active());
    let frames = find(&dialog, &|r: &adw::ComboRow| r.title() == tr("Frames")).unwrap();
    frames.set_selected(1);
    let save_mask = find(&dialog, &|r: &adw::SwitchRow| r.title() == tr("Save dust mask")).unwrap();
    assert!(save_mask.is_sensitive());
    assert_eq!(save_mask.subtitle().as_deref(), Some(tr_format!("PNG for {available} of {total} photos with dust detection.", available = 1, total = 2).as_str()));
    let version = find(&dialog, &|r: &adw::ComboRow| r.title() == tr("Photo version")).unwrap();
    version.set_selected(3);
    find(&dialog, &|r: &adw::ComboRow| r.title() == tr("Format")).unwrap().set_selected(3);
    assert!(!version.is_sensitive() && version.selected() == 0 && save_mask.is_sensitive());
    dialog.close();
}

fn check_ir_scan_default(win: &Window, dir: &std::path::Path) {
    use nv_process::DustMode;
    let imp = win.imp();
    let prefs = show_dialog(win, "preferences").downcast::<adw::PreferencesWindow>().unwrap();
    let page = find(&prefs, &|p: &adw::PreferencesPage| p.title() == tr("Scanning")).unwrap();
    prefs.set_visible_page(&page);
    let toggle = |key| find(&page, &|r: &adw::SwitchRow| r.title() == tr(key)).unwrap();
    assert!(toggle("Capture Infrared").is_active());
    toggle("Apply IR correction").set_active(false);
    snapshot(&prefs, "ir-prefs");
    prefs.close();
    assert!(!crate::prefs::Prefs::load().correct_ir);
    assert_eq!(win.effective_params(2).dust.mode, DustMode::Correct, "existing rolls retain their settings");
    assert!(win.create_named_roll(dir, "IR", false));
    {
        let mut roll = imp.roll.borrow_mut();
        let settings = &mut roll.as_mut().unwrap().settings;
        assert_eq!(settings.with_ir, Some(true));
        settings.export.folder = Some(dir.join("ir-auto"));
        settings.export.after_scan = true;
    }
    let count = imp.export_jobs.borrow().len();
    win.start_preview();
    feed_image(win, 100);
    win.handle_scan_event(ScanEvent::ScanDone);
    wait_for(|| !imp.busy.get() && imp.preview_ready.get());
    win.start_final_scan();
    feed_image(win, 128);
    win.handle_scan_event(ScanEvent::ColorFrameDone);
    win.handle_scan_event(ScanEvent::IrFrameStarted { width_px: 96, height_px: Some(64), bytes_per_line: 96, depth: 8 });
    let mut ir = vec![220; 96 * 64];
    ir[32 * 96 + 48] = 0;
    win.handle_scan_event(ScanEvent::DataChunk { offset: 0, data: ir });
    win.handle_scan_event(ScanEvent::IrFrameDone);
    win.handle_scan_event(ScanEvent::ScanDone);
    wait_for(|| !imp.busy.get() && win.has_image() && !imp.render_busy.get() && !win.exports_active());
    let raw = nv_store::RawReader::read(&win.frame_source(1).unwrap().path).unwrap();
    assert_eq!(raw.channels, 4);
    assert_eq!(win.effective_params(1).dust.mode, DustMode::Off);
    assert!(find(win, &|b: &gtk::ToggleButton| b.label().as_deref() == Some(tr("Before")) && b.is_active() && b.is_mapped()).is_some());
    let jobs = imp.export_jobs.borrow();
    assert_eq!(jobs.len(), count + 1);
    let job = jobs.last().unwrap();
    assert!(job.extras.is_empty());
    assert!(matches!(&job.state, super::export::JobState::Done(p) if p.is_file()));
    drop(jobs);

    // Reclassify the sample as an imported TIFF whose fourth channel
    // is transparency. Neither the canvas nor export may offer IR.
    imp.roll.borrow_mut().as_mut().unwrap().frame_mut(1).unwrap().raw.as_mut().unwrap().has_ir = false;
    win.load_params_for(Some(1));
    wait_for(|| !imp.render_busy.get());
    assert!(!win.effective_params(1).can_detect_dust(true));
    assert!(find(win, &|b: &gtk::ToggleButton| b.label().as_deref() == Some(tr("Mask")) && b.is_mapped()).is_none());
    assert!(!imp.dust_mode_row.borrow().as_ref().unwrap().is_sensitive());
    let dialog = show_dialog(win, "export");
    assert!(!find(&dialog, &|r: &adw::SwitchRow| r.title() == tr("Save dust mask")).unwrap().is_sensitive());
    dialog.close();
}

fn check_automatic_rotation(win: &Window, dir: &std::path::Path) {
    use nv_process::Orientation;
    let imp = win.imp();
    let ready = || !imp.busy.get() && !imp.analysing.get() && win.has_image() && !imp.render_busy.get() && !win.exports_active();
    let activate = |name| gio::prelude::ActionGroupExt::activate_action(win, name, None);
    let prefs = show_dialog(win, "preferences").downcast::<adw::PreferencesWindow>().unwrap();
    let page = find(&prefs, &|p: &adw::PreferencesPage| p.title() == tr("Scanning")).unwrap();
    prefs.set_visible_page(&page);
    let row = find(&page, &|r: &adw::SwitchRow| r.title() == tr("Automatic Rotation")).unwrap();
    assert!(!row.is_active());
    row.set_active(true);
    snapshot(&prefs, "rotation-prefs");
    prefs.close();
    assert!(crate::prefs::Prefs::load().auto_rotate);

    // A negative with a level horizon, a small cloud and textured ground.
    let pixels: Vec<_> = (0..120 * 80)
        .flat_map(|i| {
            let (x, y) = (i % 120, i / 120);
            let t = if (35..55).contains(&x) && (6..10).contains(&y) {
                5
            } else if y < 32 {
                30 + y / 12
            } else {
                90 + (i * 37 + y * 13) % 135
            };
            [t as u8; 3]
        })
        .collect();
    let turned = |rotation| Orientation { rotation, ..Orientation::IDENTITY }.apply(&pixels, 120, 80, 3).2;
    let sideways = turned(1);
    let count = imp.export_jobs.borrow().len();
    // The preceding IR check leaves the manual-advance banner up.
    assert!(win.advancing());
    imp.roll.borrow_mut().as_mut().unwrap().settings.process.dust_mode = Some(nv_process::DustMode::Correct);
    win.start_final_scan();
    assert_eq!(imp.scan_target.get(), Some(2));
    assert!(win.rotation_film_type(2).is_some());
    win.handle_scan_event(ScanEvent::ScanStarted { width_px: 80, height_px: Some(120), bytes_per_line: 80 * 3, depth: 8, channels: 3 });
    win.handle_scan_event(ScanEvent::DataChunk { offset: 0, data: sideways.clone() });
    win.handle_scan_event(ScanEvent::ColorFrameDone);
    win.handle_scan_event(ScanEvent::IrFrameStarted { width_px: 80, height_px: Some(120), bytes_per_line: 80, depth: 8 });
    let mut infrared = vec![181; 80 * 120];
    infrared[53 * 80 + 27] = 0;
    win.handle_scan_event(ScanEvent::DataChunk { offset: 0, data: infrared.clone() });
    win.handle_scan_event(ScanEvent::IrFrameDone);
    win.handle_scan_event(ScanEvent::ScanDone);
    wait_for(ready);
    assert_eq!(win.orientation_of(2).rotation, 3);
    assert_eq!(win.canvas_image_size(), Some((120.0, 80.0)));
    assert_eq!(win.effective_params(2).dust.mode, nv_process::DustMode::Correct);
    assert!(find(win, &|b: &gtk::ToggleButton| b.label().as_deref() == Some(tr("After")) && b.is_active() && b.is_mapped()).is_some());
    assert!(win.rotation_film_type(2).is_none(), "rescanning must respect prior edits");
    let src = win.frame_source(2).unwrap();
    let original = nv_store::RawReader::read(&src.path).unwrap();
    assert_eq!((original.width, original.effective_height(), original.channels), (80, 120, 4));
    for (i, p) in original.as_bytes().as_chunks::<4>().0.iter().enumerate() {
        assert_eq!(&p[..3], &sideways.as_chunks::<3>().0[i]);
        assert_eq!(p[3], infrared[i]);
    }
    {
        let jobs = imp.export_jobs.borrow();
        assert_eq!(jobs.len(), count + 1);
        let super::export::JobState::Done(photo) = &jobs.last().unwrap().state else { panic!("no export") };
        let export = nv_store::RawReader::read(photo).unwrap();
        assert!(export.width > export.effective_height(), "automatic export uses the final orientation");
    }

    let root = imp.roll_root.borrow().clone().unwrap();
    win.open_roll_at(&root);
    win.select_frame(2);
    wait_for(ready);
    assert_eq!(win.orientation().rotation, 3);
    win.do_undo();
    assert!(win.orientation().is_identity());
    win.do_redo();
    assert_eq!(win.orientation().rotation, 3);
    win.do_undo();
    imp.prefs.borrow_mut().auto_rotate = false;
    activate("auto-rotate");
    wait_for(ready);
    assert_eq!(win.orientation().rotation, 3);
    activate("auto-rotate");
    wait_for(ready);
    win.do_undo();
    assert!(win.orientation().is_identity(), "a second application must not add an undo step");
    activate("auto-rotate");
    activate("rotate-right");
    wait_for(ready);
    assert_eq!(win.orientation().rotation, 1, "a manual rotation overrides a pending result");

    assert!(win.create_named_roll(dir, "Orient", false));
    imp.prefs.borrow_mut().auto_rotate = true;
    let files = [1, 3].map(|r| {
        let path = dir.join(format!("sideways-{r}.pnm"));
        let mut buf = b"P6\n80 120\n255\n".to_vec();
        buf.extend(turned(r));
        std::fs::write(&path, buf).unwrap();
        path
    });
    win.import_raw_files(files.into());
    wait_for(ready);
    // The editor can represent a half turn by a pair of flips.
    let angles = || [1, 2].map(|i| win.orientation_of(i).canonical());
    let expected = |turns: [u8; 2]| turns.map(|rotation| Orientation { rotation, ..Orientation::IDENTITY }.canonical());
    assert_eq!(angles(), expected([3, 1]));
    activate("select-all-frames");
    activate("rotate-left");
    assert_eq!(angles(), expected([2, 0]));
    activate("auto-rotate");
    wait_for(ready);
    assert_eq!(angles(), expected([3, 1]));
    win.do_undo();
    assert_eq!(angles(), expected([2, 0]));
    win.do_redo();
    assert_eq!(angles(), expected([3, 1]));
}

fn check_immich_credentials(win: &Window) {
    use mock_immich::{ME, server};
    // Opt in only on a private D-Bus session with a disposable keyring.
    let remember = std::env::var_os("NV_TEST_KEYRING").is_some();
    let mut script = vec![(200, r#"{"major":3}"#), (200, r#"{"accessToken":"mock-session"}"#), (200, ME), (200, r#"{"major":3}"#), (401, "{}")];
    if remember {
        script.extend([(200, r#"{"major":3}"#), (200, ME), (200, "[]")]);
    }
    let (url, requests) = server(script);
    let dialog = show_dialog(win, "preferences").downcast::<adw::PreferencesWindow>().unwrap();
    let page = find(&dialog, &|p: &adw::PreferencesPage| p.title() == "Immich").unwrap();
    dialog.set_visible_page(&page);
    let server = find(&page, &|r: &adw::EntryRow| r.title() == tr("Server URL")).unwrap();
    let method = find(&page, &|r: &adw::ComboRow| r.title() == tr("Sign-in method")).unwrap();
    let secret = find(&page, &|_: &adw::PasswordEntryRow| true).unwrap();
    let email = find(&page, &|r: &adw::EntryRow| r.title() == tr("Email")).unwrap();
    let allow = find(&page, &|r: &adw::SwitchRow| r.title() == tr("Allow an unencrypted connection")).unwrap();
    let connect = find(&page, &|b: &gtk::Button| b.label().as_deref() == Some(tr("Connect"))).unwrap();
    server.set_text("https://photos.example.org");
    assert!(!allow.is_visible() && !email.is_visible());
    snapshot(&dialog, "immich-prefs");
    secret.set_text("discard-on-host-change");
    server.set_text(&url);
    assert!(secret.text().is_empty() && allow.is_visible());
    method.set_selected(2);
    assert_eq!(secret.title(), tr("Access token"));
    secret.set_text("discard-on-method-change");
    method.set_selected(3);
    assert!(!secret.is_visible() && secret.text().is_empty());
    method.set_selected(1);
    assert!(email.is_visible() && secret.is_visible());
    assert_eq!(secret.title(), tr("Password"));
    email.set_text("a@example.net");
    secret.set_text("test-password");
    find(&page, &|r: &adw::SwitchRow| r.title() == tr("Remember this sign-in")).unwrap().set_active(remember);
    connect.emit_clicked();
    assert!(win.imp().immich_client.borrow().is_none() && connect.is_sensitive());
    allow.set_active(true);
    connect.emit_clicked();
    wait_for(|| connect.is_sensitive());
    assert!(secret.text().is_empty());
    assert_eq!(win.immich_destination(false, false).unwrap().user, "user-1");
    assert_eq!(crate::prefs::Prefs::load().immich_server, format!("{url}/api"));
    assert_eq!(crate::prefs::Prefs::load().immich_saved, remember);
    let contents = std::fs::read_to_string(crate::prefs::path()).unwrap();
    for private in ["test-password", "mock-session", "a@example.net"] {
        assert!(!contents.contains(private));
    }
    method.set_selected(0);
    allow.set_active(true);
    secret.set_text("bad-test-key");
    connect.emit_clicked();
    wait_for(|| connect.is_sensitive());
    // A failed change must not replace the working account.
    assert!(win.immich_destination(false, false).is_some());
    dialog.close();
    if remember {
        win.imp().immich_client.take();
        let dialog = show_dialog(win, "preferences").downcast::<adw::PreferencesWindow>().unwrap();
        let page = find(&dialog, &|p: &adw::PreferencesPage| p.title() == "Immich").unwrap();
        dialog.set_visible_page(&page);
        assert_eq!(find(&page, &|r: &adw::ComboRow| r.title() == tr("Sign-in method")).unwrap().selected(), 3);
        find(&page, &|r: &adw::SwitchRow| r.title() == tr("Allow an unencrypted connection")).unwrap().set_active(true);
        let connect = find(&page, &|b: &gtk::Button| b.label().as_deref() == Some(tr("Connect"))).unwrap();
        connect.emit_clicked();
        wait_for(|| connect.is_sensitive());
        assert_eq!(win.immich_destination(false, false).unwrap().user, "user-1");
        dialog.close();
        let account = show_dialog(win, "immich");
        wait_for(|| find(&account, &|r: &adw::ComboRow| r.title() == tr("Album") && r.is_sensitive()).is_some());
        find(&account, &|b: &gtk::Button| b.label().as_deref() == Some(tr("Disconnect"))).unwrap().emit_clicked();
        wait_for(|| !win.imp().prefs.borrow().immich_saved);
        assert!(!crate::prefs::Prefs::load().immich_saved && win.imp().immich_client.borrow().is_none());
        account.close();
    }
    let requests = requests.join().unwrap();
    assert!(requests[1].starts_with("POST /photos/api/auth/login "));
    assert!(requests[2].to_ascii_lowercase().contains("authorization: bearer mock-session"));
    assert!(requests[4].to_ascii_lowercase().contains("x-api-key: bad-test-key"));
    if remember {
        assert!(requests[6].to_ascii_lowercase().contains("authorization: bearer mock-session"));
    }
}

/// Front-panel events travel through the real action, capture, TIFF and
/// roll paths. No worker or USB device is attached to this GTK application.
fn check_scanner_buttons(win: &Window, dir: &std::path::Path) {
    use crate::prefs::{
        Prefs,
        buttons::{Action, Slot},
    };
    use nv_acquire::event::ButtonSource;
    use nv_process::ImageType::{BwNegative, ColourNegative};
    let imp = win.imp();
    imp.prefs.borrow_mut().buttons = Default::default();
    imp.prefs.borrow_mut().auto_rotate = false;
    assert!(win.create_named_roll(dir, "Buttons", false));
    imp.scan_state.replace(imp::ScanUiState::Ready { device_name: "test:0".into() });
    imp.device_buttons.set(Some(ButtonSource::Sane));
    imp.device_resolutions.replace(vec![900, 1800, 3600, 7200]);
    imp.manual_advance.set(true);
    imp.device_ir.set(true);
    imp.device_exposure.set(false);
    {
        let mut roll = imp.roll.borrow_mut();
        let settings = &mut roll.as_mut().unwrap().settings;
        settings.resolution_dpi = Some(1800);
        settings.with_ir = Some(false);
        settings.process.image_type = Some(ColourNegative);
        settings.export.after_scan = false;
    }
    let event = |i: usize, generation| {
        let Slot(button, press) = Slot::ALL[i];
        win.handle_scan_event(ScanEvent::ButtonPressed { button, press, generation });
    };
    let press = |i| event(i, imp.button_generation.get());
    let dialog = show_dialog(win, "scanner-buttons").downcast::<adw::PreferencesWindow>().unwrap();
    wait_for(|| dialog.is_mapped());
    assert_eq!(dialog.visible_page_name().as_deref(), Some("buttons"));
    let page = dialog.visible_page().unwrap();
    let toggle = find(&page, &|r: &adw::SwitchRow| r.title() == tr("Use Scanner Buttons")).unwrap();
    toggle.set_active(false);
    press(2);
    assert!(!imp.busy.get() && imp.button_count.get() == 0);
    toggle.set_active(true);
    let interval = find(&page, &|r: &adw::ComboRow| r.title() == tr("Time Between Presses")).unwrap();
    interval.set_selected(2);
    assert_eq!(Prefs::load().buttons.double_ms, 700);
    interval.set_selected(1);
    assert_eq!(Prefs::load().buttons.double_ms, 500);
    // Without a window manager GTK may have no focused toplevel.
    let focus = |window: &gtk::Window| {
        if let Some(surface) = window.surface().and_downcast::<gtk::gdk::Toplevel>() {
            surface.focus(gtk::gdk::CURRENT_TIME);
        }
        wait_for(|| window.is_active());
    };
    focus(dialog.upcast_ref());
    win.handle_scan_event(ScanEvent::ButtonWatchStatus { generation: imp.button_generation.get(), ready: true });
    press(2);
    press(3);
    assert!(!imp.busy.get() && win.all_frame_indices().is_empty());
    assert_eq!(imp.button_count.get(), 2);
    assert!(imp.button_status.upgrade().unwrap().subtitle().unwrap().contains(&Slot::ALL[3].title()));
    snapshot(&dialog, "buttons");
    let row = find(&page, &|r: &adw::ActionRow| r.widget_name() == "scanner-button-3").unwrap();
    adw::prelude::ActionRowExt::activate(&row);
    let editor = || find(&dialog, &|r: &adw::ComboRow| r.title() == tr("On Press") && r.is_mapped());
    wait_for(|| editor().is_some());
    let form = editor().unwrap().ancestor(adw::PreferencesPage::static_type()).unwrap();
    let dropdown = |key| find(&form, &|r: &adw::ComboRow| r.title() == tr(key)).unwrap();
    let ir = find(&form, &|r: &adw::SwitchRow| r.title() == tr("Capture Infrared")).unwrap();
    assert!(!ir.is_sensitive() && !ir.is_active());
    assert_eq!(dropdown("Film Type").selected(), 2);
    assert_eq!(dropdown("On Press").subtitle().as_deref(), Some(tr("Completes the current preview or adds a new frame to the roll.")));
    assert_eq!(Prefs::load().buttons.profiles[3], Slot::ALL[3].initial(), "viewing a profile must not edit it");
    snapshot(&dialog, "buttons-bw");
    dropdown("Film Type").set_selected(1);
    assert!(ir.is_sensitive());
    ir.set_active(true);
    dropdown("Film Type").set_selected(2);
    assert!(!ir.is_sensitive() && !ir.is_active());
    dropdown("On Press").set_selected(1);
    assert_eq!(dropdown("On Press").subtitle().as_deref(), Some(tr("Check the crop before scanning this frame.")));
    assert!(!ir.is_visible());
    dropdown("On Press").set_selected(0);
    dropdown("Film Profile").set_selected(1);
    assert_eq!(Prefs::load().buttons.profiles[3].stock, "kodak-tmax-400");
    let entry = find(&form, &|r: &adw::EntryRow| r.title() == tr("New Profile Name")).unwrap();
    entry.set_text("T-MAX");
    find(&form, &|b: &gtk::Button| b.label().as_deref() == Some(tr("Save"))).unwrap().emit_clicked();
    assert_eq!(Prefs::load().buttons.saved["T-MAX"], imp.prefs.borrow().buttons.profiles[3]);
    let click = |label| {
        wait_for(|| editor().is_some());
        let form = editor().unwrap().ancestor(adw::PreferencesPage::static_type()).unwrap();
        find(&form, &|b: &gtk::Button| b.label().as_deref() == Some(tr(label))).unwrap().emit_clicked();
    };
    click("Copy from Current Roll");
    let copied = Prefs::load().buttons.profiles[3].clone();
    assert_eq!((copied.film, copied.dpi, copied.infrared), (Some(ColourNegative), 1800, false));
    click("Reset This Press");
    assert_eq!(Prefs::load().buttons.profiles[3], Slot::ALL[3].initial());
    click("Apply");
    assert_eq!(Prefs::load().buttons.profiles[3].stock, "kodak-tmax-400");
    assert_eq!(Prefs::load().buttons.profiles[2], Slot::ALL[2].initial());
    let stale = imp.button_generation.get();
    dialog.close();
    win.present();
    focus(win.upcast_ref());
    event(2, stale);
    assert!(!imp.busy.get(), "a diagnostic event cannot start a real capture");

    // Double IntelliScan starts a single direct scan on a new roll.
    press(3);
    assert!(imp.busy.get() && !win.scan_with_ir());
    assert_eq!(imp.scan_kind.get(), imp::ScanKind::Final);
    assert_eq!(imp.scan_target.get(), Some(1));
    assert_eq!(imp.acquisition_dpi.get(), 1800);
    // Editing the binding while the scanner runs cannot retarget this photo.
    let saved_profile = imp.prefs.borrow().buttons.profiles[3].clone();
    imp.prefs.borrow_mut().buttons.profiles[3] = Slot::ALL[2].initial();
    press(2);
    assert_eq!(win.all_frame_indices(), [1]);
    feed_image(win, 115);
    win.handle_scan_event(ScanEvent::ScanDone);
    wait_for(|| !imp.busy.get() && win.has_image());
    assert_eq!(win.effective_params(1).image_type, BwNegative);
    assert_eq!(win.effective_params(1).profile.id, "kodak-tmax-400");
    imp.prefs.borrow_mut().buttons.profiles[3] = saved_profile;
    let first = win.frame_source(1).unwrap();
    assert!(win.advancing());

    // A single IntelliScan requests colour + IR despite the roll IR switch.
    press(2);
    assert!(win.scan_with_ir());
    assert_eq!(imp.scan_target.get(), Some(2));
    feed_image(win, 108);
    win.handle_scan_event(ScanEvent::ColorFrameDone);
    win.handle_scan_event(ScanEvent::IrFrameStarted { width_px: 96, height_px: Some(64), bytes_per_line: 96, depth: 8 });
    win.handle_scan_event(ScanEvent::DataChunk { offset: 0, data: vec![181; 96 * 64] });
    win.handle_scan_event(ScanEvent::IrFrameDone);
    win.handle_scan_event(ScanEvent::ScanDone);
    wait_for(|| !imp.busy.get() && win.has_image());
    assert_eq!(win.effective_params(2).image_type, ColourNegative);
    assert!(win.frame_source(1).unwrap() == first);
    let disk = RollStore::open(imp.roll_root.borrow().as_ref().unwrap()).unwrap().roll;
    assert_eq!(disk.settings.with_ir, Some(false));
    assert_eq!(disk.settings.process.image_type, Some(ColourNegative));
    assert_eq!(disk.frame(1).unwrap().overrides.image_type, Some(BwNegative));
    assert!(!disk.frame(1).unwrap().raw.as_ref().unwrap().has_ir);
    assert!(disk.frame(2).unwrap().raw.as_ref().unwrap().has_ir);
    assert_eq!(disk.frames.len(), 2);
    snapshot(win, "buttons-roll");
    win.take_advance();
    press(3);
    assert_eq!(imp.scan_target.get(), Some(3), "do not replace a finished scan");
    win.handle_scan_event(ScanEvent::Cancelled);
    assert!(!win.advancing() && imp.button_capture.borrow().is_none());
    assert_eq!(win.all_frame_indices(), [1, 2]);
    assert_eq!(win.selected(), Some(2));

    // QuickScan double previews, then a single press finishes that same frame.
    press(1);
    assert_eq!(imp.scan_target.get(), Some(3));
    assert_eq!(imp.scan_kind.get(), imp::ScanKind::Preview);
    feed_image(win, 120);
    win.handle_scan_event(ScanEvent::ScanDone);
    wait_for(|| !imp.busy.get() && imp.preview_ready.get());
    let area = [0.1, 0.1, 0.9, 0.9];
    win.set_frame_rect(Some(area));
    press(0);
    assert_eq!(imp.scan_target.get(), Some(3));
    assert_eq!(win.scan_area(), Some(area));
    assert!(!win.scan_with_ir());
    win.handle_scan_event(ScanEvent::Cancelled);
    assert!(win.frame_source(3).unwrap().is_preview);
    assert_eq!(win.all_frame_indices(), [1, 2, 3]);

    imp.prefs.borrow_mut().buttons.profiles[0].action = Action::Disabled;
    press(0);
    assert!(!imp.busy.get());
    {
        let mut prefs = imp.prefs.borrow_mut();
        let p = &mut prefs.buttons.profiles[3];
        p.action = Action::Raw;
        p.dpi = 7200;
        p.samples = 4;
        p.long_exposure = Some(2.);
    }
    press(3);
    assert!(imp.raw_only.get() && !win.scan_with_ir());
    assert_eq!(imp.acquisition_dpi.get(), 7200);
    assert_eq!(win.scan_passes().total_scans(), 1);
    win.handle_scan_event(ScanEvent::Cancelled);
    assert!(!imp.raw_only.get() && imp.button_capture.borrow().is_none());
    assert_eq!(win.effective_params(3).image_type, ColourNegative);
    win.set_selection(vec![1, 2], Some(2));
    press(2);
    assert!(!imp.busy.get() && win.all_frame_indices() == [1, 2, 3]);
    win.handle_scan_event(ScanEvent::DeviceList(Vec::new()));
    assert!(imp.device_buttons.get().is_none());
    press(3);
    assert!(!imp.busy.get());
}
