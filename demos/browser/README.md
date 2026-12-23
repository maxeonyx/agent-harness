# browser: a chat hands a chore in real pages to a browser agent

`demos/browser/run.sh` runs on the test brain `browser` and prints its link to watch: under a minute and about ten requests on the subscription.

1. Max asks a chat (the `chat` role) to do his October expense claim: the receipts are a table in `site/receipts.html`, and the claim is a form in `site/claim.html` whose lines are added by a button. Only the work receipts, and don't submit it.
2. The chat starts a `browser` agent with a brief. The agent opens a tab of its own with `tab`, under a `background` name, reads the receipts with `look`, and fills the form with a program (`run`) in one go, with no screenshots. It leaves **Submit** alone.
3. Its tab is a running background call, so handing it on is `pass`: the agent passes the tab to the chat and finishes, and the chat, which has no browser tools, passes it to Max.
4. The script reads the browser over DevTools as he would see it: the form filled in, and not submitted.
5. He stops the call (`act PORT stop CALL`, the Stop button on it in the page), which closes the tab. Then he says the work is done, and the chat writes its result.

The browser is the limb's `browser` set, which launches Playwright's `chrome-headless-shell` with a profile of its own, or works in a browser context of its own in the headless browser that `~/.config/agent-harness/browser.json` names, on a machine that launches none. The brain's `--browser SET=REACH` says otherwise (`harness-brain --help`); Max's own Edge is reached through the Edge keeper (`demos/edge-client`).
