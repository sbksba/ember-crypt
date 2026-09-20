# Delivery image. Two stages: compile the wasm in the first, keep only the
# static files in the second.
#
#   podman build -f Containerfile -t ember-crypt .
#   podman run --rm -p 8080:8080 ember-crypt

# --- stage 1: build ----------------------------------------------------------
FROM docker.io/library/rust:1-slim-bookworm AS build

RUN apt-get update && apt-get install -y --no-install-recommends \
      pkg-config libssl-dev ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
RUN rustup target add wasm32-unknown-unknown
RUN cargo install wasm-pack --locked

WORKDIR /src

# Manifests first: while they are unchanged, podman reuses the dependency layer
# and only our own code is recompiled.
COPY Cargo.toml ./
COPY ocd-core/Cargo.toml ocd-core/
COPY ocd-cli/Cargo.toml ocd-cli/
COPY ocd-wasm/Cargo.toml ocd-wasm/
RUN mkdir -p ocd-core/src ocd-cli/src ocd-wasm/src \
    && echo "" > ocd-core/src/lib.rs \
    && echo "fn main() {}" > ocd-cli/src/main.rs \
    && echo "" > ocd-wasm/src/lib.rs \
    && cargo build --release --target wasm32-unknown-unknown -p ocd-wasm || true

COPY ocd-core ocd-core
COPY tools tools
COPY ocd-cli ocd-cli
COPY ocd-wasm ocd-wasm
COPY web web

# Break the fingerprint of the dummy files so cargo really recompiles.
RUN touch ocd-core/src/lib.rs ocd-wasm/src/lib.rs \
    && cargo test -p ocd-core --release \
    && wasm-pack build ocd-wasm --target web --out-dir ../web/pkg --release

# --- stage 2: serve ----------------------------------------------------------
FROM docker.io/library/nginx:alpine

# Unprivileged port: the image runs rootless as is, with no --cap-add and no
# special mapping.
COPY web/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /src/web /usr/share/nginx/html

# Guard rail: if a file is missing, the image still starts and nginx serves
# silent 404s — the browser then replays its cache and you end up debugging a
# ghost. Better to break the build right here.
RUN rm -f /usr/share/nginx/html/nginx.conf \
    && for f in index.html css/style.css js/main.js js/iso.js js/fx.js js/anim.js \
                js/i18n.js pkg/ocd_wasm.js pkg/ocd_wasm_bg.wasm; do \
         [ -s "/usr/share/nginx/html/$f" ] || { echo "MISSING FILE: $f"; exit 1; }; \
       done \
    && grep -q '\[hidden\]' /usr/share/nginx/html/css/style.css \
    && echo "assets complete" \
    && nginx -t

EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s \
  CMD wget -qO- http://127.0.0.1:8080/ >/dev/null || exit 1

CMD ["nginx", "-g", "daemon off;"]
