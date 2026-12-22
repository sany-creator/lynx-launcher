# Lynx Launcher

A Linux application launcher built with Rust, Dioxus and LynxEngine.
On Wayland compositors with layer-shell and EGL or `wl_shm` it opens a centered overlay.
Other Linux desktops use a regular window.

The panel shows nine applications, ordered by successful launches through
this launcher, then by name. Counts are stored by desktop ID in
`$XDG_STATE_HOME/lynx-launcher/launches.json` (default `~/.local/state/lynx-launcher/launches.json`).
After the window closes, a worker updates the counts under a file lock.
The launcher waits up to 250 ms before exiting. A timeout is reported on
stderr and the last launch may go uncounted.

Search by name, pinyin or initials: `终端`, `zhongduan` and `zd` all match
终端. Exact, prefix and substring matches precede ordered, non-contiguous
matches such as `vsc` for Visual Studio Code. Frequency breaks ties. Select the next
result with Down or Ctrl+N, the previous result with Up or Ctrl+P, or use
the wheel. Press Enter or click a result to launch. Escape (or the Esc
button) clears the query first and dismisses the panel when empty. Ctrl+G,
losing keyboard focus and a successful launch dismiss the panel immediately.

Ctrl+A/E move to the start/end, Ctrl+B/F move by one character and Ctrl+H/D
delete backward/forward. Ctrl+U/K cut to the start/end and Ctrl+W cuts the
previous Unicode word along with trailing punctuation and whitespace. If
there is no word before the caret, Ctrl+W cuts to the start. Ctrl+Y inserts
the last cut from this launcher session.

The overlay uses the compositor's XKB layout and Wayland `text-input-v3`
when available. IME composition appears in mint; only committed text filters
the list. During composition the on-screen Esc button is disabled; the
input method handles keyboard Escape and candidate selection.
Clipboard paste is not implemented.

`platform` discovers applications in XDG data directories, resolves icons,
and launches desktop entries with an argument vector. See
[the integration tests](platform/tests/discovery.rs) for examples.
Application discovery, search indexing and first-page icon preparation run
on a worker while the host initializes the window. The page waits for these
results at mount time so the list is present in the first frame.

## Development

Use the Rust toolchain pinned in `rust-toolchain.toml`. Cargo fetches LynxRust
0.3.0 from crates.io. On Linux x86-64, `lynx-host` downloads and verifies the
matching prebuilt LynxEngine SDK on the first build.

Install the libxkbcommon development package (`libxkbcommon-dev` on Debian
and Ubuntu), the Fontconfig and libepoxy runtime libraries, and Noto Sans CJK SC.

Fetch the matching CSS compiler once on Linux x86-64 (requires `curl`,
`sha256sum` and `tar`), or set `LYNX_CSSC` to the absolute path of an
existing `lynx-cssc` executable. Then build, run and test:

```sh
./scripts/fetch-cssc.sh
cargo run --locked
LYNX_LINUX_RENDERER=software cargo run --release --locked
./scripts/test.sh
```

The Linux host prefers EGL by default. `LYNX_LINUX_RENDERER=software`
uses CPU rendering and Wayland shared-memory buffers for the overlay.
Set the variable before launching the process to skip EGL probing.

The panel uses a fixed nine-row viewport so the search field stays in place
while typing. [panel.css](src/panel.css) uses the
[Radix Sage and Mint scales](https://www.radix-ui.com/colors) for neutral
surfaces, text and selection. [Search state](src/search.rs) is independent
of the rendered rows. The platform library owns application discovery and
launch; [main.rs](src/main.rs) connects the host to the Dioxus page.
