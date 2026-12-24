//! Dolny panel: warstwy i elementy jako kafelki z miniaturami.
//!
//! Kolejność w poziomie odpowiada kolejności na obrazie: z lewej jest tło,
//! a im dalej w prawo, tym bliżej wierzchu.

use super::icons::Cmd;
use super::{Win, cmd_button, cmd_icon, describe, hbox, vbox, vline};
use crate::bitmap::{Bitmap, Rgb};
use crate::doc::{Doc, Element, Node};
use crate::ui::view::to_texture;
use adw::prelude::*;
use gtk::glib::clone;
use gtk::{gdk, gio, glib, pango};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Rozmiar miniatury; bitmapa ma podwójną gęstość dla ekranów HiDPI.
const THUMB: (i32, i32) = (54, 40);

/// Wszystko, od czego zależy wygląd panelu oprócz miniatur i zaznaczenia.
#[derive(PartialEq, Clone)]
struct Spec {
    node: Node,
    name: String,
    visible: bool,
    locked: bool,
    /// Element na ukrytej warstwie też jest wyszarzony.
    dim: bool,
}

#[derive(PartialEq, Clone)]
struct Layout {
    background: (Rgb, bool),
    items: Vec<Spec>,
}

struct Tile {
    node: Node,
    widget: gtk::Widget,
    thumb: Option<(gtk::Picture, Cell<u64>)>,
}

pub struct Panel {
    pub root: gtk::Box,
    strip: gtk::Box,
    scroll: gtk::ScrolledWindow,
    /// Podpisy przycisków i suwaka, zbędne w wąskim oknie.
    pub labels: [gtk::Label; 3],
    opacity: gtk::Scale,
    opacity_label: gtk::Label,
    layout: RefCell<Option<Layout>>,
    tiles: RefCell<Vec<Tile>>,
    shown: Cell<Option<Node>>,
    /// Czy przyciski dotyczą całej warstwy, a nie elementu.
    whole_layer: Cell<bool>,
    /// Ostatnio kliknięto w panelu, więc Delete ma usunąć wybrany kafelek.
    pub picked: Cell<bool>,
    /// Blokuje sygnały w czasie, gdy suwak ustawia sam program.
    busy: Cell<bool>,
}

impl Panel {
    pub fn new() -> Panel {
        let root = hbox(10);

        let left = vbox(6);
        left.set_valign(gtk::Align::Center);
        let add = gtk::Button::builder().css_classes(["suggested-action", "wide"]).focus_on_click(false).build();
        let inner = hbox(8);
        inner.set_halign(gtk::Align::Center);
        let add_label = gtk::Label::new(Some("Nowy element"));
        inner.append(&cmd_icon(Cmd::ZoomIn, 16));
        inner.append(&add_label);
        add.set_child(Some(&inner));
        add.set_action_name(Some("win.add-element"));
        describe(&add, "Nowy element, np. okno na gotowym dachu (N)");
        let layer = gtk::Button::builder().css_classes(["flat", "wide"]).focus_on_click(false).build();
        let inner = hbox(8);
        inner.set_halign(gtk::Align::Center);
        let layer_label = gtk::Label::new(Some("Nowa warstwa"));
        inner.append(&cmd_icon(Cmd::NewLayer, 18));
        inner.append(&layer_label);
        layer.set_child(Some(&inner));
        layer.set_action_name(Some("win.add-layer"));
        describe(&layer, "Nowa warstwa nad bieżącą");
        left.append(&add);
        left.append(&layer);
        root.append(&left);
        root.append(&vline());

        let strip = hbox(8);
        let scroll = gtk::ScrolledWindow::builder()
            .vscrollbar_policy(gtk::PolicyType::Never)
            // Szerokość panelu wynika z okna, a nie z liczby kafelków.
            .propagate_natural_width(false)
            .min_content_width(90)
            .hexpand(true)
            .propagate_natural_height(true)
            .child(&strip)
            .css_classes(["strip"])
            .build();
        // Kafelki mają się przewijać, a nie ściskać, bo wtedy ucinałyby się nazwy.
        if let Some(v) = scroll.child().and_downcast::<gtk::Viewport>() {
            v.set_hscroll_policy(gtk::ScrollablePolicy::Natural);
        }
        root.append(&scroll);
        // Zwykłe kółko myszy ma przewijać poziomy pasek.
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        let adj = scroll.hadjustment();
        wheel.connect_scroll(move |c, _, dy| {
            let k = if c.unit() == gdk::ScrollUnit::Wheel { 60.0 } else { 1.0 };
            adj.set_value(adj.value() + dy * k);
            glib::Propagation::Stop
        });
        scroll.add_controller(wheel);
        root.append(&vline());

        let right = vbox(4);
        right.set_valign(gtk::Align::Center);
        // Całe wolne miejsce należy do kafelków, nie do suwaka.
        right.set_hexpand(false);
        let row = hbox(4);
        let name = gtk::Label::builder().label("Krycie").css_classes(["dim-label"]).margin_start(6).build();
        let opacity = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        opacity.set_hexpand(true);
        opacity.set_focus_on_click(false);
        opacity.add_css_class("short");
        describe(&opacity, "Krycie wybranego elementu lub warstwy");
        let opacity_label = gtk::Label::builder().xalign(1.0).width_chars(5).css_classes(["numeric"]).build();
        row.append(&name);
        row.append(&opacity);
        row.append(&opacity_label);
        right.append(&row);
        let bar = hbox(2);
        bar.set_homogeneous(true);
        for (cmd, tip, action) in [
            (Cmd::Left, "Bliżej spodu (Ctrl+[)", "win.node-down"),
            (Cmd::Right, "Bliżej wierzchu (Ctrl+])", "win.node-up"),
            (Cmd::Duplicate, "Powiel (Ctrl+D)", "win.node-duplicate"),
            (Cmd::Merge, "Scal z tym poniżej", "win.node-merge"),
            (Cmd::Trash, "Usuń", "win.node-delete"),
        ] {
            let b = cmd_button(cmd, tip, action);
            b.add_css_class("tool");
            bar.append(&b);
        }
        right.append(&bar);
        root.append(&right);

        Panel {
            root,
            strip,
            scroll,
            labels: [add_label, layer_label, name],
            opacity,
            opacity_label,
            layout: RefCell::default(),
            tiles: RefCell::default(),
            shown: Cell::new(None),
            whole_layer: Cell::new(false),
            picked: Cell::new(false),
            busy: Cell::new(false),
        }
    }

    /// Przewija pasek tak, by było widać podany kafelek.
    fn reveal(&self, n: Node) {
        let tiles = self.tiles.borrow();
        let Some(b) = tiles.iter().find(|t| t.node == n).and_then(|t| t.widget.compute_bounds(&self.strip)) else { return };
        let a = self.scroll.hadjustment();
        let (from, to) = (b.x() as f64 - 12.0, (b.x() + b.width()) as f64 + 12.0);
        if from < a.value() {
            a.set_value(from);
        } else if to > a.value() + a.page_size() {
            a.set_value(to - a.page_size());
        }
    }
}

/// Opis panelu od spodu obrazu: każda warstwa, a po niej jej elementy.
fn describe_doc(d: &Doc) -> Layout {
    let mut items = Vec::new();
    for l in &d.layers {
        let (node, name) = (Node::Layer(l.id), l.name.clone());
        items.push(Spec { node, name, visible: l.visible, locked: l.locked, dim: !l.visible });
        for e in &l.elements {
            let (node, name) = (Node::Element(e.id), e.name.clone());
            items.push(Spec { node, name, visible: e.visible, locked: false, dim: !e.visible || !l.visible });
        }
    }
    Layout { background: (d.background, d.show_background), items }
}

/// Miniatura elementu na szachownicy oznaczającej przezroczystość.
fn thumbnail(e: &Element) -> Option<gdk::Paintable> {
    let (w, h) = (THUMB.0 * 2, THUMB.1 * 2);
    let mut out = checkers(w, h);
    if !e.is_empty() {
        let k = ((w - 8) as f64 / e.bmp.w as f64).min((h - 8) as f64 / e.bmp.h as f64).min(4.0);
        let side = |v: i32| ((v as f64 * k).round() as i32).max(1);
        // Zgrubne pomniejszenie dużych zdjęć; dopiero potem dokładne.
        let rough = (1.0 / k / 3.0).floor() as i32;
        let small = if rough > 1 {
            e.bmp.scale((e.bmp.w / rough).max(1), (e.bmp.h / rough).max(1), false)
        } else {
            (*e.bmp).clone()
        };
        let s = small.scale(side(e.bmp.w), side(e.bmp.h), true);
        out.blit(&s, (w - s.w) / 2, (h - s.h) / 2, None, 100);
    }
    half_size(&out)
}

/// Obrazek o podwójnej gęstości, który w układzie zajmuje miejsce pojedynczej.
fn half_size(b: &Bitmap) -> Option<gdk::Paintable> {
    let (w, h) = (THUMB.0 as f32, THUMB.1 as f32);
    let s = gtk::Snapshot::new();
    s.append_texture(&to_texture(b), &gtk::graphene::Rect::new(0.0, 0.0, w, h));
    s.to_paintable(Some(&gtk::graphene::Size::new(w, h)))
}

fn checkers(w: i32, h: i32) -> Bitmap {
    let mut b = Bitmap::new(w, h, Rgb::WHITE.px());
    for y in 0..h {
        for x in 0..w {
            if (x / 8 + y / 8) % 2 == 1 {
                b.set(x, y, Rgb(0xE2, 0xE2, 0xE4).px());
            }
        }
    }
    b
}

impl Win {
    pub(super) fn connect_panel(self: &Rc<Self>) {
        // Gdy pasek zmieni szerokość, wybrany kafelek trzeba z powrotem przewinąć na widok.
        self.panel.scroll.hadjustment().connect_page_size_notify(clone!(
            #[weak(rename_to = win)]
            self,
            move |_| win.panel.shown.set(None)
        ));
        self.panel.opacity.connect_value_changed(clone!(
            #[weak(rename_to = win)]
            self,
            move |s| {
                if !win.panel.busy.get() {
                    let (n, v) = (win.selected_node(), s.value().round() as u8);
                    win.edit(|e| e.set_opacity(n, v));
                }
            }
        ));
    }

    /// To, na co działają przyciski panelu: element albo cała jego warstwa.
    pub fn selected_node(&self) -> Node {
        let ed = self.ed.borrow();
        if self.panel.whole_layer.get() { Node::Layer(ed.doc.layer().id) } else { ed.node() }
    }

    pub fn forget_layer_selection(&self) {
        self.panel.whole_layer.set(false);
        self.panel.picked.set(false);
    }

    fn pick(self: &Rc<Self>, n: Node) {
        self.panel.whole_layer.set(matches!(n, Node::Layer(_)));
        self.panel.picked.set(true);
        self.edit(|e| e.select(n));
        self.view.area.grab_focus();
    }

    /// Dopasowuje panel do dokumentu. Kafelki powstają od nowa tylko po zmianie układu.
    pub(super) fn sync_panel(self: &Rc<Self>) {
        let p = &self.panel;
        let node = self.selected_node();
        let ed = self.ed.borrow();
        let layout = describe_doc(&ed.doc);
        let rebuilt = p.layout.borrow().as_ref() != Some(&layout);
        if rebuilt {
            while let Some(c) = p.strip.first_child() {
                p.strip.remove(&c);
            }
            self.build_tiles(&layout);
            *p.layout.borrow_mut() = Some(layout);
        }
        for t in p.tiles.borrow().iter() {
            if let (Some((pic, rev)), Node::Element(id)) = (&t.thumb, t.node) {
                let e = ed.doc.find_element(id).map(|(l, e)| &ed.doc.layers[l].elements[e]);
                if let Some(e) = e.filter(|e| rev.replace(e.rev) != e.rev) {
                    pic.set_paintable(thumbnail(e).as_ref());
                }
            }
            if t.node == node {
                t.widget.add_css_class("selected");
            } else {
                t.widget.remove_css_class("selected");
            }
        }
        if p.shown.replace(Some(node)) != Some(node) || rebuilt {
            // Położenie kafelków jest znane dopiero po rozłożeniu okna.
            glib::timeout_add_local_once(
                std::time::Duration::from_millis(60),
                clone!(
                    #[weak(rename_to = win)]
                    self,
                    move || win.panel.reveal(node)
                ),
            );
        }
        let o = ed.opacity(node);
        p.busy.set(true);
        p.opacity.set_value(o as f64);
        p.opacity_label.set_text(&format!("{o}%"));
        p.busy.set(false);
    }

    fn build_tiles(self: &Rc<Self>, l: &Layout) {
        let p = &self.panel;
        let mut tiles = Vec::new();
        let mut row: Option<gtk::Box> = None;
        p.strip.append(&self.background_tile(l.background));
        for s in &l.items {
            let is_layer = matches!(s.node, Node::Layer(_));
            if is_layer {
                let group = vbox(4);
                group.add_css_class("group");
                // Wolne miejsce zostaje z prawej; warstwa ma tyle, ile zajmują jej kafelki.
                group.set_hexpand(false);
                let head = self.layer_head(s);
                group.append(&head);
                let line = hbox(3);
                group.append(&line);
                p.strip.append(&group);
                self.connect_tile(&head, s.node);
                tiles.push(Tile { node: s.node, widget: group.upcast(), thumb: None });
                row = Some(line);
            } else if let Some(line) = &row {
                let (tile, pic) = self.element_tile(s);
                line.append(&tile);
                self.connect_tile(&tile, s.node);
                tiles.push(Tile { node: s.node, widget: tile.upcast(), thumb: Some((pic, Cell::new(0))) });
            }
        }
        *p.tiles.borrow_mut() = tiles;
    }

    fn layer_head(self: &Rc<Self>, s: &Spec) -> gtk::Box {
        let head = hbox(0);
        head.add_css_class("group-head");
        let name = gtk::Label::builder().label(&s.name).xalign(0.0).hexpand(true).max_width_chars(16).build();
        name.set_ellipsize(pango::EllipsizeMode::End);
        // Krótka nazwa jest widoczna w całości, nawet gdy warstwa ma jeden element.
        name.set_width_chars((s.name.chars().count() as i32 + 1).min(13));
        name.set_tooltip_text(Some(&s.name));
        if s.dim {
            name.add_css_class("dim-label");
        }
        head.append(&name);
        let node = s.node;
        if let Node::Layer(id) = node {
            let tip = if s.locked { "Odblokuj warstwę" } else { "Zablokuj warstwę" };
            let lock = if s.locked { Cmd::Lock } else { Cmd::Unlock };
            let b = self.small_button(lock, tip, move |w| w.edit(|e| e.toggle_lock(id)));
            b.set_opacity(if s.locked { 1.0 } else { 0.45 });
            head.append(&b);
        }
        let (cmd, tip) = if s.visible { (Cmd::Eye, "Ukryj warstwę") } else { (Cmd::EyeOff, "Pokaż warstwę") };
        head.append(&self.small_button(cmd, tip, move |w| w.edit(|e| e.toggle_visible(node))));
        head
    }

    /// Kafelek z miniaturą, podpisem i okiem w rogu.
    fn tile(self: &Rc<Self>, pic: &impl IsA<gtk::Widget>, name: &str, shown: bool, dim: bool, eye: gtk::Button) -> gtk::Box {
        let tile = vbox(3);
        tile.add_css_class("tile");
        tile.set_valign(gtk::Align::End);
        pic.set_size_request(THUMB.0, THUMB.1);
        pic.set_halign(gtk::Align::Center);
        pic.set_overflow(gtk::Overflow::Hidden);
        pic.add_css_class("thumb");
        pic.set_opacity(if dim { 0.4 } else { 1.0 });
        eye.set_halign(gtk::Align::End);
        eye.set_valign(gtk::Align::Start);
        eye.add_css_class("eye");
        if !shown {
            eye.add_css_class("off");
        }
        let over = gtk::Overlay::builder().child(pic).build();
        over.add_overlay(&eye);
        tile.append(&over);
        let label = gtk::Label::builder().label(name).css_classes(["tile-name"]).build();
        label.set_ellipsize(pango::EllipsizeMode::End);
        label.set_max_width_chars(10);
        label.set_tooltip_text(Some(name));
        if dim {
            label.add_css_class("dim-label");
        }
        tile.append(&label);
        tile
    }

    fn element_tile(self: &Rc<Self>, s: &Spec) -> (gtk::Box, gtk::Picture) {
        let pic = gtk::Picture::builder().content_fit(gtk::ContentFit::Fill).can_shrink(true).build();
        let node = s.node;
        let (cmd, tip) = if s.visible { (Cmd::Eye, "Ukryj") } else { (Cmd::EyeOff, "Pokaż") };
        let eye = self.small_button(cmd, tip, move |w| w.edit(|e| e.toggle_visible(node)));
        (self.tile(&pic, &s.name, s.visible, s.dim, eye), pic)
    }

    fn background_tile(self: &Rc<Self>, (color, on): (Rgb, bool)) -> gtk::Box {
        let (w, h) = (THUMB.0 * 2, THUMB.1 * 2);
        let b = if on { Bitmap::new(w, h, color.px()) } else { checkers(w, h) };
        let pic = gtk::Picture::builder().content_fit(gtk::ContentFit::Fill).can_shrink(true).build();
        pic.set_paintable(half_size(&b).as_ref());
        let (cmd, tip) = if on { (Cmd::Eye, "Wyłącz tło: obraz będzie przezroczysty") } else { (Cmd::EyeOff, "Włącz tło") };
        let eye = self.small_button(cmd, tip, |w| w.edit(|e| e.toggle_background()));
        let tile = self.tile(&pic, if on { "Tło" } else { "Bez tła" }, on, false, eye);
        tile.add_css_class("paper");
        pic.set_tooltip_text(Some("Kliknij, aby wybrać tło: przezroczyste, białe lub kolorowe"));
        let click = gtk::GestureClick::new();
        click.connect_released(clone!(
            #[weak(rename_to = win)]
            self,
            move |g, _, x, y| {
                let at = gtk::graphene::Point::new(x as f32, y as f32);
                if let Some(p) = g.widget().and_then(|w| w.compute_point(&win.panel.root, &at)) {
                    win.popup_menu(&super::actions::background_menu(), p.x() as i32, p.y() as i32);
                }
            }
        ));
        pic.add_controller(click);
        self.connect_tile_drop(&tile, None);
        tile
    }

    fn small_button(self: &Rc<Self>, cmd: Cmd, tip: &str, run: impl Fn(&Rc<Win>) + 'static) -> gtk::Button {
        let b = gtk::Button::builder().child(&cmd_icon(cmd, 15)).css_classes(["flat", "small"]).build();
        b.set_valign(gtk::Align::Center);
        b.set_focus_on_click(false);
        describe(&b, tip);
        b.connect_clicked(clone!(
            #[weak(rename_to = win)]
            self,
            move |_| run(&win)
        ));
        b
    }

    /// Kliknięcie wybiera, dwuklik zmienia nazwę, prawy przycisk otwiera menu.
    fn connect_tile(self: &Rc<Self>, w: &gtk::Box, n: Node) {
        let click = gtk::GestureClick::new();
        click.connect_pressed(clone!(
            #[weak(rename_to = win)]
            self,
            move |g, times, x, y| {
                // Oko i kłódka działają same; ukrycie elementu nie ma go przy okazji wybierać.
                let under = g.widget().and_then(|w| w.pick(x, y, gtk::PickFlags::DEFAULT));
                if under.is_some_and(|u| u.is::<gtk::Button>() || u.ancestor(gtk::Button::static_type()).is_some()) {
                    return;
                }
                win.pick(n);
                if times == 2 {
                    win.rename_node();
                }
            }
        ));
        w.add_controller(click);
        let menu = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
        menu.connect_pressed(clone!(
            #[weak(rename_to = win)]
            self,
            move |g, _, x, y| {
                let at = g.widget().and_then(|w| w.compute_point(&win.panel.root, &gtk::graphene::Point::new(x as f32, y as f32)));
                // Wybranie kafelka może przebudować pasek, dlatego położenie liczone jest wcześniej.
                win.pick(n);
                if let Some(p) = at {
                    win.node_menu(p.x() as i32, p.y() as i32);
                }
            }
        ));
        w.add_controller(menu);
        self.connect_drag(w, n);
        self.connect_tile_drop(w, Some(n));
    }

    // ---- Przeciąganie kafelków ------------------------------------------------

    fn connect_drag(&self, w: &gtk::Box, n: Node) {
        let text = match n {
            Node::Layer(id) => format!("malarz-warstwa:{id}"),
            Node::Element(id) => format!("malarz-element:{id}"),
        };
        let drag = gtk::DragSource::builder().actions(gdk::DragAction::MOVE).build();
        drag.set_content(Some(&gdk::ContentProvider::for_value(&text.to_value())));
        drag.connect_drag_begin(clone!(
            #[weak]
            w,
            move |d, _| d.set_icon(Some(&gtk::WidgetPaintable::new(Some(&w))), 20, 20)
        ));
        w.add_controller(drag);
    }

    fn connect_tile_drop(self: &Rc<Self>, w: &gtk::Box, onto: Option<Node>) {
        let drop = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
        // Kreska pokazuje, po której stronie kafelka wyląduje element.
        drop.connect_motion(clone!(
            #[weak]
            w,
            #[upgrade_or]
            gdk::DragAction::empty(),
            move |_, x, _| {
                let after = x > w.width() as f64 / 2.0 || onto.is_none();
                w.remove_css_class(if after { "drop-before" } else { "drop-after" });
                w.add_css_class(if after { "drop-after" } else { "drop-before" });
                gdk::DragAction::MOVE
            }
        ));
        let clear = |w: &gtk::Box| {
            w.remove_css_class("drop-before");
            w.remove_css_class("drop-after");
        };
        drop.connect_leave(clone!(
            #[weak]
            w,
            move |_| clear(&w)
        ));
        drop.connect_drop(clone!(
            #[weak(rename_to = win)]
            self,
            #[weak]
            w,
            #[upgrade_or]
            false,
            move |_, v, x, _| {
                clear(&w);
                let Ok(text) = v.get::<String>() else { return false };
                let Some((kind, id)) = text.split_once(':') else { return false };
                let Ok(id) = id.parse::<u64>() else { return false };
                let after = x > w.width() as f64 / 2.0;
                match kind {
                    "malarz-element" => win.drop_element(id, onto, after),
                    "malarz-warstwa" => win.drop_layer(id, onto, after),
                    _ => return false,
                }
                true
            }
        ));
        w.add_controller(drop);
    }

    fn drop_element(self: &Rc<Self>, id: u64, onto: Option<Node>, after: bool) {
        let place = {
            let d = &self.ed.borrow().doc;
            let from = d.find_element(id);
            match onto {
                // Na nagłówek warstwy: na jej wierzch. Na tło: na sam spód obrazu.
                Some(Node::Layer(l)) => Some((l, usize::MAX)),
                None => Some((d.layers[0].id, 0)),
                Some(Node::Element(t)) if t == id => None,
                Some(Node::Element(t)) => d.find_element(t).map(|(l, e)| {
                    let at = if after { e + 1 } else { e };
                    // Wyjęcie elementu z tej samej warstwy przesuwa dalsze o jeden.
                    let shift = from.is_some_and(|(fl, fe)| fl == l && fe < at);
                    (d.layers[l].id, at - shift as usize)
                }),
            }
        };
        if let Some((layer, at)) = place {
            self.forget_layer_selection();
            self.edit(|e| e.move_element(id, layer, at));
        }
    }

    fn drop_layer(self: &Rc<Self>, id: u64, onto: Option<Node>, after: bool) {
        let at = {
            let d = &self.ed.borrow().doc;
            let target = match onto {
                Some(Node::Layer(l)) => d.find_layer(l),
                Some(Node::Element(e)) => d.find_element(e).map(|(l, _)| l),
                None => Some(0),
            };
            let (Some(from), Some(t)) = (d.find_layer(id), target) else { return };
            if t == from {
                return;
            }
            let at = if after && onto.is_some() { t + 1 } else { t };
            at - (from < at) as usize
        };
        self.edit(|e| e.move_layer(id, at));
    }

    // ---- Polecenia -------------------------------------------------------------

    fn node_menu(self: &Rc<Self>, x: i32, y: i32) {
        let item = |m: &gio::Menu, label: &str, action: &str| m.append(Some(label), Some(action));
        let (menu, a, b, c) = (gio::Menu::new(), gio::Menu::new(), gio::Menu::new(), gio::Menu::new());
        item(&a, "Zmień nazwę… (F2)", "win.node-rename");
        item(&a, "Powiel", "win.node-duplicate");
        item(&b, "Bliżej wierzchu", "win.node-up");
        item(&b, "Bliżej spodu", "win.node-down");
        item(&b, "Scal z tym poniżej", "win.node-merge");
        if let Node::Element(_) = self.selected_node() {
            let to = gio::Menu::new();
            let ed = self.ed.borrow();
            for l in ed.doc.layers.iter().filter(|l| l.id != ed.doc.layer().id) {
                let it = gio::MenuItem::new(Some(&l.name.replace('_', "__")), None);
                it.set_action_and_target_value(Some("win.move-to-layer"), Some(&l.id.to_variant()));
                to.append_item(&it);
            }
            if to.n_items() > 0 {
                b.append_submenu(Some("Przenieś na warstwę"), &to);
            }
        }
        item(&c, "Usuń", "win.node-delete");
        for s in [&a, &b, &c] {
            menu.append_section(None, s);
        }
        self.popup_menu(&menu, x, y);
    }

    fn popup_menu(&self, menu: &gio::Menu, x: i32, y: i32) {
        // Za każdym razem nowe okienko: to samo z podmienionym menu zachowuje stary rozmiar.
        let popup = gtk::PopoverMenu::from_model(Some(menu));
        popup.set_parent(&self.panel.root);
        popup.set_position(gtk::PositionType::Top);
        popup.set_pointing_to(Some(&gdk::Rectangle::new(x, y, 1, 1)));
        let area = self.view.area.clone();
        popup.connect_closed(move |p| {
            // Dopiero po obsłużeniu kliknięcia, bo wybrana akcja szuka okna przez rodzica.
            let (p, area) = (p.clone(), area.clone());
            glib::idle_add_local_once(move || {
                p.unparent();
                area.grab_focus();
            });
        });
        popup.popup();
    }

    pub fn delete_node(self: &Rc<Self>) {
        let n = self.selected_node();
        let gone = self.ed.borrow_mut().delete_node(n);
        self.refresh();
        if let Some(name) = gone {
            let t = adw::Toast::builder().title(format!("Usunięto „{name}”")).timeout(5).use_markup(false).build();
            t.set_button_label(Some("Cofnij"));
            t.set_action_name(Some("win.undo"));
            self.toast(t);
        }
    }

    pub fn rename_node(self: &Rc<Self>) {
        let n = self.selected_node();
        let Some(old) = self.ed.borrow().name_of(n) else { return };
        let title = if matches!(n, Node::Layer(_)) { "Nazwa warstwy" } else { "Nazwa elementu" };
        let d = adw::AlertDialog::new(Some(title), None);
        let entry = gtk::Entry::builder().text(&old).activates_default(true).build();
        d.set_extra_child(Some(&entry));
        d.add_responses(&[("cancel", "Anuluj"), ("ok", "Zmień")]);
        d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
        d.set_default_response(Some("ok"));
        d.set_close_response("cancel");
        d.connect_response(
            Some("ok"),
            clone!(
                #[weak(rename_to = win)]
                self,
                #[weak]
                entry,
                move |_, _| {
                    let name = entry.text().trim().to_string();
                    if !name.is_empty() && name != old {
                        win.edit(|e| e.rename(n, &name));
                    }
                }
            ),
        );
        self.show_dialog(&d);
        entry.grab_focus();
    }
}
