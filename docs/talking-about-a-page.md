# Talking about a page while looking at it

A design for Max to say yes or no to. Nothing here is built. The mock-up is at https://pages.dev.localhost/talk/ on his work machine only, because it uses a real page of his and this repo is public. Tap a picture, press the microphone, and move on while it types. The microphone is pretend: it types what he really said about these pictures the next day.

## The answer

**Tap a picture on a chat's page and it fills the window, with the same reply box and microphone still under it. What he says goes to the agent with the picture he was on.** Moving to the next picture is the cut. When he closes it, he is back in the chat with his words in the box, ready to send.

On a page of text nothing changes. His words there already say which part they mean.

## Why this, and not markers for everything

He asked for "markers for where my focus is while i'm talking" (`max:d6c04b50`). The evidence says the trouble is with pictures and built pages, not with text.

- **On text, his words are enough.** Between 8 and 23 December, 141 of the 248 messages he sent in answer to a chat's page covered three or more parts of it. A model cut 45 of those into 271 remarks and placed each one. 242 were settled by his words or by order, and 16 of the other 29 were about the page as a whole. 89 of them could have fitted another part about as well, yet none was visibly taken for the wrong part. The one misreading he complained of (`max:7f893cfd`) had the right part and the wrong meaning.
- **Knowing what was on screen would add little there.** It would have separated the likely part from the next likeliest for about 1 remark in 20 on his computer, and 1 in 8 on his phone. The agent got nearly all of those right anyway.
- **Small pictures stopped him.** On 21 December a page showed him a storyboard as seven small pictures: "I would like to give more detailed feedback, but I can't exactly do that… it's just a bit small" (`max:3731349d`). The next day he got the same story at full size on a page of its own, and gave 699 words, picture by picture, all of them clear.
- **He never pointed while reading.** A mock-up app he used from 9 to 14 December let him mark what he was looking at by dragging, clicking or resting the mouse. In 14 long notes he made one mark each, the whole frame. When he clicked for other reasons, the marks chopped his sentences: one note came out in 40 pieces. But 24 of its 139 notes carry a picture he drew a box round, so he does point at things he can see and can't name.

What this can't show: a remark that went to the wrong part when neither he nor the agent said so. That is the one question for him, at the end.

## What he sees

- **Opening.** A tap on a picture opens it over the chat, as wide as the window, instead of in a new tab. Ctrl-click still opens a tab. The other pictures in the same figure are beside it: a swipe, an arrow key or the arrow at the side moves on. Esc or the × goes back.
- **Bigger still.** A click enlarges it to its own size, to scroll around. On the phone, pinching works as it does anywhere.
- **Talking.** The microphone stays on through opening, moving and closing. The words in the box have a thumbnail of the picture beside them, so he can see what they are tied to. There is no other marker, no sound and no hint text: the next picture sliding in is the signal.
- **Moving mid-sentence.** The sentence finishes with the picture it began on. The last words reach the box about a second after he says them, and this rule keeps them where they belong. A picture he passes without speaking leaves nothing.
- **Correcting.** He says so: "I mean the one before." The words win. The × beside a part puts its words back in the box, as it does today.
- **Not using it.** Nothing is different. Nobody has to open a picture to talk about it.

## What the agent gets

The thumbnail in the box is a line before the words. This uses his real words of 22 December on the pictures from the page of 21 December. Where he was looking wasn't recorded, so the cuts here are taken from the numbers and titles he read out.

Before, words only, in one run of 699:

> …I've picked up the parcel. And then I would move on to the next one, number 5, number 6, whatever. All right. Number 2, what happened to what I just said? This looks good. … On 3, where did that thought go? Now, this is the first one I have substantial feedback on, and that is the why. Now, the why is written as a chain here, but whys aren't chains. They are DAGs. …

After:

> [harness] Max said this with picture 2 of 7 filling his window, “Mid-task at the PC: five things said in one breath become rows, one held in red because it reads two ways”:
>
> Number 2, what happened to what I just said? This looks good. …
>
> [harness] And this with picture 3 of 7, “Where one thought went: your words untouched, its why traced to a goal, its likely day”:
>
> On 3, where did that thought go? Now, this is the first one I have substantial feedback on, and that is the why. …
>
> [harness] And this with no picture open:
>
> …

On this message the lines change no placement, because the pictures had numbers and he read them out. They let him skip reading them out, and they hold when pictures have no numbers. The size is what changes the outcome: he could have given this feedback on the 21st.

## A page the harness didn't draw

An HTML page an agent built opens in a tab of its own today, with no box and no microphone. 35 of the 328 messages I read were about something outside the chat's page, mostly a mock-up. On 9 December the agent couldn't tell which thing on one he meant, and he had to circle it on a screenshot (`max:78e37633`).

It opens in the same view, over the same box. The harness can always say which page was open. A page that wants to say more sends one message, `parent.postMessage({ showing: "The storyboard, frame 3" }, "*")`, each time it shows something else, and the harness treats that as moving to the next picture. That is all a future feedback app has to do to join in. A site that refuses to be shown inside another, such as GitHub, opens in a tab as now.

This is the second piece, after he has tried pictures.

## How it is kept

A message of his is already a list of parts that he stages in the box. A part of words gains one optional key: what filled the window as he said it.

```json
{ "type": "text", "text": "On 3, where did that thought go? …", "on": { "picture": "84b995c9…", "alt": "Where one thought went: …", "nth": 3, "of": 7 } }
```

- Moving on stages what is in the box, as Enter does now, once the sentence under way has ended or no words have come for a moment. Parts said on the same picture, one after the other, join.
- The draft, both his devices, the label on his words and every later quote of them carry it with no further work, because it is part of the message. That is what he asked for in `max:7f893cfd`, for pictures.
- No event and no core type changes. A message with no picture open is the same bytes as today.
- `render::words` turns `on` into the lines above, and is the only place that does. The model provider would refuse the extra key, so it must never pass through.

## Each way of marking focus, and why not

| Mark | How it does | Used? |
|---|---|---|
| The picture he opened | Exact for which picture. Wrong when he compares it with another, and then his words say so | Yes |
| Drawing a box round a bit | Exact, and he did it in 24 of 139 notes. Needs a hand | Later, if "this" inside a picture is still unclear |
| What is on screen in a text page | Settles about 1 remark in 20 on the computer, 1 in 8 on the phone | No, unless the question below says so |
| Mouse | With the mouse in hand on a staff list, the item it was on most was right for 13 of 17 remarks. None on a phone, and it wanders when he reads | No |
| Clicks and taps | He clicks for other reasons, and it chopped his sentences | No |
| A key or a sound at each change | Has to be operated, which he should never have to do | No |

## What it leaves out

Markers on text pages, a sound, an editor for marks, eye tracking, stepping through paragraphs, and a full-window view for text, whose card is already as tall as the window. Dictation itself and the map aren't touched.

## Alternatives

- **One picture to a paragraph.** Works today with no code: a page already draws a picture alone at the full column width. It fixes the size for tall pictures, and the page guide should say it now. It doesn't fix wide mock-ups or built pages, and doesn't tie words to pictures.
- **A list of times and places kept beside the words.** Carries every kind of mark, but adds a type, an event field and the matching of offsets to edits. It is only worth it if text pages need marks.
- **What was on screen at every sentence, sent silently.** The nearest to his first words, but it helps where the measure shows least harm, and does nothing about size.
- **A feedback app of its own.** A second box and a second record of his words.

## The first piece, and what it settles

Pictures only. It is worth keeping if, the next time an agent shows him several pictures, he talks from the big view rather than the page, and each remark reaches the right one without him reading out numbers. If he opens pictures and still goes back to the chat to talk, delete the cut and keep the big view.

### Task 1: the page guide (minutes)

In `crates/program/src/page-guide.md`, the line on pictures: ones he is to comment on each get a paragraph of their own, with a number and a title. Several in one paragraph are for glancing at.

### Task 2: pictures over the chat (one engineer)

- `sheet.js` `pictures`: a plain press opens the view. The view is a new file, `look.js` with `look.css`: a sideways strip with scroll-snap, one pane to a picture, with the panel's own `.compose` under it, moved and never rebuilt, so a running dictation and the caret survive.
- The view must show a microphone, since a chat's own is its blob, which the view covers (`compose.js`, `mic.hidden`).
- `compose.js`: the part's `on`; the cut when the view moves; the thumbnail beside a part and beside the words under way; parts with a different `on` stay apart when joined for sending; × gives back the words and their `on`. Three places keep only the text of a part today and would drop `on`: `message` where it joins parts, `split` for a fork, and Edit on a sent message (`log.js`).
- `render.rs` `words`: the lines above, for messages, quotes and `read max:…`. `log.js`: the thumbnail beside his sent words.
- A demo that feeds dictation edits, moves on mid-sentence, sends, and shows what the agent got. Check that a reload with unsent words keeps their pictures, that the phone's keyboard leaves the picture visible, and that Esc closes the view before the card.

### Task 3: built pages over the chat (one engineer, after he has tried task 2)

A link to a page on Max's own machines opens in the view as a frame, `on` holds its link, title and last `showing`, and the guide for building pages gains the one line of script. Check first that Edge shows `pages.dev.localhost` inside `harness.dev.localhost`, and that Esc works with the frame focused.

## The question for Max

**When you talk through a page of text, do agents sometimes answer about the wrong part, and you let it go?** I can only see the times somebody said so, and there were none. If it does happen, the harness should also note what was on your screen as you began each sentence, and the list kept beside your words above becomes worth building. If it doesn't, text pages stay as they are.
