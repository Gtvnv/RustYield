# syntax=docker/dockerfile:1

# ---- Build ----
FROM rust:1-slim-bookworm AS builder
WORKDIR /app

# Camada de dependências: compila com fontes vazias para cachear crates.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src \
    && echo "fn main() {}" > src/main.rs \
    && touch src/lib.rs \
    && cargo build --release --locked \
    && rm -rf src target/release/deps/rustyield* target/release/rustyield*

# Fontes reais (templates e migrations são embutidos em tempo de compilação).
COPY src ./src
COPY templates ./templates
COPY migrations ./migrations
# touch: força o cargo a recompilar o crate (evita reutilizar o binário vazio da camada de cache).
RUN find src -type f -exec touch {} + \
    && cargo build --release --locked --bin rustyield

# ---- Runtime ----
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home --shell /usr/sbin/nologin rustyield

COPY --from=builder /app/target/release/rustyield /usr/local/bin/rustyield

USER rustyield
ENV PORT=3000
EXPOSE 3000

HEALTHCHECK --interval=30s --timeout=5s --start-period=15s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${PORT}/health" || exit 1

CMD ["rustyield"]
