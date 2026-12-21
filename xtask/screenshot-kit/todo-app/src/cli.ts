// The `todo` command line.

import { loadTodos, saveTodos } from "./store.ts";
import { addTodo, completeTodo, formatTodo } from "./todo.ts";

const USAGE = `usage:
  todo add <title>
  todo list
  todo done <id>`;

const file = process.env.TODO_FILE ?? "todos.json";
const [command, ...args] = process.argv.slice(2);

try {
  const todos = loadTodos(file);
  switch (command) {
    case "add":
      saveTodos(file, addTodo(todos, args.join(" ")));
      break;
    case "list":
      for (const todo of todos) {
        console.log(formatTodo(todo));
      }
      break;
    case "done":
      saveTodos(file, completeTodo(todos, Number(args[0])));
      break;
    default:
      console.error(USAGE);
      process.exitCode = 1;
  }
} catch (error) {
  console.error(error instanceof Error ? error.message : error);
  process.exitCode = 1;
}
