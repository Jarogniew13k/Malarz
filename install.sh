#!/bin/sh
# Instaluje Malarza dla bieżącego użytkownika (bez uprawnień administratora).
# ./install.sh            instalacja
# ./install.sh --usun     odinstalowanie
set -eu
cd "$(dirname "$0")"
ID=pl.malarz.Malarz
BIN="$HOME/.local/bin"
SHARE="${XDG_DATA_HOME:-$HOME/.local/share}"

if [ "${1:-}" = "--usun" ]; then
    rm -f "$BIN/malarz" "$SHARE/applications/$ID.desktop" \
        "$SHARE/icons/hicolor/scalable/apps/$ID.svg"
    echo "Usunięto Malarza."
    exit 0
fi

if [ -x ./malarz ]; then
    PROGRAM=./malarz
else
    cargo build --release --locked
    PROGRAM="${CARGO_TARGET_DIR:-target}/release/malarz"
fi
mkdir -p "$BIN" "$SHARE/applications" "$SHARE/icons/hicolor/scalable/apps"
install -m 755 "$PROGRAM" "$BIN/malarz"
# Pełna ścieżka, bo ~/.local/bin nie zawsze jest w PATH środowiska graficznego.
sed "s|^Exec=malarz|Exec=\"$BIN/malarz\"|" "data/$ID.desktop" > "$SHARE/applications/$ID.desktop"
install -m 644 "data/$ID.svg" "$SHARE/icons/hicolor/scalable/apps/"
update-desktop-database "$SHARE/applications" 2>/dev/null || true
gtk4-update-icon-cache -qtf "$SHARE/icons/hicolor" 2>/dev/null || true
echo "Gotowe. Malarz jest w menu programów, w sekcji Grafika."
