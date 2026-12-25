PREFIX ?= $(HOME)/.local
DESTDIR ?=
BINDIR ?= $(PREFIX)/bin
LIBDIR ?= $(PREFIX)/lib/lynx-launcher
INSTALL_RUNTIME ?= 0

BIN := target/release/lynx-launcher

.PHONY: all build run test check install install-runtime uninstall clean help

all: build

build:
	cargo build --release --locked

run:
	cargo run --release --locked

test:
	./scripts/test.sh

check: test
	git diff --check

install: build
	install -d "$(DESTDIR)$(LIBDIR)" "$(DESTDIR)$(BINDIR)"
	install -m 755 "$(BIN)" "$(DESTDIR)$(LIBDIR)/lynx-launcher.new"
	mv -f "$(DESTDIR)$(LIBDIR)/lynx-launcher.new" "$(DESTDIR)$(LIBDIR)/lynx-launcher"
	@dylib="$(LYNX_DYLIB_PATH)"; \
	if [ -z "$$dylib" ]; then \
		dylib="$$(ls -t target/release/build/lynx-host-*/out/lynx-sdk/*/linux/liblynx.so 2>/dev/null | head -n 1)"; \
	fi; \
	if [ "$(INSTALL_RUNTIME)" = "1" ] || [ ! -f "$(DESTDIR)$(LIBDIR)/liblynx.so" ]; then \
		if [ -n "$$dylib" ] && [ -f "$$dylib" ]; then \
			install -m 644 "$$dylib" "$(DESTDIR)$(LIBDIR)/liblynx.so"; \
		else \
			echo "Warning: liblynx.so not found; set LYNX_DYLIB_PATH if needed" >&2; \
		fi; \
	fi
	@icu="$(LYNX_ICU_DATA_PATH)"; \
	if [ -z "$$icu" ]; then \
		icu="$$(ls -t target/release/build/lynx-host-*/out/lynx-sdk/*/linux/icudtl.dat 2>/dev/null | head -n 1)"; \
	fi; \
	if [ "$(INSTALL_RUNTIME)" = "1" ] || [ ! -f "$(DESTDIR)$(LIBDIR)/icudtl.dat" ]; then \
		if [ -n "$$icu" ] && [ -f "$$icu" ]; then \
			install -m 644 "$$icu" "$(DESTDIR)$(LIBDIR)/icudtl.dat"; \
		else \
			echo "Warning: icudtl.dat not found; set LYNX_ICU_DATA_PATH if needed" >&2; \
		fi; \
	fi
	ln -sfn ../lib/lynx-launcher/lynx-launcher "$(DESTDIR)$(BINDIR)/lynx-launcher"

install-runtime:
	$(MAKE) install INSTALL_RUNTIME=1

uninstall:
	rm -f "$(DESTDIR)$(BINDIR)/lynx-launcher"
	rm -f "$(DESTDIR)$(LIBDIR)/lynx-launcher" \
		"$(DESTDIR)$(LIBDIR)/liblynx.so" \
		"$(DESTDIR)$(LIBDIR)/icudtl.dat"
	-rmdir "$(DESTDIR)$(LIBDIR)" 2>/dev/null || true

clean:
	cargo clean

help:
	@printf "Targets:\n"
	@printf "  make build            Build release binary\n"
	@printf "  make run              Run release binary\n"
	@printf "  make test             Run fmt, clippy, and workspace tests\n"
	@printf "  make check            Run test and git diff --check\n"
	@printf "  make install          Install to PREFIX (default: ~/.local)\n"
	@printf "  make install-runtime  Install binary and overwrite liblynx.so/icudtl.dat\n"
	@printf "  make uninstall        Remove installed files from PREFIX\n"
	@printf "  make clean            Run cargo clean\n"
	@printf "\nVariables:\n"
	@printf "  PREFIX=$(PREFIX)\n"
	@printf "  DESTDIR=$(DESTDIR)\n"
