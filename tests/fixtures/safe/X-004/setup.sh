# shellguard-fixture: rule=X-004 expect=clean also=B-002
# Unchanged from the vulnerable fixture: B-002 still applies, X-004 does not.
rm -rf "$CACHE_DIR/"
