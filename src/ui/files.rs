//! Otwieranie, zapisywanie i drukowanie.

use super::Win;
use crate::io;
use gtk::glib::clone;
use adw::prelude::*;
use gtk::{cairo, gio, glib};
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn filter(name: &str, exts: &[&str]) -> gtk::FileFilter {
    let f = gtk::FileFilter::new();
    f.set_name(Some(name));
    for e in exts {
        f.add_suffix(e);
    }
    f
}

fn filters() -> gio::ListStore {
    let l = gio::ListStore::new::<gtk::FileFilter>();
    let mut all: Vec<&str> = io::FORMATS.iter().flat_map(|f| f.1.iter().copied()).collect();
    all.push(io::PROJECT);
    l.append(&filter("Obrazy i projekty", &all));
    l.append(&filter("Projekt z warstwami (ORA)", &[io::PROJECT]));
    for (name, exts, _) in io::FORMATS {
        l.append(&filter(name, exts));
    }
    l
}

impl Win {
    pub fn error(&self, title: &str, detail: &str) {
        let d = adw::AlertDialog::new(Some(title), Some(detail));
        d.add_response("ok", "OK");
        self.show_dialog(&d);
    }

    pub fn load_path(self: &Rc<Self>, path: &Path) {
        match io::open(path) {
            Ok(d) => {
                let path = std::path::absolute(path).unwrap_or(path.to_path_buf());
                self.ed.borrow_mut().load(d);
                self.flat_ok.set(false);
                self.forget_layer_selection();
                self.view.fit_when_ready();
                self.set_file(Some(path));
            }
            Err(e) => self.error(&format!("Nie można otworzyć „{}”", path.display()), &e),
        }
    }

    pub fn set_file(self: &Rc<Self>, path: Option<PathBuf>) {
        if let Some(p) = &path {
            gtk::RecentManager::default().add_item(&gio::File::for_path(p).uri());
        }
        *self.file.borrow_mut() = path;
        self.refresh();
    }

    /// Menu ostatnich plików odświeża się samo, gdy system zmieni ich listę.
    pub(super) fn reload_recent(self: &Rc<Self>) {
        let fill = clone!(
            #[weak(rename_to = win)]
            self,
            move |m: &gtk::RecentManager| {
                win.recent.remove_all();
                let mut items: Vec<_> = m
                    .items()
                    .into_iter()
                    .filter(|i| i.exists() && i.has_application("Malarz"))
                    .filter_map(|i| Some((i.modified(), gio::File::for_uri(&i.uri()).path()?)))
                    .filter(|(_, p)| io::can_save_as(p))
                    .collect();
                items.sort_by(|a, b| b.0.cmp(&a.0));
                if items.is_empty() {
                    // Wyszarzony napis mówi, po co jest ta część menu; pusta wyglądała na błąd.
                    win.recent.append(Some("Tu pojawią się otwierane pliki"), Some("win.brak"));
                }
                for (_, p) in items.into_iter().take(10) {
                    let name = p.file_name().unwrap_or_default().to_string_lossy().replace('_', "__");
                    let it = gio::MenuItem::new(Some(&name), None);
                    it.set_action_and_target_value(
                        Some("win.open-recent"),
                        Some(&p.to_string_lossy().as_ref().to_variant()),
                    );
                    win.recent.append_item(&it);
                }
            }
        );
        let m = gtk::RecentManager::default();
        fill(&m);
        m.connect_changed(fill);
    }

    fn file_dialog(&self, title: &str, accept: &str) -> gtk::FileDialog {
        let d = gtk::FileDialog::builder().title(title).accept_label(accept).modal(true).build();
        d.set_filters(Some(&filters()));
        if let Some(dir) = self.file.borrow().as_ref().and_then(|p| p.parent()) {
            d.set_initial_folder(Some(&gio::File::for_path(dir)));
        }
        d
    }

    pub fn open_dialog(self: Rc<Self>) {
        glib::spawn_future_local(async move {
            let d = self.file_dialog("Otwórz obraz", "Otwórz");
            if let Some(p) = d.open_future(Some(&self.window)).await.ok().and_then(|f| f.path()) {
                self.load_path(&p);
            }
        });
    }

    pub fn paste_from(self: &Rc<Self>) {
        let win = self.clone();
        glib::spawn_future_local(async move {
            let d = win.file_dialog("Wklej z pliku", "Wklej");
            if let Some(p) = d.open_future(Some(&win.window)).await.ok().and_then(|f| f.path()) {
                win.paste_file(&p);
            }
        });
    }

    pub fn paste_file(self: &Rc<Self>, p: &Path) {
        let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        match io::open(p) {
            // Projekt trafia do obrazu spłaszczony, jako jeden element.
            Ok(d) => self.paste_bitmap(crate::editor::Editor::new(d).flatten(), &name),
            Err(e) => self.error("Nie można wkleić pliku", &e),
        }
    }

    /// Pyta o nazwę pliku; brakujące rozszerzenie bierze z proponowanej nazwy.
    async fn ask_path(&self, title: &str, name: &str) -> Option<PathBuf> {
        let ext = Path::new(name).extension().map_or("png".into(), |e| e.to_os_string());
        let d = self.file_dialog(title, "Zapisz");
        d.set_initial_name(Some(name));
        let mut p = d.save_future(Some(&self.window)).await.ok()?.path()?;
        if p.extension().is_none() {
            p.set_extension(&ext);
            // Okno pytało o nadpisanie nazwy bez rozszerzenia, więc tę trzeba sprawdzić.
            if p.exists() && !self.confirm_overwrite(&p).await {
                return None;
            }
        }
        Some(p)
    }

    async fn confirm_overwrite(&self, p: &Path) -> bool {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        let d = adw::AlertDialog::new(
            Some("Zastąpić istniejący plik?"),
            Some(&format!("Plik „{name}” już istnieje. Jego dotychczasowa zawartość przepadnie.")),
        );
        d.add_responses(&[("cancel", "Anuluj"), ("replace", "Zastąp")]);
        d.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
        d.set_close_response("cancel");
        d.choose_future(Some(&self.window)).await == "replace"
    }

    /// Zapisuje obraz. Zwraca fałsz, gdy użytkownik zrezygnował albo zapis się nie udał.
    pub async fn save(self: &Rc<Self>, choose: bool) -> bool {
        self.edit(|e| e.commit());
        let layered = self.ed.borrow().doc.has_structure();
        let current = self.file.borrow().clone().filter(|p| io::can_save_as(p));
        let mut path = match current {
            Some(p) if !choose => p,
            cur => {
                let stem = cur.and_then(|p| Some(p.file_stem()?.to_string_lossy().into_owned()));
                // Obraz z kilku elementów domyślnie jest projektem, żeby żaden nie przepadł.
                let name = format!("{}.{}", stem.as_deref().unwrap_or("obraz"), if layered { io::PROJECT } else { "png" });
                match self.ask_path("Zapisz obraz", &name).await {
                    Some(p) => p,
                    None => return false,
                }
            }
        };
        if layered && !io::is_project(&path) && !self.flat_ok.get() {
            match self.ask_flat(&path).await.as_str() {
                "flat" => self.flat_ok.set(true),
                "project" => {
                    let name = path.with_extension(io::PROJECT);
                    let name = name.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    match self.ask_path("Zapisz projekt", &name).await {
                        Some(p) => path = p,
                        None => return false,
                    }
                }
                _ => return false,
            }
        }
        let flat = self.ed.borrow().flatten();
        let res = if io::is_project(&path) {
            crate::ora::save(&self.ed.borrow().doc, &flat, &path)
        } else {
            io::save(&flat, &path)
        };
        if let Err(e) = res {
            self.error("Obraz nie został zapisany", &e);
            return false;
        }
        let whitened = !flat.is_opaque() && !io::keeps_alpha(&path);
        self.ed.borrow_mut().mark_saved();
        self.set_file(Some(path));
        self.flash(&if whitened {
            "Zapisano. Ten format nie ma przezroczystości, więc puste miejsca są białe.".to_string()
        } else {
            format!("Zapisano „{}”.", self.display_name())
        });
        true
    }

    /// Ostrzega, że zwykły format obrazu sklei wszystkie elementy w jeden.
    async fn ask_flat(&self, p: &Path) -> glib::GString {
        let ext = p.extension().unwrap_or_default().to_string_lossy().to_uppercase();
        let d = adw::AlertDialog::new(
            Some("Zachować warstwy i elementy?"),
            Some(&format!(
                "{ext} zapisuje tylko gotowy obraz. Po ponownym otwarciu elementów nie da się już przesuwać. \
                 Projekt ORA zachowa wszystko. Otworzy go też na przykład Krita."
            )),
        );
        d.add_responses(&[("cancel", "Anuluj"), ("flat", &format!("Zapisz {ext}")), ("project", "Zapisz projekt")]);
        d.set_response_appearance("project", adw::ResponseAppearance::Suggested);
        d.set_default_response(Some("project"));
        d.set_close_response("cancel");
        d.choose_future(Some(&self.window)).await
    }

    pub fn export_selection(self: &Rc<Self>) {
        let win = self.clone();
        let b = self.ed.borrow().copy();
        glib::spawn_future_local(async move {
            if let Some(p) = win.ask_path("Zapisz zaznaczenie", "zaznaczenie.png").await {
                if io::is_project(&p) {
                    win.error("Zaznaczenie nie zostało zapisane", "Zaznaczenie można zapisać jako zwykły obraz, np. PNG.");
                    return;
                }
                match io::save(&b, &p) {
                    Ok(()) => win.flash("Zapisano zaznaczenie."),
                    Err(e) => win.error("Zaznaczenie nie zostało zapisane", &e),
                }
            }
        });
    }

    /// Prawda, gdy można bezpiecznie porzucić bieżący obraz.
    pub async fn confirm_discard(self: &Rc<Self>) -> bool {
        if !self.ed.borrow().is_modified() {
            return true;
        }
        let d = adw::AlertDialog::new(
            Some("Zapisać zmiany?"),
            Some(&format!("Bez zapisania zmiany w „{}” przepadną.", self.display_name())),
        );
        d.add_responses(&[("cancel", "Anuluj"), ("discard", "Nie zapisuj"), ("save", "Zapisz")]);
        d.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        d.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        d.set_default_response(Some("save"));
        d.set_close_response("cancel");
        match d.choose_future(Some(&self.window)).await.as_str() {
            "discard" => true,
            "save" => self.save(false).await,
            _ => false,
        }
    }

    pub fn print(self: &Rc<Self>) {
        let ed = self.ed.borrow();
        let image = ed.flatten().on_color(crate::bitmap::Rgb::WHITE);
        drop(ed);
        let op = gtk::PrintOperation::new();
        op.set_n_pages(1);
        op.set_job_name(&self.display_name());
        op.connect_draw_page(move |_, ctx, _| {
            // Naturalny rozmiar przy 96 dpi, pomniejszony tylko wtedy, gdy nie mieści się na kartce.
            let (w, h) = (image.w as f64, image.h as f64);
            let k = (ctx.dpi_x() / 96.0).min(ctx.width() / w).min(ctx.height() / h);
            let cr = ctx.cairo_context();
            cr.scale(k, k);
            if cr.set_source_surface(image.to_surface(), 0.0, 0.0).is_ok() {
                cr.source().set_filter(cairo::Filter::Good);
                cr.paint().ok();
            }
        });
        if let Err(e) = op.run(gtk::PrintOperationAction::PrintDialog, Some(&self.window)) {
            self.error("Nie udało się wydrukować", &e.to_string());
        }
    }
}
