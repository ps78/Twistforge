# syntax=docker/dockerfile:1
# The solver service. Build context: the repository root (the Cargo workspace).
#   docker build -f engine/service/Dockerfile .
# Multi-arch by construction (no arch-specific steps): `docker buildx build --platform
# linux/amd64,linux/arm64` gives the Pi image too.

FROM rust:1.100-slim-trixie AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY .cargo .cargo
COPY engine engine
# `sharing=locked`: Compose builds the host and solver images in parallel, and both use these
# caches. Shared (the default), two cargo processes unpack the same crate at once and fail.
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/src/target,sharing=locked \
    cargo build --release --locked -p twistforge-service \
 && cp target/release/twistforge-service /usr/local/bin/

FROM debian:trixie-slim
RUN useradd --system --uid 10001 solver  && mkdir -p /var/lib/twistforge/tables  && chown solver /var/lib/twistforge/tables
COPY --from=build /usr/local/bin/twistforge-service /usr/local/bin/
USER solver
# The optimal 3×3×3 tables (1.7 GB strong, 115 MB standard): built here at the first start and
# kept, given a volume.
ENV TWISTFORGE_SOLVER_ADDR=0.0.0.0:8080 RUST_LOG=info TWISTFORGE_TABLES=/var/lib/twistforge/tables
VOLUME /var/lib/twistforge/tables
# Not published: only the host reaches this port, over the internal Docker network.
EXPOSE 8080
ENTRYPOINT ["twistforge-service"]
