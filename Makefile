# The Ember Crypt — build entry points.
#
#   make            list the targets
#   make test       engine tests
#   make serve      build the wasm and serve on :8080
#   make bench N=500
#
# Everything runs inside podman by default, so a full rustup plus the wasm32
# target never has to be installed on the host. Set RUST_LOCAL=1 to use your own
# toolchain instead; the same fallback applies automatically when podman is
# missing.

IMAGE_DEV := ember-crypt-dev
IMAGE_WEB := ember-crypt
PORT      ?= 8080
N         ?= 500

PODMAN := $(shell command -v podman 2>/dev/null)
# `-t` only when a terminal is attached, so the targets also work in CI.
TTY := $(shell [ -t 0 ] && echo -t)

ifneq ($(strip $(RUST_LOCAL)),)
  CONTAINERISED := 0
else ifeq ($(strip $(PODMAN)),)
  CONTAINERISED := 0
else
  CONTAINERISED := 1
endif

ifeq ($(CONTAINERISED),1)
  # The cargo caches live in named volumes; without them every invocation would
  # recompile the whole dependency graph.
  RUN := $(PODMAN) run --rm -i $(TTY) \
           -v "$(CURDIR):/src:Z" \
           -v ember-cargo-registry:/usr/local/cargo/registry \
           -v ember-cargo-target:/src/target \
           -v ember-tool-cache:/root/.cache \
           -w /src $(IMAGE_DEV)
  TOOLCHAIN := dev-image
else
  RUN :=
  TOOLCHAIN :=
endif

.DEFAULT_GOAL := help
.PHONY: help test bench wasm serve serve-local image dev-image fmt clippy check clean clean-volumes

help:
	@echo "The Ember Crypt"
	@echo
	@echo "  make test            run the engine test suite"
	@echo "  make bench [N=500]   balance report from two reference bots"
	@echo "  make wasm            compile ocd-wasm into web/pkg"
	@echo "  make serve [PORT=]   build and serve the game on :$(PORT)"
	@echo "  make image           build the delivery image only"
	@echo "  make fmt clippy      format and lint"
	@echo "  make check           fmt --check, clippy and tests, as CI would"
	@echo "  make clean           drop build artefacts"
	@echo "  make clean-volumes   drop the podman cache volumes"
	@echo
ifeq ($(CONTAINERISED),1)
	@echo "  running through podman (set RUST_LOCAL=1 to use your own toolchain)"
else
	@echo "  running on the host toolchain"
endif

dev-image:
	@if ! $(PODMAN) image exists $(IMAGE_DEV) 2>/dev/null; then \
	  echo "-> building the dev image (once)"; \
	  $(PODMAN) build -f Containerfile.dev -t $(IMAGE_DEV) . ; \
	fi

test: $(TOOLCHAIN)
	$(RUN) cargo test -p ocd-core

bench: $(TOOLCHAIN)
	$(RUN) cargo run --release -p ocd-cli -- --bench $(N)

# The cargo target volume is shared across invocations and cargo decides what to
# rebuild from modification times. An extracted archive restores old mtimes, so
# cargo can treat a cache built from OTHER sources as still valid and rebuild
# nothing. Touching the sources removes the ambiguity at no cost.
wasm: $(TOOLCHAIN)
	@find ocd-core ocd-cli ocd-wasm -name '*.rs' -exec touch {} +
	$(RUN) wasm-pack build ocd-wasm --target web --out-dir ../web/pkg --release
	@echo "   web/pkg ready: $$(du -sh web/pkg | cut -f1)"

image: wasm
	$(PODMAN) build -f Containerfile -t $(IMAGE_WEB) .

ifeq ($(CONTAINERISED),1)
serve: image
	@echo "-> http://localhost:$(PORT)"
	$(PODMAN) run --rm -i $(TTY) -p "$(PORT):8080" --name $(IMAGE_WEB) $(IMAGE_WEB)
else
serve: serve-local
endif

# Without podman a static server is enough; .wasm just has to go out with the
# right MIME type, or the browser refuses to stream-instantiate it.
serve-local: wasm
	@echo "-> http://localhost:$(PORT) (Ctrl-C to stop)"
	@cd web && python3 -c "import http.server as h, socketserver as s, sys; \
	  H=h.SimpleHTTPRequestHandler; \
	  H.extensions_map['.wasm']='application/wasm'; \
	  H.extensions_map['.js']='text/javascript'; \
	  s.TCPServer.allow_reuse_address=True; \
	  s.TCPServer(('', $(PORT)), H).serve_forever()"

fmt: $(TOOLCHAIN)
	$(RUN) cargo fmt --all

clippy: $(TOOLCHAIN)
	$(RUN) cargo clippy --workspace --all-targets -- -D warnings

check: $(TOOLCHAIN)
	$(RUN) cargo fmt --all -- --check
	$(RUN) cargo clippy --workspace --all-targets -- -D warnings
	$(RUN) cargo test -p ocd-core

clean:
	rm -rf target web/pkg

clean-volumes:
	-$(PODMAN) volume rm ember-cargo-registry ember-cargo-target ember-tool-cache
