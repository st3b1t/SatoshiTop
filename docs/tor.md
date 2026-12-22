# Tor

The Tor page shows the state of the tor daemon of the node: its version,
bootstrap and network, its bandwidth, circuits, entry guards and onion
services. It reads them from the control port of tor, as
[Nyx](https://nyx.torproject.org) does, and only reads: it never changes the
configuration of tor.

Its panels are reached with the keys of every page (see [Highlighting and zooming a panel](ui.md#highlighting-and-zooming-a-panel)),
and `--show` starts on one of them (see [Starting on a panel](ui.md#starting-on-a-panel)).

## Configuration

The page is off by default. Turn it on in `[pages]` of `~/.satoprc`, after
the options:

```ini
[pages]
tor = on
```

For one run, `--pages tor=on` turns it on too (see [Pages](config.md#pages)).
It connects to `127.0.0.1:9051`. tor needs its control port open, with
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
- With the page off, `satop` never connects to tor.

## Panels

Five panels. Before the first answer of tor they are empty; when tor cannot
be reached, Status shows the error in red, such as
`Connection error: 127.0.0.1:9051 Connection refused`, and the others stay
empty until it answers again. A value tor does not give shows its error in
red, the others stay. The places below are the defaults: the `[layout.tor]`
section turns the panels on or off and moves them (see [Layouts](config.md#layouts)).

- **Status**, top left: the version of tor and what the directory
  authorities say of it (`recommended`, `new`, `obsolete`, …), the newest
  recommended version when it differs, uptime, network (`up` or `down`),
  whether a circuit is established, whether tor is dormant, the
  [bootstrap](#bootstrap) with its progress bar and, until it is done, what
  tor is doing; last, the control port.
- **Bandwidth**, top right: the traffic in and out per second, as two
  sparklines, with the bytes since tor started. The title gives the
  `BandwidthRate` and `BandwidthBurst` limits of the torrc.
- **Circuits**, below Status: how many circuits by state, then by purpose,
  built and in total. The title counts them.
- **Guards**, below Bandwidth: the entry guards, by nickname, state (`up`
  green, `down` red, `never-connected` dimmed) and fingerprint; those up come
  first. The title counts those up.
- **OnionServices**, bottom left: the onion services of the torrc, by the
  name of their directory, each port with its target. The title gives how
  many there are and the circuits of the services.

### Bootstrap

The bootstrap is how far tor has come in joining the Tor network since it
started. Until it reaches 100% tor builds no circuit: no traffic goes through
it and its onion services cannot be reached. Status shows:

- `Bootstrap: 75% enough_dirinfo`: the progress and the name of the phase,
  yellow until 100%, then green when tor is ready;
- a bar of the progress;
- below 100%, what tor is doing, such as `Handshaking with a relay`;
- in red, the problem tor reports when it is stuck, such as `Connection refused`.

When it stays at the same phase:

- below 75%, tor cannot reach the network or download the consensus: a
  firewall, no connection, or a wrong clock;
- at 75%, tor knows the network but cannot build a circuit: its guards cannot
  be reached, or its version is too old (`obsolete` in Version).
