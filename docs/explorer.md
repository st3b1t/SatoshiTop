# Explorer

The Explorer page looks for the blocks, the transactions and the addresses of the chain, and goes from one to the other. Blocks and transactions come from the RPC of Bitcoin Core, what an address holds from an Electrum server.

## Configuration

The page is off by default. Turn it on in the `[pages]` section of `~/.satoprc`, after the options:

```ini
[pages]
explorer = on
```

For one run, `--pages explorer=on` turns it on too (see [Pages](config.md#pages)).

For the addresses, give the [Electrum server](#electrum-server) in `electrumserver`, before the sections:

```ini
electrumserver = 127.0.0.1:50001
```

## Requirements

| source | needed by |
|---|---|
| [RPC of Bitcoin Core](#bitcoin-core) | the whole page |
| [Electrum server](#electrum-server) | the balance and the history of an address |

### Bitcoin Core

Any node will do, but some cannot answer everything:

| node | what is missing |
|---|---|
| without `txindex=1` in `bitcoin.conf` | a confirmed transaction is not found by writing its txid; it opens from its block, from an address, or from a transaction that spends it |
| pruned | the blocks it deleted, with their transactions |
| older than Bitcoin Core 24 | the fee and the inputs of the confirmed transactions |

With an `rpcwhitelist`, add the methods of the page (see [Read-only access](config.md#read-only-access)).

### Electrum server

Bitcoin Core has no index of the addresses: an Electrum server has. It is needed only for them, and the [Electrum page](electrum.md) can stay off.

- It must speak version 1.6 of the protocol on a plain TCP port, as Fulcrum does; Electrs, SSL ports and onion addresses do not work (see [Electrum server](config.md#electrum-server)).
- It must follow the same chain as the node, which opens the transactions of the history.
- **SatoshiTop** connects to it at the first search of an address, not before.
- Who runs the server sees the addresses looked for, and the connection is not encrypted: use your own, on your machine or network.

Without a server an address shows its type and script alone.

## Keys

Letters, digits and `:` write in Search at once, on this page only:

| key | action |
|---|---|
| `Enter` | look for the text; without a new text, open the chosen row; with the text deleted, go back to the latest blocks |
| `↑` `↓` | choose a row of Results |
| `PageUp` `PageDown` | the same, a page at a time |
| `Backspace` | delete the last character |
| `q` | quit, only with the field empty; `Ctrl-C` always does |

`←`, `→`, `Esc` and `Ctrl-L` do as on [every page](ui.md#keys). The panels are not highlighted nor zoomed: `--show explorer_results` starts with Results filling the page.

## Panels

### Search

The text and, below it, how it is read:

| text | it is |
|---|---|
| only digits | the height of a block |
| 64 hexadecimal digits | the hash of a block or a txid |
| a txid, `:` and a number | an output of the transaction, from 0: it opens the transaction with that output already chosen |
| an address | an address of the chain of the node: the node checks it |

After opening a row it shows the height, hash, txid or address that is open; the first character written then takes its place, but `:` is added to it, to go on with the index of an output.

### Results

The main keys are on the right of its title, where there is room, unless `hideshortcuts` hides them (see [Options](config.md#options)); on its lower border, the hash, txid or address of the chosen row, whole, where it fits. At the start, the last 5 blocks: `↓` on the last one adds 5 older ones, each read whole by the node from its disk. A result stays as it was when it was opened: look for it again to update it.

- **Block:** its place in the chain, size, reward and fee rates, average and by percentage of its weight; the node gives the latter in whole sat/vB. Below, the blocks before and after it, which can be opened, the one after already chosen so that `Enter` goes on along the chain, and its transactions, the fee rate in the colors of the [Treemap](mempool.md#panels). Their amounts and fees are asked as they come on the screen, and show `—` until then. `[Show QRCode]`, above everything, opens the QR code of its hash, as the one of an address.
- **Transaction:** its fee and size, then its block, which can be opened. Below, its inputs on the left and its outputs on the right: each row opens what it shows. An input has the address it spends from and, below it, after `└`, the output it spends (`txid:index`), the one that paid that address, which opens that transaction with the output already chosen; an output has its address. In the mempool, only the first 100 inputs have their amounts. `[Show QRCode]`, above everything, opens the QR code of the txid, as the one of an address.
- **Address:** its type, the instructions of its script, the confirmed balance, what the mempool adds to it or takes, and how many transactions it has; they are listed below, the newest first, and can be opened. The date is the one of its block, in UTC, with the time where the txids are whole, and the amount what it adds to the address, or takes if negative. Both are asked to the node as the rows come on the screen, and stay `—` where the node does not have the transaction; in the mempool there is no date. A history of more than about ten thousand transactions is too long to be listed: only the balance is shown. `[Show QRCode]`, above everything and chosen at first, opens the QR code of the address above the page; `Enter` or `Esc` closes it. It needs a terminal of 21 rows, or of 64x35 on the Linux console.
