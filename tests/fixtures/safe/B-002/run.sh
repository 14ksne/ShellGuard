# shellguard-fixture: rule=B-002 expect=clean
# BUILD_DIR is a non-empty constant set by the script itself.
BUILD_DIR="/opt/app/build"
rm -rf "$BUILD_DIR/"
