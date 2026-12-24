# Malarz

Prosty edytor graficzny w stylu Painta, napisany w całości w Ruście, z GTK 4 i libadwaita.
Ma własny, nowoczesny wygląd z pływającymi panelami, a cały interfejs jest po polsku.

![Jasny motyw](data/zrzut-jasny.png)
![Ciemny motyw](data/zrzut-ciemny.png)

## Uruchomienie

Potrzebne są Rust 1.92 lub nowszy (najłatwiej przez [rustup](https://rustup.rs)),
GTK 4.10 lub nowsze i libadwaita 1.5 lub nowsza:

| System | Biblioteki |
|---|---|
| Ubuntu 24.04+, Debian 13+ | `sudo apt install libgtk-4-dev libadwaita-1-dev build-essential` |
| Fedora | `sudo dnf install gtk4-devel libadwaita-devel gcc` |
| Arch | `sudo pacman -S gtk4 libadwaita base-devel` |

```sh
cargo run --release              # uruchom
cargo run --release -- foto.png  # otwórz plik
./install.sh                     # dodaj do menu programów (tylko dla Ciebie)
./install.sh --usun              # odinstaluj
```

## Co potrafi

- **Elementy:** każdy fragment rysunku może być osobnym obiektem. Narysuj dach, wciśnij **Nowy element** (N)
  i narysuj okno – potem jedno i drugie przesuniesz, przeskalujesz, obrócisz albo usuniesz niezależnie (narzędzie M).
- **Warstwy** grupują elementy. Mają nazwę, krycie, widoczność i blokadę. W dolnym panelu są kafelkami:
  z lewej jest spód obrazu, z prawej wierzch, a kolejność zmienia się przeciąganiem.
- **Przezroczystość:** gumka ściera do przezroczystości, a PNG, WebP, TIFF, GIF i ICO ją zapisują. Kliknięcie kafelka
  „Tło” pozwala wybrać tło przezroczyste, białe lub kolorowe oraz usunąć jednolite tło z otwartego obrazka.
- **Cofanie i ponawianie** każdej zmiany, także na warstwach (przyciski w lewym dolnym rogu, Ctrl+Z i Ctrl+Y).
- **Rysowanie:** ołówek, osiem pędzli (okrągły, dwie stalówki, marker, kredka, węgiel, akwarela, olej),
  aerograf, gumka, wypełnianie z tolerancją, pobieranie koloru.
- **Kształty:** linia, krzywa, wielokąt i 23 gotowe kształty. Po narysowaniu można je przesuwać
  i rozciągać uchwytami, zanim wtopią się w obraz.
- **Tekst** pisany wprost na obrazie: czcionka, styl, wyrównanie, tło.
- **Zaznaczanie** prostokątne i odręczne: przenoszenie, kopiowanie (Ctrl), smuga (Shift),
  skalowanie, przezroczyste tło, kadrowanie.
- **Obraz:** zmiana rozmiaru, pochylanie, obroty, odbicia, negatyw, szarości, czerń i biel.
- **Widok:** powiększenie 3–3200% (także szczypaniem na gładziku), dopasowanie do okna, siatka pikseli,
  linijki, ukrywanie paneli (F9), pełny ekran.
- **Motyw** jasny lub ciemny, domyślnie taki jak w systemie.
- **Pliki:** projekty z warstwami w otwartym formacie OpenRaster (`.ora`, otwiera go też Krita)
  oraz PNG, JPEG, BMP, GIF, WebP, TIFF i ICO, drukowanie, schowek, upuszczanie plików na okno.

Prawy przycisk myszy rysuje kolorem 2, a prawy przycisk gumki ściera tylko kolor 1.
W menu „Warstwy i elementy” można włączyć opcję, by każdy kształt i tekst sam stawał się osobnym elementem.
Pełna lista skrótów jest w programie pod klawiszem F1.

## Ograniczenia

- Zwykłe formaty (PNG, JPEG i inne) zapisują tylko gotowy obraz, bez podziału na elementy. Program o tym uprzedza.
- Kształty i tekst po zatwierdzeniu stają się pikselami, więc napisu nie da się już przeredagować.
- Z projektów innych programów wczytują się warstwy i ich krycie, ale nie tryby mieszania.
- Z animowanego GIF-a otwiera się tylko pierwsza klatka.
- Największy bok obrazu to 16 000 pikseli.

## Budowa kodu

| Plik | Zawartość |
|---|---|
| `src/bitmap.rs` | piksele, skalowanie, obroty, wypełnianie |
| `src/brush.rs` | ołówek, pędzle, gumka, aerograf |
| `src/shapes.rs` | kształty |
| `src/text.rs` | pole tekstowe |
| `src/doc.rs` | dokument: tło, warstwy, elementy |
| `src/history.rs` | cofanie i ponawianie |
| `src/editor.rs`, `src/editor/layers.rs` | obsługa narzędzi i warstw, niezależna od okna |
| `src/io.rs`, `src/ora.rs` | odczyt i zapis obrazów oraz projektów |
| `src/ui/` | okno libadwaita, panele, menu, okna dialogowe, ikony |

Testy: `cargo test`. Nie potrzebują ekranu.

Licencja: MIT.
