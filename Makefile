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
PORT        ?= 8080
EDITOR_PORT ?= 8081
SITE_PORT   ?= 8082
SEED        ?= 42
MAP         ?= ocd-core/prefabs/example-dungeon.map
N           ?= 500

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
.PHONY: help bench blame-ignore check clean clean-volumes clippy dev-image editor fmt image lan map play-map prefabs serve serve-local serve-site share site survey test validate wasm xcheck

help:
	@echo "The Ember Crypt"
	@echo
	@echo "  make test            run the engine test suite"
	@echo "  make bench [N=500]   balance report from two reference bots"
	@echo "  make wasm            compile ocd-wasm into web/pkg"
	@echo "  make serve [PORT=]   build and serve the game on :$(PORT)"
	@echo "  make lan             same, plus the address phones on your network use"
	@echo ""
	@echo "  authoring tools"
	@echo "  make map [SEED=42]   print a generated dungeon, no fog"
	@echo "  make survey [N=500]  scan seeds for unreachable or stunted dungeons"
	@echo "  make prefabs         validate every file in ocd-core/prefabs"
	@echo "  make editor          serve the prefab editor on :$(EDITOR_PORT)"
	@echo "  make xcheck          check the editor still agrees with the engine"
	@echo "  make blame-ignore    refresh .git-blame-ignore-revs from the history"
	@echo "  make site            build the public site into _site/"
	@echo "  make serve-site      build it and serve it on :$(SITE_PORT)"
	@echo "  make validate MAP=   parse and check a community map"
	@echo "  make play-map MAP=   watch a bot play one"
	@echo "  make share MAP=      print a share link for one"
	@echo ""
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

map: $(TOOLCHAIN)
	$(RUN) cargo run --release -p ocd-cli -- --map --seed $(SEED)

survey: $(TOOLCHAIN)
	$(RUN) cargo run --release -p ocd-cli -- --survey $(N)

# Every prefab is parsed and echoed back. A file that fails here would panic at
# run time instead, which is a much worse place to learn about a typo.
prefabs: $(TOOLCHAIN)
	@for f in ocd-core/prefabs/*.map; do \
	  echo "-> $$f"; \
	  $(RUN) cargo run --quiet --release -p ocd-cli -- --check-prefab "$$f" >/dev/null || exit 1; \
	done
	@echo "all prefabs valid"

# The editor re-implements validation and share links in JavaScript. This holds
# it to tools/xcheck/expected.tsv, the same contract the Rust test uses, so the
# editor can never export a dungeon the game would refuse. Runs on the host:
# the dev image carries no Node.
xcheck:
	node tools/xcheck/check_editor.js

# Collect every formatting-only commit so `git blame` can skip them. Hashes are
# per-repository — a rebase or a `git am` gives the same change a new one — so
# the list is derived from the history rather than maintained by hand.
blame-ignore:
	@grep '^#' .git-blame-ignore-revs > .git-blame-ignore-revs.new
	@git log --format='%H %s' | awk '$$2 == "style:" { print $$1 }' >> .git-blame-ignore-revs.new
	@mv .git-blame-ignore-revs.new .git-blame-ignore-revs
	@echo "$$(grep -c '^[0-9a-f]' .git-blame-ignore-revs) formatting commit(s) listed"

# Plain HTML with no build step, so file:// works too — this just avoids
# clipboard and download restrictions some browsers put on local files.
editor:
	@echo "-> http://localhost:$(EDITOR_PORT)/editor.html (Ctrl-C to stop)"
	@cd tools && python3 -m http.server $(EDITOR_PORT)

validate: $(TOOLCHAIN)
	$(RUN) cargo run --release -p ocd-cli -- --validate $(MAP)

play-map: $(TOOLCHAIN)
	$(RUN) cargo run --release -p ocd-cli -- --play-map $(MAP) --seed $(SEED)

share: $(TOOLCHAIN)
	$(RUN) cargo run --release -p ocd-cli -- --share $(MAP)

# The landing page, the game and the editor, assembled exactly as GitHub Pages
# serves them. The deploy workflow runs this same script, so what you check
# locally is what gets published.
site: wasm
	python3 site/build.py

# Serve _site the way Pages does, from a subpath, so a link or an asset that
# only works at a domain root fails here rather than after deploying.
serve-site: site
	python3 site/serve.py $(SITE_PORT)

image: wasm
	$(PODMAN) build -f Containerfile -t $(IMAGE_WEB) .

# `-p` publishes on every interface, not just the loopback, so the container is
# already reachable from the network. What is usually missing is a hole in the
# host firewall — see the `lan` target.
SERVE_CMD = $(PODMAN) run --rm -i $(TTY) -p "$(PORT):8080" --name $(IMAGE_WEB) $(IMAGE_WEB)

ifeq ($(CONTAINERISED),1)
serve: image
	@echo "-> http://localhost:$(PORT)"
	$(SERVE_CMD)

# Hand the game to phones on the same network: prints the address they should
# open, a QR code when `qrencode` is installed, and the firewall command when
# the port looks closed.
lan: image
	@ip=$$(ip route get 1.1.1.1 2>/dev/null | awk '{print $$7; exit}'); \
	[ -n "$$ip" ] || ip=$$(hostname -I 2>/dev/null | awk '{print $$1}'); \
	if [ -z "$$ip" ]; then echo "could not work out this machine's address"; exit 1; fi; \
	url="http://$$ip:$(PORT)"; \
	echo; echo "   $$url"; echo; \
	if command -v qrencode >/dev/null 2>&1; then qrencode -t ANSIUTF8 "$$url"; \
	else echo "   (install qrencode to get a scannable QR code here)"; fi; \
	if command -v firewall-cmd >/dev/null 2>&1 && \
	   ! firewall-cmd --query-port=$(PORT)/tcp >/dev/null 2>&1; then \
	  echo; \
	  echo "   Port $(PORT) looks closed in firewalld, so phones will just time out."; \
	  echo "   Open it for this session:"; \
	  echo "     sudo firewall-cmd --add-port=$(PORT)/tcp"; \
	  echo "   Or for good:"; \
	  echo "     sudo firewall-cmd --add-port=$(PORT)/tcp --permanent && sudo firewall-cmd --reload"; \
	fi; \
	echo
	$(SERVE_CMD)
else
serve: serve-local

lan: serve-local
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
	rm -rf target web/pkg _site

clean-volumes:
	-$(PODMAN) volume rm ember-cargo-registry ember-cargo-target ember-tool-cache
