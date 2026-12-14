#!/usr/bin/env bash
# Flags words and characters from docs/development/writing.md in public text:
# the README, docs/, CHANGELOG and the app's strings in src/.
# Put "writing-ok" in a comment on a line to allow it there.
set -uo pipefail
cd "$(dirname "$0")/.."
words='delve|deep dive|crucial|pivotal|robust|seamless|seamlessly|enhance|enhances|enhanced|elevate|bolster|leverage|utilize|foster|fostering|cultivate|showcase|showcasing|underscore|underscores|tapestry|landscape|realm|intricate|multifaceted|nuanced|meticulous|meticulously|vibrant|testament|enduring|align with|aligns with|resonate|garner|valuable insights|comprehensive|holistic|streamline|empower|supercharge|effortless|hassle-free|game-changer|additionally|furthermore|moreover|in summary|in conclusion|ultimately|let me know|i hope this helps|serves as|stands as|boasts|ensure|ensures|ensuring|oops|whoops|awesome|delightful|magic|magically|powerful|unleash'
files=$(git ls-files 'README.md' 'CHANGELOG.md' 'docs/*.md' 'docs/**/*.md' 'src/*.rs' 2>/dev/null | grep -v '^docs/development/writing.md$')
[ -z "$files" ] && exit 0
status=0
# shellcheck disable=SC2086
if grep -n -i -w -E "$words" $files | grep -v 'writing-ok'; then status=1; fi
# Em dashes and curly quotes.
chars=$(printf '\342\200\224|\342\200\234|\342\200\235|\342\200\230|\342\200\231')
# shellcheck disable=SC2086
if grep -n -E "$chars" $files | grep -v 'writing-ok'; then status=1; fi
# Exclamation marks in strings the app shows.
# shellcheck disable=SC2086
if grep -n -E '"[^"]*[a-z]![^="]*"' $(echo $files | tr ' ' '\n' | grep '\.rs$') | grep -v 'writing-ok' | grep -v 'macro_rules\|!(\|![a-z_]'; then status=1; fi
if [ $status -ne 0 ]; then echo "check-writing: see docs/development/writing.md" >&2; fi
exit $status
