# noriba SDD demo

This page stays open while the demo runs. The sidebar list on the left shows
which step the demo is on, and this page jumps to the matching section.

This tab is the controller. It plays the controller role of a small
subagent-driven development run: it opens worker tabs, sends them tasks and
waits for their answers.

The workers are scripted fake agents. No AI is involved and the controller
makes no network calls of its own. Everything it does is a plain `noriba-cli`
command that you can type yourself.

There are 12 steps. The run ends with a PASS or a FAIL.

## Opening a worker tab

```
noriba-cli terminal open --role demo-worker -- <command>
```

The command opens a new tab that you can see, runs the given program in it and
prints the terminal ID of the new tab.

The controller keeps that ID. From now on it talks to the tab only through the
ID it got here.

## Sending a task

```
noriba-cli msg send <terminal-id> -
```

A message is addressed by terminal ID. The text comes from standard input.

noriba holds the message until the program in the tab reads input. Then it
pastes the text and presses Enter a moment later, so the program receives it
as one message.

A failed send is never repeated: the controller cannot know whether the first
one arrived.

## Waiting for a reply

The worker answers with its own `noriba-cli msg send`. What arrives in the
controller tab starts with a sender header:

```
[noriba msg from <role>@<host> <id>]
```

The controller reads the header and accepts a reply only from a terminal ID it
opened itself. A message from any other terminal is dropped and logged.

The wait has a deadline. A worker that stays silent fails the step.

## A fresh reviewer

Every review round gets a new reviewer tab. The first reviewer is closed when
its review is in, and a second one is opened for the next round.

Nothing carries over between the two tabs, so each review starts with no
context from the one before.

## Closing tabs

```
noriba-cli terminal close <terminal-id>
```

A closed tab leaves the `noriba-cli msg list` table. The controller waits
until it is gone.

Closing the same tab a second time is an error, and that error is what the
last step expects: `terminal not found`.

## The result

At the end, the sidebar list marks each step that ran as passed (`[x]`) or
failed (`[!]`), and the controller writes `result.json` and prints a summary
ending in PASS or FAIL.

`noriba-cli msg send` and `noriba-cli msg list` work the same way with tabs on
another PC in the same project.
