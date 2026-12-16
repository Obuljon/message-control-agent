import type { LucideIcon } from "lucide-react";
import {
  Activity,
  Bot,
  BotMessageSquare,
  LayoutDashboard,
  ListTodo,
  MessageSquare,
  Network,
  Settings,
  Sparkles,
  Users,
  Wrench,
} from "lucide-react";

export type PageId =
  | "overview"
  | "assistant"
  | "accounts"
  | "chats"
  | "ai-models"
  | "tasks"
  | "automation"
  | "workflows"
  | "activity"
  | "settings"
  | "telegram-authorization"
  | "developer-tools";

export type NavItem = {
  id: PageId;
  label: string;
  description: string;
  icon: LucideIcon;
};

export const NAV_ITEMS: NavItem[] = [
  {
    id: "overview",
    label: "Overview",
    description: "Workspace summary",
    icon: LayoutDashboard,
  },
  {
    id: "assistant",
    label: "Assistant",
    description: "Chat and task forms",
    icon: BotMessageSquare,
  },
  {
    id: "accounts",
    label: "Accounts",
    description: "Messenger connections",
    icon: Users,
  },
  {
    id: "chats",
    label: "Chats",
    description: "Connected conversations",
    icon: MessageSquare,
  },
  {
    id: "ai-models",
    label: "AI Models",
    description: "Providers and playground",
    icon: Sparkles,
  },
  {
    id: "tasks",
    label: "Tasks",
    description: "Scheduled automation",
    icon: ListTodo,
  },
  {
    id: "automation",
    label: "Automation",
    description: "Runtime controls",
    icon: Bot,
  },
  {
    id: "workflows",
    label: "Workflows",
    description: "Workflow planning",
    icon: Network,
  },
  {
    id: "activity",
    label: "Activity",
    description: "Runtime activity",
    icon: Activity,
  },
  {
    id: "settings",
    label: "Settings",
    description: "Application preferences",
    icon: Settings,
  },
  {
    id: "developer-tools",
    label: "Developer Tools",
    description: "Synthetic fixtures and diagnostics",
    icon: Wrench,
  },
];

export function pageTitle(page: PageId): string {
  if (page === "telegram-authorization") return "Telegram authorization";
  return NAV_ITEMS.find((item) => item.id === page)?.label ?? "Overview";
}
