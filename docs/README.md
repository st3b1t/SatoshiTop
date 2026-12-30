# SatoshiTop documentation

For an overview of **SatoshiTop**, see the [main README](../README.md).

## [Installing](install.md)

- [Precompiled binaries](install.md#precompiled-binaries)
- [Starting at boot](install.md#starting-at-boot): the systemd unit `satop.service`
- [Compile from source](install.md#compile-from-source)
- [Building on one machine, running on another](install.md#building-on-one-machine-running-on-another):
  the static musl build
- [Bash completion](install.md#bash-completion): `satop --completion`

## [Configuration](config.md)

- [Options](config.md#options): command line and environment variables
- [Authentication](config.md#authentication): cookie or user and password
- [Configuration file .satoprc](config.md#configuration-file-satoprc)
- [Examples](config.md#examples)
- [Bitcoin Core RPC Configuration](config.md#bitcoin-core-rpc-configuration):
  enabling RPC on the node, read-only access, a node on another machine

## [Using the interface](ui.md)

- [Elements](ui.md#name-of-elements): the names of the menu, tabs, pages and panels
- [Pages](ui.md#pages): dashboard, Settings, About
- [Keys](ui.md#keys)
- [Highlighting and zooming a panel](ui.md#highlighting-and-zooming-a-panel)
- [Starting on a panel](ui.md#starting-on-a-panel): `satop --show mempoolinfo`
- [Panels](ui.md#panels): a picture of each panel and what it shows

## [Explorer](explorer.md)

- [Requirements](explorer.md#requirements): what some nodes cannot answer, the Electrum server for the addresses
- [Configuration](explorer.md#configuration): turning the page on
- [Keys](explorer.md#keys): writing, opening a row, going back
- [Panels](explorer.md#panels): what can be looked for and what is shown of it

## [Mempool](mempool.md)

- [Requirements](mempool.md#requirements): the ZMQ channels and the RPC of the node, the Electrum server
- [Configuration](mempool.md#configuration): turning the page on, the addresses
- [Panels](mempool.md#panels): what each panel of the Mempool page shows

## [Electrum](electrum.md)

- [Configuration](electrum.md#configuration): turning the page on, the values of `electrumserver`
- [Panels](electrum.md#panels): what each panel of the Electrum page shows
- [Electrum protocol: 1.4, 1.6 and 1.7](electrum-protocol.md): what changes between versions

## [Tor](tor.md)

- [Configuration](tor.md#configuration): the control port and the cookie
- [Panels](tor.md#panels): what each panel of the Tor page shows

## [Showing SatoshiTop on the machine's console](console.md)

- [With --tty](console.md#with---tty): `satop --tty /dev/tty1`
- [Permissions on the tty device](console.md#permissions-on-the-tty-device)
- [With systemd-run](console.md#with-systemd-run)
- [Screen size: rows and columns](console.md#screen-size-rows-and-columns)
- [Limits of the Linux console](console.md#limits-of-the-linux-console)
- [Colors on other terminals](console.md#colors-on-other-terminals): `satop --dev-colors`

## [Development](development.md)

- [Requirements](development.md#requirements)
- [Code layout](development.md#code-layout)
- [Adding a feature](development.md#adding-a-feature): conventions, new node
  values, system metrics and panels
- [Test environment](development.md#test-environment): [fake mode](development.md#fake-mode),
  unit tests, regtest, a remote node through an SSH tunnel
- [Reporting a vulnerability](development.md#reporting-a-vulnerability): to the author, with PGP
