# shellguard-fixture: rule=X-005 expect=clean
# The ENV value reaches the script but is only used as data.
FROM debian:12-slim
ENV LOG_LEVEL=info
COPY start.sh /usr/local/bin/start.sh
USER app
CMD ["bash", "/usr/local/bin/start.sh"]
