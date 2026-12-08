# shellguard-fixture: rule=X-004 expect=fire also=B-002
# setup.sh contains a B-002 pattern and runs before USER switches away from root.
FROM debian:12-slim
COPY setup.sh /usr/local/bin/setup.sh
RUN bash /usr/local/bin/setup.sh
USER app
