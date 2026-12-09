# Laravel for Rust: Rust, Node.js, and the Laravel CLI, which runs `laravel dev` and the application's
# commands.
FROM rust:1-bookworm

ARG WWWGROUP=1000
ARG NODE_VERSION=24

WORKDIR /var/www/html

ENV DEBIAN_FRONTEND=noninteractive
ENV TZ=UTC
ENV LANG=C.UTF-8
# Builds go to a volume, apart from the target directory the developer's own machine builds into.
ENV CARGO_TARGET_DIR=/home/sail/target
ENV SAIL_CACHE_DIRECTORIES="/usr/local/cargo/registry /home/sail/target"

RUN printf 'Acquire::http::Pipeline-Depth 0;\nAcquire::http::No-Cache true;\nAcquire::BrokenProxy true;\n' > /etc/apt/apt.conf.d/99custom \
    && apt-get update \
    && apt-get install -y gosu socat xz-utils postgresql-client \
    && curl -fsSL https://deb.nodesource.com/setup_$NODE_VERSION.x | bash - \
    && apt-get install -y nodejs \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* \
    && chmod a+rwx /usr/local/cargo

COPY install-laravel-cli /usr/local/bin/install-laravel-cli
RUN install-laravel-cli

RUN groupadd --force -g $WWWGROUP sail \
    && useradd -ms /bin/bash --no-user-group -g $WWWGROUP -u 1337 sail \
    && git config --global --add safe.directory /var/www/html

COPY start-container sail-dev /usr/local/bin/

EXPOSE 8000/tcp

ENTRYPOINT ["start-container"]
CMD ["sail-dev"]
