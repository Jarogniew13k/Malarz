mod bitmap;
mod brush;
mod doc;
mod editor;
mod history;
mod io;
mod ora;
mod shapes;
mod text;
mod tools;
#[cfg(not(test))]
mod ui;

fn main() -> gtk::glib::ExitCode {
    #[cfg(not(test))]
    return ui::run();
    #[cfg(test)]
    gtk::glib::ExitCode::SUCCESS
}
