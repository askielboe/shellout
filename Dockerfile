FROM rust:1-bookworm AS builder
RUN apt-get update && apt-get install -y build-essential pkg-config libclang-dev && rm -rf /var/lib/apt/lists/*
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY shellout-core/ shellout-core/
COPY shellout-server/ shellout-server/
# Stub out the TUI crate to avoid building its dependencies
RUN mkdir -p shellout-tui/src && echo 'fn main() {}' > shellout-tui/src/main.rs
COPY shellout-tui/Cargo.toml shellout-tui/Cargo.toml
ARG CARGO_BUILD_JOBS=0
RUN cargo build --release -p shellout-server --jobs=${CARGO_BUILD_JOBS}

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /build/target/release/shellout-server /usr/local/bin/
EXPOSE 3000
ENTRYPOINT ["shellout-server", "serve"]
