# shellguard-fixture: rule=B-006 expect=fire
# The first argument is run as a shell command by another user.
su app -c "$1"
