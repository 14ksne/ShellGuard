# shellguard-fixture: rule=B-003 expect=clean
# mktemp creates a file with a unique, unpredictable name.
stamp="$(mktemp)"
date > "$stamp"
rm -f "$stamp"
