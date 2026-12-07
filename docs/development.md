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

No C libraries are needed: Cargo downloads every dependency. Check that
everything is green:

```sh
cargo build && cargo test && cargo clippy --all-targets
```

### Terminal libraries

The screen is drawn by two libraries with separate jobs.

| library | repository | used for |
|---|---|---|
| ratatui | [ratatui/ratatui](https://github.com/ratatui/ratatui) | the terminal, the layout of menu, pages and panels, borders, tables, text and our own widgets (`src/ui/widgets/`) |
| malevich | [shergin/malevich](https://github.com/shergin/malevich) | the charts inside the panels: lines, bars, sparklines |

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
SysSource / RpcBackend  →  AppState  →  ui::panels::*::render  →  terminal
 (real or fake)            (history,     (pure: state in,
                            snapshot)      widgets out)
```

| path | contents |
|---|---|
| `src/main.rs` | the `satop` binary: options, `--completion`, `--dev-colors`, `--confgen`, `--verbose`, then `app::run` |
| `src/app.rs` | `AppState`, the refresh cadences and the event loop (one tokio `select!` on keys, timers and RPC results) |
| `src/config/` | command line (clap), `~/.satoprc`, merge and validation, RPC credentials, `--show` (`show.rs`), bash completion (`completion.rs`) |
| `src/system/` | `SysSource` trait, the real source (sysinfo), `SysHistory` (the last 61 samples) |
| `src/bitcoin/` | `RpcBackend` trait and HTTP client, RPC types, `NodeSnapshot`; one file per panel with its pure logic (`fees.rs`, `blocks.rs`, …) |
| `src/ui/` | `draw` in `mod.rs` (menu row, then the selected page), `menu.rs` (the tabs), `settings.rs`, `about.rs`, `dashboard.rs` (grid and dispatch), `console.rs` (glyphs for the Linux console), `device.rs` (`--tty`: drawing on another terminal), `colors.rs` (`--dev-colors`), `panels/` (one file per panel), `widgets/` (`lcd.rs`, `qr.rs`), `panel_block` and `BORDER_COLOR` in `mod.rs` |
| `src/util/` | formatting (`human.rs`), `COLORS`, `truncate` |
| `src/tests/` | the fake sources used by `FAKESYS`/`FAKERPC`, with JSON fixtures; production code, not only tests |
| `src/test_util.rs` | helpers shared by the unit tests (`TempDir`) |

## Adding a feature

### Conventions

- Keep logic pure and testable: computing values, labels and titles goes in
  plain functions (in `src/bitcoin/<panel>.rs` or the panel file), and
  `render` only lays them out.
- Keep the observable behaviour of SatoshiTop: same options, environment
  variables, `~/.satoprc` and panels. A deliberate difference is fine, but
  record why.
- Comments, doc comments and test messages are in English.
- Panels use `ui::panel_block(title)` for their border, so all borders share
  `ui::BORDER_COLOR`.

### A new value from the node

1. Add the RPC result type in `src/bitcoin/types.rs` (serde, only the fields
   you need).
2. Add a field to `NodeSnapshot` in `src/bitcoin/snapshot.rs` and fetch it in
   `SnapshotFetcher::fetch`, in the `futures::join!` with the other calls. Each
   field is a `Result`, so one failing call does not hide the others.
3. Answer the same method in `src/tests/rpc_fake.rs`, with a fixture in
   `src/tests/fixtures/` if the response is large, so fake mode shows it.

### A new system metric

1. Add a method to the `SysSource` trait in `src/system/mod.rs`, and implement
   it in `src/system/real.rs` (sysinfo or `/proc`) and in
   `src/tests/sys_fake.rs`.
2. Store it in `SysHistory` (`src/system/history.rs`) and sample it in
   `src/app.rs` at the right cadence: `intervalsys/3` for fast values,
   `intervalsys` for processes and temperature, `intervalsys*5` for disks and the system versions.

### A new panel

1. Create `src/ui/panels/<name>.rs` with a `TITLE` constant and a
   `render(frame, area, …)` function; declare it in `src/ui/panels/mod.rs`.
2. Give it a cell in `PANELS` in `src/ui/dashboard.rs` (row, column, row span,
   column span on the 20x20 grid): its default place, which `[layout]` in
   `~/.satoprc` may change (`src/config/layout.rs`). Add a branch in the
   `match` of `draw_panel`, its line in `src/config/dot.satoprc.example` and
   its name in `NAMES` of `src/config/show.rs`. Other cells may need to
   shrink: the dashboard tests check that the default layout covers the
   screen without gaps or overlaps. The arrows and `Enter` then
   reach it with no other change (see [Highlighting and zooming a frame](ui.md#highlighting-and-zooming-a-frame)).
3. Show an empty `panel_block(TITLE)` until the data arrives, and the error in
   red if its field of the snapshot failed, like the other Bitcoin panels.

### Fake mode

Environment variables replace the real data sources with simulated data:

| variable | effect |
|---|---|
| `FAKERPC=1` | simulates the Bitcoin node's RPC responses |
| `FAKESYS=1` | simulates all system metrics (cpu, ram, network, temperature, disks, processes) |
| `FAKESEED=<n>` | fixes the random seed of the simulations, for reproducible runs |

They are not options and do not appear in `--help`. An unset or empty
variable, `0`, `false`, `no` and `off` leave simulation off; any other value
turns it on. With `FAKERPC` no credentials are needed.

```sh
FAKESYS=1 FAKERPC=1 cargo run                          # everything simulated
FAKESYS=1 cargo run                                    # real node, simulated system
FAKESYS=1 FAKERPC=1 FAKESEED=42 cargo run              # same data at every run
```

`cargo dev`, an alias defined in `.cargo/config.toml`, is the same as
`FAKESYS=1 FAKERPC=1 TERM=linux cargo run -- --verbose=true --intervalsys=500 --intervalrpc=1000`:
everything simulated, faster refresh, and the final configuration printed on
stderr before the dashboard starts. `TERM=linux` draws the dashboard as on the
Linux text console of a node, with only the glyphs its font has; to see the
full glyphs of your terminal, run the same command without it.

The fake node starts at height 978655, mines new blocks and is syncing; its
peers, mempool and first blocks come from the fixtures. The fake system has 4
cores, 16 GiB of memory, `eth0`, three disks, seventeen processes and the
versions of a Debian 12 machine.

## Test environment

### Unit tests

```sh
cargo test                     # all tests
cargo test fees                # only tests whose name contains "fees"
cargo test -- --nocapture      # show what the tests print
```

What is tested and how:

- **Pure logic** (formatting, fees, block columns, config precedence,
  credentials): plain inputs and expected values.
- **Charts:** a malevich `Plot` is rendered to a string with
  `malevich::Frame::plain(width, height)` and checked for its labels.
- **Panels and layout:** drawn on ratatui's `TestBackend` at fixed sizes;
  the tests read the buffer back (text, colors, exact `Rect`s).
- **RPC client:** a local tokio listener plays the node and answers with
  200, an RPC error, 401, a delay or a closed connection.
- **Files:** `test_util::TempDir` creates a temporary directory for
  configuration and cookie files.

Tests never change the process environment (`set_var` is unsafe in edition
2024 and tests run in parallel): code that reads a variable takes it as a
parameter.

### Running checks at every save

[cargo-watch](https://crates.io/crates/cargo-watch) runs cargo commands again
whenever a file of the project changes (files ignored by git, like `target/`,
do not count):

```sh
cargo watch -x test                                # the tests
cargo watch -c -x 'clippy --all-targets' -x test   # lints, then tests, on a cleared screen
cargo watch -x 'test fees'                         # only the tests about fees
cargo watch -x dev                                 # the dashboard on simulated data, restarted
```

With `-x dev`, quit the dashboard with `q` before stopping `cargo watch` with
`Ctrl-C`: a dashboard stopped by a restart does not restore the terminal, and
`reset` brings it back.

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
another machine, without exposing its RPC port on the network.
`scripts/satop-tunnel-rpc.sh` asks for the node's host name, SSH user and SSH
port, then opens a background tunnel from `127.0.0.1:8332` to port 8332 on the
node, the same as:

```sh
ssh -fN -l <user> -p 22 -L 127.0.0.1:8332:localhost:8332 <host>
```

Then run `cargo run -- --rpcuser=<username> --rpcpassword=<password>`.

- Port 8332 on your machine must be free; for testnet, signet or regtest
  change the second port of `-L` (18332, 38332, 18443).
- The cookie file is on the node: use `rpcuser`/`rpcpassword`, or copy the
  cookie and pass it with `--rpccookiefile`.
- The system panels show your machine, not the node.
- Close the tunnel with `pkill -f 'ssh -fN .*-L 127.0.0.1:8332:localhost:8332'`.

## Reporting a vulnerability

Do not open a public issue for a security problem: write to the author, [st3b1t](https://github.com/st3b1t)
