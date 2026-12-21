# Lynx Launcher

- Keep Linux application discovery, icon lookup and process launch in `platform/`.
  Return `UnsupportedPlatform` where Linux behavior is unavailable.
- Treat `.desktop` files as untrusted. Preserve XDG precedence and desktop ID
  masking, including hidden and invalid entries. Keep field expansion within
  argv boundaries and launch with `Command` directly. Never invoke a shell to
  interpret `Exec`. Keep child reaping off the caller thread.
- Before changing parsing or launch behavior, read the injection regression in
  `platform/tests/discovery.rs`. Cover behavior changes there.
- Use `rust-toolchain.toml` and the workspace lockfile. Run `./scripts/test.sh`
  and `git diff --check` before delivery.
- Use the repository-local Git identity. Commit and push only when explicitly
  authorized.
