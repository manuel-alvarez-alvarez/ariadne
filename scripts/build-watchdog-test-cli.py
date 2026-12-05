#!/usr/bin/env python3
"""Build the current CLI before the watchdog MCP integration test."""
import json
import os
import subprocess
import sys


def main():
    result = subprocess.run(
        [os.environ.get("CARGO", "cargo"), "build", "--locked", "-p", "ariadne-cli",
         "--bin", "ariadne", "--message-format=json"],
        capture_output=True, text=True, timeout=600,
    )
    if result.returncode:
        sys.stderr.write(result.stdout + result.stderr)
        return result.returncode
    executable = None
    for line in result.stdout.splitlines():
        message = json.loads(line)
        if (message.get("reason") == "compiler-artifact"
                and message.get("target", {}).get("name") == "ariadne"
                and "bin" in message["target"]["kind"]):
            executable = message.get("executable")
    if not executable or "\n" in executable or "\r" in executable:
        sys.stderr.write("Cargo returned no usable CLI executable path.\n")
        return 1
    with open(os.environ["NEXTEST_ENV"], "a", encoding="utf-8") as output:
        output.write(f"ARIADNE_TEST_CLI={executable}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
