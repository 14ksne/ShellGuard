# shellguard-fixture: rule=X-003 expect=fire
# A downloaded script is piped straight into a shell.
FROM debian:12-slim
RUN curl -fsSL https://example.com/install.sh | sh
USER app
