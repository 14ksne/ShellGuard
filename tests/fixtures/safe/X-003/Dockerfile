# shellguard-fixture: rule=X-003 expect=clean
# The script is saved, checked against a pinned hash (placeholder), then run: nothing is piped into a shell.
FROM debian:12-slim
RUN curl -fsSL -o /opt/install.sh https://example.com/install.sh \
    && echo "0000000000000000000000000000000000000000000000000000000000000000  /opt/install.sh" | sha256sum -c - \
    && sh /opt/install.sh
USER app
