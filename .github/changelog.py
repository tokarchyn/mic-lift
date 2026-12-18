import os
import re
import secrets
import subprocess
import sys
import tomllib
from pathlib import Path

CHANGELOG = Path(__file__).resolve().parent.parent / "CHANGELOG.toml"
VERSION_PATTERN = re.compile(r"\d+\.\d+(?:\.\d+)?")
SECTIONS = {"new": "What's new", "fixes": "Fixes"}
INSTALL = """\
## Install
1. Download `Mic-Lift-{version}.dmg`, open it and drag Mic Lift to Applications. Mic Lift needs a Mac with Apple silicon and macOS 14 or later.
2. Open Mic Lift. Muting and switching microphones work right away. To boost your voice, turn on **Enhancement**: Mic Lift opens an installer for its **Mic Lift Enhanced** microphone, which asks for your password and restarts Mac audio.
"""
USAGE = "usage: changelog.py plan | notes [version]"


def fail(message):
    sys.exit(f"CHANGELOG.toml: {message}")


def order(version):
    numbers = [int(part) for part in version.split(".")]
    return tuple(numbers + [0] * (3 - len(numbers)))


def check(entry):
    version = entry.get("version")
    if not isinstance(version, str) or not VERSION_PATTERN.fullmatch(version):
        fail(f'version {version!r} must be a quoted string like "1.5" or "1.5.1"')
    unknown = entry.keys() - {"version", *SECTIONS}
    if unknown:
        fail(f"{version} has unknown keys: {', '.join(sorted(unknown))}")
    for key in SECTIONS:
        changes = entry.get(key, [])
        if not isinstance(changes, list) or not all(isinstance(change, str) and change.strip() for change in changes):
            fail(f"{version}: {key} must be a list of non-empty strings")
    if not any(entry.get(key) for key in SECTIONS):
        fail(f"{version} lists no changes")


def releases():
    try:
        entries = tomllib.loads(CHANGELOG.read_text()).get("release")
    except tomllib.TOMLDecodeError as error:
        fail(error)
    if not isinstance(entries, list) or not entries:
        fail("add a [[release]] entry")
    for entry in entries:
        check(entry)
    for newer, older in zip(entries, entries[1:]):
        if order(newer["version"]) <= order(older["version"]):
            fail(f"list versions newest first: {newer['version']} is above {older['version']}")
    return entries


def notes(entry):
    sections = [
        f"## {title}\n" + "".join(f"- {change}\n" for change in entry[key])
        for key, title in SECTIONS.items()
        if entry.get(key)
    ]
    return "\n".join(sections + [INSTALL.format(version=entry["version"])])


def released_versions():
    refs = subprocess.run(
        ["git", "ls-remote", "--tags", "--refs", "origin"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    tags = (line.rpartition("refs/tags/")[2] for line in refs.splitlines())
    return [tag[1:] for tag in tags if tag.startswith("v") and VERSION_PATTERN.fullmatch(tag[1:])]


def write_outputs(**outputs):
    path = os.environ.get("GITHUB_OUTPUT")
    if not path:
        return
    delimiter = f"END_{secrets.token_hex(8)}"
    with open(path, "a") as file:
        for name, value in outputs.items():
            file.write(f"{name}<<{delimiter}\n{value.rstrip()}\n{delimiter}\n")


def plan():
    newest = releases()[0]
    version = newest["version"]
    released = released_versions()
    unreleased = all(order(tag) != order(version) for tag in released)
    latest = max(released, key=order, default=None)
    if unreleased and latest and order(latest) > order(version):
        fail(f"{version} must be higher than the latest release, {latest}")
    if unreleased:
        print(f"Mic Lift {version} has no v{version} tag yet, so a push to main releases it.")
    else:
        print(f"Mic Lift {version} is released. Add a higher version at the top of CHANGELOG.toml to release again.")
    write_outputs(version=version, release=str(unreleased).lower(), notes=notes(newest))


def print_notes(version=None):
    entries = releases()
    entry = next((entry for entry in entries if version in (None, entry["version"])), None)
    if entry is None:
        fail(f"has no version {version}")
    print(notes(entry), end="")


def main():
    match sys.argv[1:]:
        case ["plan"]:
            plan()
        case ["notes"]:
            print_notes()
        case ["notes", version]:
            print_notes(version)
        case _:
            sys.exit(USAGE)


main()
