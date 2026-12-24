//! Mysz, tablet, klawiatura i upuszczanie plików.

use super::Win;
use crate::editor::Ptr;
use crate::text::Move;
use crate::tools::Tool;
use gtk::glib::clone;
use adw::prelude::*;
use gtk::{gdk, glib};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Co robi bieżące przeciągnięcie po widoku.
#[derive(Clone, Copy, PartialEq)]
enum Grab {
    None,
    Edit { right: bool, double: bool },
    /// Przesuwanie widoku środkowym przyciskiem; pamięta początkowe przewinięcie.
    Pan(f64, f64),
}

impl Win {
    fn ptr(&self, x: f64, y: f64, m: gdk::ModifierType, right: bool, double: bool) -> Ptr {
        let (x, y) = self.view.pointer_to_image(x, y);
        Ptr {
            x,
            y,
            right,
            double,
            shift: m.contains(gdk::ModifierType::SHIFT_MASK),
            ctrl: m.contains(gdk::ModifierType::CONTROL_MASK),
            zoom: self.view.zoom(),
        }
    }

    fn update_cursor(&self) {
        let Some((x, y)) = self.view.pointer.get() else { return };
        let p = self.ptr(x, y, gdk::ModifierType::empty(), false, false);
        self.view.area.set_cursor_from_name(Some(self.ed.borrow().cursor(&p)));
    }

    pub(super) fn connect_input(self: &Rc<Self>) {
        let area = &self.view.area;
        area.set_draw_func(clone!(
            #[weak(rename_to = win)]
            self,
            move |_, cr, w, h| win.view.paint(&mut win.ed.borrow_mut(), cr, w, h)
        ));
        self.view.hruler.set_draw_func(clone!(
            #[weak(rename_to = win)]
            self,
            move |_, cr, w, h| win.view.paint_ruler(cr, w, h, true)
        ));
        self.view.vruler.set_draw_func(clone!(
            #[weak(rename_to = win)]
            self,
            move |_, cr, w, h| win.view.paint_ruler(cr, w, h, false)
        ));
        area.connect_resize(clone!(
            #[weak(rename_to = win)]
            self,
            move |_, _, _| {
                // Zmiana widoczności pasków w trakcie rozkładania okna jest niedozwolona.
                glib::idle_add_local_once(move || {
                    win.view.resized();
                    win.refresh();
                });
            }
        ));
        for a in [&self.view.hadj, &self.view.vadj] {
            a.connect_value_changed(clone!(
                #[weak(rename_to = win)]
                self,
                move |_| win.view.redraw()
            ));
        }
        self.connect_pointer();
        self.connect_scroll();
        self.connect_keys();
        self.connect_drop();
    }

    fn connect_pointer(self: &Rc<Self>) {
        let motion = gtk::EventControllerMotion::new();
        let moved = clone!(
            #[weak(rename_to = win)]
            self,
            move |_: &gtk::EventControllerMotion, x: f64, y: f64| {
                win.view.pointer.set(Some((x, y)));
                if win.ed.borrow().tool() == Tool::Move && !win.ed.borrow().is_dragging() {
                    // Samo najechanie podświetla element, który dałoby się chwycić.
                    let p = win.ptr(x, y, gdk::ModifierType::empty(), false, false);
                    win.ed.borrow_mut().motion(p);
                }
                win.update_cursor();
                win.refresh_pointer();
            }
        );
        motion.connect_enter(moved.clone());
        motion.connect_motion(moved);
        motion.connect_leave(clone!(
            #[weak(rename_to = win)]
            self,
            move |_| {
                win.view.pointer.set(None);
                win.refresh_pointer();
            }
        ));
        self.view.area.add_controller(motion);

        let grab = Rc::new(Cell::new(Grab::None));
        let last_click = Cell::new((Instant::now() - Duration::from_secs(9), 0.0, 0.0));
        let drag = gtk::GestureDrag::builder().button(0).build();
        drag.connect_drag_begin(clone!(
            #[weak(rename_to = win)]
            self,
            #[strong]
            grab,
            move |g, x, y| {
                win.view.area.grab_focus();
                win.view.pointer.set(Some((x, y)));
                let right = match g.current_button() {
                    gdk::BUTTON_MIDDLE => {
                        grab.set(Grab::Pan(win.view.hadj.value(), win.view.vadj.value()));
                        win.view.area.set_cursor_from_name(Some("grabbing"));
                        return;
                    }
                    b => b == gdk::BUTTON_SECONDARY,
                };
                let tool = win.ed.borrow().tool();
                if tool == Tool::Zoom {
                    win.set_zoom(win.view.step(!right), Some((x, y)));
                    return;
                }
                if right && tool.is_selection() {
                    win.popup.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                    win.popup.popup();
                    return;
                }
                let (t, lx, ly) = last_click.get();
                let double = !right
                    && t.elapsed() < Duration::from_millis(400)
                    && (x - lx).abs() < 5.0
                    && (y - ly).abs() < 5.0;
                last_click.set((Instant::now(), x, y));
                grab.set(Grab::Edit { right, double });
                let p = win.ptr(x, y, g.current_event_state(), right, double);
                // Praca na obrazie dotyczy elementu, nawet jeśli wcześniej wybrano całą warstwę.
                win.forget_layer_selection();
                win.ed.borrow_mut().press(p);
                if win.ed.borrow().is_spraying() {
                    win.start_spray();
                }
                win.refresh();
                win.update_cursor();
            }
        ));
        drag.connect_drag_update(clone!(
            #[weak(rename_to = win)]
            self,
            #[strong]
            grab,
            move |g, dx, dy| {
                let Some((sx, sy)) = g.start_point() else { return };
                match grab.get() {
                    Grab::None => {}
                    Grab::Pan(h, v) => {
                        win.view.hadj.set_value(h - dx);
                        win.view.vadj.set_value(v - dy);
                    }
                    Grab::Edit { right, double } => {
                        let (x, y) = (sx + dx, sy + dy);
                        let state = g.current_event_state();
                        let mut ed = win.ed.borrow_mut();
                        if ed.is_freehand() {
                            // GTK scala ruchy w jeden na klatkę; pośrednie punkty wygładzają łuki.
                            for (ox, oy) in skipped_points(g) {
                                ed.motion(win.ptr(x + ox, y + oy, state, right, double));
                            }
                        }
                        ed.motion(win.ptr(x, y, state, right, double));
                        drop(ed);
                        win.view.pointer.set(Some((x, y)));
                        win.refresh_pointer();
                    }
                }
            }
        ));
        drag.connect_drag_end(clone!(
            #[weak(rename_to = win)]
            self,
            #[strong]
            grab,
            move |g, dx, dy| {
                if let (Grab::Edit { right, double }, Some((sx, sy))) = (grab.get(), g.start_point()) {
                    let p = win.ptr(sx + dx, sy + dy, g.current_event_state(), right, double);
                    win.ed.borrow_mut().release(p);
                    win.refresh();
                }
                grab.set(Grab::None);
                win.update_cursor();
            }
        ));
        drag.connect_cancel(clone!(
            #[weak(rename_to = win)]
            self,
            move |_, _| {
                if grab.replace(Grab::None) != Grab::None && win.ed.borrow().is_dragging() {
                    win.ed.borrow_mut().cancel();
                    win.refresh();
                }
            }
        ));
        self.view.area.add_controller(drag);
    }

    fn start_spray(self: &Rc<Self>) {
        glib::timeout_add_local(
            Duration::from_millis(16),
            clone!(
                #[weak(rename_to = win)]
                self,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    if !win.ed.borrow().is_spraying() {
                        return glib::ControlFlow::Break;
                    }
                    win.ed.borrow_mut().tick();
                    win.view.area.queue_draw();
                    glib::ControlFlow::Continue
                }
            ),
        );
    }

    fn connect_scroll(self: &Rc<Self>) {
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        scroll.connect_scroll(clone!(
            #[weak(rename_to = win)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |c, mut dx, mut dy| {
                let state = c.current_event_state();
                let wheel = c.unit() == gdk::ScrollUnit::Wheel;
                if state.contains(gdk::ModifierType::CONTROL_MASK) {
                    let z = match (wheel, dy) {
                        (_, 0.0) => return glib::Propagation::Stop,
                        // Kółko skacze po równych stopniach, gładzik powiększa płynnie.
                        (true, _) => win.view.step(dy < 0.0),
                        (false, _) => win.view.zoom() * (-dy * 0.01).exp(),
                    };
                    win.set_zoom(z, win.view.pointer.get());
                    return glib::Propagation::Stop;
                }
                if state.contains(gdk::ModifierType::SHIFT_MASK) && dx == 0.0 {
                    (dx, dy) = (dy, 0.0);
                }
                let k = if wheel { 60.0 } else { 1.0 };
                win.view.hadj.set_value(win.view.hadj.value() + dx * k);
                win.view.vadj.set_value(win.view.vadj.value() + dy * k);
                win.refresh_pointer();
                glib::Propagation::Stop
            }
        ));
        self.view.area.add_controller(scroll);

        // Szczypanie na gładziku lub ekranie dotykowym.
        let pinch = gtk::GestureZoom::new();
        let start = Rc::new(Cell::new(1.0));
        pinch.connect_begin(clone!(
            #[weak(rename_to = win)]
            self,
            #[strong]
            start,
            move |_, _| {
                start.set(win.view.zoom());
                // Drugi palec oznacza powiększanie, a nie rysowanie.
                if win.ed.borrow().is_dragging() {
                    win.ed.borrow_mut().cancel();
                }
            }
        ));
        pinch.connect_scale_changed(clone!(
            #[weak(rename_to = win)]
            self,
            move |g, k| win.set_zoom(start.get() * k, g.bounding_box_center())
        ));
        self.view.area.add_controller(pinch);
    }

    // ---- Klawiatura ----------------------------------------------------------

    fn connect_keys(self: &Rc<Self>) {
        self.im.set_client_widget(Some(&self.view.area));
        self.im.connect_commit(clone!(
            #[weak(rename_to = win)]
            self,
            move |_, s| win.type_text(s)
        ));
        self.im.connect_preedit_changed(clone!(
            #[weak(rename_to = win)]
            self,
            move |im| {
                let s = im.preedit_string().0.to_string();
                win.ed.borrow_mut().edit_text(|t, _| t.preedit = s);
                win.view.redraw();
            }
        ));
        self.keys.connect_key_pressed(clone!(
            #[weak(rename_to = win)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, state| win.key(key, state)
        ));
        self.view.area.add_controller(self.keys.clone());
        // Gdy fokus ma np. lista pędzli, skróty narzędzi mają nadal działać.
        let rest = gtk::EventControllerKey::new();
        rest.connect_key_pressed(clone!(
            #[weak(rename_to = win)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, state| {
                let res = win.key(key, state);
                if res == glib::Propagation::Stop {
                    win.view.area.grab_focus();
                }
                res
            }
        ));
        self.window.add_controller(rest);
    }

    /// Włącza lub wyłącza metodę wprowadzania i mruganie kursora.
    pub(super) fn set_typing(&self, on: bool) {
        if !on {
            self.im.focus_out();
            self.im.reset();
            self.keys.set_im_context(None::<&gtk::IMMulticontext>);
            return;
        }
        self.keys.set_im_context(Some(&self.im));
        self.im.focus_in();
        self.view.caret_on.set(true);
        let Some(win) = self.me() else { return };
        glib::timeout_add_local(
            Duration::from_millis(530),
            clone!(
                #[weak]
                win,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    if !win.typing.get() {
                        return glib::ControlFlow::Break;
                    }
                    win.view.caret_on.set(!win.view.caret_on.get());
                    win.view.area.queue_draw();
                    glib::ControlFlow::Continue
                }
            ),
        );
    }

    pub(super) fn type_text(self: &Rc<Self>, s: &str) {
        self.ed.borrow_mut().edit_text(|t, _| {
            t.preedit.clear();
            t.insert(s);
        });
        self.view.caret_on.set(true);
        self.refresh();
    }

    fn key(self: &Rc<Self>, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
        let alt = state.contains(gdk::ModifierType::ALT_MASK);
        if key == gdk::Key::Escape {
            if self.ed.borrow_mut().cancel() {
                self.refresh();
            } else if self.window.is_fullscreen() {
                self.window.unfullscreen();
            }
            return glib::Propagation::Stop;
        }
        if alt {
            return glib::Propagation::Proceed;
        }
        let done = if self.ed.borrow().is_typing() {
            self.text_key(key, ctrl, shift)
        } else if !ctrl {
            self.tool_key(key, shift)
        } else {
            false
        };
        if done {
            self.refresh();
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    }

    fn text_key(self: &Rc<Self>, key: gdk::Key, ctrl: bool, shift: bool) -> bool {
        let mv = match key {
            gdk::Key::Left | gdk::Key::KP_Left if ctrl => Move::WordLeft,
            gdk::Key::Right | gdk::Key::KP_Right if ctrl => Move::WordRight,
            gdk::Key::Left | gdk::Key::KP_Left => Move::Left,
            gdk::Key::Right | gdk::Key::KP_Right => Move::Right,
            gdk::Key::Up | gdk::Key::KP_Up => Move::Up,
            gdk::Key::Down | gdk::Key::KP_Down => Move::Down,
            gdk::Key::Home | gdk::Key::KP_Home if ctrl => Move::Start,
            gdk::Key::End | gdk::Key::KP_End if ctrl => Move::End,
            gdk::Key::Home | gdk::Key::KP_Home => Move::LineStart,
            gdk::Key::End | gdk::Key::KP_End => Move::LineEnd,
            gdk::Key::BackSpace | gdk::Key::Delete | gdk::Key::KP_Delete => {
                let m = match (key == gdk::Key::BackSpace, ctrl) {
                    (true, true) => Move::WordLeft,
                    (true, false) => Move::Left,
                    (false, true) => Move::WordRight,
                    (false, false) => Move::Right,
                };
                self.ed.borrow_mut().edit_text(|t, s| t.delete(m, s));
                return true;
            }
            gdk::Key::Return | gdk::Key::KP_Enter => {
                if ctrl {
                    self.ed.borrow_mut().commit();
                } else {
                    self.type_text("\n");
                }
                return true;
            }
            _ => return false,
        };
        self.ed.borrow_mut().edit_text(|t, s| t.move_cursor(mv, shift, s));
        self.view.caret_on.set(true);
        true
    }

    fn tool_key(self: &Rc<Self>, key: gdk::Key, shift: bool) -> bool {
        let d = if shift { 10 } else { 1 };
        let delete = matches!(key, gdk::Key::Delete | gdk::Key::KP_Delete | gdk::Key::BackSpace);
        if delete && self.panel.picked.get() {
            self.delete_node();
            return true;
        }
        if delete && self.ed.borrow().tool() == Tool::Move {
            self.forget_layer_selection();
            self.delete_node();
            return true;
        }
        if key == gdk::Key::F2 {
            self.rename_node();
            return true;
        }
        if matches!(key, gdk::Key::n | gdk::Key::N) {
            self.forget_layer_selection();
            self.ed.borrow_mut().add_element();
            return true;
        }
        let mut ed = self.ed.borrow_mut();
        match key {
            gdk::Key::Left | gdk::Key::KP_Left => ed.nudge(-d, 0),
            gdk::Key::Right | gdk::Key::KP_Right => ed.nudge(d, 0),
            gdk::Key::Up | gdk::Key::KP_Up => ed.nudge(0, -d),
            gdk::Key::Down | gdk::Key::KP_Down => ed.nudge(0, d),
            gdk::Key::Delete | gdk::Key::KP_Delete | gdk::Key::BackSpace => {
                if ed.has_selection() {
                    ed.delete_selection();
                    true
                } else {
                    // Delete usuwa też niezatwierdzony kształt.
                    matches!(ed.float_rect(), Some(_)) && ed.cancel()
                }
            }
            gdk::Key::Return | gdk::Key::KP_Enter => {
                ed.commit();
                true
            }
            gdk::Key::bracketleft | gdk::Key::bracketright => {
                let up = key == gdk::Key::bracketright;
                if let Some((v, lo, hi)) = ed.size() {
                    let step = (*v / 10).max(1);
                    *v = (if up { *v + step } else { *v - step }).clamp(lo, hi);
                }
                true
            }
            _ => match key.to_lower().to_unicode() {
                Some('x') => {
                    ed.swap_colors();
                    true
                }
                Some(c) => match Tool::from_key(c) {
                    Some(t) => {
                        ed.set_tool(t);
                        true
                    }
                    None => false,
                },
                None => false,
            },
        }
    }

    fn connect_drop(self: &Rc<Self>) {
        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        drop.connect_drop(clone!(
            #[weak(rename_to = win)]
            self,
            #[upgrade_or]
            false,
            move |_, value, _, _| {
                let Ok(list) = value.get::<gdk::FileList>() else { return false };
                let Some(path) = list.files().first().and_then(|f| f.path()) else { return false };
                glib::spawn_future_local(async move {
                    if win.confirm_discard().await {
                        win.load_path(&path);
                    }
                });
                true
            }
        ));
        self.view.area.add_controller(drop);
    }
}

/// Przesunięcia pominiętych punktów względem bieżącego położenia wskaźnika.
fn skipped_points(g: &gtk::GestureDrag) -> Vec<(f64, f64)> {
    let Some(ev) = g.current_event() else { return Vec::new() };
    let Some((x, y)) = ev.position() else { return Vec::new() };
    let mut out = Vec::new();
    for tc in ev.history() {
        let need = gdk::AxisFlags::X | gdk::AxisFlags::Y;
        if tc.flags().contains(need) {
            let a = tc.axes();
            out.push((a[gdk::ffi::GDK_AXIS_X as usize] - x, a[gdk::ffi::GDK_AXIS_Y as usize] - y));
        }
    }
    out
}
