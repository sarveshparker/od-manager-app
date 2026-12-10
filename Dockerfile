FROM rust:1 AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
COPY templates ./templates
RUN cargo build --release --bin od_manager

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
    && useradd --system --home /app app && mkdir -p /app
WORKDIR /app
COPY --from=build /src/target/release/od_manager /app/od_manager
COPY public ./public
USER app
# Set DATABASE_URL (PostgreSQL / Supabase) when running the container.
ENV PRODUCTION=true
EXPOSE 10000
CMD ["/app/od_manager"]
