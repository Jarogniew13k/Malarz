//! Okno programu.

mod actions;
mod config;
mod dialogs;
mod files;
mod icons;
mod input;
mod layers;
mod palette;
mod view;

use crate::bitmap::Rgb;
use crate::brush::BrushKind;
use crate::doc::Doc;
use crate::editor::Editor;
use crate::shapes::ShapeKind;
use crate::tools::Tool;
use adw::prelude::*;
use config::Config;
use gtk::glib::clone;
use gtk::{gdk, gio, glib, pango};
use icons::Cmd;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use view::View;

pub const APP_ID: &str = "pl.malarz.Malarz";

/// Szerokości okna, przy których układ się upraszcza.
const NO_INFO: i32 = 1060;
const COMPACT: i32 = 920;
/// Odstęp dolnego panelu od przycisków w rogach okna.
const PANEL_GAP: i32 = 24;
const PANEL_GAP_MIN: i32 = 10;

thread_local! {
    /// Trzyma okna przy życiu do chwili ich zamknięcia.
    static WINDOWS: RefCell<Vec<Rc<Win>>> = const { RefCell::new(Vec::new()) };
}

pub struct Win {
    pub window: adw::ApplicationWindow,
    pub ed: RefCell<Editor>,
    pub view: View,
    pub file: RefCell<Option<PathBuf>>,
    /// Użytkownik zgodził się już zapisywać ten obraz bez warstw.
    flat_ok: Cell<bool>,
    pub config: Config,
    toasts: adw::ToastOverlay,
    last_toast: RefCell<Option<adw::Toast>>,
    im: gtk::IMMulticontext,
    keys: gtk::EventControllerKey,
    typing: Cell<bool>,
    recent: gio::Menu,
    popup: gtk::PopoverMenu,

    title: adw::WindowTitle,
    save: gtk::Button,
    panel: layers::Panel,

    tools: Vec<(Tool, gtk::ToggleButton)>,
    shapes: gtk::MenuButton,
    /// Kształt pokazywany na przycisku kształtów.
    last_shape: Rc<Cell<Tool>>,
    shown_tool: Cell<Option<Tool>>,

    options: gtk::Box,
    opt_size: gtk::Box,
    size_scale: gtk::Scale,
    size_label: gtk::Label,
    opt_brush: gtk::DropDown,
    opt_fill: gtk::Box,
    opt_tolerance: gtk::Box,
    opt_smooth: gtk::ToggleButton,
    opt_select: gtk::Box,
    opt_move: gtk::Box,
    opt_text: gtk::Box,
    hint: gtk::Label,
    hint_box: gtk::Revealer,
    hint_id: Cell<u32>,

    colors: gtk::Box,
    custom: RefCell<Vec<Rgb>>,
    custom_box: gtk::Box,
    custom_buttons: Vec<gtk::Button>,

    info: gtk::Label,
    zoom_label: gtk::Label,
}

pub fn run() -> glib::ExitCode {
    glib::set_application_name("Malarz");
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    app.connect_startup(|app| {
        let css = gtk::CssProvider::new();
        css.load_from_data(include_str!("style.css"));
        if let Some(d) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&d, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
            provide_icon(&d);
        }
        gtk::Window::set_default_icon_name(APP_ID);
        actions::set_accels(app);
    });
    app.connect_activate(|app| {
        Win::open(app, None);
    });
    app.connect_open(|app, files, _| {
        for f in files {
            Win::open(app, f.path());
        }
    });
    app.run()
}

/// Uruchomiony bez instalacji program nie ma ikony w systemie, więc podkłada własną.
fn provide_icon(display: &gdk::Display) {
    let theme = gtk::IconTheme::for_display(display);
    if theme.has_icon(APP_ID) {
        return;
    }
    let base = glib::user_cache_dir().join("malarz").join("icons");
    let dir = base.join("hicolor").join("128x128").join("apps");
    let file = dir.join(format!("{APP_ID}.png"));
    let png = include_bytes!("../../data/malarz-128.png");
    // Bez zapisu w pamięci podręcznej zabraknie tylko obrazka w oknie „O programie”.
    if std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, png)).is_ok() {
        theme.add_search_path(&base);
    }
}

fn hbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

fn vbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

fn vline() -> gtk::Separator {
    gtk::Separator::new(gtk::Orientation::Vertical)
}

/// Podpowiedź, która jest też nazwą dla czytnika ekranu.
fn describe(w: &(impl IsA<gtk::Widget> + IsA<gtk::Accessible>), text: &str) {
    w.set_tooltip_text(Some(text));
    w.update_property(&[gtk::accessible::Property::Label(text)]);
}

fn cmd_icon(cmd: Cmd, px: i32) -> gtk::DrawingArea {
    icons::widget(px, move |cr, fg| icons::command(cr, cmd, fg))
}

/// Płaski przycisk z ikoną, podpięty do akcji.
fn cmd_button(cmd: Cmd, tip: &str, action: &str) -> gtk::Button {
    let b = gtk::Button::builder().child(&cmd_icon(cmd, 20)).css_classes(["flat"]).focus_on_click(false).build();
    b.set_action_name(Some(action));
    describe(&b, tip);
    b
}

/// Przełącznik z ikoną w stylu przycisków narzędzi.
fn tool_toggle(icon: &impl IsA<gtk::Widget>, tip: &str) -> gtk::ToggleButton {
    let b = gtk::ToggleButton::builder().child(icon).css_classes(["flat", "tool"]).focus_on_click(false).build();
    b.set_valign(gtk::Align::Center);
    describe(&b, tip);
    b
}

fn tool_icon(t: Tool, px: i32) -> gtk::DrawingArea {
    icons::widget(px, move |cr, fg| icons::tool(cr, t, fg))
}

fn tool_tip(t: Tool) -> String {
    match t.key() {
        Some(k) => format!("{} ({})", t.label(), k.to_uppercase()),
        None => t.label().into(),
    }
}

impl Win {
    pub fn open(app: &adw::Application, path: Option<PathBuf>) {
        let win = Win::build(app);
        WINDOWS.with_borrow_mut(|w| w.push(win.clone()));
        if let Some(p) = path {
            win.load_path(&p);
        }
        win.window.present();
        win.view.area.grab_focus();
    }

    fn build(app: &adw::Application) -> Rc<Win> {
        let config = Config::load();
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Malarz")
            .default_width(config.int("szerokosc", 1220).max(680))
            .default_height(config.int("wysokosc", 850).max(480))
            .width_request(680)
            .height_request(480)
            .build();
        if config.bool("maksymalizacja", false) {
            window.maximize();
        }

        let mut ed = Editor::new(Doc::new(960, 540, Some(Rgb::WHITE)));
        ed.s.smooth = config.bool("wygladzanie", true);
        ed.s.separate = config.bool("osobne", false);
        ed.s.brush_size = config.int("pedzel", ed.s.brush_size).clamp(1, 120);
        ed.s.line_size = config.int("linia", ed.s.line_size).clamp(1, 60);
        ed.s.eraser_size = config.int("gumka", ed.s.eraser_size).clamp(1, 150);

        // Pasek nagłówka
        let recent = gio::Menu::new();
        let header = adw::HeaderBar::new();
        let title = adw::WindowTitle::new("Bez nazwy", "");
        header.set_title_widget(Some(&title));
        let open = adw::SplitButton::builder().label("Otwórz").menu_model(&actions::file_menu(&recent)).build();
        open.set_action_name(Some("win.open"));
        open.set_tooltip_text(Some("Otwórz obraz (Ctrl+O)"));
        open.set_dropdown_tooltip("Plik i ostatnio używane");
        header.pack_start(&open);
        header.pack_start(&cmd_button(Cmd::New, "Nowy obraz (Ctrl+N)", "win.new"));
        let menu_button = |cmd, tip: &str, model: &gio::Menu| {
            let b = gtk::MenuButton::builder().child(&cmd_icon(cmd, 20)).menu_model(model).build();
            b.add_css_class("flat");
            describe(&b, tip);
            b
        };
        let main_menu = menu_button(Cmd::Menu, "Menu główne (F10)", &actions::main_menu());
        main_menu.set_primary(true);
        header.pack_end(&main_menu);
        header.pack_end(&menu_button(Cmd::Picture, "Obraz: rozmiar, obroty i kolory", &actions::image_menu()));
        let layers_button =
            gtk::ToggleButton::builder().child(&cmd_icon(Cmd::Layers, 20)).css_classes(["flat"]).focus_on_click(false).build();
        layers_button.set_action_name(Some("win.layers"));
        describe(&layers_button, "Warstwy i elementy (F7)");
        header.pack_end(&layers_button);
        let save = gtk::Button::builder().label("Zapisz").focus_on_click(false).build();
        save.set_action_name(Some("win.save"));
        save.set_tooltip_text(Some("Zapisz obraz (Ctrl+S)"));
        header.pack_end(&save);

        let view = View::new();
        let panel = |b: gtk::Box, h: gtk::Align, v: gtk::Align| {
            b.add_css_class("panel");
            b.set_halign(h);
            b.set_valign(v);
            b
        };

        // Przybornik po lewej
        let toolbox = vbox(2);
        let mut tools: Vec<(Tool, gtk::ToggleButton)> = Vec::new();
        let last_shape = Rc::new(Cell::new(Tool::Shape(ShapeKind::Rectangle)));
        let shapes = {
            let last = last_shape.clone();
            let icon = icons::widget(22, move |cr, fg| icons::tool(cr, last.get(), fg));
            gtk::MenuButton::builder()
                .child(&icon)
                .direction(gtk::ArrowType::Right)
                .css_classes(["flat", "shapes"])
                .focus_on_click(false)
                .build()
        };
        for (i, group) in Tool::GROUPS.iter().enumerate() {
            if i > 0 {
                toolbox.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            }
            for &t in *group {
                let b = tool_toggle(&tool_icon(t, 22), &tool_tip(t));
                toolbox.append(&b);
                tools.push((t, b));
                if t == Tool::Line {
                    toolbox.append(&shapes);
                }
            }
        }
        let side = panel(vbox(0), gtk::Align::Start, gtk::Align::Center);
        side.append(
            // W niskim oknie przybornik da się przewinąć.
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .propagate_natural_height(true)
                .propagate_natural_width(true)
                .child(&toolbox)
                .build(),
        );
        side.set_margin_start(14);

        // Opcje narzędzia u góry
        let options = panel(hbox(8), gtk::Align::Center, gtk::Align::Start);
        options.set_margin_top(14);
        let opt_brush = brush_dropdown();
        let opt_size = hbox(4);
        let size_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 1.0, 100.0, 1.0);
        size_scale.set_focus_on_click(false);
        describe(&size_scale, "Grubość (klawisze [ i ])");
        let size_label = gtk::Label::builder().xalign(0.0).css_classes(["value", "numeric"]).build();
        let size_name = gtk::Label::builder().label("Grubość").css_classes(["dim-label"]).margin_start(8).build();
        opt_size.append(&size_name);
        opt_size.append(&size_scale);
        opt_size.append(&size_label);
        let opt_fill = hbox(2);
        let opt_tolerance = hbox(4);
        let opt_smooth = tool_toggle(&cmd_icon(Cmd::Smooth, 20), "Wygładzanie krawędzi");
        opt_smooth.set_action_name(Some("win.smooth"));
        let opt_select = hbox(2);
        let opt_move = hbox(2);
        let opt_text = hbox(2);
        for w in [
            opt_brush.upcast_ref::<gtk::Widget>(),
            opt_size.upcast_ref(),
            opt_fill.upcast_ref(),
            opt_tolerance.upcast_ref(),
            opt_select.upcast_ref(),
            opt_move.upcast_ref(),
            opt_text.upcast_ref(),
            opt_smooth.upcast_ref(),
        ] {
            w.set_valign(gtk::Align::Center);
            options.append(w);
        }

        // Podpowiedź pojawiająca się pod opcjami po zmianie narzędzia
        let hint = gtk::Label::builder().ellipsize(pango::EllipsizeMode::End).build();
        hint.add_css_class("panel");
        hint.add_css_class("hint");
        let hint_box = gtk::Revealer::builder()
            .child(&hint)
            .transition_type(gtk::RevealerTransitionType::Crossfade)
            .transition_duration(250)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Start)
            .margin_top(76)
            .can_target(false)
            .build();
        // Miejsce na cień, który Revealer inaczej by przyciął.
        for m in [gtk::Widget::set_margin_start, gtk::Widget::set_margin_end, gtk::Widget::set_margin_bottom] {
            m(hint.upcast_ref(), 24);
        }

        // Kolory po prawej, lustrzanie do przybornika
        let color_list = vbox(0);
        let colors = panel(vbox(0), gtk::Align::End, gtk::Align::Center);
        colors.set_margin_end(14);
        colors.append(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .propagate_natural_height(true)
                .propagate_natural_width(true)
                .child(&color_list)
                .build(),
        );
        for w in [&side, &colors] {
            // Oba kończą się nad rogami z położeniem wskaźnika i powiększeniem.
            w.set_margin_top(14);
            w.set_margin_bottom(74);
        }
        let custom_box = vbox(0);
        let custom_buttons: Vec<gtk::Button> = (0..palette::CUSTOM).map(|_| swatch_button()).collect();

        // Warstwy i elementy na dole
        let layers_panel = layers::Panel::new();
        layers_panel.root.add_css_class("panel");
        layers_panel.root.add_css_class("layers");
        // Opakowanie, bo osobno chowają go F7 (sam panel) i F9 (wszystkie panele).
        let bottom = hbox(0);
        layers_panel.root.set_hexpand(true);
        bottom.append(&layers_panel.root);
        bottom.set_margin_bottom(16);

        // Cofanie w lewym dolnym rogu, lustrzanie do powiększenia
        let undo_box = panel(hbox(0), gtk::Align::Start, gtk::Align::End);
        undo_box.set_margin_start(16);
        undo_box.set_margin_bottom(16);
        let undo_labels = ["Cofnij", "Ponów"].map(|t| gtk::Label::new(Some(t)));
        for (label, cmd, tip, action) in [
            (&undo_labels[0], Cmd::Undo, "Cofnij ostatnią zmianę (Ctrl+Z)", "win.undo"),
            (&undo_labels[1], Cmd::Redo, "Przywróć cofniętą zmianę (Ctrl+Y)", "win.redo"),
        ] {
            let inner = hbox(5);
            inner.set_halign(gtk::Align::Center);
            inner.append(&cmd_icon(cmd, 17));
            inner.append(label);
            let b = gtk::Button::builder().child(&inner).css_classes(["flat", "zoom", "undo"]).focus_on_click(false).build();
            b.set_hexpand(true);
            b.set_action_name(Some(action));
            describe(&b, tip);
            undo_box.append(&b);
        }

        // Położenie wskaźnika u góry i powiększenie w prawym dolnym rogu
        let info =
            gtk::Label::builder().css_classes(["panel", "info", "numeric"]).can_target(false).visible(false).build();
        let zoom_box = panel(hbox(0), gtk::Align::End, gtk::Align::End);
        zoom_box.set_margin_end(16);
        zoom_box.set_margin_bottom(16);
        // Stałe miejsce na „1600%”, żeby panel obok nie drgał przy powiększaniu.
        let zoom_label = gtk::Label::builder().css_classes(["numeric"]).width_chars(5).build();
        let zoom_menu =
            gtk::MenuButton::builder().child(&zoom_label).menu_model(&actions::view_menu()).css_classes(["flat", "zoom-value"]).build();
        zoom_menu.set_direction(gtk::ArrowType::Up);
        zoom_menu.set_focus_on_click(false);
        describe(&zoom_menu, "Widok i powiększenie");
        let zoom_out = cmd_button(Cmd::ZoomOut, "Pomniejsz (Ctrl+−)", "win.zoom-out");
        let zoom_in = cmd_button(Cmd::ZoomIn, "Powiększ (Ctrl++)", "win.zoom-in");
        for b in [&zoom_out, &zoom_in] {
            b.add_css_class("zoom");
        }
        zoom_box.append(&zoom_out);
        zoom_box.append(&zoom_menu);
        zoom_box.append(&zoom_in);
        zoom_menu.set_hexpand(true);
        // Oba rogi mają tę samą szerokość, więc odstępy po bokach panelu też są równe.
        let corners = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        corners.add_widget(&undo_box);
        corners.add_widget(&zoom_box);

        // Osobne opakowania: progi szerokości okna chowają je niezależnie od zawartości.
        let info_wrap = hbox(0);
        info_wrap.set_halign(gtk::Align::Start);
        info_wrap.set_valign(gtk::Align::Start);
        info_wrap.set_margin_start(14);
        info_wrap.set_margin_top(20);
        info_wrap.set_can_target(false);
        info_wrap.append(&info);
        for w in [
            side.upcast_ref::<gtk::Widget>(),
            options.upcast_ref(),
            hint_box.upcast_ref(),
            colors.upcast_ref(),
            bottom.upcast_ref(),
            info_wrap.upcast_ref(),
            undo_box.upcast_ref(),
            zoom_box.upcast_ref(),
        ] {
            view.overlay.add_overlay(w);
        }
        view.overlay.connect_get_child_position(clone!(
            #[weak]
            bottom,
            #[weak]
            undo_box,
            #[weak]
            zoom_box,
            #[upgrade_or]
            None,
            move |overlay, w| (w == &bottom).then(|| place_between(overlay, &bottom, &undo_box, &zoom_box))
        ));

        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&view.root));
        let frame = adw::ToolbarView::new();
        frame.add_top_bar(&header);
        frame.set_content(Some(&toasts));
        window.set_content(Some(&frame));

        // Coraz węższe okno: najpierw znika położenie wskaźnika,
        // a potem przyciski + i − oraz podpisy.
        let hide = |width: i32, list: &[&gtk::Widget]| {
            let Ok(cond) = adw::BreakpointCondition::parse(&format!("max-width: {width}px")) else { return };
            let bp = adw::Breakpoint::new(cond);
            for w in list {
                bp.add_setter(*w, "visible", Some(&false.to_value()));
            }
            window.add_breakpoint(bp);
        };
        let info_w = info_wrap.upcast_ref::<gtk::Widget>();
        hide(NO_INFO, &[info_w]);
        // Większa czcionka to szersze podpisy, więc znikają odpowiednio wcześniej.
        let full = 2 * (corner_size(&undo_box, &zoom_box, gtk::Orientation::Horizontal) + PANEL_GAP)
            + bottom.measure(gtk::Orientation::Horizontal, -1).0;
        hide(
            full.max(COMPACT),
            &[
                info_w,
                zoom_out.upcast_ref(),
                zoom_in.upcast_ref(),
                undo_labels[0].upcast_ref(),
                undo_labels[1].upcast_ref(),
                size_name.upcast_ref(),
                layers_panel.labels[0].upcast_ref(),
                layers_panel.labels[1].upcast_ref(),
                layers_panel.labels[2].upcast_ref(),
            ],
        );

        let popup = gtk::PopoverMenu::from_model(Some(&actions::context_menu()));
        popup.set_parent(&view.area);
        popup.set_has_arrow(false);
        popup.set_halign(gtk::Align::Start);

        let mut custom = config.colors("wlasne");
        custom.truncate(palette::CUSTOM);
        let win = Rc::new(Win {
            window,
            ed: RefCell::new(ed),
            view,
            file: RefCell::new(None),
            flat_ok: Cell::new(false),
            config,
            toasts,
            last_toast: RefCell::new(None),
            im: gtk::IMMulticontext::new(),
            keys: gtk::EventControllerKey::new(),
            typing: Cell::new(false),
            recent,
            popup,
            title,
            save,
            panel: layers_panel,
            tools,
            shapes,
            last_shape,
            shown_tool: Cell::new(None),
            options,
            opt_size,
            size_scale,
            size_label,
            opt_brush,
            opt_fill,
            opt_tolerance,
            opt_smooth,
            opt_select,
            opt_move,
            opt_text,
            hint,
            hint_box,
            hint_id: Cell::new(0),
            colors: color_list,
            custom: RefCell::new(custom),
            custom_box,
            custom_buttons,
            info,
            zoom_label,
        });
        actions::install(&win);
        win.connect_tools();
        win.build_shapes();
        win.build_fill_options();
        win.build_selection_options();
        win.build_move_options();
        win.build_text_options();
        win.build_colors();
        win.connect_input();
        win.connect_panel();
        win.connect_window();
        win.reload_recent();
        // Panele, które „Ukryj panele” zdejmuje z obrazu.
        for w in [side, win.options.clone(), colors, bottom, undo_box, zoom_box] {
            win.view.add_panel(&w);
        }
        win.refresh();
        win
    }

    pub fn select_tool(self: &Rc<Self>, t: Tool) {
        self.ed.borrow_mut().set_tool(t);
        self.refresh();
        self.view.area.grab_focus();
    }

    fn connect_tools(self: &Rc<Self>) {
        for (t, b) in &self.tools {
            let t = *t;
            b.connect_clicked(clone!(
                #[weak(rename_to = win)]
                self,
                move |_| win.select_tool(t)
            ));
        }
        self.size_scale.connect_value_changed(clone!(
            #[weak(rename_to = win)]
            self,
            move |s| {
                let v = s.value().round() as i32;
                let changed = match win.ed.borrow_mut().size() {
                    Some((size, lo, hi)) if *size != v => {
                        *size = v.clamp(lo, hi);
                        true
                    }
                    _ => false,
                };
                if changed {
                    win.refresh();
                }
            }
        ));
        self.opt_brush.connect_selected_notify(clone!(
            #[weak(rename_to = win)]
            self,
            move |d| {
                win.ed.borrow_mut().s.brush = BrushKind::ALL[d.selected() as usize % BrushKind::ALL.len()];
                win.view.area.grab_focus();
            }
        ));
    }

    /// Okienko z siatką kształtów otwierane z przybornika.
    fn build_shapes(self: &Rc<Self>) {
        let grid = gtk::Grid::builder().row_spacing(2).column_spacing(2).build();
        let pop = gtk::Popover::builder().child(&grid).build();
        let list = [Tool::Curve, Tool::Polygon].into_iter().chain(ShapeKind::ALL.into_iter().map(Tool::Shape));
        for (i, t) in list.enumerate() {
            let b = gtk::Button::builder().child(&tool_icon(t, 22)).css_classes(["flat", "shape"]).build();
            describe(&b, &tool_tip(t));
            b.connect_clicked(clone!(
                #[weak(rename_to = win)]
                self,
                #[weak]
                pop,
                move |_| {
                    pop.popdown();
                    win.select_tool(t);
                }
            ));
            grid.attach(&b, i as i32 % 5, i as i32 / 5, 1, 1);
        }
        describe(&self.shapes, "Kształty");
        self.shapes.set_popover(Some(&pop));
        // Już samo otwarcie włącza ostatni kształt, więc wystarczy kliknąć obok i rysować.
        pop.connect_show(clone!(
            #[weak(rename_to = win)]
            self,
            move |_| {
                win.ed.borrow_mut().set_tool(win.last_shape.get());
                win.refresh();
            }
        ));
    }

    fn build_fill_options(self: &Rc<Self>) {
        let modes = [(true, false, "Sam obrys"), (true, true, "Obrys i wypełnienie"), (false, true, "Samo wypełnienie")];
        let mut first: Option<gtk::ToggleButton> = None;
        for (outline, fill, tip) in modes {
            let b = tool_toggle(&icons::widget(22, move |cr, fg| icons::fill_mode(cr, outline, fill, fg)), tip);
            match &first {
                Some(f) => b.set_group(Some(f)),
                None => {
                    b.set_active(true);
                    first = Some(b.clone());
                }
            }
            b.connect_toggled(clone!(
                #[weak(rename_to = win)]
                self,
                move |b| {
                    if b.is_active() {
                        let mut ed = win.ed.borrow_mut();
                        (ed.s.outline, ed.s.fill) = (outline, fill);
                        drop(ed);
                        win.view.redraw();
                    }
                }
            ));
            self.opt_fill.append(&b);
        }
        let label = gtk::Label::builder().xalign(0.0).css_classes(["value", "numeric"]).build();
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        scale.set_focus_on_click(false);
        describe(&scale, "Jak bardzo kolor może się różnić, by też został zamalowany");
        scale.connect_value_changed(clone!(
            #[weak(rename_to = win)]
            self,
            #[weak]
            label,
            move |s| {
                let v = s.value().round() as i32;
                win.ed.borrow_mut().s.tolerance = v;
                label.set_text(&format!("{v}%"));
            }
        ));
        // Osobna zmienna: sygnał suwaka sam pożycza edytor.
        let tolerance = self.ed.borrow().s.tolerance;
        scale.set_value(tolerance as f64);
        let name = gtk::Label::builder().label("Tolerancja").css_classes(["dim-label"]).margin_start(8).build();
        self.opt_tolerance.append(&name);
        self.opt_tolerance.append(&scale);
        self.opt_tolerance.append(&label);
        for (cmd, tip, action) in [
            (Cmd::WholeImage, "Granice wyznacza cały widoczny obraz, a nie sam element", "win.fill-all"),
            (Cmd::Transparent, "Usuwaj: wypełnia przezroczystością zamiast koloru", "win.fill-erase"),
        ] {
            let b = tool_toggle(&cmd_icon(cmd, 20), tip);
            b.set_action_name(Some(action));
            self.opt_tolerance.append(&b);
        }
    }

    fn build_selection_options(self: &Rc<Self>) {
        let transparent = tool_toggle(&cmd_icon(Cmd::Transparent, 20), "Przezroczyste tło: kolor 2 nie zasłania obrazu");
        transparent.set_action_name(Some("win.transparent"));
        self.opt_select.append(&transparent);
        self.opt_select.append(&vline());
        for (cmd, tip, action) in [
            (Cmd::Split, "Wydziel jako osobny element (Ctrl+J)", "win.split"),
            (Cmd::Crop, "Kadruj do zaznaczenia (Ctrl+Shift+X)", "win.crop"),
            (Cmd::Resize, "Zmień rozmiar lub pochyl (Ctrl+W)", "win.resize"),
            (Cmd::RotateLeft, "Obróć w lewo", "win.rotate-left"),
            (Cmd::RotateRight, "Obróć w prawo", "win.rotate-right"),
            (Cmd::FlipH, "Odbij w poziomie", "win.flip-h"),
            (Cmd::FlipV, "Odbij w pionie", "win.flip-v"),
        ] {
            let b = cmd_button(cmd, tip, action);
            b.add_css_class("tool");
            self.opt_select.append(&b);
        }
    }

    /// Opcje narzędzia przesuwania – wszystkie dotyczą wybranego elementu.
    fn build_move_options(self: &Rc<Self>) {
        for list in [
            &[
                (Cmd::Resize, "Rozmiar elementu (Ctrl+W)", "win.resize"),
                (Cmd::RotateLeft, "Obróć w lewo", "win.rotate-left"),
                (Cmd::RotateRight, "Obróć w prawo", "win.rotate-right"),
                (Cmd::FlipH, "Odbij w poziomie", "win.flip-h"),
                (Cmd::FlipV, "Odbij w pionie", "win.flip-v"),
            ][..],
            &[
                (Cmd::Up, "Wyżej (Ctrl+])", "win.node-up"),
                (Cmd::Down, "Niżej (Ctrl+[)", "win.node-down"),
                (Cmd::Duplicate, "Powiel (Ctrl+D)", "win.node-duplicate"),
                (Cmd::Trash, "Usuń (Delete)", "win.node-delete"),
            ],
        ] {
            if self.opt_move.first_child().is_some() {
                self.opt_move.append(&vline());
            }
            for (cmd, tip, action) in list {
                let b = cmd_button(*cmd, tip, action);
                b.add_css_class("tool");
                self.opt_move.append(&b);
            }
        }
    }

    fn build_text_options(self: &Rc<Self>) {
        let font = gtk::FontDialogButton::new(Some(gtk::FontDialog::builder().title("Czcionka").build()));
        font.set_font_desc(&self.ed.borrow().s.text.font);
        font.set_use_size(false);
        font.connect_font_desc_notify(clone!(
            #[weak(rename_to = win)]
            self,
            move |b| {
                if let Some(d) = b.font_desc() {
                    win.with_text_style(|s| s.font = d);
                }
            }
        ));
        self.opt_text.append(&font);
        self.opt_text.append(&vline());
        let toggle = |markup: &str, tip: &str, f: fn(&mut crate::text::TextStyle, bool)| {
            let l = gtk::Label::new(None);
            l.set_markup(markup);
            let b = tool_toggle(&l, tip);
            b.connect_toggled(clone!(
                #[weak(rename_to = win)]
                self,
                move |b| win.with_text_style(|s| f(s, b.is_active()))
            ));
            self.opt_text.append(&b);
        };
        toggle("<b>B</b>", "Pogrubienie", |s, on| {
            s.font.set_weight(if on { pango::Weight::Bold } else { pango::Weight::Normal })
        });
        toggle("<i>I</i>", "Kursywa", |s, on| {
            s.font.set_style(if on { pango::Style::Italic } else { pango::Style::Normal })
        });
        toggle("<u>U</u>", "Podkreślenie", |s, on| s.underline = on);
        toggle("<s>S</s>", "Przekreślenie", |s, on| s.strike = on);
        self.opt_text.append(&vline());
        let mut first: Option<gtk::ToggleButton> = None;
        for (cmd, tip, align) in [
            (Cmd::AlignLeft, "Do lewej", pango::Alignment::Left),
            (Cmd::AlignCenter, "Do środka", pango::Alignment::Center),
            (Cmd::AlignRight, "Do prawej", pango::Alignment::Right),
        ] {
            let b = tool_toggle(&cmd_icon(cmd, 20), tip);
            match &first {
                Some(f) => b.set_group(Some(f)),
                None => {
                    b.set_active(true);
                    first = Some(b.clone());
                }
            }
            b.connect_toggled(clone!(
                #[weak(rename_to = win)]
                self,
                move |b| {
                    if b.is_active() {
                        win.with_text_style(|s| s.align = align);
                    }
                }
            ));
            self.opt_text.append(&b);
        }
        self.opt_text.append(&vline());
        let opaque = tool_toggle(&cmd_icon(Cmd::Backdrop, 20), "Tło tekstu w kolorze 2");
        opaque.connect_toggled(clone!(
            #[weak(rename_to = win)]
            self,
            move |b| win.with_text_style(|s| s.opaque = b.is_active())
        ));
        self.opt_text.append(&opaque);
    }

    fn with_text_style(&self, f: impl FnOnce(&mut crate::text::TextStyle)) {
        let mut ed = self.ed.borrow_mut();
        f(&mut ed.s.text);
        ed.refresh_text();
        drop(ed);
        self.view.redraw();
        self.view.area.grab_focus();
    }

    fn build_colors(self: &Rc<Self>) {
        let hline = || gtk::Separator::new(gtk::Orientation::Horizontal);
        for second in [false, true] {
            let area = gtk::DrawingArea::builder().content_width(40).content_height(40).build();
            area.set_draw_func(clone!(
                #[weak(rename_to = win)]
                self,
                move |a, cr, w, _| {
                    let ed = win.ed.borrow();
                    let c = if second { ed.s.color2 } else { ed.s.color1 };
                    paint_dot(cr, w as f64 / 2.0, if second { 12.0 } else { 16.0 }, c, a, false);
                }
            ));
            let b = gtk::Button::builder().child(&area).css_classes(["well"]).focus_on_click(false).build();
            b.set_halign(gtk::Align::Center);
            describe(&b, if second { "Kolor 2: prawy przycisk i wypełnienie" } else { "Kolor 1: lewy przycisk" });
            b.connect_clicked(clone!(
                #[weak(rename_to = win)]
                self,
                move |_| win.edit_color(second)
            ));
            self.colors.append(&b);
        }
        let swap = cmd_button(Cmd::Swap, "Zamień kolory (X)", "win.swap-colors");
        swap.add_css_class("circular");
        swap.set_halign(gtk::Align::Center);
        self.colors.append(&swap);
        self.colors.append(&hline());
        let grid = || gtk::Grid::builder().halign(gtk::Align::Center).row_spacing(3).column_spacing(1).build();
        let main = grid();
        for (i, (c, name)) in palette::COLORS.into_iter().enumerate() {
            let b = swatch_button();
            self.paint_swatch(&b, move |_| Some(c));
            describe(&b, name);
            self.connect_swatch(&b, move |_| Some(c));
            main.attach(&b, i as i32 / 14, i as i32 % 14, 1, 1);
        }
        self.colors.append(&main);
        let own = grid();
        for (i, b) in self.custom_buttons.iter().enumerate() {
            let get = move |w: &Win| w.custom.borrow().get(i).copied();
            self.paint_swatch(b, get);
            self.connect_swatch(b, get);
            own.attach(b, i as i32 % 2, i as i32 / 2, 1, 1);
        }
        self.custom_box.append(&hline());
        self.custom_box.append(&own);
        self.colors.append(&self.custom_box);
        self.colors.append(&hline());
        let wheel = icons::widget(26, |cr, _| icons::color_wheel(cr));
        let more = gtk::Button::builder().child(&wheel).css_classes(["flat", "circular"]).focus_on_click(false).build();
        more.set_halign(gtk::Align::Center);
        more.set_action_name(Some("win.edit-color"));
        describe(&more, "Dowolny kolor");
        self.colors.append(&more);
        self.show_custom();
    }

    fn paint_swatch(self: &Rc<Self>, b: &gtk::Button, color: impl Fn(&Win) -> Option<Rgb> + 'static) {
        let Some(a) = b.child().and_downcast::<gtk::DrawingArea>() else { return };
        a.set_draw_func(clone!(
            #[weak(rename_to = win)]
            self,
            move |a, cr, w, _| {
                if let Some(c) = color(&win) {
                    let on = win.ed.borrow().s.color1 == c;
                    paint_dot(cr, w as f64 / 2.0, 9.0, c, a, on);
                }
            }
        ));
    }

    fn connect_swatch(self: &Rc<Self>, b: &gtk::Button, color: impl Fn(&Win) -> Option<Rgb> + Clone + 'static) {
        let get = color.clone();
        b.connect_clicked(clone!(
            #[weak(rename_to = win)]
            self,
            move |_| {
                if let Some(c) = get(&win) {
                    win.set_color(false, c);
                }
            }
        ));
        let right = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
        right.connect_pressed(clone!(
            #[weak(rename_to = win)]
            self,
            move |_, _, _, _| {
                if let Some(c) = color(&win) {
                    win.set_color(true, c);
                }
            }
        ));
        b.add_controller(right);
    }

    fn show_custom(&self) {
        let list = self.custom.borrow();
        for (i, b) in self.custom_buttons.iter().enumerate() {
            b.set_visible(i < list.len());
            if let Some(c) = list.get(i) {
                describe(b, &c.hex());
            }
            b.queue_draw();
        }
        // Pusta część z własnymi kolorami nie zajmuje miejsca.
        self.custom_box.set_visible(!list.is_empty());
    }

    pub fn set_color(self: &Rc<Self>, second: bool, c: Rgb) {
        let mut ed = self.ed.borrow_mut();
        if second { ed.s.color2 = c } else { ed.s.color1 = c }
        ed.refresh_text();
        drop(ed);
        self.refresh();
    }

    /// Dodaje kolor na początek listy własnych.
    pub fn remember_color(&self, c: Rgb) {
        let mut list = self.custom.borrow_mut();
        list.retain(|&x| x != c);
        list.insert(0, c);
        list.truncate(palette::CUSTOM);
        drop(list);
        self.show_custom();
    }

    fn connect_window(self: &Rc<Self>) {
        self.window.connect_close_request(clone!(
            #[weak(rename_to = win)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                if !win.ed.borrow().is_modified() {
                    win.store_config();
                    return glib::Propagation::Proceed;
                }
                glib::spawn_future_local(async move {
                    if win.confirm_discard().await {
                        win.store_config();
                        win.window.destroy();
                    }
                });
                glib::Propagation::Stop
            }
        ));
        self.window.connect_destroy(clone!(
            #[weak(rename_to = win)]
            self,
            move |_| {
                win.popup.unparent();
                // Zwolnienie po powrocie z sygnału, gdy nikt już z okna nie korzysta.
                glib::idle_add_local_once(move || {
                    WINDOWS.with_borrow_mut(|w| w.retain(|x| !Rc::ptr_eq(x, &win)));
                });
            }
        ));
    }

    fn store_config(&self) {
        let (c, s) = (&self.config, &self.ed.borrow().s);
        if !self.window.is_maximized() && !self.window.is_fullscreen() {
            // Nie `width()`: tamta wartość nie obejmuje ramki i okno malałoby co uruchomienie.
            let (w, h) = self.window.default_size();
            c.set_int("szerokosc", w);
            c.set_int("wysokosc", h);
        }
        c.set_bool("maksymalizacja", self.window.is_maximized());
        c.set_bool("wygladzanie", s.smooth);
        c.set_bool("osobne", s.separate);

        c.set_int("pedzel", s.brush_size);
        c.set_int("linia", s.line_size);
        c.set_int("gumka", s.eraser_size);
        c.set_colors("wlasne", &self.custom.borrow());
        c.save();
    }

    pub fn set_zoom(self: &Rc<Self>, z: f64, anchor: Option<(f64, f64)>) {
        self.view.set_zoom(z, anchor);
        self.refresh();
    }

    /// Krótki komunikat na dole okna.
    pub fn flash(&self, msg: &str) {
        self.toast(adw::Toast::builder().title(msg).timeout(3).use_markup(false).build());
    }

    fn toast(&self, t: adw::Toast) {
        // Nowy komunikat od razu zastępuje poprzedni, zamiast czekać w kolejce.
        if let Some(old) = self.last_toast.borrow_mut().replace(t.clone()) {
            old.dismiss();
        }
        self.toasts.add_toast(t);
    }

    /// Pokazuje przez kilka sekund, jak używać wybranego narzędzia.
    fn show_hint(&self, t: Tool) {
        let id = self.hint_id.get() + 1;
        self.hint_id.set(id);
        self.hint.set_text(t.hint());
        self.hint_box.set_margin_top(if self.options.get_visible() { 76 } else { 14 });
        self.hint_box.set_reveal_child(self.view.panels.get());
        let shown = self.hint_box.downgrade();
        let win = self.me();
        glib::timeout_add_local_once(Duration::from_millis(4500), move || {
            if let (Some(b), Some(w)) = (shown.upgrade(), win) {
                if w.hint_id.get() == id {
                    b.set_reveal_child(false);
                }
            }
        });
    }

    /// Ten sam obiekt jako `Rc`, gdy do dyspozycji jest tylko referencja.
    fn me(&self) -> Option<Rc<Win>> {
        WINDOWS.with_borrow(|w| w.iter().find(|w| std::ptr::eq(&***w, self)).cloned())
    }

    pub fn display_name(&self) -> String {
        let f = self.file.borrow();
        f.as_ref()
            .and_then(|p| p.file_name())
            .map_or("Bez nazwy".into(), |n| n.to_string_lossy().into_owned())
    }

    /// Dopasowuje cały interfejs do stanu edytora.
    pub fn refresh(self: &Rc<Self>) {
        let notice = self.ed.borrow_mut().take_notice();
        if let Some(n) = notice {
            self.flash(&n);
        }
        let mut ed = self.ed.borrow_mut();
        let (tool, modified, typing) = (ed.tool(), ed.is_modified(), ed.is_typing());
        let size = ed.size().map(|(v, lo, hi)| (*v, lo, hi));
        let doc = (ed.doc.w, ed.doc.h);
        let has_sel = ed.has_selection();
        let can = (ed.can_undo(), ed.can_redo());
        let brush = ed.s.brush;
        drop(ed);

        let name = self.display_name();
        let title = format!("{}{name}", if modified { "• " } else { "" });
        self.title.set_title(&title);
        self.title.set_subtitle(&format!("{} × {} px", doc.0, doc.1));
        self.window.set_title(Some(&format!("{title} – Malarz")));
        if modified {
            self.save.add_css_class("suggested-action");
        } else {
            self.save.remove_css_class("suggested-action");
        }

        // Kliknięcie włączonego przycisku samo go wyłącza, więc stan ustawiany jest zawsze.
        for (t, b) in &self.tools {
            b.set_active(*t == tool);
        }
        let is_shape = matches!(tool, Tool::Curve | Tool::Polygon | Tool::Shape(_));
        if is_shape {
            self.last_shape.set(tool);
            self.shapes.add_css_class("active");
        } else {
            self.shapes.remove_css_class("active");
        }
        if let Some(i) = self.shapes.child() {
            i.queue_draw();
        }
        if self.shown_tool.replace(Some(tool)) != Some(tool) {
            self.opt_size.set_visible(size.is_some());
            self.opt_brush.set_visible(tool == Tool::Brush);
            self.opt_fill.set_visible(tool.has_fill());
            self.opt_tolerance.set_visible(tool == Tool::Fill);
            self.opt_select.set_visible(tool.is_selection());
            self.opt_move.set_visible(tool == Tool::Move);
            self.opt_text.set_visible(tool == Tool::Text);
            let smooth = size.is_some() && !matches!(tool, Tool::Pencil | Tool::Eraser | Tool::Spray);
            self.opt_smooth.set_visible(smooth);
            self.show_options();
            self.show_hint(tool);
        }
        if let Some((v, lo, hi)) = size {
            self.size_label.set_text(&format!("{v} px"));
            // Zakres i wartość naraz, żeby sygnał nie zobaczył stanu pośredniego.
            let a = self.size_scale.adjustment();
            if (a.lower(), a.upper(), a.value()) != (lo as f64, hi as f64, v as f64) {
                a.configure(v as f64, lo as f64, hi as f64, 1.0, 10.0, 0.0);
            }
        }
        let bi = BrushKind::ALL.iter().position(|b| *b == brush).unwrap_or(0) as u32;
        if self.opt_brush.selected() != bi {
            self.opt_brush.set_selected(bi);
        }

        for (name, on) in [
            ("undo", can.0),
            ("redo", can.1),
            ("cut", has_sel || typing || tool == Tool::Move),
            ("delete", has_sel || typing || tool == Tool::Move),
            ("split", has_sel),
            ("crop", has_sel),
            ("copy-to", has_sel),
        ] {
            if let Some(a) = self.window.lookup_action(name).and_downcast::<gio::SimpleAction>() {
                a.set_enabled(on);
            }
        }
        if self.typing.replace(typing) != typing {
            self.set_typing(typing);
        }
        self.sync_panel();
        let background = {
            let d = &self.ed.borrow().doc;
            if !d.show_background { "brak" } else if d.background == Rgb::WHITE { "biel" } else { "kolor" }
        };
        if let Some(a) = self.window.lookup_action("background").and_downcast::<gio::SimpleAction>() {
            a.set_state(&background.to_variant());
        }
        redraw_tree(self.colors.upcast_ref());
        self.view.update_scroll(doc);
        // Dopiero teraz, bo dopasowanie do okna mogło zmienić powiększenie.
        self.zoom_label.set_text(&match self.view.zoom() * 100.0 {
            z if z >= 10.0 => format!("{z:.0}%"),
            z => format!("{z:.1}%").replace('.', ","),
        });
        self.refresh_pointer();
    }

    /// Pasek opcji znika, gdy narzędzie nie ma czego ustawiać.
    pub fn show_options(&self) {
        let any = !matches!(self.ed.borrow().tool(), Tool::Zoom | Tool::Picker);
        self.options.set_visible(any && self.view.panels.get());
    }

    /// Ta część, która zmienia się przy każdym ruchu wskaźnika.
    pub fn refresh_pointer(&self) {
        let ed = self.ed.borrow();
        let p = self.view.pointer.get().map(|p| self.view.pointer_to_image(p.0, p.1));
        let p = p.map(|p| (p.0.floor() as i32, p.1.floor() as i32)).filter(|p| ed.doc.contains(p.0, p.1));
        let size = ed.canvas_preview().or_else(|| ed.float_rect().map(|r| (r.w(), r.h())));
        drop(ed);
        let mut parts = Vec::new();
        if let Some((w, h)) = size {
            parts.push(format!("{w} × {h} px"));
        }
        if let Some((x, y)) = p {
            parts.push(format!("{x}, {y}"));
        }
        // W niskim oknie róg zajmuje przybornik, więc napis odsuwa się obok niego.
        self.info.set_margin_start(if self.window.height() < 800 { 66 } else { 0 });
        self.info.set_visible(!parts.is_empty() && self.view.panels.get());
        self.info.set_text(&parts.join("  ·  "));
        self.view.redraw();
    }
}

/// Miejsce zajęte przez szerszy (albo wyższy) z dolnych rogów, razem z marginesem od krawędzi okna.
fn corner_size(left: &gtk::Box, right: &gtk::Box, o: gtk::Orientation) -> i32 {
    left.measure(o, -1).1.max(right.measure(o, -1).1)
}

/// Miejsce dolnego panelu: na środku, między przyciskami w obu rogach okna.
///
/// Szerokość rogów jest mierzona, bo zależy od czcionki i skalowania tekstu w systemie.
/// Zawartość panelu nie ma na nią wpływu.
fn place_between(overlay: &gtk::Overlay, panel: &gtk::Box, left: &gtk::Box, right: &gtk::Box) -> gdk::Rectangle {
    use gtk::Orientation::{Horizontal, Vertical};
    let (width, height) = (overlay.width(), overlay.height());
    let least = panel.measure(Horizontal, -1).0;
    let free = width - 2 * corner_size(left, right, Horizontal);
    // W ciasnym oknie najpierw maleje odstęp.
    let gap = ((free - least) / 2).clamp(PANEL_GAP_MIN, PANEL_GAP);
    let (w, lift) = if free - 2 * gap >= least {
        (free - 2 * gap, 0)
    } else {
        // Ostateczność przy ogromnej czcionce: panel staje nad rogami, zamiast je zasłonić.
        ((width - 32).max(least), corner_size(left, right, Vertical) - 4)
    };
    let h = panel.measure(Vertical, w).1;
    gdk::Rectangle::new((width - w) / 2, height - h - lift, w, h)
}

/// Odświeża wszystkie widżety w panelu (próbki kolorów rysują się same).
fn redraw_tree(w: &gtk::Widget) {
    w.queue_draw();
    let mut child = w.first_child();
    while let Some(c) = child {
        redraw_tree(&c);
        child = c.next_sibling();
    }
}

/// Kółko w danym kolorze; wybrany kolor ma obwódkę w barwie wyróżnienia.
fn paint_dot(cr: &gtk::cairo::Context, mid: f64, r: f64, c: Rgb, w: &gtk::DrawingArea, on: bool) {
    let r = if on { r - 1.5 } else { r };
    let (a, b, d) = c.unit();
    cr.arc(mid, mid, r, 0.0, std::f64::consts::TAU);
    cr.set_source_rgb(a, b, d);
    cr.fill().ok();
    // Delikatny kontur, żeby biel i czerń nie zlewały się z panelem.
    let fg = w.color();
    cr.arc(mid, mid, r - 0.5, 0.0, std::f64::consts::TAU);
    cr.set_line_width(1.0);
    cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.20);
    cr.stroke().ok();
    if on {
        let c = view::accent(w);
        cr.arc(mid, mid, r + 2.6, 0.0, std::f64::consts::TAU);
        cr.set_line_width(2.0);
        cr.set_source_rgb(c.red() as f64, c.green() as f64, c.blue() as f64);
        cr.stroke().ok();
    }
}

fn swatch_button() -> gtk::Button {
    let a = gtk::DrawingArea::builder().content_width(25).content_height(25).build();
    gtk::Button::builder().child(&a).css_classes(["swatch"]).focus_on_click(false).build()
}

fn brush_dropdown() -> gtk::DropDown {
    let names: Vec<&str> = BrushKind::ALL.iter().map(|b| b.label()).collect();
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let row = hbox(10);
        row.append(&gtk::DrawingArea::builder().content_width(74).content_height(24).build());
        row.append(&gtk::Label::builder().xalign(0.0).build());
        item.set_child(Some(&row));
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let Some(row) = item.child() else { return };
        let kind = BrushKind::ALL[item.position() as usize % BrushKind::ALL.len()];
        if let Some(a) = row.first_child().and_downcast::<gtk::DrawingArea>() {
            a.set_draw_func(move |a, cr, w, h| icons::brush(cr, kind, w, h, &a.color()));
        }
        if let Some(l) = row.last_child().and_downcast::<gtk::Label>() {
            l.set_text(kind.label());
        }
    });
    let d = gtk::DropDown::builder()
        .model(&gtk::StringList::new(&names))
        .factory(&factory)
        .build();
    describe(&d, "Rodzaj pędzla");
    d
}
