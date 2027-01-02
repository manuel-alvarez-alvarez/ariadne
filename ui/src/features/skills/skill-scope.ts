/** The scopes of a skill, in the order the New skill dialog lists them. */

import type { SkillScope } from "@/api"

/** Each scope the daemon knows: the type fails where one has no word here. */
export const SKILL_SCOPES: Record<SkillScope, string> = {
  orchestrate: "Orchestrate",
  produce: "Produce",
  review: "Review",
  explain: "Explain",
  operate: "Operate",
  specification: "Specification",
}
