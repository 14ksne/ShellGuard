# shellguard-fixture: rule=B-004 expect=clean
# The password is read by mysql from a mounted file, not passed as an argument.
mysql --defaults-extra-file=/run/secrets/mysql.cnf -u app app_db
