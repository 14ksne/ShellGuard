# shellguard-fixture: rule=X-005 expect=clean
# LOG_LEVEL is printed, never evaluated.
printf 'log level: %s\n' "$LOG_LEVEL"
