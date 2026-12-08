# shellguard-fixture: rule=B-001 expect=clean
# sh -c only receives a constant string.
sh -c 'echo "build finished"'
