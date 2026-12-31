# Configuration

**SatoshiTop** reads its settings from four sources. Each one overrides the previous:

1. built-in defaults
2. the configuration file (`~/.satoprc`)
3. environment variables
4. command-line options

The pages of the menu are set in the [`[pages]`](#pages) section of the file,
and changed by `--pages`; the layout of each page on the grid only in the file, in its [`[layout]`, `[layout.tor]`, `[layout.electrum]`, `[layout.mempool]` and `[layout.explorer]`](#layouts) sections.

Run `satop --help` for the short version of this page.
The [Settings](ui.md#settings) page of **SatoshiTop** shows the value in effect of every option and the source it comes from.

## Options

CLI parameters, environment variables and configuration file keys are listed in the table below.

| option | environment | file key | default | description |
|---|---|---|---|---|
| `--conf <FILE>` | `CONF` | — | `.satoprc` | configuration file; a relative path is resolved against `$HOME` |
| `--rpcconnect <IP>` | `RPCCONNECT` | `rpcconnect` | `127.0.0.1` | address of the Bitcoin node |
| `--rpcport <PORT>` | `RPCPORT` | `rpcport` | `8332` | JSON-RPC port of the node (1–65535) |
| `--rpcclienttimeout <MS>` | `RPCCLIENTTIMEOUT` | `rpcclienttimeout` | `5000` | timeout of a request to the node, the Electrum server or tor, in milliseconds; `0` disables it |
| `--rpccookiefile <FILE>` | `RPCCOOKIEFILE` | `rpccookiefile` | — | auth cookie written by the node; absolute path |
| `--rpcuser <USER>` | `RPCUSER` | `rpcuser` | — | JSON-RPC username |
| `--rpcpassword <PASSWORD>` | `RPCPASSWORD` | `rpcpassword` | — | JSON-RPC password |
| `--zmqpubrawblock <ADDRESS>` | `ZMQPUBRAWBLOCK` | `zmqpubrawblock` | `tcp://<rpcconnect>:28332` | where the node publishes its new blocks, for the Mempool page, written as in `bitcoin.conf` (see [ZMQ channels](#zmq-channels)) |
| `--zmqpubrawtx <ADDRESS>` | `ZMQPUBRAWTX` | `zmqpubrawtx` | `tcp://<rpcconnect>:28333` | the same for the transactions that enter its mempool |
| `--incomingtxhist <MINUTES>` | `INCOMINGTXHIST` | `incomingtxhist` | `60` | how much time the IncomingTransactions panel of the [Mempool page](mempool.md) shows, in minutes (10–1440) |
| `--electrumserver <HOST:PORT>` | `ELECTRUMSERVER` | `electrumserver` | `127.0.0.1:50001` | the Electrum server of the Electrum, Mempool and Explorer pages, at its plain TCP port; an IPv6 address in brackets, such as `[::1]:50001` (see [Electrum server](#electrum-server)) |
| `--torcontrol <HOST:PORT>` | `TORCONTROL` | `torcontrol` | `127.0.0.1:9051` | the control port of tor, for the Tor page (see [Tor configuration](tor.md#configuration)) |
| `--torcookiefile <FILE>` | `TORCOOKIEFILE` | `torcookiefile` | — | the cookie of the control port; unset, the one tor gives |
| `--intervalsys <MS>` | `INTERVALSYS` | `intervalsys` | `3000` | refresh interval of the system panels, in milliseconds (at least 1) |
| `--intervalrpc <MS>` | `INTERVALRPC` | `intervalrpc` | `5000` | refresh interval of the Bitcoin, Electrum and Tor panels, in milliseconds (at least 1) |
| `--intervalredraw <MS>` | `INTERVALREDRAW` | `intervalredraw` | `60000` | clear the screen and draw it again in full every `MS` milliseconds, removing what other programs write on it (see [Limits of the Linux console](console.md#limits-of-the-linux-console)); `0` never |
| `--intervalautoplay <SECS>` | `INTERVALAUTOPLAY` | `intervalautoplay` | `0` | how long each name of `autoplay` is shown, unless it has its own, in seconds (not milliseconds); `0` means 10 with `autoplay`, otherwise off; set alone, it shows the pages in turn (see [Autoplay](ui.md#autoplay)) |
| `-n`, `--maxiterations <NUMBER>` | `MAXITERATIONS` | `maxiterations` | — | exit after `NUMBER` iterations (at least 1), leaving the last screen on the terminal (see [Capturing the screen](#capturing-the-screen)) |
| `--tty <DEVICE>` | `TTY` | `tty` | — | draw on the terminal `DEVICE`, such as the console `/dev/tty1`, at its size (see [With --tty](console.md#with---tty)) |
| `--show <PANEL>` | `SHOW` | `show` | — | start with `PANEL` filling its page, or on a whole page; one of `dashboard`, `cpu`, `network`, `ram`, `disks`, `processes`, `temperature`, `nodeinfo`, `fees`, `mempoolinfo`, `sysinfo`, `blocks`, `peers`, `nodeaddress`, `mempool`, `mempool_treemap`, `mempool_nextblocks`, `mempool_incomingtransactions`, `mempool_recenttransactions`, `explorer`, `explorer_search`, `explorer_results`, `electrum`, `electrum_chaintip`, `electrum_server`, `electrum_fees`, `electrum_peers`, `electrum_electrumaddress`, `tor`, `tor_status`, `tor_bandwidth`, `tor_circuits`, `tor_guards`, `tor_onionservices`, `tor_streams`, `settings`, `options`, `pages`, `layout`, `layout.tor`, `layout.electrum`, `layout.mempool`, `layout.explorer`, `about`, in any case (see [Starting on a panel](ui.md#starting-on-a-panel)) |
| `--pages <LIST>` | `PAGES` | — | — | turn pages on or off as in [`[pages]`](#pages), keys and values separated by commas, such as `tor=on,electrum=off`; the pages not written stay as the file says |
| `--autoplay <LIST>` | `AUTOPLAY` | `autoplay` | — | show in turn the pages and panels of `LIST`, names as in `--show` separated by commas, each with its own seconds after `:`, such as `dashboard:30,mempoolinfo,electrum`; a key stops it (see [Autoplay](ui.md#autoplay)) |
| `--hideshortcuts[=BOOL]` | `HIDESHORTCUTS` | `hideshortcuts` | `false` | hide the key shortcuts on the right of the menu, such as on a console with no keyboard |
| `-c`, `--nocolor[=BOOL]` | `NOCOLOR` | `nocolor` | `false` | monochrome, as htop's `-C`, also for e-paper or LCD screens without colors; with the output in a file, the last screen written as plain text (see [Capturing the screen](#capturing-the-screen)). [`NO_COLOR`](https://no-color.org), when set and not empty, turns it on too, below the file and `NOCOLOR` |
| `-v`, `--verbose[=BOOL]` | `VERBOSE` | `verbose` | `false` | print the final configuration as JSON on stderr |
| `--confgen [FILE]` | — | — | — | write an example configuration file, at `FILE` if given, and exit (see [Generating it](#generating-it)) |
| `--completion` | — | — | — | print the bash completion script and exit (see [Bash completion](install.md#bash-completion)) |
| `--dev-colors [DEVICE]` | — | — | — | show the colors a terminal can draw, and those of **SatoshiTop**, on the current terminal or on `DEVICE` (such as `/dev/tty1`), and exit (see [Colors on other terminals](console.md#colors-on-other-terminals)) |
| `-?`, `--help` | — | — | — | print help and exit |
| `-V`, `--version` | — | — | — | print version and exit |

## Authentication

The cookie file is the preferred method: the node writes a fresh one at every
start, usually in `~/.bitcoin/.cookie` (or `~/.bitcoin/<network>/.cookie`). See [cookie files](https://github.com/Kixunil/security_writings/blob/master/cookie_files.md).

When `rpccookiefile` is set, it takes precedence over `rpcuser` and
`rpcpassword`:

- if the cookie file exists, it must contain `user:password` (the password may
  contain `:`); otherwise **SatoshiTop** reports `Cookie file … in unexpected format`
- if it does not exist and there is nothing to fall back to, **SatoshiTop** reports
  `Cookie file … not found`. The node may simply not be running yet: the cookie
  is read again at every connection attempt, so a node restart (which writes a
  new cookie) does not require restarting `satop`.

Without a cookie file, both `rpcuser` and `rpcpassword` are required in the configuration file.
They can also be given on the command line:

```sh
 satop --rpcuser=<username> --rpcpassword=<password>
```

The leading space keeps the command, and the password, out of the shell
history in most setups; the configuration file avoids the problem altogether.

There is no default cookie path: set `rpccookiefile`
explicitly. Credentials for `rpcuser`/`rpcpassword` can be generated with
Bitcoin Core utility [rpcauth.py](https://github.com/bitcoin/bitcoin/blob/master/share/rpcauth/README.md).

## Electrum server

Three pages, all off by default (see [Pages](#pages)), read an Electrum server, such
as Fulcrum, with the Electrum protocol:

| page | what it needs the server for |
|---|---|
| [Electrum](electrum.md) | everything |
| [Mempool](mempool.md) | NextBlocks |
| [Explorer](explorer.md) | the balance and the history of the addresses |

- **SatoshiTop** connects to `electrumserver` over plain TCP, `50001` by default on
  Fulcrum. SSL ports (`50002`) and onion addresses are not supported.
- The server must speak version 1.6 of the protocol, as Fulcrum does.
  Electrs speaks only version 1.4 and does not work: an older server closes
  the connection, and the page shows the error.
- For Electrum and Mempool the connection stays open: the server announces each new block at once,
  the other values are read again every `intervalrpc`. Each request waits up
  to `rpcclienttimeout`. When the connection drops, **SatoshiTop** opens it again
  at the next refresh.
- Explorer has a connection of its own, opened by the first search of an address.
- No credentials are needed.
- With the three pages off, **SatoshiTop** never connects to the server.

```ini
electrumserver = 127.0.0.1:50001

[pages]
electrum = on
```

## Configuration file .satoprc

The file uses the INI format: one `key = value` per line, with the keys listed in
the table above. Lines starting with `#` or `;` are comments.

```ini
# Bitcoin node address and port
rpcconnect = 127.0.0.1
rpcport = 8332
rpcclienttimeout = 5000

# Preferred: the cookie written by the node, absolute path
rpccookiefile = /home/bitcoin/.bitcoin/.cookie

# Alternatively, user and password
#rpcuser = <username>
#rpcpassword = <password>

# Blocks and transactions the node publishes on ZMQ, for the Mempool page
#zmqpubrawblock = tcp://127.0.0.1:28332
#zmqpubrawtx = tcp://127.0.0.1:28333
# Minutes its IncomingTransactions panel shows
#incomingtxhist = 60

# Electrum server of the Electrum, Mempool and Explorer pages, plain TCP
electrumserver = 127.0.0.1:50001

# Control port of tor for the Tor page
torcontrol = 127.0.0.1:9051

intervalsys = 3000
intervalrpc = 5000
intervalredraw = 60000

# all time values is in milliseconds
```

### Location

By default the file is `$HOME/.satoprc`. Use `--conf` or `CONF` to pick another
one; a relative path is resolved against `$HOME`:

```sh
satop --conf .satoprc-testnet           # $HOME/.satoprc-testnet
CONF=/etc/satoprc satop                 # absolute path
```

**SatoshiTop** reads one file only. For the systemd unit, a file for the whole machine is set the same way: see [Starting at boot](install.md#starting-at-boot).

### Generating it

```sh
satop --confgen                     # $HOME/.satoprc, or the path given by --conf/CONF
satop --confgen satop.ini           # ./satop.ini
```

writes the commented example [src/config/dot.satoprc.example](../src/config/dot.satoprc.example) to `FILE`, relative
to the current directory unless absolute, or else to the configuration file path, with permissions `0600`, since it may hold a
password. If the file already exists, **SatoshiTop** asks before overwriting it; only the answer `y` overwrites.

## Pages

The `[pages]` section turns the pages of the menu on or off. Tor, Electrum,
Mempool and Explorer are off by default: Tor needs the [control port of tor](tor.md#configuration),
Electrum and Mempool an [Electrum server](#electrum-server), Mempool the [ZMQ channels](#zmq-channels) of the node too, Explorer an Electrum server only for the addresses. The dashboard is always on. About
is a page apart, always shown: it is not part of `[pages]`, and an `about`
line is ignored. Only the pages to change need a line:

```ini
[pages]
tor = on          # the Tor tab
settings = off    # no Settings tab
```

Values are `on` or `off` (also `true`/`false`, `yes`/`no`, `1`/`0`). The menu
keeps its order, and `←` `→` go only through the pages that are on. `--show`
with a panel of a page that is off stops `satop` with an error.

`--pages` (environment `PAGES`) changes the pages for one run, with the same
keys and values separated by commas. Only the pages it names change: the
others stay as `[pages]` or the default says.

```sh
satop --pages tor=on --show tor           # the Tor page too, starting on it
PAGES=electrum=off,settings=off satop     # without Electrum and Settings
```

## Layouts

The dashboard, the Tor, the Electrum, the Mempool and the Explorer page place their panels on a grid of 40 rows
by 40 columns, each in its own section: `[layout]` for the dashboard,
`[layout.tor]` for the Tor page, `[layout.electrum]` for the Electrum page, `[layout.mempool]` for the Mempool page, `[layout.explorer]` for the Explorer page. A section turns the panels of its
page on or off and moves them. Each line is a panel, named by its title in
lowercase without spaces, then `on` or `off`, the row and column of its top
left cell, its height and its width, in cells. The defaults of the dashboard:

```ini
[layout]
cpu         = on 0  0  8  16
network     = on 8  0  8  16
ram         = on 0  16 10 7
disks       = on 0  23 10 17
processes   = on 10 26 12 14
temperature = on 10 16 6  10
nodeinfo    = on 16 0  8  12
fees        = on 16 12 8  14
mempoolinfo = on 24 0  11 12
sysinfo     = on 35 0  5  12
blocks      = on 24 12 13 14
peers       = on 22 26 15 14
nodeaddress = on 37 12 3  28
```

The defaults of the Tor page:

```ini
[layout.tor]
status        = on 0  0  14 16
bandwidth     = on 0  16 14 24
circuits      = on 14 0  13 16
guards        = on 14 16 26 24
onionservices = on 27 0  13 16
```

The defaults of the Electrum page:

```ini
[layout.electrum]
chaintip        = on 0  0  8  16
server          = on 8  0  29 16
fees            = on 0  16 18 24
peers           = on 18 16 19 24
electrumaddress = on 37 0  3  40
```

The defaults of the Mempool page:

```ini
[layout.mempool]
treemap              = on 0  0  40 25
nextblocks           = on 0  25 9  15
incomingtransactions = on 9  25 15 15
recenttransactions   = on 24 25 16 15
```

The defaults of the Explorer page:

```ini
[layout.explorer]
search  = on 0  0  5  40
results = on 5  0  35 40
```

In every section:

- Only the panels to change need a line; the others keep their place, or
  are off when a panel written in the section covers part of it.
- A panel that is off keeps the numbers written after `off`: `on` brings it
  back there. Its place, and any cell no panel covers, stays empty.
- Panels that are on must not overlap; panels of different pages never do.
- The rows and columns of the grid share the screen, so a panel grows and
  shrinks with the terminal.
- `↑` `↓` go through the panels that are on in reading order of the grid
  (see [Highlighting and zooming a panel](ui.md#highlighting-and-zooming-a-panel)).
- The panel `mempoolinfo` of the dashboard was called `mempool` up to version
  3.1: that name in `[layout]` stops `satop` with an error that gives the new one.
- There is no section for the other pages: `[layout.settings]`
  or any other `[layout.<name>]` stops `satop` with an error.

For example, Cpu and Disks swapped and Ram off, its place left empty:

```ini
[layout]
cpu   = on  0 23 10 17
disks = on  0 0  8  16
ram   = off 0 16 10 7
```

On the Electrum page, Fees down to ElectrumAddress; Peers, under it and not
written, is off:

```ini
[layout.electrum]
fees = on 0 16 37 24
```

### Rules of the sections

- `[pages]`, `[layout]`, `[layout.tor]`, `[layout.electrum]`, `[layout.mempool]` and `[layout.explorer]` go at the end of the file,
  after the options:
  every key after a `[section]` line belongs to that section.
- They are set only in the file: there is no option or environment variable
  for them, but `--pages` (see [Pages](#pages)).
- An unknown key, a wrong value or overlapping panels stop `satop` with an
  error that names the file, as for the options. Unknown keys before the
  sections are ignored instead: in a section, a typo would turn off or move
  something without a word.
- The [Settings](ui.md#settings) page shows the sections in its Pages, Layout, Layout.tor, Layout.electrum, Layout.mempool and Layout.explorer panels; `--verbose` prints every page that is on and, under the name of each layout section, every panel with its line.

## Examples

```sh
# Node on another host, testnet port
satop --rpcconnect 192.168.1.10 --rpcport 18332

# Same, through environment variables
RPCCONNECT=192.168.1.10 RPCPORT=18332 satop

# Cookie authentication with a faster refresh
satop --rpccookiefile /home/bitcoin/.bitcoin/.cookie --intervalsys 1000

# Check which values are in effect
satop --verbose
```

## Capturing the screen

With `-n NUMBER` (`--maxiterations`) `satop` exits by itself after `NUMBER` iterations, as htop
does. An iteration ends once both the system panels and the node have new data: the first as soon
as the node answers, each of the others after the larger of `intervalsys` and `intervalrpc`.

- The last screen stays on the terminal, with the prompt below it; `q` and `Ctrl-C` leave it there
  too.
- The standard output can go to a file: it gets the escape sequences of every frame drawn, so
  `cat` on a terminal at least as large shows the last screen again.
- With `-c` (`--nocolor`) and the output in a file, the file gets only the last screen as plain
  text, one line per row with the glyphs of the Linux console, readable in any editor (see [Plain text in a file](console.md#plain-text-in-a-file) for how it looks).
  Without `-n` it is written when `satop` quits, with `q` or a signal.
- With no terminal at all, such as from cron, the screen is drawn at 100x37 and no key is read.
- In `~/.satoprc` or in `MAXITERATIONS` it applies at every start, the systemd unit too: keep it
  on the command line.

```sh
# One screen, then back to the shell
satop -n 1

# Into a file, and shown again later
satop -n 1 > satop.txt
cat satop.txt

# Plain text, to open in any editor
satop -c -n 1 > satop.txt

# Only the MempoolInfo panel, filling the screen
satop -n 1 --show mempoolinfo > mempool.txt

# Every ten minutes from cron, drawn at 100x37
*/10 * * * * satop -c -n 1 > /tmp/satop.txt 2>&1
```

## Bitcoin Core RPC Configuration

**SatoshiTop** talks to the node over its JSON-RPC interface. Settings go in the
node's `bitcoin.conf` (in its data directory, usually `~/.bitcoin/`); restart
the node after changing it.

### Enable the RPC server

`bitcoind` serves RPC by default. Bitcoin Core with the graphical interface
(`bitcoin-qt`) needs:

```ini
server=1
```

The RPC port depends on the network: 8332 (mainnet), 18332 (testnet3), 48332
(testnet4), 38332 (signet), 18443 (regtest). Pass it to `satop` with
`--rpcport` when it is not 8332.

### ZMQ channels

Only the Mempool page needs them: the lines for `bitcoin.conf` are in [ZMQ channels of Bitcoin Core](mempool.md#zmq-channels-of-bitcoin-core).

### Cookie: let SatoshiTop read it

With no `rpcuser`/`rpcpassword`/`rpcauth` in `bitcoin.conf`, the node writes
the cookie file at every start, readable only by the user running the node. If
`satop` runs as another user, let that user's group read it (Bitcoin Core 28 or
later):

```ini
rpccookieperms=group
```

then add the `satop` user to the node's group, for example
`sudo usermod -aG bitcoin "$USER"` (log in again), and point `rpccookiefile` at
the cookie, such as `/home/bitcoin/.bitcoin/.cookie`.

### A dedicated user and password

Alternatively, create RPC credentials with `rpcauth.py` from the Bitcoin Core
sources: it prints the `rpcauth=` line for `bitcoin.conf` and the password to
give `satop`:

```sh
python3 share/rpcauth/rpcauth.py satop
```

```ini
rpcauth=satop:<salt>$<hash>
```

```ini
# ~/.satoprc
rpcuser = satop
rpcpassword = <password printed by rpcauth.py>
```

`rpcauth` keeps only a hash in `bitcoin.conf`; avoid the plain
`rpcuser`/`rpcpassword` settings on the node side.

### Read-only access

**SatoshiTop** only reads. These are all the methods it calls, so a dedicated user can
be limited to them:

```ini
rpcwhitelist=satop:getblockchaininfo,getnetworkinfo,uptime,getpeerinfo,getmempoolinfo,estimatesmartfee,getblockstats,getmempoolentry,getnettotals,getblockhash,getblock,getblockheader,getrawtransaction,gettxout,validateaddress
rpcwhitelistdefault=0
```

Once any `rpcwhitelist` is set, users without one (the cookie included) are
allowed nothing; `rpcwhitelistdefault=0` keeps their full access.

### Node on another machine

By default the node accepts RPC only from `127.0.0.1`, which is also the
**SatoshiTop** default. The simplest setup is to run `satop` on the node itself. To
reach it from another machine of your local network, allow that address and
listen on an interface it can reach:

```ini
rpcbind=127.0.0.1
rpcbind=192.168.1.10
rpcallowip=192.168.1.0/24
```

```sh
satop --rpcconnect=192.168.1.10
```

RPC traffic is unencrypted, credentials included: never expose the port to the
internet, and prefer a read-only user as above.
