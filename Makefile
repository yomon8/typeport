GO ?= go
NPM ?= npm
VERSION ?= dev
PORT ?= 3847
FLAGS = -trimpath -ldflags '-s -w -X github.com/yomon8/typeport/internal/cli.Version=$(VERSION)'
WIN = CGO_ENABLED=0 GOOS=windows GOARCH=amd64
RELEASE = typeport_$(VERSION)_windows_amd64.exe

.PHONY: setup dev web-build build build-mock build-windows test lint test-e2e dist

setup:
	$(GO) mod download
	cd web && $(NPM) ci

web-build:
	cd web && $(NPM) run build

dev: build-mock
	@set -e; dist/typeport-mock --mode mock --port $(PORT) --origin http://127.0.0.1:5173 --pair & pid=$$!; \
	  trap 'kill $$pid 2>/dev/null || true' EXIT INT TERM; \
	  cd web && TYPEPORT_PORT=$(PORT) $(NPM) run dev

ifeq ($(shell $(GO) env GOOS),windows)
build: build-windows
else
build: build-mock
endif

build-mock: web-build
	mkdir -p dist
	CGO_ENABLED=0 $(GO) build -tags mock $(FLAGS) -o dist/typeport-mock ./cmd/typeport

build-windows: web-build
	mkdir -p dist
	$(WIN) $(GO) build -tags= $(FLAGS) -o dist/typeport.exe ./cmd/typeport

test: web-build
	$(GO) test ./cmd/... ./internal/...
	cd web && $(NPM) test

lint: web-build
	$(GO) vet ./cmd/... ./internal/...
	$(GO) vet -tags mock ./cmd/... ./internal/...
	$(WIN) $(GO) vet ./cmd/... ./internal/...
	cd web && $(NPM) run lint

test-e2e: build-mock
	cd web && $(NPM) run test:e2e

dist: build-windows
	cp dist/typeport.exe dist/$(RELEASE)
	cd dist && sha256sum $(RELEASE) > checksums_$(VERSION).txt
