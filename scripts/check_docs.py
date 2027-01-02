"""Check local Markdown links and decide whether the change needs Rust."""

import os
from pathlib import Path
import posixpath
import re
import subprocess
import sys
from urllib.parse import unquote


def is_doc(name):
    return name in {"AGENTS.md", "README.md", "RECOVERY.md", "assets/CREDITS.md"} or (
        name.startswith("docs/") and name.endswith(".md")
    )


def git_paths(*args):
    raw = subprocess.check_output(["git", *args])
    return {name.decode("utf-8") for name in raw.split(b"\0") if name}


def docs_only(base, untracked):
    # A shallow checkout can lack the previous tip after a multi-commit push.
    if not base:
        return False
    revision = subprocess.run(
        ["git", "rev-parse", "--verify", "--quiet", "--end-of-options", base + "^{tree}"],
        stdout=subprocess.PIPE,
        text=True,
    )
    if revision.returncode:
        print("No comparison commit available. Keeping Rust checks.")
        return False
    base = revision.stdout.strip()
    subprocess.run(["git", "diff", "--check", base, "--"], check=True)
    changed = git_paths("diff", "--name-only", "--no-renames", "-z", base, "--") | untracked
    return bool(changed) and all(map(is_doc, changed))


def headings(text):
    anchors = set()
    for heading in re.findall(r"^#{1,6} +(.+)$", text, re.MULTILINE):
        slug = re.sub(r"[^\w -]", "", heading.strip().lower()).replace(" ", "-")
        key = slug
        index = 0
        while key in anchors:
            index += 1
            key = f"{slug}-{index}"
        anchors.add(key)
    return anchors


def check_links(files):
    docs = {}
    for name in sorted(files):
        if is_doc(name):
            text = Path(name).read_text(encoding="utf-8")
            # The guides use inline links and fenced examples.
            docs[name] = re.sub(r"^```[^\n]*\n.*?^``` *$", "", text, flags=re.M | re.S)
    anchors = {name: headings(text) for name, text in docs.items()}
    errors = []
    count = 0
    for name, text in docs.items():
        for link in re.findall(r"\[[^\]\n]*\]\(([^)\s]+)\)", text):
            if re.match(r"^(?:[\w+.-]+:|//)", link):
                continue
            count += 1
            path, _, anchor = link.partition("#")
            target = name
            if path:
                target = posixpath.normpath(posixpath.join(posixpath.dirname(name), unquote(path)))
            exists = target in files or any(f.startswith(target + "/") for f in files)
            if not exists or (anchor and target in docs and unquote(anchor) not in anchors[target]):
                errors.append(f"{name} -> {link}")
    if errors:
        raise SystemExit("Broken local links\n" + "\n".join(errors))
    print(f"Checked {len(docs)} Markdown files and {count} local links.")


def check_mode(base, untracked, event=None, ref_type=None):
    if ref_type == "tag" or event == "workflow_dispatch":
        return "package"
    return "docs" if docs_only(base, untracked) else "code"


def main():
    os.chdir(Path(__file__).resolve().parents[1])
    untracked = git_paths("ls-files", "-z", "--others", "--exclude-standard")
    files = git_paths("ls-files", "-z", "--cached") | untracked
    check_links({name for name in files if Path(name).is_file()})
    base = sys.argv[1] if len(sys.argv) > 1 else "main"
    mode = check_mode(base, untracked, os.getenv("GITHUB_EVENT_NAME"), os.getenv("GITHUB_REF_TYPE"))
    print(f"Checks: {mode}")
    if output := os.getenv("GITHUB_OUTPUT"):
        with open(output, "a", encoding="utf-8") as stream:
            print(f"mode={mode}", file=stream)


if __name__ == "__main__":
    main()
