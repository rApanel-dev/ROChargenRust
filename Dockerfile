# ROChargenRust: se compila dentro de Docker para no instalar Rust en el servidor.
#   docker build -t rochargenrust:dev .
#   docker run --rm rochargenrust:dev --version

# ── 1. Compilar ──────────────────────────────────────────────────────────────
FROM rust:1.91-slim-bookworm AS compilar
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

# ── 2. Imagen final: solo el binario ────────────────────────────────────────
FROM debian:bookworm-slim
RUN useradd --system --no-create-home --shell /usr/sbin/nologin rochargen
COPY --from=compilar /src/target/release/rochargenrust /usr/local/bin/rochargenrust
USER rochargen
ENTRYPOINT ["/usr/local/bin/rochargenrust"]
