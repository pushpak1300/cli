# Laravel for Go: Go, Node.js, and the Laravel CLI, which runs `laravel dev` and the application's
# commands.
FROM golang:1-bookworm

ARG WWWGROUP=1000
ARG NODE_VERSION=24

WORKDIR /var/www/html

ENV DEBIAN_FRONTEND=noninteractive
ENV TZ=UTC
ENV LANG=C.UTF-8
ENV GOCACHE=/home/sail/.cache/go-build
ENV SAIL_CACHE_DIRECTORIES="/go/pkg /home/sail/.cache"

RUN printf 'Acquire::http::Pipeline-Depth 0;\nAcquire::http::No-Cache true;\nAcquire::BrokenProxy true;\n' > /etc/apt/apt.conf.d/99custom \
    && apt-get update \
    && apt-get install -y gosu socat xz-utils postgresql-client \
    && curl -fsSL https://deb.nodesource.com/setup_$NODE_VERSION.x | bash - \
    && apt-get install -y nodejs \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/*

COPY install-laravel-cli /usr/local/bin/install-laravel-cli
RUN install-laravel-cli

RUN groupadd --force -g $WWWGROUP sail \
    && useradd -ms /bin/bash --no-user-group -g $WWWGROUP -u 1337 sail \
    && git config --global --add safe.directory /var/www/html

COPY start-container sail-dev /usr/local/bin/

EXPOSE 8000/tcp

ENTRYPOINT ["start-container"]
CMD ["sail-dev"]
