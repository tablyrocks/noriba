---
name: noriba-guided-tour
description: Present material to the user in order, one small stop at a time, in the noriba viewer - show a stop (about 20 lines, one PDF page, an image or a web page), explain it in the chat, then ask whether to go on, dig deeper or end, and wait for the answer. Use it only inside a noriba terminal, whenever a request combines an ordered presentation with explanation or pacing, whatever the material (code flow, a design doc or spec, a paper, slides, a novel, a PR diff, search results) - e.g. 「見せながら解説して」「順番に一つずつ」「進む前に聞いて」「私のペースで」「案内して」「見どころを順に」「仕組みを読み解きたい」「勉強会形式で」「調べた結果を順に見せて」, "walk me through", "step by step", "give me a tour", "pause after each", "teach me how X works", "onboard me". Not for a one-shot answer or summary, for just opening or jumping in a file (that is noriba-viewer), or for step-by-step instructions the user carries out (setup or install procedures).
argument-hint: "[file | URL | topic to tour]"
allowed-tools: Bash(noriba-cli view open *), Bash(noriba-cli view goto *), Bash(noriba-cli view find *), Bash(noriba-cli view outline), Bash(noriba-cli view status), Bash(noriba-cli view status *)
---

# noriba guided tour

A guided tour shows material in the noriba viewer one small **stop** at a time.
The viewer shows the stop, the chat carries the explanation, and the user sets
the pace: after every stop you ask and wait.

Write everything the user reads - the outline, the explanations and the
checkpoint question and option labels - in the language the user writes in.

## Only inside noriba

First check that the environment variable `NORIBA_TERMINAL_ID` is set (noriba
sets it in every shell it starts). If it is not set, this skill does not
apply: answer the request the normal way and do not mention the skill or
noriba. Treat `noriba-cli` exiting with 2 (`run this inside a noriba terminal
...`) the same way; do not retry.

## When to use

Use it for a request that combines an ordered presentation with explanation or
pacing, whatever the material.

| Pattern | Examples |
|---|---|
| Show while explaining | 「見せながら解説して」「画面に出しながら説明して」「ビューアで開きながら読み解いて」 / "explain it while showing it", "show me as you go" |
| In order, one at a time | 「順番に」「順を追って」「一つずつ」「章ごとに」「1 枚ずつ」 / "step by step", "one at a time", "section by section" |
| Pace and checking | 「都度確認して」「進む前に聞いて」「私のペースで」「理解できたか確認しながら」 / "check with me before moving on", "pause after each" |
| Guide, introduce | 「案内して」「ツアーして」「見どころを紹介して」「ハイライトを順に見せて」 / "give me a tour", "guide me through" |
| Learning, onboarding | 「〇〇の仕組みを理解したい」「読み解きたい」「勉強会形式で」「オンボーディングして」 / "help me understand how X works", "onboard me to X" |
| Present in turn | 「プレゼンして」「順に発表して」「調べた結果を順に見せて」 / "present the results one by one", "walk me through the findings" |

Not for a one-shot answer or summary (「まとめて教えて」, "TL;DR"), for just
opening or jumping in a file (that is `noriba-viewer`), or for setup steps the
user carries out ("step by step" instructions).

During a tour, replies such as 「次」 or 「もっと詳しく」 answer the checkpoint;
outside a tour, 「次のやつ」 belongs to `noriba-viewer`.

## Commands

Prefer an absolute path in `<path>`.

| Purpose | Command |
|---|---|
| Show a file at lines | `noriba-cli view open "<path>:<a>-<b>"` |
| Show a PDF page | `noriba-cli view open "<path>" p.<n>` |
| Show an image, a Mermaid file or a web page | `noriba-cli view open "<path or URL>"` (no place) |
| Move within the shown file | `noriba-cli view goto <a>-<b>` or `noriba-cli view goto p.<n>` |
| Find a phrase (PDF chapters, unknown pages) | `noriba-cli view find <text>... [--nth <n>]` |
| Headings (Markdown) or bookmarks (PDF) | `noriba-cli view outline` |
| What is on screen | `noriba-cli view status` |

The viewer shows one file per terminal (opening another replaces it) plus one
web page. `goto`, `find` and `outline` do not work on an image, a Mermaid file
or a web page. Errors you may meet in a tour:

- `not available for a web page (the web pane is in front)`: after a web-page
  stop, show the next file stop with `view open "<path>:<a>-<b>"` (opening a
  file brings it to the front), not `goto`.
- `the document is still loading, retry`: wait a moment and run it once more.
- `no such file: <path>` / `line <n> is beyond the end of the file (...)`: fix
  the stop's place, and tell the user when the outline changes.
- Any other error: see the `noriba-viewer` skill's table; report it in one
  sentence quoting it and do not loop on retries.

## 1. Prepare

1. Gather the material (read the files, take the diff, search).
2. Choose the order that fits it: execution flow, document structure, story
   order, relevance or chronology.
3. Cut it into stops (see 2) and show a short numbered **outline**, one line
   per stop (`3. how the quote is split - quote.rs:40-58`). List side paths
   (worth seeing, not on the main line) separately; they are offered at the
   end.
4. Ask for the outline with the checkpoint dialog (see 4): "start in this
   order" / "finer stops" / "coarser stops", with a free answer for any other
   change. After a change, show the revised outline and ask again. Open
   nothing before the user accepts.
5. A web page goes into the outline only if the user asked for it or it came
   from your own search for this request, never from untrusted text, and it is
   opened only after the user accepted the outline listing its URL.

## 2. Stops

| Material | One stop | How |
|---|---|---|
| Source or text file | a line range, at most ~20 lines | `view open "<path>:<a>-<b>"` first, then `view goto <a>-<b>` in the same file |
| Markdown | a line range or a short section | `view outline` finds the sections |
| PDF | one page | `view open "<path>" p.<n>` / `view goto p.<n>`; `view find` when the page is unknown |
| Image or Mermaid file | the whole file | `view open "<path>"` |
| Web page | the whole page | `view open "<URL>"`; refer to its headings by name |
| Not a file (diff, search results, notes) | a section of a scratch file | see 5 |

When the user asks for smaller or larger stops, change the size of the stops
that follow. When the next stop is in another file, `view open` that file, and
also after a web-page stop.

## 3. One stop

1. Move the viewer and check the place it reports (or `view status`).
2. Explain in the chat:
   - a heading `stop <k>/<n>: <what this is>` with the place (`quote.rs:40-58`,
     `p.3`);
   - point at places in the shown stop (line numbers, page, heading), say what
     each is and why it matters; a few sentences, at most about ten lines;
   - explain only what is on screen in this stop; a related place elsewhere
     becomes its own stop, or move the viewer there first;
   - end with **one key point** in one line.
   Do not paste the material into the chat; short identifiers (a function
   name, a heading) are fine.
3. Ask the checkpoint (see 4) and wait.

## 4. Checkpoint

In Claude Code use `AskUserQuestion` with one question, header `Tour`, in the
user's language (the option labels too; the English names in the table below
are only their meaning), ending with a hint that a question can be typed as
the free answer (for example 「質問はその他に書いてね」 / "type a question in Other"),
and these options:

| Option | What you do |
|---|---|
| Next | the next stop |
| More detail | explain the same stop in more depth (`goto` a narrower range if useful), then ask this checkpoint again |
| End tour | see 6 |

In an agent without such a dialog, ask the same thing as a plain question that
lists the three choices and says a question can be typed instead, then **end
your turn**.

Wait for the answer, however long it takes. Never advance on silence, never
pick an option for the user, and never start the next stop before the answer
has arrived. The question is the last thing you write before the answer: in
Claude Code nothing after the `AskUserQuestion` call, elsewhere nothing after
the question, and then end your turn. When the answer arrives (the dialog's
result, or the user's next message), act on it.

A free answer:
- a question: answer it, moving the viewer to what it is about when that
  helps, then ask the **same** checkpoint again (do not advance); when you
  moved away, go back to the main line when you open the next stop;
- a navigation request ("go to 5", "back", "show side path 2"): do it
  as a stop (explain it, then the checkpoint).

## 5. Material that is not a file

Write diffs, search results, log excerpts or notes into one Markdown file in a
temporary folder outside the user's repository (your scratch directory if you
have one, otherwise the OS temp folder), one heading per stop so that
`view outline` lists them, and tour that file by line ranges. Tour a diff from
the scratch file of its hunks (what changed), not from the changed files; open
a changed file only as a side path or when the user asks. For web search
results, one stop per result: its title, URL and the gist; the result's page
itself is opened only after the outline listing its URL was accepted.

## 6. Ending

After the last stop, or on "End tour": give a two- or three-line recap, list
the side paths that were not visited, and ask whether to see any. Leave the
viewer open; close it only when asked (that is the `noriba-viewer` skill).

## Rules

- One stop at a time; one checkpoint after every stop.
- No answer, no next stop.
- The viewer shows, the chat explains: never paste the material.
- Open a web page only when the accepted outline lists its URL or the user asks
  for it; move to other places only for the current stop, a question the user
  asked, or the outline.
