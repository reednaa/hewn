#!/usr/bin/env python3
"""Build the tests, then run them side by side. Name tests to run only those."""
import argparse, concurrent.futures, json, subprocess, sys, time

args = argparse.ArgumentParser(description=__doc__)
args.add_argument("names", nargs="*")
args.add_argument("--jobs", type=int, default=4)
args = args.parse_args()

command = ["cargo", "test", "--workspace", "--profile", "checked", "--no-run", "--message-format", "json-render-diagnostics"]
command += [part for name in args.names for part in ("--test", name)] or ["--tests"]
build = subprocess.run(command, stdout=subprocess.PIPE, text=True)
if build.returncode:
    sys.exit(build.returncode)
found = [json.loads(line) for line in build.stdout.splitlines() if line.startswith("{")]
tests = {m["target"]["name"]: m["executable"] for m in found if m.get("executable") and "test" in m["target"]["kind"]}


def run(name):
    start = time.time()
    done = subprocess.run([tests[name]], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    return name, done, time.time() - start


failed = []
with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
    for job in concurrent.futures.as_completed([pool.submit(run, name) for name in tests]):
        name, done, seconds = job.result()
        print(f"{'FAILED' if done.returncode else 'passed'} {name} ({seconds:.1f} s)\n{done.stdout}", flush=True)
        if done.returncode:
            failed.append(name)
print(f"{len(tests) - len(failed)} of {len(tests)} tests passed" + (f", failed: {', '.join(failed)}" if failed else ""))
sys.exit(bool(failed))
