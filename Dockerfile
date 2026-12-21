FROM lukemathwalker/cargo-chef:latest-rust-1.93-bookworm AS chef
WORKDIR /app

FROM chef AS planner
COPY ./packages ./packages
COPY ./Cargo.toml ./Cargo.lock ./
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
WORKDIR /app

# Plain log output for Docker build logs (Komodo, CI, etc.)
ENV CARGO_TERM_COLOR=never \
    CARGO_TERM_PROGRESS_WHEN=never \
    NO_COLOR=1

# System build deps
RUN apt-get update && apt-get install -y --no-install-recommends \
    g++ pkg-config libx11-dev libasound2-dev libudev-dev libxkbcommon-x11-0 \
    && rm -rf /var/lib/apt/lists/*

# DX builds the client for wasm32.
RUN rustup target add wasm32-unknown-unknown

# Install DX before copying sources/recipe so this layer stays cached.
RUN curl -L --proto '=https' --tlsv1.2 -sSf \
        https://raw.githubusercontent.com/cargo-bins/cargo-binstall/main/install-from-binstall-release.sh | bash \
    && cargo binstall dioxus-cli --root /.cargo -y --force --version 0.7.9
ENV PATH="/.cargo/bin:$PATH"

COPY --from=planner /app/recipe.json recipe.json

# Cook dependencies for the exact targets, profiles, features and RUSTFLAGS DX
# uses. (A plain `cargo chef cook --release` builds into target/release, which DX
# does not reuse; DX builds into target/<triple>/server-release and wasm-release.)
RUN cargo chef cook --locked --no-default-features --profile server-release \
        --recipe-path recipe.json --package web --features server \
        --target x86_64-unknown-linux-gnu
RUN RUSTFLAGS='--cfg getrandom_backend="wasm_js"' \
    cargo chef cook --locked --no-default-features --profile wasm-release \
        --recipe-path recipe.json --package web --features web \
        --target wasm32-unknown-unknown

COPY ./packages ./packages
COPY ./Cargo.toml ./Cargo.lock ./

RUN dx bundle --release --package web

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends \
        ca-certificates libssl3 libbrotli1 libzstd1 zlib1g poppler-utils \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/dx/web/release/web/ /usr/local/app/

ENV PORT=8080
ENV IP=0.0.0.0
ENV RUST_LOG=info

EXPOSE 8080

WORKDIR /usr/local/app
ENTRYPOINT [ "/usr/local/app/server" ]
