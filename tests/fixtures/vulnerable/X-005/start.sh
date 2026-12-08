# shellguard-fixture: rule=X-005 expect=fire also=B-001
# ON_START comes from the Dockerfile ENV and is evaluated as code.
eval "$ON_START"
