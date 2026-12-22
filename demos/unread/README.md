# unread: a brain opens a database a later build wrote to

```sh
demos/unread/run.sh
```

It takes a few seconds and makes no model calls. A brain launches on a fresh database (the test brain `unread`'s, `.drive.ignore/unread/brain.sqlite`, started and stopped with `dev/drive.mjs`) and stops. Then a record is written as a later build would write it: the brain's next record, saying a fact this build has no word for. The brain launches again on the same database.

Every record is an envelope and a payload. The envelope (its time, its clock, whether it is said or a receipt) is the substrate's, and every build reads it. The payload is the schema's, and a later build may say something this one cannot parse. Such a record is `Unread`: held, skipped, reported, never rewritten. So going back to an earlier build always opens what a later one wrote, and going forward again loses nothing. Only the store's table layout is a boundary between builds.

The direction this protects is a build reading what a later one wrote. A build must read everything an earlier one wrote, so the facts' vocabulary only grows.
