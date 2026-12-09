FROM rust:1 AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
COPY templates ./templates
RUN cargo build --release --bin od_manager

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
    && useradd --system --home /app app && mkdir -p /app /data && chown app /data
WORKDIR /app
COPY --from=build /src/target/release/od_manager /app/od_manager
COPY static ./static
USER app
ENV DATABASE_URL=sqlite:///data/od.db UPLOAD_DIR=/data/uploads PRODUCTION=true
EXPOSE 10000
CMD ["/app/od_manager"]
