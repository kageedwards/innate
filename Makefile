# Innate build, test and installation targets (contracts/cli.md "Installation targets").
# Nothing here writes outside target/ and temp dirs except `make install`.

CARGO       ?= cargo
CARGO_FLAGS ?= --locked
PREFIX      ?= /usr/local
DESTDIR     ?=

.PHONY: all build check check-slow check-vm install uninstall

all: build

build:
	$(CARGO) build --release $(CARGO_FLAGS)

check:
	$(CARGO) test --workspace $(CARGO_FLAGS) --features innate-compositor/testing
	$(CARGO) test -p innate-compositor --bins $(CARGO_FLAGS)

# Filled in by T039a (with T044, T045a, T068a, T100).
check-slow:
	@echo "make check-slow: not implemented yet" >&2
	@exit 1

# Filled in by T039b (with T057a, T068b, T100a).
check-vm:
	@echo "make check-vm: not implemented yet" >&2
	@exit 1

# Filled in by T045.
install:
	@echo "make install: not implemented yet" >&2
	@exit 1

# Filled in by T045.
uninstall:
	@echo "make uninstall: not implemented yet" >&2
	@exit 1
