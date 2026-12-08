# shellguard-fixture: rule=X-001 expect=fire
# A secret build argument is copied into ENV and persists in the image.
FROM debian:12-slim
ARG API_TOKEN
ENV API_TOKEN=${API_TOKEN}
USER app
