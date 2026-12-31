/**
 * The pills of the AI Gateways screen: the facts of a gateway in the header of
 * its section, and of a model in its row. A value that Ariadne uses has a tint,
 * and each other value is muted.
 */

import {
  BoxesIcon,
  CircleAlertIcon,
  CircleSlashIcon,
  CodeIcon,
  KeyRoundIcon,
  MessageSquareIcon,
  MinusIcon,
  ScaleIcon,
  ShapesIcon,
  StarIcon,
  StarOffIcon,
} from "lucide-react"

import type { AiGatewayModelDto } from "@/api"
import type { Mark } from "@/components/fact-pill"

// The muted text colour is under AA contrast on the muted fill.
const MUTED = "bg-muted text-foreground/75"
const DEFAULT_TONE = "bg-status-ready-soft text-status-ready-fg"

/** A chat model: one that an agent can code on. */
export function isChatModel({ model_type }: AiGatewayModelDto): boolean {
  return model_type == null || model_type === "llm" || model_type === "vlm"
}

export function typeMark(model: AiGatewayModelDto): Mark {
  if (model.decision) return { label: "Decision", icon: ScaleIcon, tone: MUTED }
  if (isChatModel(model)) return { label: "Chat", icon: MessageSquareIcon, tone: MUTED }
  return { label: model.model_type ?? "", icon: ShapesIcon, tone: MUTED }
}

export function codingMark(selected: boolean): Mark {
  return selected
    ? { label: "Coding", icon: CodeIcon, tone: "bg-status-done-soft text-status-done-fg" }
    : { label: "Not used", icon: CircleSlashIcon, tone: MUTED }
}

export function defaultMark(selected: boolean): Mark {
  return selected
    ? { label: "Default", icon: StarIcon, tone: DEFAULT_TONE }
    : { label: "Not default", icon: StarOffIcon, tone: MUTED }
}

/** The default decision model of a gateway, by its ID. */
export function defaultModelMark(id: string): Mark {
  return { label: id, icon: StarIcon, tone: DEFAULT_TONE }
}

export function keyMark(set: boolean): Mark {
  return set
    ? { label: "Set", icon: KeyRoundIcon, tone: "bg-status-done-soft text-status-done-fg" }
    : { label: "None", icon: MinusIcon, tone: MUTED }
}

export function modelCountMark(count: number): Mark {
  return { label: String(count), icon: BoxesIcon, tone: MUTED }
}

export function codingCountMark(count: number): Mark {
  return { label: String(count), icon: CodeIcon, tone: MUTED }
}

/** The models could not be read: the gateway does not answer, or the daemon failed. */
export function modelsFailedMark(unreachable: boolean): Mark {
  return {
    label: unreachable ? "Not answering" : "Not loaded",
    icon: CircleAlertIcon,
    tone: "bg-status-danger-soft text-status-danger-fg",
  }
}
