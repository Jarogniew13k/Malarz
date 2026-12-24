//! Ustawienia zapamiętywane między uruchomieniami (~/.config/malarz/ustawienia.ini).

use crate::bitmap::Rgb;
use gtk::glib;
use std::path::PathBuf;

pub struct Config {
    file: glib::KeyFile,
}

const GROUP: &str = "Malarz";

fn path() -> PathBuf {
    glib::user_config_dir().join("malarz").join("ustawienia.ini")
}

impl Config {
    pub fn load() -> Config {
        let file = glib::KeyFile::new();
        // Brak pliku to po prostu pierwsze uruchomienie.
        file.load_from_file(path(), glib::KeyFileFlags::NONE).ok();
        Config { file }
    }

    pub fn bool(&self, key: &str, default: bool) -> bool {
        self.file.boolean(GROUP, key).unwrap_or(default)
    }

    pub fn int(&self, key: &str, default: i32) -> i32 {
        self.file.integer(GROUP, key).unwrap_or(default)
    }

    pub fn text(&self, key: &str, default: &str) -> String {
        self.file.string(GROUP, key).map_or(default.into(), |s| s.to_string())
    }

    pub fn colors(&self, key: &str) -> Vec<Rgb> {
        let s = self.file.string(GROUP, key).unwrap_or_default();
        s.split(' ').filter_map(Rgb::from_hex).collect()
    }

    pub fn set_bool(&self, key: &str, v: bool) {
        self.file.set_boolean(GROUP, key, v);
    }

    pub fn set_int(&self, key: &str, v: i32) {
        self.file.set_integer(GROUP, key, v);
    }

    pub fn set_text(&self, key: &str, v: &str) {
        self.file.set_string(GROUP, key, v);
    }

    pub fn set_colors(&self, key: &str, v: &[Rgb]) {
        let s: Vec<String> = v.iter().map(|c| c.hex()).collect();
        self.file.set_string(GROUP, key, &s.join(" "));
    }

    pub fn save(&self) {
        let p = path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).ok();
        }
        if let Err(e) = self.file.save_to_file(&p) {
            eprintln!("malarz: nie zapisano ustawień: {e}");
        }
    }
}
