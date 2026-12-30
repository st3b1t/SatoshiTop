# Tor

The Tor page shows the state of the Tor daemon of the node: its version,
bootstrap and network, its bandwidth, circuits, entry guards, onion
services and the streams of the applications that use it. It reads them from the control port of Tor, as [Nyx](https://nyx.torproject.org).

## Configuration

The page is off by default. Turn it on in the `[pages]` section of `~/.satoprc`, after the options:

```ini
[pages]
tor = on
```

For one run, `--pages tor=on` turns it on too (see [Pages](config.md#pages)).

It connects to `127.0.0.1:9051`. Tor needs its control port open, with
cookie authentication, in `/etc/tor/torrc`:

```
ControlPort 9051
CookieAuthentication 1
```

The user running `satop` must be able to read the cookie, which tor writes
readable by its group only. On Debian and Ubuntu the group is `debian-tor`:

```sh
sudo usermod -aG debian-tor $USER     # then log in again
```

**SatoshiTop** takes the path of the cookie from tor. To give another control port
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
  each request waiting up to `rpcclienttimeout`. When it drops, **SatoshiTop** opens
  it again at the next refresh.
- With the page off, **SatoshiTop** never connects to Tor.

## Panels

Six panels. Before the first answer of Tor they are empty; when Tor cannot
be reached, Status shows the error in red, such as
`Connection error: 127.0.0.1:9051 Connection refused`, and the others stay
empty until it answers again. A value Tor does not give shows its error in
red, the others stay. The places below are the defaults: the `[layout.tor]`
section turns the panels on or off and moves them (see [Layouts](config.md#layouts)).

- **Status**, top left, with the `Nickname` of the torrc in the title: the
  version of Tor and what the directory authorities say of it (`recommended`,
  `obsolete`, …), the recommended version when it differs, uptime, network,
  `Bridges: on` with `UseBridges 1`, circuit established, the age of the
  consensus, dormant, the SOCKS port, the control port and the
  [bootstrap](#bootstrap).
  - The consensus is the list of the relays, signed every hour: `fresh` in
    green, `valid` in yellow once a newer one is due, `expired` in red when
    Tor can no longer build circuits with it.
  - The SOCKS port is the one for the applications, such as `proxy=` in
    `bitcoin.conf`; `off` in yellow when Tor has none.
  - When the panel is short, the least useful lines go first, from the
    control port up.
- **Bandwidth**, top right: the traffic in and out per second, with the bytes
  since Tor started; the `BandwidthRate` and `BandwidthBurst` of the torrc in
  the title.
- **Streams**, below Status: the connections the applications open through
  Tor, such as bitcoind to its peers. The first row counts them by
  application, guessed from the port; then target, process and status of
  each, the open ones first. `bitcoin` is orange, `lightning` light magenta,
  `electrum` light cyan; the status `open` green, `connecting` dimmed,
  `failed` red.
- **Guards**, below Bandwidth: the entry guards, those up first: nickname,
  status (`up` green, `down` red, `never` dimmed when never connected),
  address, country and fingerprint. Address and country come from the
  consensus, asked again only when it or the guards change; `—` when the
  consensus does not list the guard. A narrow panel leaves out the
  fingerprint, then the address.
- **OnionServices**, bottom left: the onion services of the torrc, by the
  name of their directory, each port with its target.
- **Circuits**, bottom right: one row per circuit, the built ones first:
  purpose, age and path from the guard. Colored by purpose: `svc` green for
  the onion services of the torrc, `cli` light blue for those of others, such
  as the onion peers of bitcoind, `hsdir` cyan, `general` plain. A circuit
  being built is dimmed, a failed one red; a wide panel adds its status.

### Bootstrap

The bootstrap is how far Tor has come in joining the Tor network since it
started. Until it reaches 100% Tor builds no circuit: no traffic goes through
it and its onion services cannot be reached. Status shows:

- `Bootstrap: enough_dirinfo`: the name of the phase in yellow, `done` in
  green when Tor is ready;
- a bar with the percent;
- below 100%, what Tor is doing, such as `Handshaking with a relay`;
- in red, the problem Tor reports when it is stuck, such as `Connection refused`.

When it stays at the same phase:

- below 75%, Tor cannot reach the network or download the consensus: a
  firewall, no connection, or a wrong clock;
- at 75%, Tor knows the network but cannot build a circuit: its guards cannot
  be reached, or its version is too old (`obsolete` in Version).
