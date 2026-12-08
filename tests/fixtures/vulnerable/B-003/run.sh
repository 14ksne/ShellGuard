# shellguard-fixture: rule=B-003 expect=fire
# A fixed name under /tmp can be created in advance by another user.
date > /tmp/build-stamp
