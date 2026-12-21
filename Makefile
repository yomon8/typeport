NPM ?= npm
VERSION ?= dev
PORT ?= 3847
export CARGO_TARGET_DIR ?= target
# All Cargo builds embed the same Vite output directory.
.NOTPARALLEL:
export TYPEPORT_VERSION = $(VERSION)
export TYPEPORT_REVISION := $(shell git rev-parse HEAD 2>/dev/null || echo local)
RELEASE = typeport_$(VERSION)_windows_amd64.exe
WIN = x86_64-pc-windows-gnu
TEST_FLAGS = --features mock
ifeq ($(OS),Windows_NT)
WIN = x86_64-pc-windows-msvc
TEST_FLAGS =
EXE = .exe
endif

.PHONY: setup dev web-build build build-mock build-windows test lint test-e2e dist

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
build: build-mock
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

test: web-build
	cargo test --locked $(TEST_FLAGS)
	cd web && $(NPM) test

lint: web-build
	cargo fmt --check
	cargo clippy --locked --all-targets --features mock -- -D warnings
	cargo clippy --locked --all-targets --target $(WIN) -- -D warnings
	cd web && $(NPM) run lint

test-e2e: build-mock
	node scripts/test-lan.mjs ./dist/typeport-mock$(EXE)
	cd web && $(NPM) run test:e2e

dist: build-windows
	cp dist/typeport.exe dist/$(RELEASE)
	cd dist && sha256sum $(RELEASE) > checksums_$(VERSION).txt
