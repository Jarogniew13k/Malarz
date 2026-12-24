//! Operacje na warstwach i elementach: dodawanie, kolejność, scalanie, krycie.

use super::Editor;
use crate::bitmap::{Rect, Rgb};
use crate::doc::{Doc, Element, Layer, Node, fresh};
use crate::history::Tag;
use crate::tools::Tool;

impl Editor {
    pub fn node(&self) -> Node {
        self.doc.element().map_or(Node::Layer(self.doc.layer().id), |e| Node::Element(e.id))
    }

    /// Wybiera warstwę lub element, na którym ma się rysować.
    pub fn select(&mut self, n: Node) {
        let (l, e) = match n {
            Node::Layer(id) => match self.doc.find_layer(id) {
                Some(l) => (l, self.doc.layers[l].current),
                None => return,
            },
            Node::Element(id) => match self.doc.find_element(id) {
                Some(at) => at,
                None => return,
            },
        };
        if (l, e) != (self.doc.active, self.doc.layer().current) {
            self.commit();
            self.doc.select(l, e);
        }
    }

    /// Zaczyna nowy element; pusty, który już czeka, wystarczy.
    pub fn add_element(&mut self) {
        self.commit();
        self.unblock_layer();
        if self.tool == Tool::Move {
            let t = if matches!(self.prev_tool, Tool::Move | Tool::Select | Tool::Lasso) { Tool::Brush } else { self.prev_tool };
            self.set_tool(t);
        }
        if let Some(e) = self.doc.element().filter(|e| e.is_empty() && e.visible) {
            let msg = format!("„{}” jest pusty i czeka na rysunek.", e.name);
            self.say(msg);
            return;
        }
        let name = self.doc.free_name("Element");
        self.edit(|d| d.insert(Element::new(name)));
    }

    pub fn add_layer(&mut self) {
        let (name, inner) = (self.doc.free_name("Warstwa"), self.doc.free_name("Element"));
        self.edit(|d| {
            let mut l = Layer::new(name);
            l.elements.push(Element::new(inner));
            d.layers.insert(d.active + 1, l);
            d.active += 1;
        });
    }

    fn locked(&mut self, layer: usize) -> bool {
        let l = &self.doc.layers[layer];
        if l.locked {
            let msg = format!("„{}” jest zablokowana.", l.name);
            self.say(msg);
        }
        self.doc.layers[layer].locked
    }

    pub fn name_of(&self, n: Node) -> Option<String> {
        match n {
            Node::Layer(id) => self.doc.find_layer(id).map(|l| self.doc.layers[l].name.clone()),
            Node::Element(id) => self.doc.find_element(id).map(|(l, e)| self.doc.layers[l].elements[e].name.clone()),
        }
    }

    /// Usuwa warstwę lub element. Zwraca nazwę usuniętego.
    pub fn delete_node(&mut self, n: Node) -> Option<String> {
        self.commit();
        let name = self.name_of(n)?;
        match n {
            Node::Layer(id) => {
                let i = self.doc.find_layer(id)?;
                if self.doc.layers.len() == 1 {
                    self.say("Obraz musi mieć przynajmniej jedną warstwę.");
                    return None;
                }
                if self.locked(i) {
                    return None;
                }
                self.edit(|d| {
                    d.layers.remove(i);
                    d.active = if d.active > i || d.active == d.layers.len() { d.active - 1 } else { d.active };
                });
            }
            Node::Element(id) => {
                let (l, e) = self.doc.find_element(id)?;
                if self.locked(l) {
                    return None;
                }
                self.edit(|d| {
                    let l = &mut d.layers[l];
                    l.elements.remove(e);
                    if l.current > e || l.current == l.elements.len() {
                        l.current = l.current.saturating_sub(1);
                    }
                });
            }
        }
        Some(name)
    }

    pub fn duplicate_node(&mut self, n: Node) {
        self.select(n);
        self.edit(|d| match n {
            Node::Element(_) => {
                duplicate_current(d);
                // Przesunięcie pokazuje, że kopia naprawdę powstała.
                if let Some(e) = d.element_mut().filter(|e| !e.is_empty()) {
                    (e.x, e.y) = (e.x + 12, e.y + 12);
                }
            }
            Node::Layer(_) => {
                let mut l = d.layer().clone();
                l.id = fresh();
                l.name = copy_name(&l.name);
                l.elements.iter_mut().for_each(|e| e.id = fresh());
                d.layers.insert(d.active + 1, l);
                d.active += 1;
            }
        });
    }

    /// Przesuwa o jedno miejsce w górę lub w dół; element przechodzi też między warstwami.
    pub fn step_node(&mut self, n: Node, up: bool) {
        match n {
            Node::Layer(id) => {
                let Some(i) = self.doc.find_layer(id) else { return };
                let to = if up { i + 1 } else { i.wrapping_sub(1) };
                if to < self.doc.layers.len() {
                    self.move_layer(id, to);
                }
            }
            Node::Element(id) => {
                let Some((l, e)) = self.doc.find_element(id) else { return };
                let last = self.doc.layers[l].elements.len() - 1;
                let (tl, te) = match (up, e) {
                    (true, e) if e < last => (l, e + 1),
                    (true, _) => (l + 1, 0),
                    (false, 0) => (l.wrapping_sub(1), usize::MAX),
                    (false, e) => (l, e - 1),
                };
                if let Some(layer) = self.doc.layers.get(tl).map(|l| l.id) {
                    self.move_element(id, layer, te);
                }
            }
        }
    }

    /// Przenosi element na miejsce `at` podanej warstwy (liczone po jego wyjęciu).
    pub fn move_element(&mut self, id: u64, layer: u64, at: usize) {
        let (Some((fl, fe)), Some(tl)) = (self.doc.find_element(id), self.doc.find_layer(layer)) else { return };
        if self.locked(fl) || self.locked(tl) {
            return;
        }
        self.edit(|d| {
            let e = d.layers[fl].elements.remove(fe);
            let left = &mut d.layers[fl];
            left.current = left.current.min(left.elements.len().saturating_sub(1));
            let list = &mut d.layers[tl].elements;
            let at = at.min(list.len());
            list.insert(at, e);
            d.select(tl, at);
        });
    }

    pub fn move_layer(&mut self, id: u64, at: usize) {
        let Some(i) = self.doc.find_layer(id) else { return };
        self.edit(|d| {
            let l = d.layers.remove(i);
            let at = at.min(d.layers.len());
            d.layers.insert(at, l);
            d.active = at;
        });
    }

    /// Scala element z tym poniżej albo warstwę z warstwą poniżej.
    pub fn merge_down(&mut self, n: Node) {
        self.commit();
        match n {
            Node::Element(id) => {
                let Some((l, e)) = self.doc.find_element(id) else { return };
                if self.locked(l) {
                    return;
                }
                if e == 0 {
                    self.say("Na tej warstwie nie ma niżej żadnego elementu.");
                    return;
                }
                self.edit(|d| {
                    let list = &mut d.layers[l].elements;
                    let merged = Doc::merged(&list[e - 1..=e], list[e - 1].name.clone(), 100);
                    list.splice(e - 1..=e, [merged]);
                    d.select(l, e - 1);
                });
            }
            Node::Layer(id) => {
                let Some(i) = self.doc.find_layer(id) else { return };
                if i == 0 {
                    self.say("To jest najniższa warstwa.");
                    return;
                }
                if self.locked(i) || self.locked(i - 1) {
                    return;
                }
                let pair = [&self.doc.layers[i - 1], &self.doc.layers[i]];
                if pair.iter().any(|l| !l.visible) {
                    self.say("Ukrytej warstwy nie da się scalić. Najpierw ją pokaż.");
                    return;
                }
                // Elementy pozostają osobne, o ile obie warstwy są w pełni kryjące.
                let solid = pair.iter().all(|l| l.opacity == 100);
                self.edit(|d| {
                    let top = d.layers.remove(i);
                    let below = &mut d.layers[i - 1];
                    if solid {
                        below.elements.extend(top.elements);
                    } else {
                        let flat = |l: &Layer| Doc::merged(&l.elements, l.name.clone(), l.opacity);
                        below.elements = vec![flat(below), flat(&top)];
                        below.opacity = 100;
                    }
                    below.elements.retain(|e| !e.is_empty());
                    let last = below.elements.len().saturating_sub(1);
                    d.select(i - 1, last);
                });
            }
        }
    }

    /// Zastępuje wszystkie warstwy jednym elementem.
    pub fn merge_all(&mut self) {
        self.commit();
        self.edit(|d| {
            let layers: Vec<Element> = d
                .layers
                .iter()
                .filter(|l| l.visible)
                .map(|l| Doc::merged(&l.elements, String::new(), l.opacity))
                .collect();
            let mut l = Layer::new("Warstwa 1".into());
            l.elements.push(Doc::merged(&layers, "Scalony obraz".into(), 100));
            d.layers = vec![l];
            d.active = 0;
        });
    }

    fn tweak(&mut self, n: Node, tag: Option<Tag>, f: impl FnOnce(&mut String, &mut bool, &mut u8)) {
        self.edit_as(tag, |d| match n {
            Node::Layer(id) => {
                if let Some(i) = d.find_layer(id) {
                    let l = &mut d.layers[i];
                    f(&mut l.name, &mut l.visible, &mut l.opacity);
                }
            }
            Node::Element(id) => {
                if let Some((l, e)) = d.find_element(id) {
                    let e = &mut d.layers[l].elements[e];
                    let old = e.name.clone();
                    f(&mut e.name, &mut e.visible, &mut e.opacity);
                    e.auto_name &= e.name == old;
                }
            }
        });
    }

    pub fn rename(&mut self, n: Node, name: &str) {
        self.tweak(n, None, |old, _, _| *old = name.into());
    }

    pub fn toggle_visible(&mut self, n: Node) {
        self.tweak(n, None, |_, v, _| *v = !*v);
    }

    pub fn set_opacity(&mut self, n: Node, o: u8) {
        let (Node::Layer(id) | Node::Element(id)) = n;
        self.tweak(n, Some(("krycie", id)), |_, _, v| *v = o);
    }

    /// Krycie warstwy lub elementu w procentach.
    pub fn opacity(&self, n: Node) -> u8 {
        match n {
            Node::Layer(id) => self.doc.find_layer(id).map(|l| self.doc.layers[l].opacity),
            Node::Element(id) => self.doc.find_element(id).map(|(l, e)| self.doc.layers[l].elements[e].opacity),
        }
        .unwrap_or(100)
    }

    pub fn toggle_lock(&mut self, id: u64) {
        self.edit(|d| {
            if let Some(i) = d.find_layer(id) {
                d.layers[i].locked = !d.layers[i].locked;
            }
        });
    }

    /// Usuwa jednolite tło z bieżącego elementu, np. biel wokół otwartego logo,
    /// i wyłącza tło obrazu, żeby przezroczystość było widać.
    pub fn remove_backdrop(&mut self) {
        self.commit();
        if !self.guard() {
            return;
        }
        let Some(e) = self.doc.element().filter(|e| !e.is_empty()) else {
            self.say("Najpierw wybierz element z obrazkiem.");
            return;
        };
        let tol = (self.s.tolerance.max(4) * 255 / 100) as u8;
        let (x, y) = (e.x, e.y);
        let Some(cut) = e.bmp.without_backdrop(tol) else {
            self.say("Ten element nie ma jednolitego tła. Spróbuj wypełniania z opcją „Usuwaj”.");
            return;
        };
        if cut.content().is_none() {
            self.say("Cały element jest w jednym kolorze, więc nic by z niego nie zostało.");
            return;
        }
        self.edit(|d| {
            if let Some(e) = d.element_mut() {
                e.put(x, y, cut);
            }
            d.show_background = false;
        });
        self.say("Usunięto tło. Większa tolerancja wypełniania usuwa więcej odcieni.");
    }

    pub fn toggle_background(&mut self) {
        self.edit(|d| d.show_background = !d.show_background);
    }

    pub fn set_background(&mut self, c: Rgb) {
        self.edit(|d| (d.background, d.show_background) = (c, true));
    }

    pub(super) fn scale_element(&mut self, r: Rect, last: bool) {
        // Duży element skaluje się gładko dopiero po puszczeniu przycisku.
        let small = self.doc.element().is_some_and(|e| e.bmp.px.len() < 1_500_000);
        let smooth = self.s.smooth && (last || small);
        if let Some(e) = self.doc.element_mut() {
            e.scale_to(r, smooth);
        }
    }
}

fn copy_name(name: &str) -> String {
    if name.ends_with("(kopia)") { name.into() } else { format!("{name} (kopia)") }
}

pub(super) fn duplicate_current(d: &mut Doc) {
    if let Some(e) = d.element() {
        let copy = Element { id: fresh(), name: copy_name(&e.name), auto_name: false, ..e.clone() };
        d.insert(copy);
    }
}
