# shellguard-fixture: rule=X-002 expect=fire also=B-004
# A secret build argument is expanded on a RUN command line.
FROM debian:12-slim
ARG API_TOKEN
RUN curl -fsSL -H "Authorization: Bearer ${API_TOKEN}" -o /opt/data.json https://example.com/data.json
USER app
