# shellguard-fixture: rule=X-004 expect=fire also=B-002
# CACHE_DIR is never set: the path can expand to "/".
rm -rf "$CACHE_DIR/"
