/** The plan document of a goal: its last revision, the save of the next one, and the approval. */

import { queryOptions, useMutation, useQueryClient } from "@tanstack/react-query"

import { api, cachePlanDocument, type Host, qk, unwrap } from "@/api"

import { draftKey, usePlanDrafts } from "./drafts"

export function planDocumentQueryOptions(host: Host, goalId: string) {
  return queryOptions({
    queryKey: qk.goals.plan(host, goalId),
    queryFn: () =>
      unwrap(api(host).GET("/v1/goals/{id}/plan", { params: { path: { id: goalId } } })),
  })
}

/**
 * `PUT /v1/goals/{id}/plan`: the text as the revision after `base_revision`.
 * The daemon refuses it when another save came first, so a failure reads the
 * document again. The draft then goes on from the saved revision, also when
 * its tab closed meanwhile: what was typed during the save is an edit of it.
 */
export function useSavePlanDocument(host: Host, goalId: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: { text: string; base_revision: number }) =>
      unwrap(api(host).PUT("/v1/goals/{id}/plan", { params: { path: { id: goalId } }, body })),
    onSuccess: (saved, { text }) => {
      cachePlanDocument(queryClient, host, saved)
      const key = draftKey(host, goalId)
      const { drafts, setDraft } = usePlanDrafts.getState()
      const draft = drafts[key]
      if (!draft || draft.base.revision > saved.revision) return
      setDraft(key, { base: saved, text: draft.text === text ? saved.text : draft.text })
    },
    onError: () =>
      void queryClient.invalidateQueries({ queryKey: qk.goals.plan(host, goalId), exact: true }),
  })
}

/**
 * `POST /v1/goals/{id}/plan/approve`: the daemon creates the tasks of
 * `revision` and starts the goal. A refusal can mean that the document or the
 * goal moved on, so both are read again either way.
 */
export function useApprovePlanDocument(host: Host, goalId: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (revision: number) =>
      unwrap(
        api(host).POST("/v1/goals/{id}/plan/approve", {
          params: { path: { id: goalId } },
          body: { revision },
        }),
      ),
    onSettled: () =>
      Promise.all([
        // The plan document is a part of the goal's detail key.
        queryClient.invalidateQueries({ queryKey: qk.goals.detail(host, goalId) }),
        queryClient.invalidateQueries({ queryKey: qk.goals.lists(host) }),
        queryClient.invalidateQueries({ queryKey: qk.tasks.lists(host) }),
      ]),
  })
}
