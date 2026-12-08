# shellguard-fixture: rule=D-002 expect=clean
# The data directory is not writable by other users.
FROM debian:12-slim
RUN mkdir -p /app/data && chmod 750 /app/data
USER app
