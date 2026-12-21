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

The current source dependencies require a sibling `../lynx-rust-launcher-input`
checkout with `lynx-host`'s Linux `WindowConfig::on_input` API (branch
`feat/launcher-input`). Use the Rust toolchain pinned in `rust-toolchain.toml`,
libxkbcommon development files and Noto Sans CJK SC. To build the SDK and
CSS compiler with Fontconfig on Linux x86-64, install the framework's Linux
build prerequisites including Fontconfig and libepoxy development files:

```sh
../lynx-rust-launcher-input/scripts/build-lynx-sdk.sh --platform linux
ln -s ../lynx-rust-launcher-input/.deps .deps
```

For the existing prebuilt SDK, substitute `scripts/fetch-lynx-sdk.sh
--platform linux --tag lynx-sdk-fb3beae2-f0f2b332` in the framework checkout.
That SDK scans `/usr/share/fonts` on startup and needs the CJK font there.

Build, run and test:

```sh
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
