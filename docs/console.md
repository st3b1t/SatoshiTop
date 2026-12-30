# Showing SatoshiTop on the machine's console

> [!WARNING]
> Work in progress: this page is still being written and tested, and may be
> incomplete or change.

How to start `satop` from a remote shell (SSH) and have it drawn on the screen
attached to the machine: a virtual console such as `/dev/tty8`, typically a
small display on a node without a desktop.

## With --tty

From the remote shell, give `satop` the console to draw on:

```sh
satop --tty /dev/tty1
```

- **SatoshiTop** takes the size of the console, not of the SSH session, and follows
  it when the font changes.
- On a virtual console (`/dev/ttyN`) it draws only the glyphs the console font
  has (see [Limits of the Linux console](#limits-of-the-linux-console)); on
  other devices, such as a serial line, set `TERM=linux` for the same.
- It stays in the remote shell: `Ctrl-C` there, `kill`, or a closed SSH
  session stop it, and the console is restored.
- Keys come from the keyboard of the machine when **SatoshiTop** can read the
  console, otherwise from the remote shell (see [Permissions](#permissions-on-the-tty-device)).
  The keys are listed in [Keys](ui.md#keys).
- The device can also be set with `TTY` or with `tty` in `~/.satoprc` (see [Options](config.md#options)).
- With no keyboard, `--autoplay` shows the pages and panels in turn (see [Autoplay](ui.md#autoplay)):
  `satop --tty /dev/tty1 --hideshortcuts --autoplay dashboard:30,mempoolinfo,blocks,peers`.

A plain redirection, `satop </dev/tty1 >/dev/tty1`, is not the same: it lays
the dashboard out for the size of the SSH session, and the screen is garbled.

## Permissions on the tty device

**SatoshiTop** must open the device for **writing** (to draw) and, to read the keys
of the machine's keyboard, for **reading**. Check who may do that:

```sh
ls -l /dev/tty8
```

```
crw--w---- 1 root tty 4, 8 ... /dev/tty8
```

| device | owner, group, mode | who can read and write |
|---|---|---|
| free virtual console (`/dev/tty1`…) | `root:tty`, `0620` | only root |
| virtual console with a user logged in | `<user>:tty`, `0620` | that user, and root |
| serial line (`/dev/ttyS0`, `/dev/ttyUSB0`) | `root:dialout`, `0660` | root and the members of `dialout` |

The `tty` group can only write: with it, `satop --tty` draws on the console
and takes the keys from the remote shell. To use the machine's keyboard:

- **`--tty`:** own the device, that is, be logged in on that console (the
  shell there then reads the same keyboard: log out of it, or stop `satop`
  from the remote shell), or run it with `sudo`; for a serial line, be a
  member of `dialout` (`sudo usermod -aG dialout "$USER"`, then log in again).
- **systemd-run, systemd unit:** nothing. systemd opens the device as root and
  hands it to the user given with `--uid` / `User=`, making that user its owner
  for as long as the service runs.

Do not `chmod` the device to open it to everyone: any user could then read
what is typed on that console, and the mode is reset at the next login anyway.

## With systemd-run

One command, no file to create, and no SSH session to keep open:

```sh
sudo systemd-run --unit=satop --uid="$USER" \
  -p TTYPath=/dev/tty8 -p StandardInput=tty -p StandardOutput=tty \
  -p TTYReset=yes -p TTYVHangup=yes -E TERM=linux \
  /usr/local/bin/satop
sudo chvt 8                  # bring console 8 to the screen
```

- `-E TERM=linux` tells **SatoshiTop** it draws on the Linux console, so it replaces
  the glyphs the console font lacks (see [Limits of the Linux console](#limits-of-the-linux-console)).
  The unit in [Starting at boot](install.md#starting-at-boot) sets it too.
- `--uid` runs `satop` as your user, so it reads your `~/.satoprc` and can
  read the cookie file you configured. Use the user that owns the node's
  cookie if that is a different one.
- Options go after the path, environment variables with `-E`:
  `-E RPCPORT=18332`, or `/usr/local/bin/satop --rpcport=18332`.
- Console 8 is used because login prompts are only started on consoles 1 to 6,
  so nothing else reads the keyboard there. To use `tty1`, stop its login
  prompt first: `sudo systemctl stop getty@tty1`.

To stop it, press `q` on the keyboard attached to the machine, or from the
remote shell:

```sh
sudo systemctl stop satop
```

`systemctl status satop` shows whether it is running.

To start it at every boot, see [Starting at boot](install.md#starting-at-boot).

## With fbterm

The Linux console draws text with a bitmap font of at most 512 glyphs, so **SatoshiTop** falls back to coarser ones there (see [Limits of the Linux console](#limits-of-the-linux-console)).
fbterm is a terminal that runs on the same screen, without a desktop, but draws
text with any TrueType font on the framebuffer (`/dev/fb0`): bars keep their
eighth blocks, the temperature its heavy lines, and the font size can be
chosen in pixels.

### Installing

```sh
sudo apt install fbterm fonts-dejavu-core
sudo usermod -aG video "$USER"     # access to /dev/fb0; log in again afterwards
```

Any monospaced font with the block elements and box drawing characters works;
DejaVu Sans Mono has all the glyphs **SatoshiTop** draws. `fc-list :spacing=mono family`
lists the monospaced fonts installed.

### Starting `satop` in fbterm

fbterm draws on the virtual console it is started on, and **SatoshiTop** draws inside
fbterm as in any terminal: the console is chosen when starting fbterm, and
`satop` takes no `--tty`.

Log in on the console (`Ctrl-Alt-F8` for `/dev/tty8`) and start it there:

```sh
fbterm -n "DejaVu Sans Mono" -s 14 -- env TERM=fbterm satop
```

- Stop it with `q` on the machine's keyboard, or from a remote shell with
  `pkill -x satop`.
- `env TERM=fbterm` is needed: fbterm sets `TERM=linux` for the command it
  runs, and with that **SatoshiTop** would replace the glyphs as on the plain console.
- `-n` is the font family, `-s` its size in pixels. To set them once, write
  them as `font-names` and `font-size` in `~/.fbtermrc`, which fbterm creates
  at its first start, and drop `-n` and `-s`.
- When `satop` quits, fbterm ends with it; `Ctrl-Alt-E` closes fbterm.

### Font size and screen size

The rows and columns are the resolution of the screen divided by the size of
one character, as on the console, but the font size is now any number of
pixels instead of the few sizes of the console fonts.
Lower `-s` until **SatoshiTop** fits the display (see [Screen size: rows and columns](#screen-size-rows-and-columns)), checking with `stty size` in a shell inside fbterm.
`fbterm -v` prints the fonts it picked.

### Colors in fbterm

fbterm draws the 16 basic colors of the charts. It has no 24-bit colors, and
its 256 colors use escape sequences of its own, so the panel borders may not
show their color.
Check it in a shell inside fbterm with `TERM=fbterm satop --dev-colors` (see [Colors on other terminals](#colors-on-other-terminals)).

## Screen size: rows and columns

**SatoshiTop** lays the dashboard out for the number of character rows and columns of
the terminal it draws on. On a console that number is small and easy to get
wrong, so check it first (as root, or as the owner of the console):

```sh
sudo stty size </dev/tty8     # prints: rows columns
```

```
30 100
```

| size (columns x rows) | result |
|---|---|
| below 40x13 | only the message `Terminal too small` / `WxH (min 40x13)` |
| 40x13 to about 80x24 | every panel, with shortened labels and few rows per table; some content does not fit |
| about 100x37 | the size the layout is designed for (a 12-inch display): every panel complete |
| larger | every panel, with more room |

On a small screen, the arrows and `Enter` make one panel fill the page (see [Highlighting and zooming a panel](ui.md#highlighting-and-zooming-a-panel)), and `--show` starts with it, such as `satop --tty /dev/tty1 --show mempoolinfo` (see [Starting on a panel](ui.md#starting-on-a-panel)).

### Getting more rows and columns

The size of a console is the resolution of the screen divided by the size of
one character of the font: a 480x320 display with the usual 8x16 font is 60x20,
with a 6x12 font it is 80x26.

- **Smaller font, now:** `sudo setfont -C /dev/tty8 Lat15-Terminus12x6`
  (fonts are in `/usr/share/consolefonts/`, from the `console-setup` package;
  the name ends with the height and width of a character).
- **Smaller font, at every boot:** set `FONTFACE` and `FONTSIZE` in
  `/etc/default/console-setup`, for example `FONTFACE="Terminus"` and
  `FONTSIZE="6x12"`, or run `sudo dpkg-reconfigure console-setup`.
- **Higher resolution:** if the display supports it, with the kernel parameter
  `video=`, for example `video=1024x600`. `fbset` prints the current one.
- **Rotated display:** the kernel parameter `fbcon=rotate:1` (or `2`, `3`)
  turns the console, swapping rows and columns.

**SatoshiTop** reads the size again at every redraw, so it follows a change of font
within a few seconds, without a restart.

### When the size is wrong

- **Serial lines** do not know the size of the display at the other end and
  report `0 0`. Set it by hand before starting `satop`, with the real size of
  the display:

  ```sh
  stty -F /dev/ttyS0 rows 24 cols 80
  ```

- **The dashboard is cut or leaves an empty band:** the size reported by
  `stty size` does not match what the display really shows, typically after a
  change of resolution or rotation. Fix it with `stty -F /dev/tty8 rows R cols C`
  or by setting the font again with `setfont`.

## Limits of the Linux console

The text console is poorer than a terminal emulator:

- **Characters.** A console font holds at most 512 glyphs. The fonts of
  Debian's console, such as `Lat15-Fixed16`, have the full block but none of
  the partial ones that end the bars (`▂`, `▄`, `▆`, `▍`, `▌`), and the font
  built into the kernel lacks the heavy lines of the temperature (`━`, `┃`).
  With `TERM=linux` or `--tty /dev/ttyN`, **SatoshiTop** draws only glyphs every
  console font has: a partial block becomes a full one from half a cell up and
  an empty cell below, so a bar loses up to half a cell; heavy lines become
  light ones (`─`, `│`); the About page shows the donation offer as text
  instead of its QR code. A framebuffer terminal with a Unicode font, such as
  `kmscon` or `fbterm` (see [With fbterm](#with-fbterm)), shows them all.
- **Colors.** The console has 16 colors: the panel borders are drawn in the
  nearest one, cyan (see [Colors on other terminals](#colors-on-other-terminals)).
- **Other programs writing on it.** See [Other programs writing on the console](#other-programs-writing-on-the-console).
- **Screen blanking.** The console may blank after some minutes without key
  presses. `setterm --blank 0 --powerdown 0 >/dev/tty8` (as root) disables
  it, as does the kernel parameter `consoleblank=0`.

## Other programs writing on the console

Kernel messages, `wall` and other programs may write on the console over the
dashboard. **SatoshiTop** sends only the cells that change, so what they write stays
until **SatoshiTop** clears the screen and draws it again in full: every minute by
default (`intervalredraw`, see [Options](config.md#options)), or at once with `Ctrl-L`.

Kernel messages are the most frequent; keep them off the console with
`sudo dmesg -n 1` until the next boot, or at every boot with the kernel
parameter `quiet` or a file in `/etc/sysctl.d/` holding `kernel.printk = 3 4 1 3`.

## Colors on other terminals

**SatoshiTop** draws the panel borders in a 24-bit color (`#06989a`) and the charts in
the 16 basic colors. A terminal with fewer colors shows the nearest one it has,
as the Linux console does, and `TERM` does not tell what it really draws.

`satop --dev-colors` shows every color the terminal can draw, each with its
code, and the colors of **SatoshiTop**, then exits; it needs no configuration and no
node. To draw on a console from a remote shell, give its device and its `TERM`
(see [Permissions on the tty device](#permissions-on-the-tty-device)):

```sh
satop --dev-colors                         # this terminal
TERM=linux satop --dev-colors /dev/tty1    # the console
```

![satop --dev-colors](images/colors.png)

On a display without colors, such as e-paper or an LCD, start `satop` with `-c` (see [Options](config.md#options)):
it draws in the default colors of the terminal only, with no bold or reverse.

![satop -c](images/satoshitop-v3.0.9-monochrome.gif)

With the output in a file, `satop -c -n 1 > satop.txt` writes the screen as plain text (see [Capturing the screen](config.md#capturing-the-screen)):

```text
 SatoshiTop v3.0.9  Electrum  Settings  About                                                     ←→ tabs  ↑↓ panels  enter +  esc -  q quit
┌Cpu (4 cores)─────────────────────────────────────────┐┌Ram(10.6GB/17.2GB)────┐┌Disks (681.7GB/2.0TB)─────────────────────────────────────┐
│100 ┤                                                •││100 ┤                 ││        /dev/sda1 ┤29%████████                            │
│    │                                                •││    │                 ││                / └┬───────────┬───────────┬────────────┬─│
│    │                                                 ││    │                 ││                  0GB        10GB        20GB         30GB│
│    │                                                 ││ 50 ┤  ████████       ││                                                          │
│  0 ┤                                                 ││    │  ████████       ││        /dev/sda2 ┤67%███████████████████████             │
└──────────────────────────────────────────────────────┘│    │  ████████       ││/media/Blockchain └┬──────────────────┬───────────────────│
┌Network (eth0, hostname: minibolt)────────────────────┐│  0 ┤  ███61%██ █6%█  ││                  0GB              1000GB           2000GB│
│In: 0.00 B/s Tot: 1.0TB                               │└──────────────────────┘└──────────────────────────────────────────────────────────┘
│                                                      │┌Temperature (CPU pkg)────────────┐┌Processes (17, 5 users)────────────────────────┐
│                                                      ││        _   _   _         max 60C││%CPU %Ram User     Command                     │
│Out: 0.00 B/s Tot: 160.5GB                            ││       │_  │ │ │                 ││96.3 0.0  electrum init                        │
│                                                      ││        _│ │_│ │_         min 50C││81.6 0.0  electrum nvme-reset-wq               │
└──────────────────────────────────────────────────────┘└─────────────────────────────────┘│29.5 0.0  bitcoin  bitcoin                     │
┌NodeInfo (chain: main)──────────────────┐┌Fees (Estimate Priority)───────────────────────┐│28.9 0.0  root     irq/163:queue_3             │
│Status: Syncing 3%                      ││              Low        Medium     High       ││27.4 0.0  root     irq/166-iwlwifi:queue_6     │
│UpTime: 8D 10h 6m 11/12/26              ││              ██████████ ██████████ ██████████ ││26.1 0.0  electrum cryptd                      │
│UserAgent: Satoshi:22.0.0               ││              ██████████ ██████████ ██████████ ││25.8 0.0  electrum nvme-wq                     │
│minrelaytxfee: 1 SvB                    ││              ██████████ ██████████ ██████████ ││25.4 0.0  root     irq/164-system:queue_4      │
│mempoolfullrbf: off           Pruned: no││   ██15 SvB██ ██41 SvB██ ██38 SvB██ ██44 SvB██ │└───────────────────────────────────────────────┘
│                                        ││      Slow       1hour      1hour      20min   │┌Peers (20 connected, 9 in 11 out)──────────────┐
└────────────────────────────────────────┘└───────────────────────────────────────────────┘│Type  UserAgent      Address                   │
┌Mempool (295.7MB/300.0MB)───────────────┐┌Blocks (size on disk: 556.7GB)─────────────────┐│out   Satoshi:22.0.0 3qzn65cgxionqbmihrgh25l...│
│Unconfirmed: 70853 TXs                  ││Difficulty: 52.35T                             ││out   Satoshi:25.0.0 blxa63ds5hxdh7ebnqyyiss...│
│Unbroadcast: 0 TXs                      ││                                    ██████████ ││out   Satoshi:25.0.0 wf5ivjb7yczwbqgh5bemwnj...│
│Min: 7 SvB, Tot: 8.0 BTC                ││                                    ██████████ ││out   Satoshi:24.0.1 z6rjobanyzl7f3hkwhhdtzw...│
│Avg: 10 SvB                             ││                                    ██████████ ││out   Satoshi:0.21.0 ddwrfz5inomec6ccvr2nwrb...│
│                                        ││   ██████████ ██████████ ██████████ ██████████ ││out   Satoshi:23.0.0 ycxok464w3jifwucwm7giht...│
│99%████████████████████████████████████ ││   ██████████ ██████████ ██████████ ██████████ ││out   Satoshi:24.0.1 g4vpenb2c7upeqcnmlvlofu...│
│┬───────────────────┬──────────────────┬││   ███1.4MB██ ███1.4MB██ ███1.4MB██ ███2.4MB██ ││out   Satoshi:0.21.0 satoshitop4uir46yp2csxh...│
│0MB               150MB            300MB││   ██5328tx██ ██5288tx██ ██4216tx██ ██2823tx██ ││in    Satoshi:24.1.0 127.0.0.1:56150           │
└────────────────────────────────────────┘│   ███9m29s██ ███6m45s██ ███6m14s██ ███1m27s██ ││in    Satoshi:25.0.0 127.0.0.1:56468           │
┌SysInfo (Debian 12 Bookworm)────────────┐│     978655     978654     978653     978652   ││in    Satoshi:23.0.0 127.0.0.1:56142           │
│Kernel: 6.1.0-18              28/11/2026│└───────────────────────────────────────────────┘└───────────────────────────────────────────────┘
│Tor: 0.4.8.10  SSH: 9.2p1               │┌NodeAddress (tor, total: ↓29.1GB ↑87.3GB)───────────────────────────────────────────────────────┐
│glibc: 2.36  OpenSSL: 3.0.15            ││satoshitopm72cepqoa2l54adxtg3qwdd7ci6oddzcco5yjqd7mrdwqk.onion:8333                             │
└────────────────────────────────────────┘└────────────────────────────────────────────────────────────────────────────────────────────────┘
```
