# shellguard-fixture: rule=X-006 expect=clean
# The token file is mounted for one RUN only: it is never written to a layer.
FROM node:22-slim
RUN --mount=type=secret,id=npmrc,target=/root/.npmrc npm ci
USER app
