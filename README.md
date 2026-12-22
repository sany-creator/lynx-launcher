# Lynx Launcher

A Linux application launcher built with Rust, Dioxus and LynxEngine.
On Wayland compositors with layer-shell and EGL or `wl_shm` it opens a centered overlay.
Other Linux desktops use a regular window.

Type to search application names. Prefix matches come first. Select the next
result with Down or Ctrl+N, the previous result with Up or Ctrl+P, or use
the wheel. Press Enter or click a result to launch. Escape, losing keyboard
focus, and a successful launch all dismiss the panel.

The overlay uses the compositor's XKB layout and Wayland `text-input-v3`
when available. IME composition appears in mint; only committed text filters
the list. While composing, the input method handles candidate selection.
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

The panel uses a fixed six-row viewport so the search field stays in place
while typing. [panel.css](src/panel.css) uses the
[Radix Sage and Mint scales](https://www.radix-ui.com/colors) for neutral
surfaces, text and selection. [Search state](src/search.rs) is independent
of the rendered rows. The platform library owns application discovery and
launch; [main.rs](src/main.rs) connects the host to the Dioxus page.
