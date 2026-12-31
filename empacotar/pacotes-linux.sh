#!/bin/bash
set -e
G=$1; EXE=$2; OUT=$3; V=1.0.0
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
mkdir -p "$OUT"

mkdir -p "$W/casa"
cp "$EXE" "$W/oasis"; chmod 755 "$W/oasis"
env -u XDG_DATA_HOME -u XDG_CONFIG_HOME HOME="$W/casa" "$W/oasis" --install --quiet
FEITO=$W/casa/.local/share

licencas() {
  cp "$G/assets/LICENCA-icones.txt" "$G/assets/fontes/LICENCA-Inter.txt" "$1/"
  chmod 644 "$1"/LICENCA-*.txt
}

T=$W/oasis-$V-linux-x86_64
mkdir -p "$T"
cp "$W/oasis" "$T/oasis"
licencas "$T"
cat > "$T/instalar.sh" <<'E'
#!/bin/sh
cd "$(dirname "$0")" || exit 1
if [ "$(id -u)" = 0 ]; then
  echo "Rode sem sudo: o Oásis é instalado só para o seu usuário."
  exit 1
fi
if [ "$(uname -m)" != x86_64 ]; then
  echo "Este pacote é para computadores x86_64; o seu é $(uname -m)."
  exit 1
fi
chmod +x oasis
falta=$(ldd ./oasis 2>&1 | grep 'not found')
if [ -n "$falta" ]; then
  echo "Faltam partes no sistema:"
  echo "$falta"
  echo
  echo "Instale o que falta e rode de novo:"
  echo "  Debian, Ubuntu, Mint:  sudo apt install libx11-6 libxext6 libxrandr2 libcairo2 libpangocairo-1.0-0 libfontconfig1 libglib2.0-0"
  echo "  Fedora:                sudo dnf install libX11 libXext libXrandr cairo pango fontconfig glib2"
  echo "  Arch, Manjaro:         sudo pacman -S libx11 libxext libxrandr cairo pango fontconfig glib2"
  echo "  openSUSE:              sudo zypper install libX11-6 libXext6 libXrandr2 libcairo2 libpango-1_0-0 fontconfig libglib-2_0-0"
  exit 1
fi
if ./oasis --install --quiet && [ -x "$HOME/.local/bin/oasis" ]; then
  echo "Pronto. O Oásis está no menu de aplicativos."
  if [ -n "$DISPLAY" ]; then
    (setsid "$HOME/.local/bin/oasis" >/dev/null 2>&1 &)
  fi
else
  echo "Não foi possível instalar."
  exit 1
fi
E
chmod 755 "$T/instalar.sh"
cat > "$T/LEIA-ME.txt" <<'E'
Oásis 1.0.0 para Linux (x86_64)
Produzido por: Dedecofy

INSTALAR
  Abra um terminal nesta pasta e rode:
    ./instalar.sh
  Não pede senha. O Oásis entra no menu de aplicativos.

USAR SEM INSTALAR
    ./oasis

DESINSTALAR
    ~/.local/bin/oasis --uninstall
  Seus ajustes ficam em ~/.config/oasis.

PRECISA DE
  Ubuntu 22.04, Debian 12, Mint 21, Fedora 35 ou mais novos (glibc 2.34).
  No GNOME, o ícone perto do relógio precisa da extensão AppIndicator
  (o Ubuntu já vem com ela).

BOM SABER
  - No Wayland o Oásis roda pelo XWayland. O FPS é contado em jogos que também
    rodam por ele: a Steam, o Proton e o Wine rodam assim por padrão.
  - Os watts exatos do processador só aparecem se o sistema deixar ler o sensor.
    Sem isso, o Oásis mostra uma estimativa, marcada com "~".
E
tar -C "$W" --owner=0 --group=0 -czf "$OUT/oasis-$V-linux-x86_64.tar.gz" "$(basename "$T")"

D=$W/deb
mkdir -p "$D/DEBIAN" "$D/usr/bin" "$D/usr/share/applications" "$D/usr/share/doc/oasis" "$D/usr/share/icons"
cp "$W/oasis" "$D/usr/bin/oasis"
cp -r "$FEITO/icons/hicolor" "$D/usr/share/icons/"
sed 's|^Exec=.*|Exec=/usr/bin/oasis|' "$FEITO/applications/oasis.desktop" > "$D/usr/share/applications/oasis.desktop"
licencas "$D/usr/share/doc/oasis"
{
  echo "Oásis $V"
  echo "Produzido por: Dedecofy"
  echo
  echo "Ícones: ver LICENCA-icones.txt. Fonte Inter: ver LICENCA-Inter.txt."
} > "$D/usr/share/doc/oasis/copyright"
cat > "$D/DEBIAN/control" <<E
Package: oasis
Version: $V
Section: utils
Priority: optional
Architecture: amd64
Installed-Size: $(du -sk "$D/usr" | cut -f1)
Depends: libc6 (>= 2.34), libgcc-s1, libx11-6, libxcb1, libxext6, libxrandr2, libcairo2, libpango-1.0-0 (>= 1.44), libpangocairo-1.0-0, libfontconfig1, libglib2.0-0 | libglib2.0-0t64
Recommends: libgdk-pixbuf-2.0-0, libdrm-common, pci.ids
Suggests: curl, zenity | kdialog
Maintainer: Dedecofy <dedecofy@localhost>
Description: Monitor de desempenho com ilha dinâmica
 Mostra uso, temperatura, FPS, rede e consumo do computador numa ilha no topo
 da tela e numa janela com tudo em detalhe.
E
find "$D" -type d -exec chmod 755 {} +
find "$D/usr" -type f -exec chmod 644 {} +
chmod 755 "$D/usr/bin/oasis"
dpkg-deb --root-owner-group --build "$D" "$OUT/oasis_${V}_amd64.deb" >/dev/null
ls -l "$OUT"
