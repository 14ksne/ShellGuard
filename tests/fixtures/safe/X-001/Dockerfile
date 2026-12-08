# shellguard-fixture: rule=X-001 expect=clean
# Same ARG -> ENV flow, but the build argument is not a secret.
FROM debian:12-slim
ARG APP_VERSION
ENV APP_VERSION=${APP_VERSION}
USER app
