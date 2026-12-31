# Development

How to set up a development environment, find your way in the code, add a
feature and test it, with or without a Bitcoin node.

The reference for the behaviour is the original Node.js version, in the [v2.5.x-nodejs](https://github.com/st3b1t/SatoshiTop/tree/v2.5.x-nodejs) branch.

## Requirements

| tool | version | needed for |
|---|---|---|
| Rust | 1.88 or later, edition 2024 | building ([rustup](https://rustup.rs)) |
| `rustfmt`, `clippy` | from the same toolchain | formatting and lints (`rustup component add rustfmt clippy`) |
| tmux | any | optional: trying the dashboard at fixed sizes |
| [cargo-watch](https://crates.io/crates/cargo-watch) | any | optional: running checks again at every save (`cargo install cargo-watch`) |
| xterm, xfonts-utils, console-setup-linux, cargo-watch | any | optional: [emulating the Linux console in a window](#emulate-linux-terminal-in-a-window) |
| [cargo-release](https://crates.io/crates/cargo-release) | any | optional: [making a release](#making-a-release) (`cargo install cargo-release`) |

No C libraries are needed: Cargo downloads every dependency. Check that
everything is green:

```sh
cargo build && cargo test && cargo clippy --all-targets
```

### Terminal libraries

The screen is drawn by two libraries with separate jobs.

| library | repository | used for |
|---|---|---|
| ratatui | [ratatui/ratatui](https://github.com/ratatui/ratatui) | the terminal, the layout of menu, pages and panels, borders, tables, text and our own widgets (`lcd.rs`, `qr.rs`, `treemap.rs` in `src/ui/widgets/`) |
| malevich | [shergin/malevich](https://github.com/shergin/malevich) | the charts inside the panels: lines, bars, sparklines, and our column chart with text of Fees and Blocks (`columns.rs` in `src/ui/widgets/`) |

How they differ:

- **ratatui** owns the terminal and the frame: it splits the screen into
  `Rect`s, draws widgets into a `Buffer` and sends only the changed cells.
  It is general purpose: its own chart widgets are basic, so it is not used
  for charts.
- **malevich** only plots: a `Plot` is built from marks (`Line`, `Bars`,
  `Area`, …), scales and a theme, or from a preset (`line`, `bar`,
  `sparkline`). It never takes over the terminal, has no event loop and does
  not read input; the same `Plot` renders to a string for tests or, with the
  `ratatui` feature, into a ratatui area through `plot.widget()`.
- Rule of thumb: text and tables with ratatui, charts with malevich. Before
  drawing a chart by hand, look for a mark or preset in malevich that already
  does it.

## Code layout

Data flows one way: sources produce samples, the app keeps them, pure
functions turn them into widgets.

```
SysSource / RpcBackend  →  AppState  →  ui::<source>::*::render  →  terminal
 (real or fake)            (history,     (pure: state in,
                            snapshot)      widgets out)
```

| path | contents |
|---|---|
| `src/main.rs` | the `satop` binary: options, `--completion`, `--dev-colors`, `--confgen`, `--verbose`, then `app::run` |
| `src/app.rs` | `AppState`, the refresh cadences and the event loop (one tokio `select!` on keys, timers and RPC results) |
| `src/config/` | command line (clap), `~/.satoprc`, merge and validation, RPC credentials, the words of every error (`errors.rs`), `--show` (`show.rs`), bash completion (`completion.rs`) |
| `src/system/` | `SysSource` trait, the real source (sysinfo), `SysHistory` (the last 61 samples) |
| `src/bitcoin/` | `RpcBackend` trait and HTTP client, `TxFeed` trait and ZMQ client (`zmq.rs`), RPC types, `NodeSnapshot`; one file per panel with its pure logic (`fees.rs`, `blocks.rs`, …) |
| `src/electrum/` | the same for the Electrum page: `ElectrumBackend` trait and TCP client (protocol 1.6), types, `ElectrumSnapshot` and `ElectrumFetcher`, the pure logic of its panels |
| `src/tor/` | the same for the Tor page: `TorBackend` trait and TCP client of the control protocol (cookie authentication), `TorSnapshot` and `TorFetcher`, the parsing of the replies, `TorHistory` for the bandwidth |
| `src/mempool/` | the pure logic of the Mempool page: the next blocks the mempool would fill (`projected.rs`), from the fee histogram of the `ElectrumSnapshot`; the transactions that arrive (`txs.rs`), read by `rawtx.rs`, and the task that gathers them with their fees (`feed.rs`) |
| `src/explorer/` | the search of the Explorer page: how its text is read (`query.rs`), what it asks to the node and the task that does it (`lookup.rs`), the addresses and their Electrum server (`address.rs`), the result on the screen and the chosen row (`state.rs`) |
| `src/ui/` | `draw` in `mod.rs` (menu row, then the selected page), `menu.rs` (the tabs), `settings.rs`, `about.rs`, `gridset.rs` (the 40x40 grid pages place their panels on), `dashboard.rs` (default places and dispatch), `console.rs` (glyphs for the Linux console), `device.rs` (`--tty`: drawing on another terminal), `colors.rs` (`--dev-colors`), one folder of panels per source of data (`system/`, `bitcoin/`, `electrum/`, `tor/`) or page (`explorer/`, `mempool/`, where `treemap.rs` is the Treemap panel), one file per panel (in `explorer/`, `latest.rs`, `block.rs`, `tx.rs` and `address.rs` are what the Results panel shows), `widgets/` (`columns.rs`, `lcd.rs`, `qr.rs`, `treemap.rs`, which draws the squares of that panel), `panel_block` and `BORDER_COLOR` in `mod.rs` |
| `src/util/` | formatting (`human.rs`), `truncate` |
| `src/tests/` | the fake sources used by `FAKESYS`/`FAKERPC`/`FAKEELECTRUM`/`FAKETOR` ([fake mode](#fake-mode)), with JSON fixtures; production code, not only tests |
| `src/test_util.rs` | helpers shared by the unit tests (`TempDir`) |

## Adding a feature

### Conventions

- Logic goes in pure, tested functions (`src/bitcoin/<panel>.rs` or the
  panel file); `render` only lays out widgets.
- Keep options, environment variables, `~/.satoprc` and panels as they are;
  record the reason for any deliberate difference.
- Comments, doc comments and test messages are in English.
- Panel borders come from `ui::panel_block(title)`.

### A new value from the node

1. Add the result type in `src/bitcoin/types.rs` (serde, only the fields you need).
2. Add a `Result` field to `NodeSnapshot` (`src/bitcoin/snapshot.rs`) and
   fetch it in the `futures::join!` of `SnapshotFetcher::fetch`.
3. Answer the method in `src/tests/rpc_fake.rs` (large responses in
   `src/tests/fixtures/`), so [fake mode](#fake-mode) shows it.

### A new value from the Electrum server

Read the method in the [Electrum protocol](https://electrum-protocol.readthedocs.io/en/latest/protocol-methods.html):
**SatoshiTop** speaks version 1.6 only.

1. Add the result type in `src/electrum/types.rs`.
2. Add a `Result` field to `ElectrumSnapshot` (`src/electrum/snapshot.rs`)
   and ask it in `Connection::poll`, or in `open` if it does not change while
   the connection is open.
3. Answer the method in `src/tests/electrum_fake.rs` (large responses in
   `src/tests/fixtures/electrum/`).

### A new system metric

1. Add a method to `SysSource` (`src/system/mod.rs`) and implement it in
   `src/system/real.rs` and `src/tests/sys_fake.rs`.
2. Store it in `SysHistory` (`src/system/history.rs`) and sample it in
   `src/app.rs`: `intervalsys/3` for fast values, `intervalsys` for processes
   and temperature, `intervalsys*5` for disks and versions.

### A new panel

1. Create `src/ui/<source>/<name>.rs` with `TITLE` and `render(frame, area, …)`,
   where `<source>` is `system`, `bitcoin` or `electrum`, and declare it in
   `src/ui/<source>/mod.rs` (`src/ui/electrum.rs` for Electrum).
2. Register it: its default place on the 40x40 grid of `src/ui/gridset.rs`,
   in `PANELS` (`src/ui/dashboard.rs`) or `CELLS` (`src/ui/electrum.rs`, with
   its title in `TITLES`), a branch in `draw_panel`, its line in the
   `[layout]` or `[layout.electrum]` section of `src/config/dot.satoprc.example`,
   its name in `NAMES` (`src/config/show.rs`), and its colors as `pub` constants
   listed in its `PALETTE`, added to `PALETTES` (`src/ui/colors.rs`), so
   `--dev-colors` shows them. The tests of the page check
   that the default layout has no gaps or overlaps. Arrows and `Enter` reach it
   with no other change (see [Highlighting and zooming a panel](ui.md#highlighting-and-zooming-a-panel)).
3. Draw an empty `panel_block(TITLE)` until the data arrives, and the error in
   red if its snapshot field failed.

## Test environment

### Fake mode

Environment variables replace the real data sources with simulated data:

| variable | effect |
|---|---|
| `FAKERPC=1` | simulates the Bitcoin node's RPC responses and its ZMQ channels |
| `FAKEELECTRUM=1` | simulates the Electrum server of the Electrum, Mempool and Explorer pages |
| `FAKETOR=1` | simulates the control port of tor for the Tor page |
| `FAKESYS=1` | simulates all system metrics (cpu, ram, network, temperature, disks, processes) |
| `FAKESEED=<n>` | fixes the random seed of the simulations, for reproducible runs |

They are not options and do not appear in `--help`. An unset or empty
variable, `0`, `false`, `no` and `off` leave simulation off; any other value
turns it on. With `FAKERPC` no credentials are needed. The pages
that show `FAKEELECTRUM` are off by default: turn them on in `[pages]`.

```sh
FAKESYS=1 FAKERPC=1 cargo run                          # everything simulated
FAKESYS=1 cargo run                                    # real node, simulated system
FAKESYS=1 FAKERPC=1 FAKESEED=42 cargo run              # same data at every run
```

`cargo dev`, an alias defined in `.cargo/config.toml`, is the same as
`FAKESYS=1 FAKERPC=1 FAKEELECTRUM=1 FAKETOR=1 PAGES=mempool=on,explorer=on TERM=linux cargo run -- --verbose=true --intervalsys=500 --intervalrpc=1000`:
everything simulated, the Mempool and Explorer pages on, faster refresh, and the final configuration printed on
stderr before the dashboard starts. `TERM=linux` draws the dashboard as on the
Linux text console of a node, with only the glyphs its font has; to see the
full glyphs of your terminal, run the same command without it.

The fake node starts at height 978655, mines new blocks and is syncing; its
peers, mempool and first blocks come from the fixtures. It loads its mempool
for the first 5 seconds, then the Mempool page starts with a thousand
transactions; its IncomingTransactions panel gets a new point every 2.5 seconds
instead of every minute, so the line is seen moving. The Explorer
page finds any block up to the tip and any txid that does not start with eight
zeros; the addresses of its transactions have a history of their own, any other one of
mainnet is empty. The fake system has 4
cores, 16 GiB of memory, `eth0`, three disks, seventeen processes and the
versions of a Debian 12 machine. The fake Electrum server is a Fulcrum that follows the fake node,
each new block 1.5 seconds later; its features, fee histogram and peers come
from the fixtures. The fake tor bootstraps in 18 seconds, then builds circuits
and moves traffic; it has six entry guards, three onion services and the
streams of a Bitcoin and a Lightning node.

### Unit tests

```sh
cargo test                     # all tests
cargo test fees                # only tests whose name contains "fees"
```

### Running checks at every save

```sh
cargo dev-watch
```

### Emulate Linux Terminal in a window

On a node without a desktop environment, **SatoshiTop** draws on the Linux text
console, with `--tty` or the systemd unit (see [console.md](console.md)). The
console has a single font of at most 512 glyphs and 16 colors: what the font
lacks shows as a diamond. A desktop terminal hides this, since it borrows
every missing glyph from another font and shows 256 and 24-bit colors, so a
panel that looks right in it can be broken on the node.

`scripts/terminal.sh` shows on the desktop what such a node shows: it runs
`cargo dev-watch` (see [Running checks at every save](#running-checks-at-every-save)),
so `satop` starts again at every save, in an xterm drawn like a console of
100x37 characters, with every page on (`PAGES`).

```sh
scripts/terminal.sh                       # Lat15-Fixed18, easier to read
FONT=Lat15-Fixed16 scripts/terminal.sh    # Debian's default, as on an 800x600 console
FONT=Lat15-Terminus16 scripts/terminal.sh # another font of /usr/share/consolefonts
scripts/terminal.sh --show mempoolinfo    # the options of satop, after those of cargo dev
PAGES=tor=off scripts/terminal.sh         # the pages as in --pages
scripts/terminal.sh --dev-colors          # the colors table, as the console draws it
```

The window stays open when `satop` exits, as cargo-watch waits for the next
save; close it from the window manager.

- It converts the console font into an X font once (`scripts/psf2bdf.py`, then
  `bdftopcf`), in `~/.cache/satop/xterm-console`, and xterm draws with that
  font alone: 100x37 characters of 8x18 pixels, the 16 colors of the console
  palette on black.
- A glyph the font lacks shows as an empty box, where the console shows a
  diamond.
- 256 colors stay true in xterm, while the console rounds them to its 16.
- Needs `xterm`, `xfonts-utils` (`bdftopcf`, `mkfontdir`), `python3`, the
  console fonts (`console-setup-linux`) and `cargo-watch`.
- The font of a node is in its `/etc/default/console-setup` (`CODESET`,
  `FONTFACE`, `FONTSIZE`, such as `Lat15-Fixed16`), its resolution in
  `/sys/class/graphics/fb0/virtual_size`.

### A real node on regtest

regtest is a private chain on your machine: blocks are mined on demand and
nothing is downloaded.

```sh
bitcoind -regtest -daemon -fallbackfee=0.0001
bitcoin-cli -regtest createwallet dev
bitcoin-cli -regtest -generate 101          # mature coinbase, so there are funds
cargo run -- --rpcport=18443 --rpccookiefile="$HOME/.bitcoin/regtest/.cookie"
```

In another shell, make the panels move:

```sh
bitcoin-cli -regtest -generate 1                                         # a new block
bitcoin-cli -regtest sendtoaddress "$(bitcoin-cli -regtest getnewaddress)" 0.1   # a mempool transaction
```

Stop the node with `bitcoin-cli -regtest stop`. Fee estimates stay
empty (`-- SvB`) on regtest until enough blocks with transactions are mined.

### A remote Bitcoin full node through an SSH tunnel

For development only: to run `satop` from your working copy against a node on
another machine, without exposing its RPC, ZMQ and Electrum ports on the
network.
`scripts/satop-tunnel-rpc.sh` asks for the node's host name, SSH user and SSH
port, then opens a background tunnel from the ports 8332 (RPC), 28332 (ZMQ
`rawblock`), 28333 (ZMQ `rawtx`) and 50001 (Electrum server) of `127.0.0.1` to the same ones on the
node, the same as:

```sh
ssh -fN -l <user> -p 22 -L 127.0.0.1:8332:localhost:8332 \
  -L 127.0.0.1:28332:localhost:28332 -L 127.0.0.1:28333:localhost:28333 \
  -L 127.0.0.1:50001:localhost:50001 <host>
```

Then run `cargo run -- --rpcuser=<username> --rpcpassword=<password>`.

- The four ports on your machine must be free; for testnet, signet or regtest
  change the second port of the first `-L` (18332, 38332, 18443).
- The cookie file is on the node: use `rpcuser`/`rpcpassword`, or copy the
  cookie and pass it with `--rpccookiefile`.
- The system panels show your machine, not the node.
- Close the tunnel with `pkill -f 'ssh -fN .*-L 127.0.0.1:8332:localhost:8332'`.

## Making a release

Releases are made with [cargo-release](https://github.com/crate-ci/cargo-release).
It sets the version in `Cargo.toml` and `Cargo.lock`, commits them, tags the
commit `vX.Y.Z` and pushes both; nothing is published on crates.io
(`publish = false`). The tag starts the build workflow, which attaches the
archives and `SHA256SUMS` to a GitHub release; a tag with `-`, such as
`v3.1.0-alpha.1`, makes a pre-release.

cargo-release stops when the working tree has uncommitted changes, and does
not run clippy, the tests or rustfmt: commit your work first, then run them.

```sh
cargo +1.88 clippy --locked --all-targets -- -D warnings && cargo test && cargo fmt --check
cargo +1.88 build --locked
```

Without `--execute` it only shows what it would do. From version 3.0.6:

```sh
cargo release patch                      # dry run: 3.0.6 -> 3.0.7
cargo release patch --execute            # 3.0.7: bump, commit, tag, push
cargo release minor --execute            # 3.1.0
cargo release major --execute            # 4.0.0
cargo release 3.0.8 --execute            # an explicit version
cargo release alpha --execute            # 3.1.0-alpha.1, a pre-release
cargo release rc --execute               # 3.1.0-rc.1
cargo release release --execute          # drop the suffix: 3.1.0
cargo release patch --execute --no-push  # all but the push, to check first
```

## Reporting a vulnerability

Do not open a public issue for a security problem: write to the author, [st3b1t](https://github.com/st3b1t)
