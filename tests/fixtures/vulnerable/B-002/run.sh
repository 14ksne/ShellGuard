# shellguard-fixture: rule=B-002 expect=fire
# BUILD_DIR comes from the environment and can be empty: the path can expand to "/".
rm -rf "$BUILD_DIR/"
