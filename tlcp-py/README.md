# tlcp-py

PyO3 bindings for the [`tlcp`](../tlcp) parser crate. Built as a CPython
extension module via [maturin](https://www.maturin.rs/), distributed as the
Python package `tlcp`.

The current surface is a smoke-test stub (`tlcp._smoke_parse_ok`); real
bindings will land as the Python-side fuzzing/property-test work grows.

## Requirements

- A recent Rust toolchain (stable, edition 2021 / `rustc` 1.75+)
- Python 3.10 or newer
- [`uv`](https://docs.astral.sh/uv/) for the Python environment
- `maturin` (installed via `uv` below)

The extension is built against the stable CPython ABI (`abi3-py310`), so a
single wheel works for any Python 3.10+ interpreter.

## Quick start (development install with uv)

From the workspace root:

```bash
# 1. Create a virtualenv for the bindings
uv venv .venv
source .venv/bin/activate          # or: . .venv/bin/activate.fish, etc.

# 2. Build and install the extension into the venv, in editable-ish mode.
#    Run this from the tlcp-py directory so maturin finds pyproject.toml.
cd tlcp-py
uvx maturin develop --uv

# 3. Smoke-check
python -c "import tlcp; print(tlcp.__version__); print(tlcp._smoke_parse_ok('1'))"
```

`maturin develop` compiles the cdylib, renames it to the platform's CPython
extension suffix (e.g. `tlcp.abi3.so` on Linux), and drops it into the active
venv's `site-packages`. The `--uv` flag tells maturin to use `uv pip` instead
of `pip` for the install step.

Re-run `uvx maturin develop --uv` after any change to the Rust source. There
is no auto-rebuild; the binary in `site-packages` is whatever was built last.

## Building a release wheel

```bash
cd tlcp-py
uvx maturin build --release           # wheel ends up in ../target/wheels/
uv pip install ../target/wheels/tlcp-*.whl
```

Use `maturin build` (not `develop`) when you want a redistributable wheel —
e.g. to install into a different environment or hand off to CI.

## Running just the Rust side

The Python wrapper is a separate workspace member, so cargo commands on the
core crate are unaffected:

```bash
cargo build -p tlcp --bins           # tlcp / tlcp-check / tlcp-parse binaries
cargo test  -p tlcp                  # core tests, no Python involved
```

To build the extension's `.so` directly without installing it:

```bash
cargo build -p tlcp-py --release     # produces target/release/libtlcp.so
```

Note that the raw cargo output is named `libtlcp.so` — Python won't import it
under that name. Use `maturin develop` (or `maturin build` + install) to get
a properly-named, importable extension module.

## Troubleshooting

- **`ImportError: ... undefined symbol: PyXxx`** — the wheel was built without
  the `extension-module` feature. The `[tool.maturin]` section in
  `pyproject.toml` enables it; build via maturin, not bare cargo, when
  producing something to import.
- **`maturin develop` installs into the wrong interpreter** — make sure the
  venv is activated (`which python` should point inside `.venv/`). `uvx
  maturin` itself runs in an ephemeral environment, but it inspects the
  active venv to decide where to install.
- **Stale module after a rebuild** — Python caches imported modules per
  process. Restart the interpreter (or `importlib.reload`) after
  `maturin develop`.
