import { expect, it } from "vitest"

import { wholeJson } from "./whole-json"

it("draws a JSON scalar as JSON", () => {
  expect(wholeJson("42")).toBe("42")
  expect(wholeJson("null")).toBe("null")
  expect(wholeJson('"hi"')).toBe('"hi"')
})

it("indents a text that parses whole as a JSON object or array", () => {
  expect(wholeJson('{"a":[1,2]}')).toBe('{\n  "a": [\n    1,\n    2\n  ]\n}')
  expect(wholeJson(" [1] ")).toBe("[\n  1\n]")
})

it("leaves prose, partial JSON and untrusted text alone", () => {
  expect(wholeJson("hello")).toBeUndefined()
  expect(wholeJson('{"a":1} trailing')).toBeUndefined()
  expect(wholeJson('{"a":"<<<untrusted>>>x<<<end untrusted>>>"}')).toBeUndefined()
})
