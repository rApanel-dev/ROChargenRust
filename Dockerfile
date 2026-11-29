# ROChargenRust: se compila dentro de Docker para no instalar Rust en el servidor.
#   docker build -t rochargenrust:dev .
#   docker run --rm rochargenrust:dev --version
#   docker run --rm -v /ruta/al/cliente:/cliente:ro rochargenrust:dev cliente /cliente

# ── 1. Compilar ──────────────────────────────────────────────────────────────
FROM rust:1.91-slim-bookworm AS compilar
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --locked -p rochargen-cli

# ── 2. Imagen final: solo el binario ────────────────────────────────────────
FROM debian:bookworm-slim
RUN useradd --system --no-create-home --shell /usr/sbin/nologin rochargen
COPY --from=compilar /src/target/release/rochargen /usr/local/bin/rochargen
USER rochargen
ENTRYPOINT ["/usr/local/bin/rochargen"]
