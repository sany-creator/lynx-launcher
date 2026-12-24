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
the wheel. Hover over a result to select it. Press Enter or click a result
to launch. Escape (or the Esc button) clears the query first and dismisses
the panel when empty. Ctrl+G, losing keyboard focus and a successful launch
dismiss the panel immediately.

Home/Ctrl+A and End/Ctrl+E jump to the start and end of the query.
Left/Ctrl+B and Right/Ctrl+F move by one character. Backspace/Ctrl+H and
Delete/Ctrl+D delete backward and forward. Ctrl+U/K cut to the start/end
and Ctrl+W cuts the previous word. With a selection, these cut commands
cut the selection. Ctrl+Y inserts the last cut from this launcher session.

The overlay uses the compositor's XKB layout and Wayland `text-input-v3`
when available. The input method displays candidates. Only committed text
appears in the field and filters the list. During composition the on-screen Esc button is disabled; the
input method handles keyboard Escape and candidate selection.
Click in the field to move the caret. Ctrl+V pastes clipboard text when
the clipboard is accessible to the host.

`platform` discovers applications in XDG data directories, resolves icons,
and launches desktop entries with an argument vector. See
[the integration tests](platform/tests/discovery.rs) for examples.
Application discovery, search indexing and first-page icon preparation run
on a worker while the host initializes the window. The page waits for these
results at mount time so the list is present in the first frame.

## Development

Use the Rust toolchain pinned in `rust-toolchain.toml`. Cargo fetches
LynxRust at the revision in `Cargo.toml`. For the matching Linux runtime,
build the SDK from that revision. The SDK shipped with LynxRust 0.3.0 lacks
the patches for candidate positioning, placeholder alignment and single-line
Home/End handling. See [native input](docs/native-input.md) for test cases.

Install the libxkbcommon development package (`libxkbcommon-dev` on Debian
and Ubuntu), the Fontconfig and libepoxy runtime libraries, and Noto Sans CJK SC.

From the Launcher checkout, build the SDK once in an ignored directory
following the [LynxRust build prerequisites](https://github.com/sany-creator/lynx-rust/tree/2d411f680aef5aba3d9f9471bc9ed96f2ea3f40b):

```sh
git clone https://github.com/sany-creator/lynx-rust.git .deps/lynx-rust
git -C .deps/lynx-rust checkout --detach 2d411f680aef5aba3d9f9471bc9ed96f2ea3f40b
git -C .deps/lynx-rust submodule update --init third_party/lynx
.deps/lynx-rust/scripts/build-lynx-sdk.sh --platform linux
```

Point the compiler and host at that build:

```sh
out="$(realpath .deps/lynx-rust/third_party/lynx/out)"
export LYNX_CSSC="$out/lynx-cssc/lynx-cssc"
export LYNX_DYLIB_PATH="$out/clay_linux/liblynx.so"
export LYNX_ICU_DATA_PATH="$out/clay_linux/icudtl.dat"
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
