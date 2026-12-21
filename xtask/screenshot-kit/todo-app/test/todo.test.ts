import assert from "node:assert/strict";
import { test } from "node:test";
import { addTodo, completeTodo, formatTodo, removeTodo } from "../src/todo.ts";

const milk = { id: 1, title: "Buy milk", done: false };
const plants = { id: 3, title: "Water plants", done: false };

test("addTodo appends an open todo with the next id", () => {
  assert.deepEqual(addTodo([], "  Buy milk "), [milk]);
  assert.equal(addTodo([milk, plants], "Call mom")[2].id, 4);
});

test("addTodo rejects an empty title", () => {
  assert.throws(() => addTodo([], "   "), /title/);
});

test("completeTodo marks one todo as done", () => {
  const todos = completeTodo([milk, plants], 3);
  assert.deepEqual(todos, [milk, { ...plants, done: true }]);
  assert.equal(plants.done, false);
});

test("removeTodo drops one todo", () => {
  assert.deepEqual(removeTodo([milk, plants], 1), [plants]);
});

test("completeTodo and removeTodo reject an unknown id", () => {
  assert.throws(() => completeTodo([milk], 9), /no todo with id 9/);
  assert.throws(() => removeTodo([milk], 9), /no todo with id 9/);
});

test("formatTodo shows the state, id and title", () => {
  assert.equal(formatTodo(milk), "[ ] 1 Buy milk");
  assert.equal(formatTodo({ ...milk, done: true }), "[x] 1 Buy milk");
});
