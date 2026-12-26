#!/bin/sh
# Starts one test for cargo-nextest, which checks.sh names as cargo's target
# runner. cargo-nextest gives each test a process group of its own, outside
# the stage's, so its number is recorded in TFII_TEST_GROUPS_FILE for the
# leftover process check. The number is this process's own, which the test
# then takes over.
printf '%s\n' "$$" >>"$TFII_TEST_GROUPS_FILE"
exec "$@"
