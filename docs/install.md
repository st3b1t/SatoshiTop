# Installing

## Precompiled binaries

Download the archive for your system from the [releases page](https://github.com/st3b1t/SatoshiTop/releases):

| archive | system |
|---|---|
| `satop-<version>-x86_64-linux-gnu.tar.gz` | x86_64 with glibc 2.35 or later: Debian 12 and 13, Ubuntu 22.04 and 24.04 |
| `satop-<version>-aarch64-linux-gnu.tar.gz` | 64-bit ARM: Raspberry Pi OS 64-bit |
| `satop-<version>-x86_64-linux-portable.tar.gz` | any x86_64 Linux: a static binary, for older or other distributions |

Each archive holds the `satop` binary, its license `satop.LICENSE` and the
systemd unit `satop.service` (see [Starting at boot](#starting-at-boot)). Check
it against `SHA256SUMS`, from the same release, then extract it and install the
binary:

```sh
sha256sum -c SHA256SUMS --ignore-missing
tar xzf satop-3.0.0-x86_64-linux-gnu.tar.gz
sudo install -m 0755 satop /usr/local/bin/satop
satop --version
```

## Starting at boot

To show **SatoshiTop** on the machine's console at every boot (see [console.md](console.md)), install the systemd unit `satop.service`, from the release archive or from [scripts/](../scripts/satop.service) in the sources:

```sh
sudo install -m 0644 satop.service /etc/systemd/system/satop.service
```

It starts `satop` after the network and `bitcoind.service` on console 1
(`/dev/tty1`), the one the screen shows at boot, in place of its login prompt.
Change `User=` to the user whose `~/.satoprc` should be used, and drop
`bitcoind.service` if the node runs elsewhere or under another unit name.

The user of `User=` needs no group to use the console: systemd opens it as
root and makes that user its owner while the service runs (see [Permissions on the tty device](console.md#permissions-on-the-tty-device)).

For one configuration file for the whole machine instead, `/etc/satoprc`,
uncomment `Environment=CONF=/etc/satoprc` in the unit and create the file,
readable by the user of `User=` (here `bitcoin`), since it may hold a password:

```sh
sudo satop --confgen /etc/satoprc            # written with mode 0600, owned by root
sudo chown root:bitcoin /etc/satoprc
sudo chmod 0640 /etc/satoprc
```

Then:

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now satop
```

With `Restart=always` the dashboard comes back five seconds after `q`. To stop
it and get the login prompt back:

```sh
sudo systemctl stop satop
sudo systemctl start getty@tty1
```

## Compile from source

Build with Rust 1.88 or later. Distribution packages (Debian's, for one) may be
older, so install the build tools and the toolchain with rustup. On Debian:

```sh
sudo apt install build-essential git curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

```sh
cargo build --release
sudo install -m 0755 target/release/satop /usr/local/bin/satop
```

Or, only for the current user: `cargo install --path .` (into `~/.cargo/bin`).
To uninstall: `sudo rm /usr/local/bin/satop` or `cargo uninstall satoshitop`.

## Building on one machine, running on another

The binary needs the glibc it was built with or a newer one. Copied to an older
system it fails, for example from Ubuntu 24.04 to Debian 12:

```
./satop: /lib/x86_64-linux-gnu/libc.so.6: version `GLIBC_2.39' not found
```

Build a static binary with musl instead; it runs on any x86_64 Linux. It is
the same build as the precompiled `satop-<version>-x86_64-linux-portable.tar.gz`:

```sh
rustup target add x86_64-unknown-linux-musl
cargo compile-unknown-linux
# binary in target/x86_64-unknown-linux-musl/release/satop
```

`cargo compile-unknown-linux` is an alias defined in `.cargo/config.toml`, the
same as `cargo build --release --locked --target x86_64-unknown-linux-musl`.

## Bash completion

`satop --completion` prints the bash completion script, so that Tab completes:

- the options: `satop --hide` and Tab gives `--hideshortcuts`;
- the values of `--show`: `satop --show no` and Tab gives `node`, then `nodeinfo` and `nodeaddress`;
- file paths after `--conf`, `--rpccookiefile`, `--confgen`, `--tty` and `--dev-colors`.

After the other options Tab offers nothing, as their values are numbers, names or addresses.
`-v`, `--verbose` and `--hideshortcuts` take their value after `=`, such as `--verbose=false`.

Install it for your user, or for everyone as root:

```sh
# your user
mkdir -p ~/.local/share/bash-completion/completions
satop --completion > ~/.local/share/bash-completion/completions/satop

# everyone
satop --completion | sudo tee /etc/bash_completion.d/satop >/dev/null
```

It takes effect in new shells; in the current one, `source <(satop --completion)`.
