# ROChargenRust: se compila dentro de Docker para no instalar Rust en el servidor.
#
# Imagen (herramienta y servicio en un solo binario):
#   docker build -t rochargenrust .
#   docker run --rm rochargenrust --version
#   docker run --rm -v /ruta/al/cliente:/cliente:ro rochargenrust cliente /cliente
#
# Solo el binario estático, para instalarlo sin Docker (ver docs/INSTALAR.md):
#   docker build --target binario --output dist .
#   → dist/rochargen (Linux x86_64, sin dependencias)

# ── 1. Compilar un binario estático (musl) ──────────────────────────────────
FROM rust:1.91-slim-bookworm AS compilar
RUN rustup target add x86_64-unknown-linux-musl
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --locked -p rochargen-cli --target x86_64-unknown-linux-musl

# ── 2. Solo el binario (docker build --target binario --output dist .) ─────
FROM scratch AS binario
COPY --from=compilar /src/target/x86_64-unknown-linux-musl/release/rochargen /rochargen

# ── 3. Imagen final: el binario y nada más, sin usuario root ────────────────
FROM scratch
COPY --from=compilar /src/target/x86_64-unknown-linux-musl/release/rochargen /rochargen
USER 65534:65534
EXPOSE 8095
ENTRYPOINT ["/rochargen"]
