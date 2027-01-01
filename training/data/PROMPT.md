# Prompt for ChatGPT: broader training data

Write `training/data/zero_data_broad.tsv` and push it to the branch
`claude/zero-app`. Do not change any other file. Do not look for, ask for or
write test sets.

It trains the classifier of ZERO, a Linux voice assistant, which picks one
action for a spoken request.

Format: one row per line, real tab characters, header `request<TAB>tool<TAB>argument`.

| tool | argument |
|---|---|
| volume | `+N`, `-N`, `N`, `mute` or `unmute` |
| brightness | `+N`, `-N` or `N` |
| media | `play`, `pause`, `next` or `previous` |
| power | `shutdown`, `reboot` or `suspend` |
| lock | empty |
| workspace | `1` to `9`, `next` or `previous` |
| open_app | the app's name |
| open_url | the full https address |
| open_file | the file name |
| web_search | what to search for, in the request's words |
| timer | such as `90s`, `8m`, `1h30m` |
| type_text | exactly the words to type |
| none | empty |

Write 1500 rows:

- 600 `none` rows: everyday talk ZERO must ignore. Greetings and farewells,
  remarks to people in the room, thinking aloud, unfinished sentences, stories
  about the past that mention volume, films or restarting, questions about how
  something works, taking a request back, things ZERO cannot do (delete, install,
  send, buy, change settings or passwords).
- 900 rows spread evenly over the other actions. For each action use many
  different ways of asking: plain orders, polite questions, complaints that
  imply the action ("I can barely hear this"), the reason first and the order
  after, and many different opening verbs and phrases.

Rules: no two rows that differ only in a number or a name; Indian English is
welcome; the argument must be readable from the request itself.

## Quality rules

The first `zero_data_broad.tsv` was rejected as templated. Replace it from
scratch and reuse none of its sentences. "Opening" means the first three words.

1. No opening on more than 20 action rows, or on more than 5 `none` rows.
2. No single polite wrapper ("could you", "would you", "please", "I need you
   to", "ZERO") starts more than 45 action rows. Most rows have none.
3. At most 90 action rows end in "please" or "right now".
4. No two rows that differ only in polite words, fillers or punctuation.
5. Amounts are said as people say them ("up by ten", "to sixty"). A request
   never contains "+10" or "-25"; the sign belongs in the argument only.
6. Every `none` row is a whole sentence that a person would say. Do not join a
   stock opening to a fragment.
7. Write in batches of 100, each sentence on its own. No templates, no lists of
   parts to combine and no generator script.

Before pushing, count rules 1 to 5 over the whole file and report the numbers.
