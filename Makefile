NPM ?= npm
VERSION ?= dev
PORT ?= 3847
export CARGO_TARGET_DIR ?= target
# All Cargo builds embed the same Vite output directory.
.NOTPARALLEL:
export TYPEPORT_VERSION = $(VERSION)
export TYPEPORT_REVISION := $(shell git rev-parse HEAD 2>/dev/null || echo local)
RELEASE = typeport_$(VERSION)_windows_amd64.exe
RELEASE_LINUX = typeport_$(VERSION)_linux_amd64
WIN = x86_64-pc-windows-gnu
LINUX = x86_64-unknown-linux-musl
ifeq ($(OS),Windows_NT)
WIN = x86_64-pc-windows-msvc
EXE = .exe
endif

.PHONY: setup dev web-build build build-mock build-windows build-linux test lint test-e2e dist

setup:
	cargo fetch --locked
	cd web && $(NPM) ci
	$(MAKE) web-build

web-build:
	cd web && $(NPM) run build

dev: build-mock
	@set -e; dist/typeport-mock$(EXE) serve --port $(PORT) --origin http://127.0.0.1:5173 --pair & pid=$$!; \
	  trap 'kill $$pid 2>/dev/null || true' EXIT INT TERM; \
	  cd web && TYPEPORT_PORT=$(PORT) $(NPM) run dev

ifeq ($(OS),Windows_NT)
build: build-windows
else
build: build-linux
endif

build-mock: web-build
	node scripts/licenses.mjs mock
	mkdir -p dist
	cargo build --locked --features mock
	cp "$(CARGO_TARGET_DIR)/debug/typeport$(EXE)" dist/typeport-mock$(EXE)

build-windows: web-build
	node scripts/licenses.mjs $(WIN)
	mkdir -p dist
	cargo build --locked --release --target $(WIN) --no-default-features
	cp "$(CARGO_TARGET_DIR)/$(WIN)/release/typeport.exe" dist/typeport.exe

build-linux: web-build
	node scripts/licenses.mjs $(LINUX)
	mkdir -p dist
	cargo build --locked --release --target $(LINUX) --no-default-features
	cp "$(CARGO_TARGET_DIR)/$(LINUX)/release/typeport" dist/typeport

test: web-build
ifeq ($(OS),Windows_NT)
	cargo test --locked
else
	cargo test --locked --features mock
	cargo test --locked --no-default-features
endif
	cd web && $(NPM) test

lint: web-build
	cargo fmt --check
	cargo clippy --locked --all-targets --features mock -- -D warnings
ifneq ($(OS),Windows_NT)
	cargo clippy --locked --all-targets --no-default-features -- -D warnings
endif
	cargo clippy --locked --all-targets --target $(WIN) -- -D warnings
	cd web && $(NPM) run lint

test-e2e: build-mock
	node scripts/test-lan.mjs ./dist/typeport-mock$(EXE)
	cd web && $(NPM) run test:e2e

ifeq ($(OS),Windows_NT)
dist: build-windows
	cp dist/typeport.exe dist/$(RELEASE)
	cd dist && sha256sum $(RELEASE) > checksums_$(VERSION).txt
else
dist: build-windows build-linux
	cp dist/typeport.exe dist/$(RELEASE)
	cp dist/typeport dist/$(RELEASE_LINUX)
	cd dist && sha256sum $(RELEASE) > checksums_$(VERSION).txt
	cd dist && sha256sum $(RELEASE_LINUX) > checksums_$(VERSION)_linux_amd64.txt
endif
