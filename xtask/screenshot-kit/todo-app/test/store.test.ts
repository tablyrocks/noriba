import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { loadTodos, saveTodos } from "../src/store.ts";

const dir = mkdtempSync(join(tmpdir(), "todo-app-"));
after(() => rmSync(dir, { recursive: true, force: true }));

test("loadTodos returns an empty list for a missing file", () => {
  assert.deepEqual(loadTodos(join(dir, "missing.json")), []);
});

test("saveTodos writes pretty JSON that loadTodos reads back", () => {
  const path = join(dir, "todos.json");
  const todos = [{ id: 1, title: "Buy milk", done: false }];
  saveTodos(path, todos);
  assert.match(readFileSync(path, "utf8"), /\n  \{\n/);
  assert.deepEqual(loadTodos(path), todos);
});

test("loadTodos reports a broken file", () => {
  const path = join(dir, "broken.json");
  writeFileSync(path, "{");
  assert.throws(() => loadTodos(path), SyntaxError);
});
