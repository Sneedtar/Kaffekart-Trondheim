# Bygges fra repo-roten (trenger database/migrations):
#   docker build -f backend/Dockerfile .
FROM rust:1-bookworm AS build
WORKDIR /app
COPY database ./database
COPY backend/Cargo.toml backend/Cargo.lock ./backend/
# Bufre avhengigheter i et eget lag
RUN mkdir -p backend/src && echo 'fn main(){}' > backend/src/main.rs && touch backend/src/lib.rs \
    && cd backend && cargo build --release
COPY backend/src ./backend/src
RUN touch backend/src/main.rs backend/src/lib.rs && cd backend && cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 kaffekart
COPY --from=build /app/backend/target/release/kaffekart-backend /usr/local/bin/kaffekart-backend
USER kaffekart
ENV HOST=0.0.0.0 PORT=8080 RUST_LOG=info,kaffekart=info
EXPOSE 8080
HEALTHCHECK --interval=15s --timeout=3s --start-period=10s CMD curl -fsS http://localhost:8080/api/health || exit 1
CMD ["kaffekart-backend"]
