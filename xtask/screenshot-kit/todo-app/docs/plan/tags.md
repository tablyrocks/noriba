# Tags Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add tags to todos.

**Architecture:** A todo holds `tags: string[]`. A tag is a lowercase string without spaces. The tag logic is pure functions in `src/todo.ts`; `src/cli.ts` only parses arguments and calls them.

**Tech Stack:** TypeScript run by Node.js >= 23.6, `node --test`, no dependencies.

## Global Constraints

- Follow `CLAUDE.md`.
- Every function returns new values and never changes its arguments.
- `npm test` passes after every task.

---

### Task 1: Tag model

**Files:**
- Modify: `src/todo.ts`, `src/store.ts`, `test/todo.test.ts`, `test/store.test.ts`

**Interfaces:**
- `Todo` gains `tags: string[]`; `addTodo` creates it as `[]`.
- `normalizeTag(tag: string): string` in `src/todo.ts`: trims and lowercases; throws `Error` with `invalid tag` when the result is empty or holds whitespace.
- `loadTodos` gives `tags: []` to a todo saved without tags.

- [ ] **Step 1: Write the failing tests.** `normalizeTag(" Home ")` is `"home"`; `normalizeTag("")` and `normalizeTag("two words")` throw `/invalid tag/`; `addTodo` creates `tags: []`; a file holding `[{"id":1,"title":"Buy milk","done":false}]` loads with `tags: []`. Add `tags: []` to the existing test todos.
- [ ] **Step 2: Run** `npm test` and see the new tests fail.
- [ ] **Step 3: Implement** the field, `normalizeTag` and the default in `loadTodos`.
- [ ] **Step 4: Run** `npm test` and see everything pass.
- [ ] **Step 5: Commit** `feat: add tags to the todo model`

### Task 2: Add and remove tags

**Files:**
- Modify: `src/todo.ts`, `src/cli.ts`, `test/todo.test.ts`

**Interfaces:**
- `addTag(todos: Todo[], id: number, tag: string): Todo[]`: normalizes the tag and appends it unless the todo already has it.
- `removeTag(todos: Todo[], id: number, tag: string): Todo[]`: normalizes the tag and removes it; a missing tag changes nothing.
- Both throw `no todo with id <id>` for an unknown id.
- CLI: `todo tag <id> <tag>` and `todo untag <id> <tag>`, both listed in the usage text.

- [ ] **Step 1: Write the failing tests.** `addTag` adds `"home"` for `"Home"`; adding it twice keeps one; `removeTag` removes it; removing a missing tag changes nothing; an unknown id throws for both.
- [ ] **Step 2: Run** `npm test` and see the new tests fail.
- [ ] **Step 3: Implement** both functions and the two CLI commands.
- [ ] **Step 4: Run** `npm test` and see everything pass.
- [ ] **Step 5: Commit** `feat: add and remove tags`

### Task 3: Filter by tag

**Files:**
- Modify: `src/todo.ts`, `src/cli.ts`, `test/todo.test.ts`

**Interfaces:**
- `filterByTag(todos: Todo[], tag: string): Todo[]`: the todos holding the normalized tag, in their order.
- CLI: `todo list [tag]` prints only the matching todos when a tag is given.

- [ ] **Step 1: Write the failing tests.** Of three todos, two tagged `home`, `filterByTag(todos, "HOME")` returns those two in order; an unused tag returns `[]`.
- [ ] **Step 2: Run** `npm test` and see the new tests fail.
- [ ] **Step 3: Implement** `filterByTag` and the optional argument of `todo list`.
- [ ] **Step 4: Run** `npm test` and see everything pass.
- [ ] **Step 5: Commit** `feat: filter the list by tag`

### Task 4: Show tags in list

**Files:**
- Modify: `src/todo.ts`, `test/todo.test.ts`

**Interfaces:**
- `formatTodo(todo: Todo): string` appends ` #<tag>` for each tag, in order.

- [ ] **Step 1: Write the failing test.** A todo tagged `["home", "errand"]` formats as `[ ] 1 Buy milk #home #errand`; a todo without tags formats as before.
- [ ] **Step 2: Run** `npm test` and see the new test fail.
- [ ] **Step 3: Implement** the suffix in `formatTodo`.
- [ ] **Step 4: Run** `npm test` and see everything pass.
- [ ] **Step 5: Commit** `feat: show tags in the list`

### Task 5: Update README

**Files:**
- Modify: `README.md`

- [ ] **Step 1: Write** a short "Tags" section: `todo tag`, `todo untag`, `todo list <tag>`, the tag rules, and one example of the list output.
- [ ] **Step 2: Check** each example by running it with `TODO_FILE` set to a temporary file.
- [ ] **Step 3: Run** `npm test` and see everything pass.
- [ ] **Step 4: Commit** `docs: describe tags in the README`
