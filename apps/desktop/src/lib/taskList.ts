import type { MessageKey } from "./i18n";
import type { ScheduledTask, TaskAction } from "./runtime";

/** Groups shown as filters above the task list. */
export type TaskCategory = "all" | "check_in" | "conversation" | "notification" | "ai" | "test";

export const TASK_CATEGORIES: Array<{ id: TaskCategory; label: MessageKey }> = [
  { id: "all", label: "All" },
  { id: "check_in", label: "Assignments" },
  { id: "conversation", label: "Conversations" },
  { id: "notification", label: "Notifications" },
  { id: "ai", label: "AI requests" },
  { id: "test", label: "Test (synthetic)" },
];

export function taskCategory(type: TaskAction["type"]): Exclude<TaskCategory, "all"> {
  switch (type) {
    case "telegram_check_in":
      return "check_in";
    case "telegram_mission":
      return "conversation";
    case "notification":
      return "notification";
    case "ai_prompt":
      return "ai";
    default:
      return "test";
  }
}

const STATE_ORDER: Record<ScheduledTask["state"], number> = {
  enabled: 0,
  disabled: 1,
  cancelled: 2,
};

function dueMs(task: ScheduledTask): number {
  const ms = task.next_due_at ? Date.parse(task.next_due_at) : Number.NaN;
  return Number.isNaN(ms) ? Number.POSITIVE_INFINITY : ms;
}

/**
 * Enabled tasks first, then disabled, then cancelled; inside each group the
 * next run comes first, tasks without a next run last, then by name.
 */
export function sortTasks(tasks: ScheduledTask[]): ScheduledTask[] {
  return [...tasks].sort(
    (a, b) =>
      STATE_ORDER[a.state] - STATE_ORDER[b.state] ||
      dueMs(a) - dueMs(b) ||
      a.name.localeCompare(b.name) ||
      a.id.localeCompare(b.id),
  );
}

export function filterTasks(tasks: ScheduledTask[], category: TaskCategory): ScheduledTask[] {
  return category === "all" ? tasks : tasks.filter((task) => taskCategory(task.action.type) === category);
}

export function countByCategory(tasks: ScheduledTask[]): Record<TaskCategory, number> {
  const counts: Record<TaskCategory, number> = {
    all: tasks.length,
    check_in: 0,
    conversation: 0,
    notification: 0,
    ai: 0,
    test: 0,
  };
  for (const task of tasks) counts[taskCategory(task.action.type)] += 1;
  return counts;
}

/** Keeps only selected ids that still exist (after a refresh or delete). */
export function pruneSelection(selected: Set<string>, tasks: ScheduledTask[]): Set<string> {
  const ids = new Set(tasks.map((task) => task.id));
  return new Set([...selected].filter((id) => ids.has(id)));
}
