//! Lista narzędzi z nazwami, skrótami i podpowiedziami.

use crate::shapes::ShapeKind;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Tool {
    Move,
    Select,
    Lasso,
    Pencil,
    Brush,
    Spray,
    Eraser,
    Fill,
    Picker,
    Text,
    Zoom,
    Line,
    Curve,
    Polygon,
    Shape(ShapeKind),
}

impl Tool {
    /// Przybornik; grupy rozdziela kreska. Pozostałe kształty są w osobnym okienku.
    pub const GROUPS: [&[Tool]; 5] = [
        &[Tool::Move, Tool::Select, Tool::Lasso],
        &[Tool::Pencil, Tool::Brush, Tool::Spray, Tool::Eraser],
        &[Tool::Fill, Tool::Picker, Tool::Text],
        &[Tool::Line],
        &[Tool::Zoom],
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Move => "Przesuwanie elementów",
            Tool::Select => "Zaznaczanie",
            Tool::Lasso => "Zaznaczanie odręczne",
            Tool::Pencil => "Ołówek",
            Tool::Brush => "Pędzel",
            Tool::Spray => "Aerograf",
            Tool::Eraser => "Gumka",
            Tool::Fill => "Wypełnianie kolorem",
            Tool::Picker => "Pobieranie koloru",
            Tool::Text => "Tekst",
            Tool::Zoom => "Lupa",
            Tool::Line => "Linia",
            Tool::Curve => "Krzywa",
            Tool::Polygon => "Wielokąt",
            Tool::Shape(k) => k.label(),
        }
    }

    /// Klawisz wybierający narzędzie.
    pub fn key(self) -> Option<char> {
        Some(match self {
            Tool::Move => 'm',
            Tool::Select => 's',
            Tool::Lasso => 'd',
            Tool::Pencil => 'o',
            Tool::Brush => 'p',
            Tool::Spray => 'a',
            Tool::Eraser => 'g',
            Tool::Fill => 'w',
            Tool::Picker => 'k',
            Tool::Text => 't',
            Tool::Zoom => 'z',
            Tool::Line => 'l',
            Tool::Curve => 'c',
            Tool::Polygon => 'v',
            Tool::Shape(ShapeKind::Rectangle) => 'r',
            Tool::Shape(ShapeKind::Ellipse) => 'e',
            Tool::Shape(_) => return None,
        })
    }

    pub fn from_key(c: char) -> Option<Tool> {
        let shapes = ShapeKind::ALL.into_iter().map(Tool::Shape);
        Tool::GROUPS.into_iter().flatten().copied().chain([Tool::Curve, Tool::Polygon]).chain(shapes).find(|t| t.key() == Some(c))
    }

    pub fn hint(self) -> &'static str {
        match self {
            Tool::Move => "Kliknij element i go przeciągnij. Uchwyty zmieniają rozmiar, Ctrl przenosi kopię, Delete usuwa.",
            Tool::Select => "Zaznacz fragment bieżącego elementu. Ctrl: przenieś kopię, Shift: ciągnij smugę.",
            Tool::Lasso => "Obrysuj obszar, który chcesz zaznaczyć.",
            Tool::Pencil | Tool::Brush | Tool::Spray => {
                "Lewy przycisk: kolor 1, prawy: kolor 2. Shift: prosto w pionie lub poziomie."
            }
            Tool::Eraser => "Ściera bieżący element do przezroczystości. Prawy przycisk ściera tylko kolor 1.",
            Tool::Fill => "Kliknij obszar, by zamalować go na bieżącym elemencie. Prawy przycisk: kolor 2.",
            Tool::Picker => "Lewy przycisk pobiera kolor 1, prawy: kolor 2.",
            Tool::Text => "Przeciągnij ramkę albo kliknij i pisz. Kliknięcie obok zatwierdza tekst.",
            Tool::Zoom => "Lewy przycisk powiększa, prawy pomniejsza.",
            Tool::Line => "Przeciągnij linię, potem popraw jej końce. Shift: co 45°. Enter zatwierdza.",
            Tool::Curve => "Przeciągnij linię, a potem dwa razy ją wygnij.",
            Tool::Polygon => "Przeciągnij pierwszy bok i klikaj kolejne wierzchołki. Dwuklik zamyka.",
            Tool::Shape(_) => "Przeciągnij kształt, potem popraw go uchwytami. Shift: równe boki. Enter zatwierdza.",
        }
    }

    pub fn is_selection(self) -> bool {
        matches!(self, Tool::Select | Tool::Lasso)
    }

    /// Czy narzędzie korzysta z obrysu lub wypełnienia.
    pub fn has_fill(self) -> bool {
        matches!(self, Tool::Polygon | Tool::Shape(_))
    }
}
