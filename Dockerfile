# Multi-stage build
FROM rust:1.75-bookworm AS builder

WORKDIR /app
COPY Cargo.toml Cargo.lock* ./
COPY build.rs ./
COPY src/ ./src/

RUN cargo build --release

# Runtime
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /app/target/release/docker-log-analyzer /app/dla
RUN mkdir -p /app/logs

EXPOSE 8080

CMD ["/app/dla"]
