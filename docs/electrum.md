# Electrum

The Electrum page shows the state of an Electrum server, whether it answers and how fast, its chain tip beside the one of Bitcoin Core, its fee estimates and mempool, and the other servers it knows.

**SatoshiTop** speaks **version 1.6** of the Electrum protocol; what changes between
versions 1.4, 1.6 and 1.7 is in [Electrum protocol](electrum-protocol.md).

Its panels are reached with the keys of every page (see [Highlighting and zooming a panel](ui.md#highlighting-and-zooming-a-panel)),
and `--show` starts on one of them (see [Starting on a panel](ui.md#starting-on-a-panel)).

## Configuration

The page is off by default. Turn it on in the `[pages]` section of `~/.satoprc`, after the options:

```ini
[pages]
electrum = on
```

For one run, `--pages electrum=on` turns it on too (see [Pages](config.md#pages)).

The address of the server goes in `electrumserver`, before the sections:

```ini
electrumserver = 127.0.0.1:50001
```

NextBlocks of the [Mempool page](mempool.md) and the addresses of the [Explorer page](explorer.md#electrum-server) read the same server, with this page on or off.

`electrumserver` is `HOST:PORT`, the plain TCP port of the server:

| value | server |
|---|---|
| `127.0.0.1:50001` | on the same machine, the default |
| `192.168.1.10:50001`, `mynode.local:50001` | on another machine of the network, by address or name |
| `[::1]:50001` | an IPv6 address, in brackets |

`50001` is the TCP port of Fulcrum on mainnet. The SSL port
(`50002`) and onion addresses do not work. The same value can be given with
`--electrumserver` or `ELECTRUMSERVER`; the details are in [Electrum server](config.md#electrum-server).

To start on the Electrum page with a server on another machine of the
network, with the page on in `[pages]`:

```sh
satop --electrumserver=192.168.1.10:50001 --show electrum
```

With the page off, `satop` stops with the error
`invalid show 'electrum' from command line: the electrum page is off in [pages]`.

## Panels

Five panels. Before the first answer of the server they are empty, except
for the address in ElectrumAddress; when the server cannot be reached, Server
shows the error in red, such as
`Connection error: 127.0.0.1:50001 Connection refused`, and the others stay
as they are before the first answer until it answers again. The places below
are the defaults: the `[layout.electrum]` section turns the panels on or off and moves them (see [Layouts](config.md#layouts)).

- **ChainTip**, top left: the height of the server and of Bitcoin Core,
  whether the server is in sync (`in sync`, `1 block behind`), and the time
  since its last block. A new block shows at once, as the server announces it.
- **Server**, below it: `Status: connected` with the time of a `server.ping`,
  such as `(ping 1.5 ms)`, or its error in red; then the server software, the
  protocol in use with the versions the server supports, network, pruning,
  donation address, then its banner.
- **Fees**, top right: the fee estimates for the next 1, 3 and 6
  blocks, the minimum fees of the mempool and of relay, then the size of the
  mempool by fee rate, in bands of sat/vB. The title gives the size of the
  whole mempool.
- **Peers**: the other servers this one knows, by host: IP, protocol
  version (`Protocol`), TCP and SSL ports (`-` not offered, `def` on the default port),
  pruning. Green are those with a TCP port. The title counts them. On a
  narrow panel the IP is left out first, then the columns on the right.
- **ElectrumAddress**, across the bottom: the hosts and ports the server
  announces (`Host:`), then the address **SatoshiTop** connects to (`Address:`).
