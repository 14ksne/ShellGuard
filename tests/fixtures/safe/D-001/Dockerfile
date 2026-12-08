# shellguard-fixture: rule=D-001 expect=clean
# The final stage switches to the non-root user.
FROM debian:12-slim
RUN useradd --create-home app
USER app
CMD ["echo", "hello"]
