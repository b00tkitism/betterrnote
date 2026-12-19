#!/usr/bin/env python3

import os
import shlex
import shutil
import subprocess
from subprocess import CalledProcessError
import sys

project_build_root = sys.argv[1]
project_src_root = sys.argv[2]
cargo_env = sys.argv[3]
cargo_cmd = sys.argv[4]
cargo_options = sys.argv[5]
bin_output = sys.argv[6]
output_file = sys.argv[7]

print(
    f"""
### executing cargo build script with arguments: ###
    project_build_root: {project_build_root}
    project_src_root: {project_src_root}
    cargo_env: {cargo_env}
    cargo_cmd: {cargo_cmd}
    cargo_options: {cargo_options}
    bin_output: {bin_output}
    output_file: {output_file}
""",
    file=sys.stderr,
)

# Run without a shell so this works with both POSIX shells and cmd.exe (e.g. MSYS2 UCRT64 python on Windows).
env = os.environ.copy()
for assignment in shlex.split(cargo_env):
    key, _, value = assignment.partition("=")
    env[key] = value
cargo_call = [cargo_cmd, "build", *shlex.split(cargo_options)]

print(f"{cargo_env} {' '.join(cargo_call)}", file=sys.stderr)
try:
    subprocess.run(cargo_call, env=env, check=True)
except (CalledProcessError, OSError) as e:
    print(f"cargo call failed: {e}", file=sys.stderr)
    sys.exit(1)

# On Windows, cargo appends the executable suffix to the binary.
if not os.path.exists(bin_output) and os.path.exists(bin_output + ".exe"):
    bin_output += ".exe"

print(f"copying {bin_output} to {output_file}", file=sys.stderr)
try:
    shutil.copy2(bin_output, output_file)
except OSError as e:
    print(f"copy failed: {e}", file=sys.stderr)
    sys.exit(1)

print("### cargo build script finished ###", file=sys.stderr)
