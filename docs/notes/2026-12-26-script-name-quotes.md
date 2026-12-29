## What's new

- **Python scripts** can give a name, tag or other text with quotes and
  braces in it, such as `5" pipe` or `A{B`; it arrives exactly as written.

## Build log

- Text arguments of `operandi.run` and the calls built on it keep single and
  uneven braces (#2225, branch script-name-quotes). `operandi.py` `_quoted`,
  read back by `command_line::tokens`. Tests: `a_name_keeps_its_quotes_and_braces`,
  `lists_and_tag_values_keep_their_quotes_and_braces`. Not hand-checked.
