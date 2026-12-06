# The Sid account service (sid-server): accounts, end-to-end encrypted sync, send-tab.
#
#   docker build -f deploy/core/Dockerfile -t sid-server .        (from the repository root)
#
# The build needs the Rust toolchain; the image holds the binary only. SQLite is compiled into the binary.

FROM rust:1.96-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# The interop suite (needs the Sid repository) and the other services are not part of this image.
RUN cargo build --release --locked -p sid-server \
    && strip target/release/sid-server

FROM debian:bookworm-slim
RUN useradd --system --uid 10001 --home-dir /data --shell /usr/sbin/nologin sid \
    && mkdir -p /data && chown sid /data
COPY --from=build /src/target/release/sid-server /usr/local/bin/sid-server
USER sid
WORKDIR /data
VOLUME /data
ENV SID_BIND=0.0.0.0:8787 \
    SID_DATABASE_URL=sqlite:///data/sid.db \
    SID_LOG_FORMAT=json
EXPOSE 8787
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD ["sid-server", "healthcheck"]
ENTRYPOINT ["sid-server"]
CMD ["serve"]
