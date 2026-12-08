# shellguard-fixture: rule=X-002 expect=clean
# The header is mounted for this RUN only and read from a file by curl.
FROM debian:12-slim
RUN --mount=type=secret,id=api_header curl -fsSL -H @/run/secrets/api_header -o /opt/data.json https://example.com/data.json
USER app
