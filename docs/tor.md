# Tor

The Tor page shows the state of the Tor daemon of the node: its version,
bootstrap and network, its bandwidth, circuits, entry guards, onion
services and the streams of the applications that use it. It reads them from the control port of Tor, as [Nyx](https://nyx.torproject.org).

## Configuration

The page is off by default. Turn it on in `[pages]` of `~/.satoprc`, after
the options:

```ini
[pages]
tor = on
```

For one run, `--pages tor=on` turns it on too (see [Pages](config.md#pages)).
It connects to `127.0.0.1:9051`. Tor needs its control port open, with
cookie authentication, in `/etc/tor/torrc`, as on MiniBolt:

```
ControlPort 9051
CookieAuthentication 1
```

The user running `satop` must be able to read the cookie, which tor writes
readable by its group only. On Debian and Ubuntu the group is `debian-tor`:

```sh
sudo usermod -aG debian-tor $USER     # then log in again
```

`satop` takes the path of the cookie from tor. To give another control port
or cookie, in `~/.satoprc`:

```ini
torcontrol = 127.0.0.1:9051
torcookiefile = /run/tor/control.authcookie
```

The same values can be given with `--torcontrol` and `--torcookiefile`, or
`TORCONTROL` and `TORCOOKIEFILE` (see [Options](config.md#options)).

- Only the cookie works: a control port with a password
  (`HashedControlPassword`) gives an error on the page.
- The connection stays open; the values are read again every `intervalrpc`,
  each request waiting up to `rpcclienttimeout`. When it drops, `satop` opens
  it again at the next refresh.
- With the page off, `satop` never connects to Tor.

## Panels

Six panels. Before the first answer of Tor they are empty; when Tor cannot
be reached, Status shows the error in red, such as
`Connection error: 127.0.0.1:9051 Connection refused`, and the others stay
empty until it answers again. A value Tor does not give shows its error in
red, the others stay. The places below are the defaults: the `[layout.tor]`
section turns the panels on or off and moves them (see [Layouts](config.md#layouts)).

- **Status**, top left, with the `Nickname` of the torrc in the title when
  it has one: the version of Tor and what the directory authorities say of
  it (`recommended`, `new`, `obsolete`, …), the newest recommended version
  when it differs, uptime, network (`up` or `down`), `Bridges: on` when the
  torrc has `UseBridges 1`, whether a circuit is established, how old the
  consensus is, whether Tor is dormant, its SOCKS port, the control port
  `satop` reads and last the [bootstrap](#bootstrap).
  - The consensus is the list of the relays of the network, signed every
    hour: `fresh` in green, `valid` in yellow once Tor should have a newer
    one, `expired` in red when Tor can no longer build circuits with it.
  - The SOCKS port is the one to give the applications, such as `proxy=` in
    `bitcoin.conf`; `off` in yellow when Tor has none.
  - When the panel is short, the control port goes first, then the SOCKS
    port, dormant, uptime, the recommended version, a fresh consensus and
    network.
- **Bandwidth**, top right: the traffic in and out per second, as two
  sparklines, with the bytes since Tor started. The title gives the
  `BandwidthRate` and `BandwidthBurst` limits of the torrc.
- **Circuits**, below Status: how many circuits by state, then by purpose,
  built and in total. The title counts them.
- **Guards**, below Bandwidth: the entry guards, by nickname, state (`up`
  green, `down` red, `never-connected` dimmed) and fingerprint; those up come
  first. The title counts those up.
- **OnionServices**, bottom left: the onion services of the torrc, by the
  name of their directory, each port with its target. The title gives how
  many there are and the circuits of the services.
- **Streams**, below Circuits: the connections the applications of the node
  open through Tor, such as bitcoind to its peers. The first row counts them
  by application, guessed from the port (`bitcoin` for 8333, `lightning` for
  9735, `electrum` for 50001 and 50002, otherwise the port), then one row
  each: target, application and status (`open` green, `connecting` dimmed,
  `failed` or `closed` red), the open ones first. The title counts them and
  those open. `no streams` means no application is using Tor.

### Bootstrap

The bootstrap is how far Tor has come in joining the Tor network since it
started. Until it reaches 100% Tor builds no circuit: no traffic goes through
it and its onion services cannot be reached. Status shows:

- `Bootstrap: 75% enough_dirinfo`: the progress and the name of the phase,
  yellow until 100%, then green when Tor is ready;
- a bar of the progress;
- below 100%, what Tor is doing, such as `Handshaking with a relay`;
- in red, the problem Tor reports when it is stuck, such as `Connection refused`.

When it stays at the same phase:

- below 75%, Tor cannot reach the network or download the consensus: a
  firewall, no connection, or a wrong clock;
- at 75%, Tor knows the network but cannot build a circuit: its guards cannot
  be reached, or its version is too old (`obsolete` in Version).
