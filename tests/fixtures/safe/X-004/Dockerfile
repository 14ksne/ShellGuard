# shellguard-fixture: rule=X-004 expect=clean also=B-002
# Same script, but it runs after USER switches to a non-root user.
FROM debian:12-slim
COPY setup.sh /usr/local/bin/setup.sh
USER app
RUN bash /usr/local/bin/setup.sh
