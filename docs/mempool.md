# Mempool

The Mempool page shows the transactions waiting to be confirmed as they reach the node: each one with its size and its fee rate, how fast they come in, and the next blocks they would fill.

It takes the transactions and the blocks from the ZMQ channels of Bitcoin
Core, the fee rates from its RPC, and the next blocks from an Electrum server.

Its panels are reached with the keys of every page (see [Highlighting and zooming a panel](ui.md#highlighting-and-zooming-a-panel)),
and `--show` starts on one of them (see [Starting on a panel](ui.md#starting-on-a-panel)).

## Configuration

The page is off by default. Turn it on in the `[pages]` section of `~/.satoprc`, after the options:

```ini
[pages]
mempool = on
```

For one run, `--pages mempool=on` turns it on too (see [Pages](config.md#pages)).

With nothing else set, **SatoshiTop** takes the channels from the host of `rpcconnect`
(see [ZMQ channels of Bitcoin Core](#zmq-channels-of-bitcoin-core)) and asks the Electrum server at
`127.0.0.1:50001`. For another server, and for the time IncomingTransactions
shows, in `~/.satoprc`, before the sections:

```ini
electrumserver = 192.168.1.10:50001
incomingtxhist = 120
```

The same values can be given on the command line or in the environment (see [Options](config.md#options)).

To start on the Mempool page, with the page on in `[pages]`:

```sh
satop --show mempool
```

With the page off this is an error, and **SatoshiTop** never connects to the ZMQ
channels. The panel of the dashboard with the memory in use is another one,
`mempoolinfo`.

## Requirements

Each panel has its own source; the others work without it:

| source | needed by |
|---|---|
| [ZMQ channels of Bitcoin Core](#zmq-channels-of-bitcoin-core) | Treemap, IncomingTransactions, RecentTransactions |
| [RPC of Bitcoin Core](config.md#authentication) | the fee rates of the transactions, and their colors |
| [Electrum server](#electrum-server) | NextBlocks |

### ZMQ channels of Bitcoin Core

The node publishes its new blocks and transactions on two ports, and **SatoshiTop**
connects to them. Each side has its own file, and the same two keys in both:

| machine | file | the address is |
|---|---|---|
| Bitcoin node | `bitcoin.conf` | where the node listens: `127.0.0.1` for programs on the node only, `0.0.0.0` for other machines too |
| **SatoshiTop** | `~/.satoprc` | where **SatoshiTop** finds the node: its IP, never `0.0.0.0` |

Both lines are needed in `bitcoin.conf`; restart the node after adding them.

**On the same machine**, in `bitcoin.conf`:

```ini
zmqpubrawblock=tcp://127.0.0.1:28332
zmqpubrawtx=tcp://127.0.0.1:28333
```

**SatoshiTop** needs nothing: these are its defaults.

**On two machines**, such as the node at `192.168.1.10` and **SatoshiTop** on another
one, in `bitcoin.conf` of the node:

```ini
zmqpubrawblock=tcp://0.0.0.0:28332
zmqpubrawtx=tcp://0.0.0.0:28333
```

In `~/.satoprc` of the other machine, the IP of the node:

```ini
rpcconnect = 192.168.1.10
```

**SatoshiTop** looks for the channels on the host of `rpcconnect`, at the ports 28332
and 28333. Only when they are elsewhere, such as on other ports, write them in
full:

```ini
zmqpubrawblock = tcp://192.168.1.10:29332
zmqpubrawtx = tcp://192.168.1.10:29333
```

The channels have no password: in the firewall of the node, open the two ports
only to your network.

To check what the node publishes, on the node:

```sh
bitcoin-cli getzmqnotifications
```

The answer must have `pubrawblock` and `pubrawtx`, with the addresses of `bitcoin.conf`.

### Electrum server

NextBlocks reads the fee rates of the whole mempool from an Electrum server:
it has no part in the ZMQ channels, and the other panels do not need it. The
server must speak version 1.6 of the protocol, as Fulcrum does, on a plain TCP
port, in `fulcrum.conf`:

```ini
tcp = 127.0.0.1:50001
```

For a server on another machine, `tcp = 0.0.0.0:50001`. Electrs, which speaks
version 1.4, does not work (see [Electrum server](config.md#electrum-server)).

## Panels

Four panels. All but NextBlocks start empty with `satop`: the node publishes
only what is new, not the transactions it already has. Until something comes,
they show the addresses **SatoshiTop** listens to and the lines `bitcoin.conf` needs;
while the node loads its mempool after a start, `loading mempool`. The places
below are the defaults: the `[layout.mempool]` section turns the panels on or off and moves them (see [Layouts](config.md#layouts)).

- **Treemap**, on the left: the transactions that came and are not confirmed
  yet, each a square as large as its size, with the border in the color of
  its fee rate, gray until it is known. In the larger ones, the fee rate and
  under it the size in vB (`35k`); the small ones are gathered by fee rate in
  the `■`. The whole panel is worth a block of 1 MvB, or more when they do not
  fit. A new block takes away its transactions. The title counts them and
  gives their size; the last row is the legend of the colors, in sat/vB.
  Without colors each fee rate has its own glyph.
- **NextBlocks**, top right: the blocks the whole mempool of the Electrum
  server would fill now, the next one on the right, in the colors of Blocks.
  Inside each, its median fee rate, then the lowest and the highest; under it
  the average wait, such as `+10min`. A rate below 1 sat/vB is shown as `<1`.
  When the server has a new block they slide right, as in Blocks: the next one
  goes out, then a new one appears on the left. The server refreshes its data
  only every few seconds: until then the mined block is left out.
  The title gives how many are shown out of all, such as `(3 of 45)`: a wider
  panel shows more, up to 6. When the server cannot be reached, its error in
  red.
- **IncomingTransactions**, below it: the vB per second that entered the
  mempool in the last hour, or in the minutes of `incomingtxhist`: one point a
  minute, each the average of 150 seconds, growing from the right; in the
  title, the rate now. Below, how long ago in minutes and hours (`-50m`,
  `-1h`); `0` is now. The level line is at 1667 vB/s, what the blocks can
  clear (1 MvB every 10 minutes): above it the mempool grows, and the line
  turns from green to yellow, orange and red. While the node loads its
  mempool the line already drawn stays, with a gap.
- **RecentTransactions**, bottom right: the last ones, the newest first: txid,
  sum of the outputs (`Amount(BTC)`), virtual size in vB (`VSize`) and fee
  rate in sat/vB (`Fee(SvB)`, `—` until it is known), which has its color in
  Treemap. The title gives how many come each second, over
  the last 30. The txid is whole where it fits, as when the panel fills the
  page. On a narrow panel VSize is left out first, then Amount.
