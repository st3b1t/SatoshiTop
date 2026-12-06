# Using the interface

The pages of `satop`, the keys that move between them, and highlighting and
zooming the frames of a page.

## Pages

The first row is the menu, one tab per page; the selected one is in reverse
video. On the right, when there is room, a reminder of the keys.

| tab | page |
|---|---|
| `SatoshiTop v…` | the dashboard: system and Bitcoin node panels |
| Electrum | not written yet: off by default |
| Tor | not written yet: off by default |
| Settings | every option with its value and source, and the configuration file in use |
| About | version and commit, author, project link, and the Lightning (Bolt12) donation offer |

Only the pages that are on have a tab: the `[pages]` section of `~/.satoprc` turns them on or off (see [Pages](config.md#pages)).
The dashboard is always on; About is a page apart, always shown and not part of `[pages]`. The `[layout]` section turns the panels of the dashboard on or off and moves them (see [Dashboard layout](config.md#dashboard-layout)).

On narrow terminals the dashboard tab shows only the version, and the key
reminder is left out. Below 40x13 characters `satop` shows only
`Terminal too small` with the current and the minimum size.

### Settings

Three frames. At the top left, Options: each option, its value in effect and
where it comes from: `default`, `file` (`~/.satoprc`), `environment` or
`command line`. The password is shown as `***`, an unset value as `-`. The
first row, `conf`, is the configuration file, `(not found)` when it does not
exist; its source tells the default, `CONF` and `--conf` apart.

Below it, side by side, the `[pages]` and `[layout]` sections as they are in
effect: Pages, every page of `[pages]` `on` or `off` (About is not among them), and Layout, every panel of the
dashboard `on` or `off` with its row, column, height and width (see [Dashboard layout](config.md#dashboard-layout)).
Their titles say whether the values come from the file or are the default,
such as `Layout (file)`; pages and panels that are off are dimmed. On a small
screen Layout is cut at the bottom: `↓` and `Enter` show it whole.

### About

Where the QR code of the donation offer does not fit, the page shows the
offer as text, then a link to a picture of the QR code.

## Keys

| key | action |
|---|---|
| `←` `→` | previous or next tab, round from one end to the other |
| `↑` `↓` | highlight the previous or next frame of the page |
| `Enter` | make the highlighted frame fill the page |
| `Esc` | back one step: from the zoomed frame to the whole page, then to no frame highlighted |
| `Ctrl-L` | clear the screen and draw it again in full, as `intervalredraw` does by itself (see [Options](config.md#options)) |
| `q`, `Ctrl-C` | quit |

`Esc` does not quit.

## Highlighting and zooming a frame

`↑` and `↓` go through the frames of the current page in reading order, top
to bottom and then left to right, and round from one end to the other; on the
dashboard, by the row and column of each panel in `[layout]`, skipping the
panels that are off. The
highlighted frame has its border and title in bold white. With no frame
highlighted, the first `↓` picks the first frame and the first `↑` the last.


`Enter` makes the highlighted frame fill the whole page below the menu, and
hides the other frames; charts and tables are drawn again at the larger
size. In a zoomed frame, `↑` and `↓` move to the previous or next frame, still
zoomed. `Esc` goes back to the whole page with the same frame highlighted, and
a second `Esc` clears the highlight. Changing tab with `←` or `→` clears both.

## Starting on a frame

`satop` starts on the whole dashboard. The option `--show` (environment
`SHOW`, `show` in `~/.satoprc`; see [Options](config.md#options)) starts with a frame filling its page, as
after `Enter`; `Esc` then goes back to the whole page.

```sh
satop --show mempool               # the dashboard, Mempool filling it
SHOW=blocks satop                  # with the environment variable: Blocks filling the dashboard
```

A frame is named by its title in lowercase, without spaces, and the name
gives its page:

| name | page |
|---|---|
| `cpu`, `ram`, `disks`, `network`, `temperature`, `processes`, `nodeinfo`, `fees`, `mempool`, `blocks`, `peers`, `nodeaddress` | dashboard |
| `options`, `pages`, `layout` | Settings |
| `about` | About |

Names are not case sensitive. Any other value, another page name included, stops
`satop` with an error that lists the valid ones (see [Options](config.md#options)).
So does a frame of a page that is off, or a panel that is off in `[layout]`.
