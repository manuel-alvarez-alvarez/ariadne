#!/usr/bin/env python3
"""Plan the README demo goal over the daemon's REST API.

Shared by both README demo recordings, so they show the same tasks:
assets/demo.tape (vhs) types `ariadne goal create`, and
assets/record-demo-ui.mjs (Playwright) fills the New goal form. Each creates
the goal itself through its own user-facing path, titled exactly
TITLE below; this script finds that goal, saves the plan document of its two
tasks, and approves it, the way the user would in the Plan tab.

Usage: seed-demo-goal.py <base-url> <model>
Prints the goal id, then the first task's id, one per line.
"""

import json
import sys
import time
import urllib.request

TITLE = "Add rate limiting to the login endpoint"
PLAN = f"""# Plan: {TITLE}

## Summary
One task limits the login attempts, and one task proves the limit.

## Decisions
- The limit applies per IP address.

## Task limiter: Add the rate limiter middleware

### Objective
Count login attempts per IP address in a fixed one-minute window and reject
the rest with 429.

### Criteria
1. The sixth attempt within a minute gets 429.

### Interfaces
None

### Out of scope
None

### Agents
#### develop
Model: MODEL

#### review
Model: MODEL

## Task proof: Test the rate limit
Depends on: limiter

### Objective
Prove the sixth login attempt within a minute gets 429 with a Retry-After
header.

### Criteria
1. A test covers the sixth attempt and its header.

### Interfaces
None

### Out of scope
None

### Agents
#### develop
Model: MODEL

#### review
Model: MODEL
"""


def call(base_url, method, path, body=None):
    request = urllib.request.Request(f"{base_url}{path}", method=method)
    if body is not None:
        request.data = json.dumps(body).encode()
        request.add_header("Content-Type", "application/json")
    with urllib.request.urlopen(request) as response:
        raw = response.read()
        return json.loads(raw) if raw else None


def wait_for(check, description, timeout=20.0):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = check()
        if value:
            return value
        time.sleep(0.15)
    raise TimeoutError(f"timed out waiting for {description}")


def main():
    base_url, model = sys.argv[1:3]

    # Started in the background before the goal exists (assets/demo.tape
    # launches it ahead of the typed `ariadne goal create`, so nothing it
    # prints reaches the recording), so the goal itself is waited for too —
    # generously, since vhs still has to finish typing out both commands at
    # its own recorded pace before the goal create one even runs.
    goal = wait_for(
        lambda: next(
            (g for g in call(base_url, "GET", "/v1/goals") if g["title"] == TITLE),
            None,
        ),
        "the demo goal",
        timeout=60.0,
    )

    plan = f"/v1/goals/{goal['id']}/plan"
    saved = call(
        base_url,
        "PUT",
        plan,
        {"text": PLAN.replace("MODEL", model), "base_revision": 0},
    )
    if saved["problems"]:
        raise SystemExit(f"the plan has problems: {saved['problems']}")
    approved = call(
        base_url, "POST", f"{plan}/approve", {"revision": saved["revision"]}
    )
    limiter = approved["tasks"][0]["id"]

    try:
        wait_for(
            lambda: call(base_url, "GET", f"/v1/tasks/{limiter}")["status"]
            != "pending",
            "the first task to leave pending",
            timeout=10.0,
        )
    except TimeoutError:
        pass

    print(goal["id"])
    print(limiter)


if __name__ == "__main__":
    main()
