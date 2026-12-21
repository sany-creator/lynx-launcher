# Lynx Launcher

Rust components for a Linux application launcher. The workspace currently
contains the `lynx-launcher-platform` library. There is no executable yet.

`platform` discovers applications in XDG data directories, resolves icons,
and launches desktop entries with an argument vector. See
[the integration tests](platform/tests/discovery.rs) for examples.

## Development

On Linux, use the Rust toolchain pinned in `rust-toolchain.toml` and run:

```sh
./scripts/test.sh
```
