# Electrum protocol: 1.4, 1.6 and 1.7

What changes between versions 1.4 (with 1.4.1, 1.4.2 and 1.4.3), 1.6 and 1.7
of the Electrum protocol, the JSON-RPC protocol between light wallets and
servers such as Electrs and Fulcrum. **SatoshiTop** speaks version 1.6 only. The
source is the [Electrum protocol specification](https://electrum-protocol.readthedocs.io/);
what does not come from it is marked.

There is **no version 1.5**: 1.6 comes right after 1.4.3.

## Methods that change

"=" same as the previous version, "—" not there.

| method | 1.4.x | 1.6 | 1.7 |
|---|---|---|---|
| `server.version` | only the first one of the connection is accepted | must be the **first message**; extra arguments are ignored | = |
| `server.ping` | `server.ping()` (result `null` in ElectrumX; not in the specification) | = | `server.ping(pong_len=0, data="")` → `{data}`; also as a notification |
| `server.features` | with `hash_function` | = | without `hash_function` |
| `blockchain.block.headers` | `{count, hex, max}`, headers joined | `{count, headers, max}`, a list | = |
| `blockchain.estimatefee` | `(number)` | `(number, mode=None)` | = |
| `blockchain.relayfee` | `()` → BTC/kvB | — | — |
| `mempool.get_info` | — | `{mempoolminfee, minrelaytxfee, incrementalrelayfee}` | = |
| `blockchain.transaction.broadcast_package` | — | `(raw_txs, verbose=false)` | = |
| `blockchain.transaction.testmempoolaccept` | — | — | `(raw_txs)` |
| `mempool.recent` | — | — | `()` |
| `blockchain.scripthash.get_balance`, `get_history`, `get_mempool`, `listunspent`, `subscribe` | yes | yes, mempool in canonical order | — |
| `blockchain.scripthash.unsubscribe` | from 1.4.2 | = | — |
| `blockchain.scriptpubkey.*` (the same six methods) | — | — | yes |
| `blockchain.outpoint.subscribe`, `get_status`, `unsubscribe` | — | — | yes |
| `blockchain.name.get_value_proof` | from 1.4.3, Namecoin only | = | = |

The same in all three: `blockchain.block.header` (with `cp_height`),
`blockchain.headers.subscribe` (always `{hex, height}`),
`blockchain.transaction.broadcast`, `get`, `get_merkle`, `id_from_pos`,
`mempool.get_fee_histogram`, `server.add_peer`, `server.banner`,
`server.donation_address`, `server.peers.subscribe`.

## From 1.4 to 1.6

### Within 1.4.x

- **1.4.1:** `block.header` and `block.headers` cut the AuxPoW data when
  `cp_height` is not zero. Not relevant to Bitcoin.
- **1.4.2:** new `blockchain.scripthash.unsubscribe`, `true` if the script was
  subscribed (`false` also when the server had dropped the subscription).
- **1.4.3:** new `blockchain.name.get_value_proof`, only for coins with a name
  index.

### 1.6

- **Negotiation:** `server.version` must be the first message of the
  connection (in 1.4 only the first one was accepted). The server must accept
  and ignore extra arguments. The specification marks this as a breaking
  change; the new format of `block.headers` (below) breaks 1.4 clients too.
- **Status of a script hash:** mempool transactions enter it in
  `(-height, tx_hash)` order, first those with height `0` (all inputs
  confirmed), then those with `-1`. In 1.4 the order was not defined, so two
  servers could give different statuses for the same history.
- `blockchain.scripthash.get_mempool` gives the transactions in the same order
  as the status.
- `blockchain.estimatefee(number, mode=None)`: `mode` goes to bitcoind's
  `estimatesmartfee` as `estimate_mode`; without it bitcoind decides. The
  result is still in BTC/kB, `-1` without an estimate.
- `blockchain.block.headers`: the `hex` string with every header joined
  becomes the `headers` list, one hexadecimal header each. With `cp_height`,
  `root` and `branch` stay.
- **New `mempool.get_info`**, every value in BTC/kvB:
  - `mempoolminfee`: the dynamic minimum fee, the higher of `minrelaytxfee`
    and the mempool minimum
  - `minrelaytxfee`: the configured minimum relay fee
  - `incrementalrelayfee`: the minimum increment for replacements and mempool
    limits
- **New `blockchain.transaction.broadcast_package`** (bitcoind's
  `submitpackage`): a child with its parents, in topological order, the child
  last. Result `{success, errors?}` (`errors`: a list of `{txid, error}`);
  with `verbose=true` the raw answer of bitcoind, not stable. Works from
  Bitcoin Core 28.0.
- **Removed `blockchain.relayfee`:** use the `minrelaytxfee` field of
  `mempool.get_info`, in the same unit.

## From 1.6 to 1.7

- **From script hash to scriptPubKey:** the six `blockchain.scripthash.*`
  methods are removed and replaced by `blockchain.scriptpubkey.*`, which take
  the scriptPubKey in hexadecimal. `sha256(scriptPubKey) == scripthash`
  (bytes reversed in the hexadecimal string).
- **Notifications of `scriptpubkey.subscribe`** still carry the **script
  hash** (`blockchain.scriptpubkey.subscribe(scripthash, status)`), so the
  client keeps a map from script hash to scriptPubKey.
- **Notifications after a reorg:** one arrives even when the status does not
  change, when a reorg moves a relevant transaction to another block at the
  same height.
- **Objects instead of arrays:**

  | method | 1.6 (`scripthash.*`) | 1.7 (`scriptpubkey.*`) |
  |---|---|---|
  | `get_history` | `[{height, tx_hash, fee?}, …]` | `{"history": [...]}` |
  | `get_mempool` | `[{height, tx_hash, fee}, …]` | `{"history": [...]}` |
  | `listunspent` | `[{height, tx_pos, tx_hash, value}, …]` | `{"utxos": [...]}` |
  | `get_balance` | `{confirmed, unconfirmed}` | = |
  | `subscribe` | status | = |
  | `unsubscribe` | `true`/`false` | = |

- **History too long:** `get_history` and `subscribe` answer with JSON-RPC
  error code `10001` when the server refuses a script with thousands of
  transactions. Before 1.7 the error code was not standard.
- **`server.ping`:** signature `server.ping(pong_len=0, data="")`, result
  `{data}` with `data` exactly `pong_len` hexadecimal characters. It can also
  be sent as a notification (no answer): by the client as a request or a
  notification, by the server only as a notification. It is meant against
  traffic analysis.
- **`server.features`:** the `hash_function` field is gone.
- **New methods:**
  - `blockchain.outpoint.subscribe(tx_hash, txout_idx, spk_hint)`: follows
    one output. Status `{funder_height?, spender_txhash?, spender_height?}`,
    a notification at every change (mempool, confirmation, reorg, RBF).
    `spk_hint` is the scriptPubKey of the output, for light servers. The
    server may drop subscriptions whose output was spent more than about 100
    blocks ago.
  - `blockchain.outpoint.get_status(tx_hash, txout_idx, spk_hint)`: the same
    status without a subscription.
  - `blockchain.outpoint.unsubscribe(tx_hash, txout_idx)`.
  - `blockchain.transaction.testmempoolaccept(raw_txs)`: for each
    transaction, in the order given, `{txid, wtxid, allowed?, reason?}`; at
    least 25 transactions accepted.
  - `mempool.recent()`: the last 10 transactions that entered the mempool, in
    any order, `[{txid, fee, vsize}, …]` with `fee` in satoshi and `vsize` in
    vbytes; fewer than 10 when the mempool is almost empty.

## Negotiating 1.4 to 1.7

The client sends as its first message
`server.version("satop/x.y.z", ["1.4", "1.7"])`. The server picks
`min(client.max, server.max)` and closes the connection if that is below
`max(client.min, server.min)`; the answer
`[server_software_version, protocol_version]` tells which methods to use:

| needed | 1.4.x | 1.6 | 1.7 |
|---|---|---|---|
| minimum relay fee | `blockchain.relayfee` | `mempool.get_info` | `mempool.get_info` |
| headers in batches | `hex` field | `headers` field | `headers` field |
| balance and history | `scripthash.*`, arrays | `scripthash.*`, arrays | `scriptpubkey.*`, objects |
| last mempool transactions | — | — | `mempool.recent` |
| ping | `server.ping()` | `server.ping()` | `server.ping(pong_len, data)` |

Which versions Electrs and Fulcrum support is not in the specification:
check it on the server.
