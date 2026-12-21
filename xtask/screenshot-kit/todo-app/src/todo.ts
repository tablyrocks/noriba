// Pure functions on a list of todos; no I/O here.

export interface Todo {
  id: number;
  title: string;
  done: boolean;
}

export function addTodo(todos: Todo[], title: string): Todo[] {
  const trimmed = title.trim();
  if (trimmed === "") {
    throw new Error("a todo needs a title");
  }
  const id = Math.max(0, ...todos.map((todo) => todo.id)) + 1;
  return [...todos, { id, title: trimmed, done: false }];
}

export function completeTodo(todos: Todo[], id: number): Todo[] {
  assertExists(todos, id);
  return todos.map((todo) => (todo.id === id ? { ...todo, done: true } : todo));
}

export function removeTodo(todos: Todo[], id: number): Todo[] {
  assertExists(todos, id);
  return todos.filter((todo) => todo.id !== id);
}

export function formatTodo(todo: Todo): string {
  const mark = todo.done ? "x" : " ";
  return `[${mark}] ${todo.id} ${todo.title}`;
}

function assertExists(todos: Todo[], id: number): void {
  if (!todos.some((todo) => todo.id === id)) {
    throw new Error(`no todo with id ${id}`);
  }
}
