SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.NOTPARALLEL:
-include Makefile.local
export RUSTUP_AUTO_INSTALL := 0

# Ask Cargo where it actually writes artifacts, including any local config.
# Keep explicit target overrides absolute for tools run in a different cwd.
ifndef CARGO_TARGET_DIR
CARGO_TARGET_DIR := $(shell cargo metadata --locked --no-deps --format-version 1 | \
	python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
endif
ifeq ($(strip $(CARGO_TARGET_DIR)),)
$(error Cannot determine the Cargo target directory)
endif
ifeq ($(filter /%,$(firstword $(CARGO_TARGET_DIR))),)
override CARGO_TARGET_DIR := $(CURDIR)/$(CARGO_TARGET_DIR)
endif
export CARGO_TARGET_DIR
RELEASE := $(CARGO_TARGET_DIR)/release
VERIFY := $(CARGO_TARGET_DIR)/verify
ARCHIVE := libnantar_rust_core.a
FLAGS := --release --locked
CFLAGS := -std=c11 -Wall -Wextra -Wpedantic -Werror -Iabi
NATIVE_LIBS := -lpthread -ldl -lm -lgcc_s -lutil -lrt -lc
NATIVE_DIR ?= $(CURDIR)/native
PREFIX ?= $(HOME)/.local
SDK := $(PREFIX)/share/nantar-rust-blood-bridge
DIST_DIR ?= $(CURDIR)/dist

# Only the generated archive link follows a change of Cargo target directory.
# Never replace ordinary files or an existing installation from another tree.
define ensure_link
	@src="$(1)"; dest="$(2)"; \
	test -e "$$src"; \
	if [[ "$(3)" == generated && -L "$$dest" && $$(readlink -- "$$dest") == */release/$(ARCHIVE) ]]; then \
	  ln -sfnT "$$src" "$$dest"; \
	elif [[ -e "$$dest" || -L "$$dest" ]]; then \
	  [[ -L "$$dest" && "$$dest" -ef "$$src" ]] || { echo "Refusing to replace $$dest" >&2; exit 1; }; \
	else ln -sT "$$src" "$$dest"; fi
endef

.PHONY: all prepare generate bindings rust sdk-target native provider build check test test-c install-miri miri sanitize bench install test-installed source-zip

all: build provider

prepare:
	mkdir -p bin native

generate: prepare
	python3 tools/bindings.py

bindings: prepare
	python3 tools/bindings.py --check

rust: bindings
	cargo build $(FLAGS) --workspace

# Cargo only marks a cache it creates itself. When a nested build runs first,
# let Cargo initialize the target so later clean --target-dir is safe.
sdk-target:
	@if [[ ! -d "$(CARGO_TARGET_DIR)" ]]; then cargo build $(FLAGS) -p nantar-bridge; fi

# Link just the .a: when both formats are present -l would prefer the .so.
native: rust
	@mkdir -p "$(NATIVE_DIR)"
	@test -s "$(RELEASE)/$(ARCHIVE)"
	$(call ensure_link,$(RELEASE)/$(ARCHIVE),$(NATIVE_DIR)/$(ARCHIVE),generated)

build: native
	blood --frozen build --release -o bin/rust-blood

provider: bindings
	blood --frozen build bridge_provider --emit cdylib --rt-prefix brblood_v1 --emit-header bin/provider.h -o bin/libnantar_blood_v1.so

check: native
	cargo fmt -p nantar-bridge -p nantar-rust-core -p nantar-blood-host --check
	rustfmt --edition 2024 --check tests/sdk/bridge.rs
	cargo clippy $(FLAGS) --workspace --all-targets -- -D warnings
	blood --frozen check
	blood --frozen lint

test-c: native provider
	@mkdir -p "$(VERIFY)"
	clang++ -std=c++20 -Werror -Wall -Wextra -pedantic -fsyntax-only -x c++ -include abi/bridge_abi.h bin/provider.h
	$(CC) $(CFLAGS) tests/host.c "$(RELEASE)/$(ARCHIVE)" $(NATIVE_LIBS) -o "$(VERIFY)/static-host"
	"$(VERIFY)/static-host"
	$(CC) $(CFLAGS) tests/host.c "$(RELEASE)/libnantar_rust_core.so" -pthread -o "$(VERIFY)/shared-host"
	"$(VERIFY)/shared-host"
	$(CC) $(CFLAGS) -Ibin tests/provider.c "$(CURDIR)/bin/libnantar_blood_v1.so" -o "$(VERIFY)/provider-host"
	"$(VERIFY)/provider-host"

test: all check test-c
	cargo test $(FLAGS) --workspace
	cargo test $(FLAGS) -p nantar-blood-host --example label
	blood --frozen test --engine native --release
	blood --frozen test --engine native --release -k "Blood Rust Blood" --seeds 128
	python3 tests/integration.py

install-miri: prepare
	bash tools/install-miri.sh

# Interpret the pure Rust SDK; the native sanitizers below exercise linked FFI.
miri: sdk-target
	cargo miri test --locked -p nantar-bridge

sanitize: native miri
	blood --frozen test --engine native --dev --asan
	blood --frozen test --engine native --dev --tsan
	blood --frozen test --engine native --dev --ubsan
	bash tools/sanitize.sh thread
	bash tools/sanitize.sh address

bench: build
	cargo run $(FLAGS) -p nantar-rust-core --example ffi_bench
	bin/rust-blood --bench rust-ast < rust-bridge/src/registry.rs
	printf 'Rust + Blood' | bin/rust-blood --bench js-compat upper
	python3 -c 'import sys; sys.stdout.buffer.write(b"B" * 4096)' | bin/rust-blood --bench blood-base64

# Blood 0.0.28 rejects whitespace (even URL-escaped spaces) in local Git
# dependency addresses. Give consumers a stable local path, not a second copy.
install: all
	mkdir -p "$(PREFIX)/bin" "$(PREFIX)/share"
	$(call ensure_link,$(CURDIR),$(SDK))
	$(call ensure_link,$(CURDIR)/bin/rust-blood,$(PREFIX)/bin/rust-blood)
	"$(PREFIX)/bin/rust-blood" --list

test-installed: sdk-target
	@mkdir -p "$(VERIFY)"
	python3 tests/installed.py "$(SDK)"

# Archive the tree, not the commit: Git otherwise puts a commit ID in the ZIP.
# Local configuration, history and untracked build outputs stay in the checkout.
source-zip:
	@root="$$(git rev-parse --show-toplevel)"; \
	[[ "$$root" -ef . ]] || { echo "Run source-zip in the bridge Git repository" >&2; exit 1; }; \
	tree="$$(git rev-parse --verify 'HEAD^{tree}')"; \
	mtime="$$(git show -s --format=%ct HEAD)"; \
	name=Nantar-Rust-Blood-Bridge-source.zip; \
	mkdir -p "$(DIST_DIR)"; \
	TZ=UTC git archive --format=zip --mtime="@$$mtime" --prefix=Nantar-Rust-Blood-Bridge/ \
	  --output="$(DIST_DIR)/$$name" "$$tree"; \
	cd "$(DIST_DIR)"; sha256sum "$$name" | tee "$$name.sha256"
