# shellguard-fixture: rule=X-005 expect=fire also=B-001
# A build ENV value reaches eval in the script started by CMD.
FROM debian:12-slim
ENV ON_START="echo ready"
COPY start.sh /usr/local/bin/start.sh
USER app
CMD ["bash", "/usr/local/bin/start.sh"]
