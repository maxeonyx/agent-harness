# browser: a chat hands a chore in real pages to a browser agent

```sh
demos/browser/run.sh
```

It runs on the test brain `browser` (`dev/drive.mjs`) and prints its link to watch. It takes under a minute and about ten requests on the subscription, every role on Sonnet at low effort (`MODEL=…` for another).

What happens:

1. You ask a chat (the `chat` role) to do your October expense claim: the receipts are a table in `site/receipts.html`, and the claim is a form in `site/claim.html` whose lines are added by a button. Only the work receipts, and don't submit it.
2. The chat starts a `browser` agent with a brief. The agent opens tabs of its own with the `tab` tool, each under a `background` name. It reads the receipts with `page` (JavaScript in the tab, returning text), goes to the claim form in the same tab, and fills the form with a `browser` script that clicks **Add line** and fills every field in one go, with no screenshots. It checks the result by reading the form back, and leaves **Submit** alone.
3. Its tab is a running background call, so handing it on is `pass`. The agent passes the tab to the chat and finishes. The chat, which has no browser tools, passes it to you. It is now yours: it shows under the chat as handed to Max.
4. The script reads the browser over DevTools as you would see it: the form filled in, and not submitted.
5. You stop the call (`act PORT stop CALL`, the Stop button on it in the face), which closes the tab. Then you say the work is done, and the chat marks it so and writes its result.

The browser is the limb's `browser` set, which launches Playwright's `chrome-headless-shell` with a profile of its own, in the set's state (`~/.local/state/harness/limbs/<limb>/browser/profile`; on a test brain, under `.drive.ignore/browser/state`). The brain's `--browser SET=REACH` says otherwise (`harness-brain --help`); Max's own Edge is reached through the Edge keeper (`demos/edge-client`).
