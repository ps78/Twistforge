# syntax=docker/dockerfile:1
# The host: the ASP.NET app with the built PWA (and its WASM engine) in wwwroot.
# Build context: the repository root.
#   docker build -f server/Api.Host/Dockerfile .
# Three toolchains, one stage each: Rust builds the engine to WASM, Node builds the PWA around it,
# .NET publishes the host that serves it.

# --- 1. The engine as WebAssembly ----------------------------------------------------------------
FROM rust:1.100-slim-trixie AS wasm
# Must match the `wasm-bindgen` version pinned in engine/wasm/Cargo.toml.
ARG WASM_BINDGEN_VERSION=0.2.130
RUN rustup target add wasm32-unknown-unknown
# `sharing=locked`: Compose builds the host and solver images in parallel, and both use these
# caches. Shared (the default), two cargo processes unpack the same crate at once and fail.
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    cargo install --locked wasm-bindgen-cli --version ${WASM_BINDGEN_VERSION}
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY .cargo .cargo
COPY engine engine
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/src/target,sharing=locked \
    cargo build --release --locked -p twistforge-wasm --target wasm32-unknown-unknown \
 && wasm-bindgen --target web --out-dir /pkg target/wasm32-unknown-unknown/release/twistforge_wasm.wasm

# --- 2. The PWA ----------------------------------------------------------------------------------
FROM node:26-trixie-slim AS ui
# Node no longer ships corepack since version 25.
RUN npm install -g corepack && corepack enable
WORKDIR /src/ui
COPY ui/package.json ui/pnpm-lock.yaml ui/pnpm-workspace.yaml ui/tsconfig.base.json ./
COPY ui/apps/twistforge/package.json apps/twistforge/
COPY ui/packages/engine/package.json packages/engine/
COPY ui/packages/render/package.json packages/render/
COPY ui/packages/runtime/package.json packages/runtime/
RUN --mount=type=cache,target=/root/.local/share/pnpm/store \
    pnpm install --frozen-lockfile
COPY ui .
COPY --from=wasm /pkg packages/engine/pkg
# Vite writes into ../server/Api.Host/wwwroot, i.e. /src/server/Api.Host/wwwroot.
RUN pnpm --filter twistforge build

# --- 3. The host ---------------------------------------------------------------------------------
FROM mcr.microsoft.com/dotnet/sdk:11.0 AS host
WORKDIR /src/server
COPY server/Directory.Build.props ./
COPY server/Api.Host/Api.Host.csproj Api.Host/
RUN dotnet restore Api.Host/Api.Host.csproj
COPY server/Api.Host Api.Host
COPY --from=ui /src/server/Api.Host/wwwroot Api.Host/wwwroot
RUN dotnet publish Api.Host/Api.Host.csproj -c Release --no-restore -o /app

FROM mcr.microsoft.com/dotnet/aspnet:11.0
WORKDIR /app
COPY --from=host /app .
# The image's default user is the unprivileged `app`, and it listens on 8080.
EXPOSE 8080
ENTRYPOINT ["dotnet", "Twistforge.Api.Host.dll"]
