# Sample data

All people, addresses, order numbers and amounts are made up. Addresses use `example.com`.

* `emails-<company>.json`: the latest 60 emails of each demo company, as the app holds them after classification
  (`GET /api/companies/{id}/state`). Field meanings are in the technical appendix (data dictionary); the main ones are
  `type` (lane), `category`, `severity` (priority), `sentiment`, `confidencePct`, `review` (a person should read it),
  `classifiedBy` (`rules`, `rules+ai` or `ai`) and `tags`.
* `messages-to-try.csv`: 42 messages to paste into the message box. `expected` is what a person would pick, written
  before the messages were run. Several are hard on purpose (Hinglish, negation, two problems in one message, words like
  "chargeback" in a harmless question, spam). `kind` says what makes each one interesting.
