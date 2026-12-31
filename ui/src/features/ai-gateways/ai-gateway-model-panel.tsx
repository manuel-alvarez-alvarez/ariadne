/**
 * One model of a gateway in a side panel, opened from its row in
 * `ai-gateway-models.tsx`: what Ariadne reads of it, then every other field
 * the gateway gives, under the gateway's own name.
 */

import { type RefObject, useEffect } from "react"

import type { AiGatewayModelDto } from "@/api"
import { CopyableId } from "@/components/copyable-id"
import { Fact, FactList } from "@/components/fact-list"
import { SectionTitle } from "@/components/section-title"
import { OverlayHeader } from "@/components/ui/overlay-header"
import { Sheet, SheetContent } from "@/components/ui/sheet"
import { When } from "@/components/when"
import { readModelDetails } from "./ai-gateway-model-details"

export function AiGatewayModelPanel({
  gateway,
  model,
  coding,
  onClose,
  finalFocus,
}: {
  gateway: string
  model: AiGatewayModelDto
  /** Whether the model is one of the gateway's coding models. */
  coding: boolean
  onClose: () => void
  finalFocus: RefObject<HTMLElement | null>
}) {
  const { context, owner, created, others: fields } = readModelDetails(model)
  // A field the gateway names but gives no value is no fact.
  const others = fields.filter(([, value]) => value != null && value !== "")

  // The panel opens on its copy button, which shows its tooltip on focus, and
  // an open tooltip takes the first Escape for itself. The tooltip is a hint,
  // not an answer, so the panel hears Escape first and closes.
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape") return
      event.stopPropagation()
      onClose()
    }
    document.addEventListener("keydown", onKeyDown, true)
    return () => document.removeEventListener("keydown", onKeyDown, true)
  }, [onClose])

  return (
    <Sheet
      open
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <SheetContent finalFocus={finalFocus} className="sm:max-w-lg" aria-describedby={undefined}>
        <OverlayHeader title={model.id} />
        <FactList>
          <Fact label="Model ID" wide>
            <CopyableId value={model.id} label="model id" wrap />
          </Fact>
          <Fact label="Gateway" text={gateway}>
            {gateway}
          </Fact>
          {model.model_type ? (
            <Fact label="Type" text={model.model_type}>
              {model.model_type}
            </Fact>
          ) : null}
          <Fact label="Decision model">{model.decision ? "Yes" : "No"}</Fact>
          <Fact label="Coding model">{coding ? "Yes" : "No"}</Fact>
          {context === null ? null : (
            <Fact label="Context window">{`${context.toLocaleString("en-US")} tokens`}</Fact>
          )}
          {owner ? (
            <Fact label="Owner" text={owner}>
              {owner}
            </Fact>
          ) : null}
          {created ? (
            <Fact label="Created">
              <When at={created} label="created" />
            </Fact>
          ) : null}
        </FactList>
        {others.length > 0 ? (
          <section aria-label="Other fields" className="flex flex-col gap-2">
            <SectionTitle>Other fields</SectionTitle>
            <FactList>
              {others.map(([name, value]) => (
                <OtherField key={name} name={name} value={value} />
              ))}
            </FactList>
          </section>
        ) : null}
      </SheetContent>
    </Sheet>
  )
}

/** A field as the gateway gives it: a list or an object as JSON. */
function OtherField({ name, value }: { name: string; value: unknown }) {
  if (typeof value === "object" && value !== null) {
    return (
      <Fact label={name} wide>
        <pre className="max-h-64 overflow-auto rounded-md bg-muted p-2 font-mono text-xs">
          {JSON.stringify(value, null, 2)}
        </pre>
      </Fact>
    )
  }
  const text = String(value)
  return (
    // A long text, such as a description, takes the row.
    <Fact label={name} text={text}>
      <span className="whitespace-pre-wrap">{text}</span>
    </Fact>
  )
}
