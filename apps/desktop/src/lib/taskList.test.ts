import { describe, expect, it } from "vitest";
import type { ScheduledTask, TaskAction } from "./runtime";
import { countByCategory, filterTasks, pruneSelection, sortTasks, taskCategory } from "./taskList";

function task(
  id: string,
  state: ScheduledTask["state"],
  next: string | null,
  action: TaskAction = { type: "notification", title: "t", body: "b" },
  name = id,
): ScheduledTask {
  return {
    id,
    name,
    schedule: { type: "daily", hour: 9, minute: 0 },
    action,
    state,
    timezone: "Asia/Tashkent",
    next_due_at: next,
    revision: 0,
    created_at: "2026-12-13T00:00:00Z",
    updated_at: "2026-12-13T00:00:00Z",
  };
}

const synthetic: TaskAction = { type: "synthetic_messenger", account_id: "a", chat_id: "c", body: "b" };

describe("task list", () => {
  it("sorts enabled first, then by next run, then by name", () => {
    const sorted = sortTasks([
      task("c", "cancelled", "2026-12-13T01:00:00Z"),
      task("d", "disabled", "2026-12-13T01:00:00Z"),
      task("late", "enabled", "2026-12-14T09:00:00Z"),
      task("none", "enabled", null),
      task("soon", "enabled", "2026-12-13T09:00:00Z"),
    ]);
    expect(sorted.map((t) => t.id)).toEqual(["soon", "late", "none", "d", "c"]);
  });

  it("filters and counts by kind", () => {
    const tasks = [
      task("n", "enabled", null),
      task("s1", "enabled", null, synthetic),
      task("s2", "disabled", null, synthetic),
      task("ai", "enabled", null, { type: "ai_prompt", prompt: "p" }),
    ];
    expect(filterTasks(tasks, "test").map((t) => t.id)).toEqual(["s1", "s2"]);
    expect(filterTasks(tasks, "all")).toHaveLength(4);
    const counts = countByCategory(tasks);
    expect(counts).toMatchObject({ all: 4, test: 2, ai: 1, notification: 1, check_in: 0 });
    expect(taskCategory("telegram_check_in")).toBe("check_in");
    expect(taskCategory("telegram_mission")).toBe("conversation");
  });

  it("drops selected ids that no longer exist", () => {
    const kept = pruneSelection(new Set(["a", "gone"]), [task("a", "enabled", null)]);
    expect([...kept]).toEqual(["a"]);
  });
});
