FROM node@sha256:6bd9ab43c0ec0190ca7b2d193906cb8b7edf6e7f4afa43ddeccd6452710bffb5
WORKDIR /opt/ts
COPY package.json package-lock.json ./
# Behind a TLS-intercepting proxy, pass its CA as the optional `ca` build secret
# (`--secret id=ca,src=FILE`); a secret never enters an image layer.
RUN --mount=type=secret,id=ca,required=false \
    if [ -s /run/secrets/ca ]; then export NODE_EXTRA_CA_CERTS=/run/secrets/ca npm_config_cafile=/run/secrets/ca; fi \
    && npm ci --ignore-scripts --no-audit --no-fund && node_modules/.bin/tsc --version
WORKDIR /
