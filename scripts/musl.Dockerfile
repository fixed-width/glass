# Keep the Rust version aligned with rust-toolchain.toml.
FROM rust:1.100.0-alpine@sha256:8d0e82abfdf9a38071e07cabc5afba4ddbe077631a80e4e742a760c38beadc33

RUN apk add --no-cache build-base cmake git perl pkgconf \
    && rustup component add rustfmt clippy

WORKDIR /work
