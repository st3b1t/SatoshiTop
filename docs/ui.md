# Using the interface

The elements of the screen and their names, the pages of **SatoshiTop**, the keys
that move between them, highlighting and zooming the panels of a page, and
what each panel of the dashboard shows.

## Name of Elements

```
 tab 1 │ tab 2 │ tab 3                                                      ← menu
╭ page 1 ┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄╮
┆┌panel 1───────────────────────────┐┌panel 2─────────┐┌panel 3─────────┐┆
┆│                                  ││                ││                │┆
┆│          layout config           ││ layout config  ││ layout config  │┆
┆│            0,0,20,20             ││   0,20,20,10   ││   0,30,20,10   │┆
┆│                                  ││                ││                │┆
┆└──────────────────────────────────┘└────────────────┘└────────────────┘┆
┆┌panel 4─────────────────────────────────────────────┐┌panel 5─────────┐┆
┆│                                                    ││                │┆
┆│                   layout config                    ││ layout config  │┆
┆│                     20,0,20,30                     ││  20,30,20,10   │┆
┆│                                                    ││                │┆
┆└────────────────────────────────────────────────────┘└────────────────┘┆
╰┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄╯
```

| element | what it is |
|---|---|
| menu | the first row: one tab per page
| tab | an entry of the menu; `←` `→` move between tabs |
| page | what is below the menu: the dashboard, Settings, About |
| panel | a box with a border and a title: Cpu, Fees, `↑` `↓` move between panels |

The numbers in each panel are its place in `[layout]`: row, column, height and width, in cells of the 40x40 grid (see [Layouts](config.md#layouts)).

## Keys

| key | action |
|---|---|
| `←` `→` | previous or next tab, round from one end to the other |
| `↑` `↓` | highlight the previous or next panel of the page |
| `Enter` | make the highlighted panel fill the page |
| `Esc` | back one step: from the zoomed panel to the whole page, then to no panel highlighted |
| `Ctrl-L` | clear the screen and draw it again in full, as `intervalredraw` does by itself (see [Options](config.md#options)) |
| `q`, `Ctrl-C` | quit |

On the Explorer page the keys write in its search field and choose its results (see [Explorer](explorer.md#keys)).

`Esc` does not quit. While the [autoplay](#autoplay) runs, the arrows,
`Enter` and `Esc` stop it.

## Highlighting and zooming a panel

`↑` and `↓` go through the panels of the current page in reading order, top
to bottom and then left to right, and round from one end to the other; on the
dashboard, the Tor, Electrum, Mempool and Explorer pages, by the row and column of each panel in
its layout section, skipping the panels that are off. The
highlighted panel has its border and title in bold white. With no panel
highlighted, the first `↓` picks the first panel and the first `↑` the last.


`Enter` makes the highlighted panel fill the whole page below the menu, and
hides the other panels; charts and tables are drawn again at the larger
size. In a zoomed panel, `↑` and `↓` move to the previous or next panel, still
zoomed. `Esc` goes back to the whole page with the same panel highlighted, and
a second `Esc` clears the highlight. Changing tab with `←` or `→` clears both.

## Starting on a panel

**SatoshiTop** starts on the whole dashboard. The option `--show` (environment
`SHOW`, `show` in `~/.satoprc`; see [Options](config.md#options)) starts with a panel filling its page, as
after `Enter`; `Esc` then goes back to the whole page. With the name of a page,
it starts on that page whole, with no panel highlighted.

```sh
satop --show mempoolinfo           # the dashboard, MempoolInfo filling it
SHOW=blocks satop                  # with the environment variable: Blocks filling the dashboard
satop --show settings              # the Settings page, whole
```

To start on the same panel every time, set it in `~/.satoprc`, before the
`[pages]` and layout sections:

```ini
show=fees                          # the dashboard, Fees filling it
```

A page is named as in `[pages]` (see [Pages](config.md#pages)). A panel is
named by its title in lowercase without spaces; on the Electrum page, after
`electrum_`, on the Tor page after `tor_`, on the Mempool page after `mempool_`, on the Explorer page after `explorer_`. The name of a panel gives its page:

| page | panels |
|---|---|
| `dashboard` | `cpu`, `ram`, `disks`, `network`, `temperature`, `processes`, `nodeinfo`, `fees`, `mempoolinfo`, `sysinfo`, `blocks`, `peers`, `nodeaddress` |
| `mempool` | `mempool_treemap`, `mempool_nextblocks`, `mempool_incomingtransactions`, `mempool_recenttransactions` |
| `explorer` | `explorer_search`, `explorer_results` |
| `electrum` | `electrum_chaintip`, `electrum_server`, `electrum_fees`, `electrum_peers`, `electrum_electrumaddress` |
| `tor` | `tor_status`, `tor_bandwidth`, `tor_circuits`, `tor_guards`, `tor_onionservices`, `tor_streams` |
| `settings` | `options`, `pages`, `layout`, `layout.tor`, `layout.electrum`, `layout.mempool`, `layout.explorer` |
| `about` | — |

Names are not case sensitive. Any other value stops `satop`
with an error that lists the valid ones (see [Options](config.md#options)).
So does a page that is off, a panel of a page that is off, or a panel that is
off in the layout section of its page. `mempool` is the page: up to version 3.1
it was the panel of the dashboard, now `mempoolinfo`.

## Autoplay

On a screen with no keyboard, **SatoshiTop** can show its pages and panels in turn by
itself. The option `--autoplay` (environment `AUTOPLAY`, `autoplay` in
`~/.satoprc`; see [Options](config.md#options)) takes the names of
[Starting on a panel](#starting-on-a-panel), separated by commas, in the order
to show them: a page whole, a panel filling its page. After the last one it
starts again from the first.

```sh
satop --autoplay dashboard,mempoolinfo,electrum           # 10 seconds each
satop --autoplay dashboard:30,mempoolinfo,fees --intervalautoplay 5
satop --intervalautoplay 20                           # the pages that are on, 20 seconds each
```

- Each name can have its own seconds after `:`; the others last
  `intervalautoplay`, or 10 seconds without it.
- `--intervalautoplay` alone shows in turn the pages that are on, without
  Settings and About.
- A page or a panel that is off is skipped.
- With `--show`, **SatoshiTop** starts there and goes to the first name after one
  interval.
- The menu shows the current name, such as `▶ 2/5`.
- The arrows, `Enter` and `Esc` stop it until `satop` starts again; `q` and
  `Ctrl-L` do not.


## Pages

The tab of the selected page is in reverse video. On the right of the menu,
when there is room, the key shortcuts; `hideshortcuts=true` hides them (see [Options](config.md#options)).

| tab | page |
|---|---|
| `SatoshiTop v…` | the dashboard: system and Bitcoin node panels |
| Mempool | the transactions that wait, as they arrive, and the next blocks they would fill: off by default (see [Mempool page](mempool.md)) |
| Explorer | the search of blocks, transactions and addresses in the chain: off by default (see [Explorer page](explorer.md)) |
| Electrum | the state of an Electrum server: off by default (see [Electrum page](electrum.md)) |
| Tor | the state of the tor daemon: off by default (see [Tor page](tor.md)) |
| Settings | every option with its value and source, and the configuration file in use |
| About | version and commit, author, project link, and the Lightning (Bolt12) donation offer |

Only the pages that are on have a tab: the `[pages]` section of `~/.satoprc` turns them on or off (see [Pages](config.md#pages)).
The dashboard is always on; About is a page apart, always shown and not part of `[pages]`. The `[layout]` section turns the panels of the dashboard on or off and moves them, `[layout.tor]`, `[layout.electrum]`, `[layout.mempool]` and `[layout.explorer]` those of the Tor, Electrum, Mempool and Explorer pages (see [Layouts](config.md#layouts)).

On narrow terminals the dashboard tab shows only the version, and the key
shortcuts are left out. Below 40x13 characters **SatoshiTop** shows only
`Terminal too small` with the current and the minimum size.

### Mempool

The transactions waiting in the mempool, as they reach the node. Off by default: turn it on with `mempool = on` in the `[pages]` section of `~/.satoprc` (see [Mempool page](mempool.md#configuration)).

### Explorer

The search of blocks, transactions and addresses in the chain. Off by default: turn it on with `explorer = on` in the `[pages]` section of `~/.satoprc` (see [Explorer page](explorer.md#configuration)).

### Electrum

Monitoring of an Electrum server. Off by default: turn it on with `electrum = on` in the `[pages]` section of `~/.satoprc` (see [Electrum page](electrum.md#configuration)).

### Tor

Monitoring of the tor daemon through its control port. Off by default: turn it on with `tor = on` in the `[pages]` section of `~/.satoprc` (see [Tor page](tor.md#configuration)).

### Settings

Seven panels. On the left, Options: each option, its value in effect and
where it comes from: `default`, `file` (`~/.satoprc`), `environment` or
`command line`. The password is shown as `***`, an unset value as `-`. The
first row, `conf`, is the configuration file, `(not found)` when it does not
exist; its source tells the default, `CONF` and `--conf` apart.

Below it, Pages: the `[pages]` section as it is in effect, every page
`on` or `off` (About is not among them).

On the right, one below the other and equally tall, Layout, Layout.tor, Layout.electrum, Layout.mempool and Layout.explorer: the `[layout]`, `[layout.tor]`, `[layout.electrum]`, `[layout.mempool]` and `[layout.explorer]` sections as they are in effect, every panel of the page named as in its section, `on` or `off` with its row, column, height (`H`) and width (`W`) (see [Layouts](config.md#layouts)).

The titles of Pages and of the layouts say whether the values come from
the file or are the default, each for its own section, such as
`Layout (file)` and `Layout.tor (default)`; Pages says `(command line)` or
`(environment)` with `--pages` or `PAGES`. Pages and panels that are
off are dimmed. On a small screen the layouts and the long values are cut:
`↓` and `Enter` show each panel whole.

### About

The page shows the QR code of the donation offer. Where it does
not fit, a smaller one opens the donations section of the project page, with
the links to a picture of the first code and to a text file with the offer
below it; where not even that fits, the offer is shown as text with the same
links. On the Linux console, whose fonts lack half blocks, the codes take twice
the columns and rows: the one of the offer needs about 120x64 characters.

## Panels

Each panel as drawn in a 100x37 terminal:

### cpu

![Cpu](images/cpu.png)

The load of every core over the last 60 samples, one dot per sample in the
color of its core, on an axis from 0 to 100%. The title counts the cores.

### ram

![Ram](images/ram.png)

Memory in use as a vertical bar from 0 to 100%, with its percent at the
bottom; the swap, when there is one, as a second, narrower bar. The title
gives the memory in use and the total.

### disks

![Disks](images/disks.png)

One gray bar per mounted disk, as long as the space in use, on its own axis
in gigabytes up to the size of the disk, so a small disk stays readable next
to a large one; the percent starts the bar. The device, in yellow, is left of
the bar and the mount point left of its axis. Boot partitions are left out.
The title gives the free space and the total of the disks shown.

### network

![Network](images/network.png)

The receive and send rates of the default interface, each with its total
since boot and a sparkline of the last samples. The title names the
interface and the host, `Network (eth0, hostname: minibolt)`.

### temperature

![Temperature](images/temperature.png)

The CPU temperature on a seven-segment display; `--C` without sensors. The
title says what it measures: `CPU pkg`, the package sensor, or `CPU avg`, the
average of the CPU sensors where there is no package sensor. On the right,
the highest (`max`) and the lowest (`min`) temperature seen since `satop`
started.

### processes

![Processes](images/processes.png)

The busiest processes, by CPU: CPU and memory share, user (cut to 11
characters) and command. A row turns yellow above 20% of CPU and red above
40%. The title counts the processes and their users.

### nodeinfo

![NodeInfo](images/nodeinfo.png)

The state of the node: sync status, red while syncing or behind; uptime and
the day it started; user agent; the relay policy, `minrelaytxfee` and
`mempoolfullrbf`; on the right, whether the node is pruned. If the node cannot
be reached, the connection error in red. The title names the chain,
`NodeInfo (chain: main)`.

### fees

![Fees](images/fees.png)

The fee rates of the node as columns, in sat/vB: Slow, in gray, the lower of
twice the minimum mempool fee and the estimate for 6 blocks; then the
estimates for 6, 3 and 1 blocks, under the time they take to confirm. Above
them, when there is room, their priority: Low, Medium, High. The title is
`Fees`, then `Fees (Estimate Priority)` once the estimates arrive.

### peers

![Peers](images/peers.png)

The connected peers, outbound first, then inbound, then the other kinds, most
recently active first: type, user agent and address. The title counts them,
inbound and outbound.

### mempoolinfo

![MempoolInfo](images/mempool.png)

Transactions waiting, those not broadcast yet, the minimum fee rate and the
total fees, and the average fee rate; then the memory in use as a purple bar,
lighter from 50% and from 80% (magenta on the Linux console), over an axis up
to the limit. The title gives the memory in use and the limit.

### blocks

![Blocks](images/blocks.png)

The last four blocks as columns as tall as their size, the newest on the
left: size, transactions, time since the previous block and height. The
current difficulty is on top. A new block slides in from the left. The title
gives the size of the chain on disk.

### sysinfo

![SysInfo](images/sysinfo.png)

The kernel version, numbers only (`6.1.0-18` of `6.1.0-18-amd64`), and the
installed versions of Tor, SSH, glibc and OpenSSL, read from the package
database of Debian-based systems; `--` for a package that is not installed.
Top right, the day of the last apt upgrade, `DD/MM/YYYY`. The title names the
operating system, `ID`, `VERSION_ID` and `VERSION_CODENAME` of
`/etc/os-release`: `SysInfo (Debian 12 Bookworm)`.

### nodeaddress

![NodeAddress](images/nodeaddress.png)

The address the node is reachable at, the onion one first. The title names
its network and the bytes received and sent to peers since the node started.
