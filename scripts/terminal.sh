#!/bin/sh
# For development only: runs `cargo dev-watch` (cargo-watch: satop starts
# again at every save) in an xterm drawn like a Linux text console: the
# console font (Lat15-Fixed18 by default, the usual Lat15-Fixed16 two pixels
# taller; set FONT to another one in /usr/share/consolefonts), 100x37
# characters, the 16 colors of the console palette. A glyph the font lacks
# shows as a box, where the console shows a diamond.
#
# The arguments go to satop, after those of `cargo dev`. Every page is on
# (PAGES, see --pages): set PAGES, or pass --pages, to change them. The window
# stays open when satop exits, as cargo-watch waits for the next save.
#   scripts/terminal.sh                         # every page, all simulated
#   scripts/terminal.sh --show tor              # starting on the Tor page
#   PAGES=electrum=off scripts/terminal.sh      # without the Electrum page
#   scripts/terminal.sh --show mempoolinfo      # one panel filling the dashboard
#   scripts/terminal.sh --dev-colors            # the colors table, as the console draws it
#   FAKESEED=42 scripts/terminal.sh             # the same fake data at every start
#   FAKESYS=0 FAKERPC=0 scripts/terminal.sh --rpcport=18443 --rpccookiefile="$HOME/.bitcoin/regtest/.cookie"
#                                               # a real node on regtest, real system

set -e
if ! cargo watch --version >/dev/null 2>&1; then
    echo "cargo-watch is missing: cargo install cargo-watch" >&2
    exit 1
fi
font=${FONT:-Lat15-Fixed18}
scripts=$(dirname "$(readlink -f "$0")")
cache=${XDG_CACHE_HOME:-$HOME/.cache}/satop/xterm-console
name=$(echo "$font" | tr 'A-Z' 'a-z' | tr -cd 'a-z0-9')

# Convert the console font into an X font once, in a cache directory.
if [ ! -f "$cache/$name.pcf" ]; then
    mkdir -p "$cache"
    zcat "/usr/share/consolefonts/$font.psf.gz" > "$cache/$name.psf"
    python3 -I "$scripts/psf2bdf.py" "$cache/$name.psf" "$cache/$name.bdf" "$name"
    bdftopcf -o "$cache/$name.pcf" "$cache/$name.bdf"
    mkfontdir "$cache"
fi
# Add the font directory to the X font path only once.
xset q | grep -q "$cache" || xset +fp "$cache"
xset fp rehash

# Every page on, unless PAGES says otherwise; --pages overrides it.
export PAGES="${PAGES:-tor=on,electrum=on,mempool=on,explorer=on,settings=on}"

# The command cargo-watch runs: `dev` and the arguments, each quoted for the
# shell cargo-watch splits it with.
command=dev
for arg in "$@"; do
    command="$command '$(printf '%s' "$arg" | sed "s/'/'\\\\''/g")'"
done

cd "$scripts/.."
exec xterm -fn "-misc-$name-medium-r-normal--*-iso10646-1" \
  -u8 -geometry 100x37 -title "satop: $font" \
  -xrm 'XTerm*renderFont: false' \
  -xrm 'XTerm*showMissingGlyphs: true' \
  -xrm 'XTerm*boldMode: false' \
  -xrm 'XTerm*background: #000000' -xrm 'XTerm*foreground: #aaaaaa' \
  -xrm 'XTerm*color0: #000000'  -xrm 'XTerm*color8: #555555' \
  -xrm 'XTerm*color1: #aa0000'  -xrm 'XTerm*color9: #ff5555' \
  -xrm 'XTerm*color2: #00aa00'  -xrm 'XTerm*color10: #55ff55' \
  -xrm 'XTerm*color3: #aa5500'  -xrm 'XTerm*color11: #ffff55' \
  -xrm 'XTerm*color4: #0000aa'  -xrm 'XTerm*color12: #5555ff' \
  -xrm 'XTerm*color5: #aa00aa'  -xrm 'XTerm*color13: #ff55ff' \
  -xrm 'XTerm*color6: #00aaaa'  -xrm 'XTerm*color14: #55ffff' \
  -xrm 'XTerm*color7: #aaaaaa'  -xrm 'XTerm*color15: #ffffff' \
  -e cargo watch -q -x "$command"
