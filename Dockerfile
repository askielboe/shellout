FROM rust:1-bookworm AS chef
RUN cargo install cargo-chef
RUN apt-get update && apt-get install -y build-essential pkg-config libclang-dev && rm -rf /var/lib/apt/lists/*
WORKDIR /build

FROM chef AS planner
COPY Cargo.toml Cargo.lock ./
COPY shellout-core/ shellout-core/
COPY shellout-server/ shellout-server/
# Stub out the TUI crate so the planner sees the full workspace
RUN mkdir -p shellout-tui/src && echo 'fn main() {}' > shellout-tui/src/main.rs
COPY shellout-tui/Cargo.toml shellout-tui/Cargo.toml
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /build/recipe.json recipe.json
ARG CARGO_BUILD_JOBS=0
# Build dependencies (cached until Cargo.toml/Cargo.lock change)
RUN cargo chef cook --release -p shellout-server --jobs=${CARGO_BUILD_JOBS} --recipe-path recipe.json
COPY Cargo.toml Cargo.lock ./
COPY shellout-core/ shellout-core/
COPY shellout-server/ shellout-server/
# Stub out the TUI crate to avoid building its dependencies
RUN mkdir -p shellout-tui/src && echo 'fn main() {}' > shellout-tui/src/main.rs
COPY shellout-tui/Cargo.toml shellout-tui/Cargo.toml
RUN cargo build --release -p shellout-server --jobs=${CARGO_BUILD_JOBS}

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /build/target/release/shellout-server /usr/local/bin/
EXPOSE 3000
ENTRYPOINT ["shellout-server", "serve"]
