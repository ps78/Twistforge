# syntax=docker/dockerfile:1
# The solver service. Build context: the repository root (the Cargo workspace).
#   docker build -f engine/service/Dockerfile .
# Multi-arch by construction (no arch-specific steps): `docker buildx build --platform
# linux/amd64,linux/arm64` gives the Pi image too.

FROM rust:1.99-slim-trixie AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY .cargo .cargo
COPY engine engine
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p twistforge-service \
 && cp target/release/twistforge-service /usr/local/bin/

FROM debian:trixie-slim
RUN useradd --system --uid 10001 solver
COPY --from=build /usr/local/bin/twistforge-service /usr/local/bin/
USER solver
ENV TWISTFORGE_SOLVER_ADDR=0.0.0.0:8080 RUST_LOG=info
# Not published: only the host reaches this port, over the internal Docker network.
EXPOSE 8080
ENTRYPOINT ["twistforge-service"]
