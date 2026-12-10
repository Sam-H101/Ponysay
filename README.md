# ponysay

`cowsay` reimplemented for ponies — now a single Rust binary with no
dependencies beyond the standard library.

```
$ ponysay -f applejack "Howdy, partner"
$ fortune | ponysay
$ ponysay -q            # a random pony says one of its own quotes
$ ponythink -f derpy "muffins…"
```

## Build and install

Requires Rust 1.85 or newer.

```sh
cargo build --release
install -Dm755 target/release/ponysay ~/.local/bin/ponysay
ln -sf ponysay ~/.local/bin/ponythink
mkdir -p ~/.local/share/ponysay
cp -a ponies extraponies balloons ponyquotes ~/.local/share/ponysay/
```

The binary looks for its data in `$PONYSAY_DATA`, next to itself
(`../share/ponysay`, or the source tree when run from `target/`),
`$XDG_DATA_HOME/ponysay`, then each `$XDG_DATA_DIRS` entry. Running
`cargo run -- hello` from a checkout works without installing anything.

### Prebuilt binaries

Each [release](https://github.com/Sam-H101/Ponysay/releases) has a tarball
for Linux and macOS (x86_64 and aarch64) holding `bin/` and `share/ponysay/`.
Unpack it anywhere and run `bin/ponysay`, or copy both directories into
`~/.local` or `/usr/local`.

For Windows (x86_64 and ARM64) there is a zip holding `ponysay.exe`,
`ponythink.exe` and the pony data side by side. Unpack it anywhere and add
that folder to your `PATH`. Colour needs Windows 10 or newer; Windows
Terminal gets 24-bit colour. On Windows the data is also looked for in
`%LOCALAPPDATA%\ponysay` and `%APPDATA%\ponysay`.

Building from a Windows checkout works too: alternative pony names are
symlinks in the repository, and when git checks them out as small text
files (`core.symlinks=false`, the Windows default) ponysay follows them.

### Docker

```sh
docker run --rm ghcr.io/sam-h101/ponysay -f applejack "Howdy, partner"
fortune | docker run --rm -i ghcr.io/sam-h101/ponysay
docker run --rm --entrypoint ponythink ghcr.io/sam-h101/ponysay "muffins…"
```

Add `-t` to wrap at your terminal's width. Build it locally with
`docker build -t ponysay .`.

### Releasing

Pushing a tag `vX.Y.Z` that matches the version in `Cargo.toml` publishes
the release tarballs and the `X.Y.Z` and `latest` image tags. Pushes to
`master` publish the image as `edge`.

## Usage

| Option | Meaning |
| --- | --- |
| `-f, --pony <NAME\|FILE>` | Pony to use; repeat to pick one of several at random |
| `-q, --quote` | The pony says one of its own quotes |
| `-b, --balloon <STYLE>` | Balloon style: `rounded` (default), `ascii`, or a file in `balloons/` |
| `-t, --think` | Thought bubble (also what `ponythink` does) |
| `-W, --wrap <COLS\|none>` | Wrap column; defaults to the terminal width |
| `-o, --pony-only` | Just the pony |
| `-x, --extras` | Include `extraponies/` in random selection and `--list` |
| `-i, --info` | Show the pony's metadata |
| `-l, --list` / `-B, --list-balloons` | List ponies / balloon styles |
| `--color <auto\|256\|truecolor\|never>` | Colour encoding; `auto` honours `NO_COLOR` and `COLORTERM` |

## Original ponies and foxes

Twenty art files in `ponies/` are original to this fork and drawn by
`dev/gen-critters.py` (Python 3, seeded, so re-running reproduces them):

* twelve ponies with randomised coats, manes, tails, kinds and markings:
  `bramble`, `tansy`, `pebble`, `nimbus`, `sorrel`, `juniper`, `thistle`,
  `quillon`, `marlow`, `larkin`, `dapplewick`, `oskar`
* four foxes, standing and sitting: `redfox`, `arcticfox`, `silverfox`,
  `fennecfox`, plus `redfoxsitting` and so on

```
$ ponysay -f redfox "What does the fox say?"
```

They are in the normal random pool. Change `SEED` or `PONY_NAMES` in the
script to roll a different herd.

## What changed from the Python version

* The `.pony`, `.say`/`.think` and quote file formats are unchanged, so
  existing pony collections keep working. With `-b ascii` the layout follows
  the Python version (minus its screen clear and height truncation).
* New default balloon drawn with rounded box characters; 24-bit colour output
  on terminals that advertise it; `NO_COLOR` support; "did you mean" on a
  misspelt pony name.
* Not carried over: Linux-VT rendering (`ttyponies/`, KMS), `ponysayrc`,
  UCS pony names, the `ponysay-tool` utility, the old shell completions and
  the `++`-style options (`-x` replaces them). The Texinfo manual under
  `manuals/` still describes the Python version.

## Tests

```sh
cargo test    # unit tests plus an end-to-end run over every pony and balloon
```

## Licence

Code is GPL-3.0-or-later, as before (see `COPYING`). Pony art and quotes keep
their original terms; see `CREDITS` and each pony file's metadata.
