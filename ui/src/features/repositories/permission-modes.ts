/**
 * The four ways a repository answers its agents' ACP permission requests, in
 * the order the picker lists them, and the one line each means on screen.
 */

import {
  CheckCheckIcon,
  CircleHelpIcon,
  GraduationCapIcon,
  type LucideIcon,
  MessageCircleQuestionIcon,
  SparklesIcon,
} from "lucide-react"

import type { PermissionMode } from "@/api"
import type { Mark } from "@/components/fact-pill"

export const PERMISSION_MODES: { value: PermissionMode; label: string; meaning: string }[] = [
  { value: "auto", label: "Auto", meaning: "approve every request without asking" },
  { value: "ask", label: "Ask", meaning: "wait for an answer in the session console" },
  {
    value: "learn",
    label: "Learn",
    meaning: "ask once per tool, then remember an approval",
  },
  {
    value: "ai",
    label: "AI",
    meaning: "let the AI permission model allow safe requests, and ask once for the rest",
  },
]

/** The label a mode is shown with. */
export function permissionModeLabel(mode: PermissionMode): string {
  return PERMISSION_MODES.find((one) => one.value === mode)?.label ?? mode
}

const MODE_ICONS: Record<PermissionMode, LucideIcon | undefined> = {
  auto: CheckCheckIcon,
  ask: MessageCircleQuestionIcon,
  learn: GraduationCapIcon,
  ai: SparklesIcon,
}

/** The pill of a mode in the repositories table. A mode is a setting, so none is good or bad. */
export function permissionModeMark(mode: PermissionMode): Mark {
  return {
    label: permissionModeLabel(mode),
    icon: MODE_ICONS[mode] ?? CircleHelpIcon,
    tone: "bg-muted text-foreground/75",
  }
}
