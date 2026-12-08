# shellguard-fixture: rule=B-004 expect=fire
# The password is passed as an argument: it is visible in the process list.
mysql -u app -p"$DB_PASSWORD" app_db
