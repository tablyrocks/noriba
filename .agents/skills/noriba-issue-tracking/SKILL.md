---
name: noriba-issue-tracking
description: Use at the two transitions of every noriba development task - (1) as soon as the outline of the task is known (a title and a few lines can describe it, usually early in brainstorming, before any spec, plan or branch), to make sure a GitHub Issue exists and sits at the top of ToDo on the project board; (2) when the feature branch is created, to move the Issue to In Progress. Also use when the user asks about an Issue for the current work - e.g. "これ Issue ある？", "Issue 化して", "ボードに載せて", "In Progress にして", "track this on the board". Do not use for closing Issues (the PR merge does that) or for anything outside tablyrocks/noriba.
argument-hint: "[outline <title> | branch <issue-number> | find <keywords>]"
allowed-tools: Bash(gh issue *), Bash(gh project *), Bash(gh label list *), Bash(gh api graphql *), Bash(gh auth status)
---

# noriba Issue tracking

Development tasks of noriba are tracked on GitHub Issues (`tablyrocks/noriba`)
and on the project board `orgs/tablyrocks/projects/3`, whose **ToDo column is
ordered by priority** (top = next). The rule lives in
`.agents/rules/process.md` ("Issue Tracking"); this skill is the procedure.
Run `gh` through the shell tool in a Bash shell so the heredocs below work.

| Transition | When | Result |
|---|---|---|
| Outline known | The task can be described with a title and a few lines (early in brainstorming; always before a spec, plan or branch) | An Issue exists, is on the board, and is at the top of ToDo |
| Branch created | the feature branch (`feature/<slug>` or `feat/<slug>`) was created and implementation starts | The Issue is In Progress |

Done is never set by hand: the merged PR closes the Issue and the board's
"Item closed" workflow moves it to Done.

## Board identifiers

| Thing | Value |
|---|---|
| Project | number `3`, owner `tablyrocks`, id `PVT_kwDOA2cJY84BniYK` |
| Status field | `PVTSSF_lADOA2cJY84BniYKzhmGhnE` |
| Status options | Backlog `0b18494d`, ToDo `5243a7de`, In Progress `41089fbf`, Done `7b55596e` |

If a command rejects one of these ids, refresh them with
`gh project field-list 3 --owner tablyrocks --format json --jq '.fields[] | select(.name=="Status")'`
and update this table in the same change. `gh project item-edit 3 --owner tablyrocks --url <issue-url> --field Status --value ToDo` also sets the Status without any id (gh 2.100+); the position mutation still needs the project id.

## Transition 1: outline known

### Step 1 - look for an existing Issue

Search the open Issues with two or three keywords of the task (the area name,
the feature, the symptom), in English since the titles are English:

```bash
gh issue list --state open -L 50 --search "<keywords>" --json number,title,labels,url \
  --jq '.[] | "#\(.number) [\(.labels|map(.name)|join(","))] \(.title)"'
```

Run it a second time with different words when the first list is empty. An
Issue matches only when it asks for the **same change**, not merely the same
area or a follow-up of it (an Issue titled "Viewer: split viewer_nav.rs" is not
the Issue for a new viewer feature). Decide as follows:

- Exactly one plausible match: use it (go to Step 3 with that number).
- Two or more plausible matches, or one you are not sure about: show the
  candidates to the user with their numbers and ask which one, if any, is this
  task. Wait for the answer; never pick on the user's behalf.
- No match: create one (Step 2).

### Step 2 - draft, get approval, create

Draft the Issue in English (Directive 3), in the form of the existing Issues:

- **Title**: `<Area>: <what changes, as a sentence fragment>` (`Viewer: render
  Mermaid diagrams in Markdown and .mmd files`). The area words in use are
  `Viewer`, `PDF`, `Links`, `msg`, `Messaging`, `Remote terminal view`,
  `Sidebar`, `UI`, `Terminal`, `Windows`, `macOS`, `Tooling`; pick the one the
  existing Issues use for that area.
- **Labels**: the `area:*` labels that apply (`gh label list` prints them),
  plus `os:windows` / `os:macos` when one OS only, `performance` / `security`
  when relevant.
- **Body**: one paragraph on the motivation (what is missing or wrong today,
  from the user's own words), then `## Items` with a numbered list of the
  concrete changes as far as they are known. Keep it short; the spec will carry
  the detail.

Creating an Issue is outward-facing. **Show the title, labels and body to the
user and wait for the answer**; silence is not approval and nothing is
created until the user says yes. Then:

```bash
gh issue create --title "<title>" --label "area:viewer" --label "area:docs" --body-file - <<'EOF'
<body>
EOF
```

The heredoc spans several lines, so this call asks for permission even with
the skill's allow list; that is fine for an outward-facing step. It prints
the Issue URL; note the number.

### Step 3 - put the Issue at the top of ToDo

Each shell call starts a fresh shell, so a variable set in one call is gone in
the next: copy the literal item id (`PVTI_...`) that a command prints into the
commands that follow, in place of `<item-id>`.

Put the Issue on the board (the board's "Auto-add to project" workflow usually
adds a new Issue within seconds; `item-add` is harmless when it is already
there) and read its item id and Status:

```bash
gh project item-add 3 --owner tablyrocks --url https://github.com/tablyrocks/noriba/issues/<N> --format json --jq '.id'
gh project item-list 3 --owner tablyrocks --format json -L 200 \
  --jq '.items[] | select(.content.number==<N>) | "\(.id) \(.status)"'
```

(Use `--jq`; piping the JSON into another tool has failed on a stray control
character in an Issue body. Raise `-L` if the Issue is not in the list.)

For a **new** Issue the board's "Item added to project" workflow sets the
Status to Backlog a few seconds after the add, and it would overwrite a ToDo
written before it: repeat the `item-list` command until the Status is no
longer `null` (normally one or two tries), and only then go on.

- Status `In Progress`: leave it alone and report that the task is already
  running.
- Otherwise set ToDo and move the item to the top of the board. The position
  is one list for the whole board, so the top of the board is the top of ToDo:

```bash
gh project item-edit --project-id PVT_kwDOA2cJY84BniYK --id <item-id> \
  --field-id PVTSSF_lADOA2cJY84BniYKzhmGhnE --single-select-option-id 5243a7de
gh api graphql -f p=PVT_kwDOA2cJY84BniYK -f i=<item-id> \
  -f query='mutation($p:ID!,$i:ID!){ updateProjectV2ItemPosition(input:{projectId:$p,itemId:$i}){ items(first:3){ nodes{ content{... on Issue{number title}} } } } }' \
  --jq '.data.updateProjectV2ItemPosition.items.nodes[] | "\(.content.number) \(.content.title)"'
```

The mutation without `afterId` places the item first and prints the new top
three rows; the first one must be the Issue. Finish with the `item-list`
command once more and check that it prints `ToDo`.

## Transition 2: branch created

Right after the feature branch is created (`git switch -c feature/<slug>` or
`feat/<slug>`, before the first commit), set the Issue to In Progress with the
item id from Transition 1 (or look it up with the `item-list` command above):

```bash
gh project item-edit --project-id PVT_kwDOA2cJY84BniYK --id <item-id> \
  --field-id PVTSSF_lADOA2cJY84BniYKzhmGhnE --single-select-option-id 41089fbf
```

End commit messages with `(#N)` as the existing history does, and start the PR
body with `Closes #N.` (a bare `(#N)` only links): that line is what closes the
Issue on merge and lets the board move it to Done.

## Reading the result

`gh issue create` prints the URL, `item-add` prints the item id, `item-edit`
prints `Edited item "<title>"`, and the position mutation prints the top rows.
Otherwise:

| stderr | What to do |
|---|---|
| `gh: Not logged in` / `authentication required` | Run `gh auth status`; the user has to log in (`gh auth login`). |
| `your token has not been granted the required scopes` (`project`, `read:project`) | The user runs `gh auth refresh -s project` once; retry afterwards. |
| `could not add label: 'x' not found` | The label does not exist; pick one from `gh label list` or drop it. |
| `Could not resolve to a ProjectV2Item` / `Could not resolve to a node` | A stale id; look the item up again with `item-list`, or refresh the field ids (see "Board identifiers"). |
| `Resource not accessible by integration` | The token cannot write the board; tell the user instead of retrying. |

Report errors in a sentence, quoting the text; do not loop on retries.

## After it works

Confirm in one short line: for Transition 1 the Issue number, its URL and
"at the top of ToDo" (or "already In Progress"); for Transition 2 the number
and "In Progress". Do not paste the Issue body back into the chat unless asked.
