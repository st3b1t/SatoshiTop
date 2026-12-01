# Installing

## Precompiled binaries

Download the archive for your system from the [releases page](https://github.com/st3b1t/SatoshiTop/releases):

| archive | system |
|---|---|
| `satop-<version>-x86_64-linux-gnu.tar.gz` | x86_64 with glibc 2.35 or later: Debian 12 and 13, Ubuntu 22.04 and 24.04 |
| `satop-<version>-aarch64-linux-gnu.tar.gz` | 64-bit ARM: Raspberry Pi OS 64-bit |
| `satop-<version>-x86_64-linux-portable.tar.gz` | any x86_64 Linux: a static binary, for older or other distributions |

Each archive holds the `satop` binary and its license, `satop.LICENSE`. Check
it against `SHA256SUMS`, from the same release, then extract it and install the
binary:

```sh
sha256sum -c SHA256SUMS --ignore-missing
tar xzf satop-3.0.0-x86_64-linux-gnu.tar.gz
sudo install -m 0755 satop /usr/local/bin/satop
satop --version
```

## Compile from source

Build with Rust 1.88 or later. Distribution packages (Debian's, for one) may be
older, so install the toolchain with rustup. On Debian:

install the build tools and rustup for building from source:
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

## Bash completion

`satop --completion` prints the bash completion script, so that Tab completes
the options. Install it for your user, or for everyone as root:

```sh
# your user
mkdir -p ~/.local/share/bash-completion/completions
satop --completion > ~/.local/share/bash-completion/completions/satop

# everyone
satop --completion | sudo tee /etc/bash_completion.d/satop >/dev/null
```

It takes effect in new shells; in the current one, `source <(satop --completion)`.

## Starting at boot

To show `satop` on the machine's console at every boot (see [console.md](console.md)), install the systemd unit [scripts/satop.service](../scripts/satop.service):

```sh
sudo install -m 0644 scripts/satop.service /etc/systemd/system/satop.service
```

It starts `satop` on console 8 (`/dev/tty8`) after the network and `bitcoind.service`. Change `User=` to the user whose `~/.satoprc` should be used, and drop
`bitcoind.service` if the node runs elsewhere or under another unit name. Then:

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now satop
sudo chvt 8
```

With `Restart=always` the dashboard comes back five seconds after `q`; stop it
with `sudo systemctl stop satop`.

To show console 8 at boot without typing `chvt`, add
`ExecStartPre=+/usr/bin/chvt 8` to the `[Service]` section.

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

For a 64-bit ARM machine such as a Raspberry Pi, build on the machine itself or
cross-compile with [cross](https://github.com/cross-rs/cross), as the precompiled `satop-<version>-aarch64-linux-gnu.tar.gz` is:

```sh
cross build --release --target aarch64-unknown-linux-gnu
# binary in target/aarch64-unknown-linux-gnu/release/satop
```
