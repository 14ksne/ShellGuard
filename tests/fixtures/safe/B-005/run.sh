# shellguard-fixture: rule=B-005 expect=clean
# The key is read at runtime from a mounted secret file.
AWS_ACCESS_KEY_ID="$(cat /run/secrets/aws_access_key_id)"
export AWS_ACCESS_KEY_ID
