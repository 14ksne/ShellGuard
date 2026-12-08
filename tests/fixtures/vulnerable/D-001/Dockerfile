# shellguard-fixture: rule=D-001 expect=fire
# A user is created but the final stage never switches to it: the container runs as root.
FROM debian:12-slim
RUN useradd --create-home app
CMD ["echo", "hello"]
