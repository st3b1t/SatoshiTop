# SatoshiTop

Terminal dashboard to monitor a Bitcoin full node.

*Update, November 2026: since version 3 **SatoshiTop** is written in Rust.
The original Node.js version is archived in the [v2.5.x-nodejs](https://github.com/st3b1t/SatoshiTop/tree/v2.5.x-nodejs) branch.*

## What is SatoshiTop?

**SatoshiTop** is an *htop for Bitcoin*: a dashboard that shows much of what a
modern Bitcoin explorer shows, with very low requirements. It needs no graphical environment and exchanges very little data
with the node, so it suits slow connections such as Tor and small,
low-resolution, low-refresh displays.

## Features

- **System Resources:** cpu, memory, disks, network, processes, temperature,
  kernel, last apt upgrade, Tor, SSH, glibc and OpenSSL versions
- **Bitcoin Core:** node status, sync progress, uptime, user agent, fee
  estimates, mempool usage, last blocks, connected peers, node address
- **Mempool:** an optional page with the transactions as they reach the node, how fast
  they come in and the next blocks they would fill (see [Mempool](docs/mempool.md))
- **Explorer:** an optional page to look for blocks, transactions and addresses in the chain (see [Explorer](docs/explorer.md))
- **Electrum Server:** an optional page for a server such as Fulcrum: chain tip,
  ping, fees, mempool, peers and address (see [Electrum](docs/electrum.md))
- **Tor Network:** an optional page for the tor daemon, read from its control port: version,
  bootstrap, bandwidth, circuits, entry guards and onion services (see [Tor](docs/tor.md))


## Requirements

- Zero dependencies: a single binary with nothing to install at runtime
- Linux and Raspberry Pi, the only supported platform
- A Bitcoin Core node with the RPC interface reachable (see [Bitcoin Core RPC Configuration](docs/config.md#bitcoin-core-rpc-configuration))
- Optional an Electrum server, that supports version 1.6 of the Electrum Protocol, for the Electrum page, the next blocks of Mempool and the addresses of Explorer (see [Electrum server](docs/config.md#electrum-server))
- Optional, for the Tor page: the control port of tor with cookie authentication, readable by the user running the binary (see [Tor](docs/tor.md#configuration))
- A terminal of at least 40x13 characters. The layout is designed for a 12-inch
  display with a 100x37 terminal; it adapts reasonably well to other sizes

## Quick start

Try **SatoshiTop** on simulated data, with no Bitcoin full node and no
configuration: every panel is fed by fake system metrics and fake RPC responses (see [Fake mode](docs/development.md#fake-mode)).

```sh
git clone https://github.com/st3b1t/SatoshiTop.git
cd SatoshiTop
cargo dev
```

### BitcoinCore and Electrum Server:
![Screenshot](docs/images/satoshitop-v3.0.8.gif)

### Mempool Treemap:
![Screenshot](docs/images/satoshitop-v3.1.2-mempool.gif)

### Explorer and Search:
![Screenshot](docs/images/satoshitop-v3.1.3-explorer.gif)

### Tor Network:
![Screenshot](docs/images/satoshitop-v3.1.1-tor.gif)


The menu on the first row has one tab per page: move between them with the `←` and `→` keys, and quit with `q` or `Ctrl-C`. The `↑` and `↓` keys highlight a panel of the page and `Enter` zooms it: see [Using the interface](docs/ui.md).

## Installing

Download and run the precompiled binary, here for x86_64:

```sh
curl -fL https://github.com/st3b1t/SatoshiTop/releases/download/v3.1.3/satop-3.1.3-x86_64-linux-gnu.tar.gz | tar xz
./satop
```

For other systems, the portable static build and building from source, see [docs/install.md](docs/install.md).

## Usage

### Connecting to Bitcoin Core

Run `satop` on the machine you want to monitor, with the cookie file of
Bitcoin Core (its path depends on the node's [datadir](https://github.com/bitcoin/bitcoin/blob/master/doc/init.md#configuration)):

```sh
satop --rpccookiefile=/home/bitcoin/.bitcoin/.cookie
```

For user name and password instead of the cookie, see [Authentication](docs/config.md#authentication).

### Configuration file

To keep the settings in a configuration file:

```sh
satop --confgen                  # create a commented ~/.satoprc, readable only by you
satop --confgen ./satop.ini      # or at the path you give
```

### On the console of the machine

To show the dashboard on the screen attached to the machine, from an SSH session, give the console device; **SatoshiTop** takes its size and draws there:

```sh
satop --tty /dev/tty1
```

See [Showing SatoshiTop on the machine's console](docs/console.md) for permissions, starting at boot and small displays.

### Starting on a panel

To start with a single panel filling its page, such as the mempool on a small display, give its name:

```sh
satop --show mempool_treemap
```

The names of the panels are in [Starting on a panel](docs/ui.md#starting-on-a-panel). On a screen with no keyboard, `satop --autoplay dashboard,mempoolinfo,blocks` shows them in turn (see [Autoplay](docs/ui.md#autoplay)).

### Capturing the screen

To capture the screen, as with htop, give the number of iterations: `satop` exits after them and leaves the last screen on the terminal, or, with `-c`, writes it to a file as plain text:

```sh
satop -c -n 1 > satop.txt     # plain text, for any editor
```

See [Capturing the screen](docs/config.md#capturing-the-screen) for the iterations, cron and more examples.

### Following an Electrum server

To follow an Electrum server too, turn on its page and give its address, here in `~/.satoprc` (see [Electrum configuration](docs/electrum.md#configuration)):

```ini
electrumserver = 127.0.0.1:50001

[pages]
electrum = on
```

## Documentation

The full documentation is in [docs/README.md](docs/README.md).

## Credits and License

**SatoshiTop** is written by [st3b1t](https://github.com/st3b1t), PGP key [0xAF2E5D05D21BA845](https://keys.openpgp.org/search?q=0xAF2E5D05D21BA845).
Proposals and bug reports are welcome in the [issue tracker](https://github.com/st3b1t/SatoshiTop/issues).
Released under the [MIT License](LICENSE).

## Donate

Donate via Lightning Network (Bolt12) ⚡ to support new features and bug fixes.

![donate](https://github.com/st3b1t/st3b1t/raw/main/donate_bolt12.png)

lno1pgqppmsrse80qf0aara4slvcjxrvu6j2rp5ftmjy4yntlsmsutpkvkt6878s98hg39x6ct93flx6jjkpcygfnqzmap67azxk5m792zhs0mg50z8vqgpqc4ecv0ff9klzlrru7uz95jylq9nfhzc5fpk0ezgu6490tr6rrwcqx06a2clgplqdqzfgd3x4h960zypk9md35uxh4suz3frxcz9dckyfm0gs5hl5lgxt8mgawyt63nsu4lzz0pvs95j825qfsvyxcuy9ntytqa7ljz70pcqletnnuklslxgx7zrj8ylrqqertseym9scshtsgcqe0tlyfhwynug9qve279l8j6txr72qr7qrnjrkm3lh7v23vpwlk298jgf34jlrl46s
