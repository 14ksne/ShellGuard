# shellguard-fixture: rule=D-002 expect=fire
# The data directory is made world-writable.
FROM debian:12-slim
RUN mkdir -p /app/data && chmod 777 /app/data
USER app
