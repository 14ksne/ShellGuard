# shellguard-fixture: rule=B-006 expect=clean
# su -c only receives a constant string.
su app -c 'echo "running as app"'
