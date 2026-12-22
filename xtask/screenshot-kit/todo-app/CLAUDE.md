# CLAUDE.md

## What this is

`todo-app` is a small command line TODO list written in TypeScript. It has no
dependencies and Node.js (23.6 or later) runs the sources directly.

This is a public sample with nothing confidential: Non-Work.

## Verification

```sh
npm test   # node --test
```

## Conventions

- Pure functions live in `src/todo.ts`; I/O happens only in `src/store.ts` and `src/cli.ts`.
- Erasable TypeScript only: no `enum`, no parameter properties, no namespaces.
- Imports use the `.ts` extension, and types are imported with `import type`.
- No dependencies: do not run `npm install`.
- Every function has a test under `test/`.

## Git

- Work on the branch `feature/tags`; the base branch is `main`.
- There is no remote and there are no pull requests: commit locally only.

## Language

Write everything (code, comments, commits, reports, messages to other agents) in English.
