/**
 * Add or edit an AI gateway. An edit keeps the name read-only. The app never
 * reads a key, so the key field starts empty: empty keeps the stored key, and
 * "Clear key" sends `""`. `PUT` writes the whole gateway, so it always carries
 * the base URL, and the key only when it changes.
 *
 * A 400 names its field as `ai_gateways.{name}.{field}` and lands on it, and a
 * 409 is a taken name. Any other refusal shows in the dialog.
 */

import type { ComponentProps } from "react"
import { useEffect, useId } from "react"
import { Controller, useForm } from "react-hook-form"
import { toast } from "sonner"

import { type AiGatewayDto, ApiError, type UpdateAiGatewayRequest } from "@/api"
import { FormDialog, FormDialogBody, FormDialogContent } from "@/components/form-dialog"
import { Checkbox } from "@/components/ui/checkbox"
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { describeError } from "@/lib/format"
import { useCreateAiGateway, useUpdateAiGateway } from "./queries"

interface GatewayFormValues {
  name: string
  base_url: string
  api_key: string
  clear_key: boolean
}

const EMPTY_VALUES: GatewayFormValues = { name: "", base_url: "", api_key: "", clear_key: false }

/** The field a refusal is about. */
function fieldOf(error: unknown): "name" | "base_url" | "api_key" | null {
  if (!ApiError.is(error)) return null
  if (error.status === 409) return "name"
  if (error.status !== 400) return null
  // A refused name can hold dots and colons, so match any name before the field.
  const field = /^ai_gateways\..*\.(name|base_url|api_key):/.exec(error.message)?.[1]
  return (field as "name" | "base_url" | "api_key" | undefined) ?? null
}

export function AiGatewayFormDialog({
  open,
  onOpenChange,
  gateway,
  finalFocus,
}: {
  finalFocus?: ComponentProps<typeof FormDialogContent>["finalFocus"]
  open: boolean
  onOpenChange: (open: boolean) => void
  /** The gateway being edited, or null to add one. */
  gateway: AiGatewayDto | null
}) {
  const createGateway = useCreateAiGateway()
  const updateGateway = useUpdateAiGateway()
  const clearId = useId()

  const form = useForm<GatewayFormValues>({ defaultValues: EMPTY_VALUES })
  const { control, formState, handleSubmit, register, reset, setError, clearErrors, watch } = form
  const clearKey = watch("clear_key")

  // Every open starts from what is stored; keyed off the opening so an event
  // mid-edit does not wipe the draft.
  useEffect(() => {
    if (!open) return
    reset(
      gateway ? { ...EMPTY_VALUES, name: gateway.name, base_url: gateway.base_url } : EMPTY_VALUES,
    )
  }, [open, gateway, reset])

  async function submit(values: GatewayFormValues) {
    const name = values.name.trim()
    const base_url = values.base_url.trim()
    const api_key = values.api_key.trim()
    try {
      if (gateway) {
        const body: UpdateAiGatewayRequest = { base_url }
        if (values.clear_key) body.api_key = ""
        else if (api_key) body.api_key = api_key
        if (base_url === gateway.base_url && body.api_key === undefined) {
          onOpenChange(false)
          return
        }
        await updateGateway.mutateAsync({ name: gateway.name, body })
        toast.success("AI gateway updated", { description: gateway.name })
      } else {
        await createGateway.mutateAsync({ name, base_url, ...(api_key ? { api_key } : {}) })
        toast.success("AI gateway added", { description: name })
      }
      onOpenChange(false)
    } catch (error) {
      setError(fieldOf(error) ?? "root", { message: describeError(error) })
    }
  }

  const errors = formState.errors
  return (
    <FormDialog open={open} onOpenChange={onOpenChange} dirty={formState.isDirty}>
      <FormDialogContent
        finalFocus={finalFocus}
        className="sm:max-w-lg"
        title={gateway ? "Edit gateway" : "Add gateway"}
        description="A server with an OpenAI-compatible API."
        onSubmit={handleSubmit(submit)}
        error={
          errors.root
            ? {
                title: "Could not save the gateway",
                error: null,
                description: errors.root.message,
              }
            : null
        }
        submitLabel={gateway ? "Save changes" : "Add gateway"}
        pending={createGateway.isPending || updateGateway.isPending}
      >
        <FormDialogBody>
          <Field data-invalid={errors.name ? true : undefined}>
            <FieldLabel htmlFor="ai-gateway-name">Name</FieldLabel>
            <Input
              id="ai-gateway-name"
              autoComplete="off"
              spellCheck={false}
              readOnly={gateway !== null}
              aria-invalid={errors.name ? true : undefined}
              {...register("name", { onChange: () => clearErrors() })}
            />
            {errors.name ? (
              <FieldError errors={[errors.name]} />
            ) : (
              <FieldDescription>
                {gateway ? "A gateway cannot be renamed." : "Letters, digits, - and _."}
              </FieldDescription>
            )}
          </Field>

          <Field data-invalid={errors.base_url ? true : undefined}>
            <FieldLabel htmlFor="ai-gateway-base-url">Base URL</FieldLabel>
            <Input
              id="ai-gateway-base-url"
              placeholder="http://127.0.0.1:8000/v1"
              autoComplete="off"
              spellCheck={false}
              className="font-mono"
              aria-invalid={errors.base_url ? true : undefined}
              {...register("base_url", { onChange: () => clearErrors() })}
            />
            {errors.base_url ? <FieldError errors={[errors.base_url]} /> : null}
          </Field>

          <Field data-invalid={errors.api_key ? true : undefined}>
            <FieldLabel htmlFor="ai-gateway-api-key">API key</FieldLabel>
            <Input
              id="ai-gateway-api-key"
              type="password"
              placeholder={gateway?.api_key_set ? "unchanged" : undefined}
              autoComplete="off"
              spellCheck={false}
              className="font-mono"
              disabled={clearKey}
              aria-invalid={errors.api_key ? true : undefined}
              {...register("api_key", { onChange: () => clearErrors() })}
            />
            {errors.api_key ? (
              <FieldError errors={[errors.api_key]} />
            ) : (
              <FieldDescription>Optional.</FieldDescription>
            )}
          </Field>

          {gateway?.api_key_set ? (
            <Controller
              control={control}
              name="clear_key"
              render={({ field }) => (
                <div className="flex items-center gap-2">
                  <Checkbox
                    id={clearId}
                    aria-labelledby={`${clearId}-label`}
                    checked={field.value}
                    onCheckedChange={(next) => {
                      field.onChange(next === true)
                      clearErrors()
                    }}
                  />
                  <FieldLabel id={`${clearId}-label`} htmlFor={clearId}>
                    Clear key
                  </FieldLabel>
                </div>
              )}
            />
          ) : null}
        </FormDialogBody>
      </FormDialogContent>
    </FormDialog>
  )
}
