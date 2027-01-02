import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import check_docs


class CheckDocs(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(work.name)
        Path("docs").mkdir()
        Path("docs/guide.md").write_text("## На берегу\n", encoding="utf-8")
        Path("README.md").write_text("[guide](docs/guide.md#на-берегу)\n", encoding="utf-8")
        Path("main.rs").touch()

    def test_links_and_anchors(self):
        files = {"README.md", "docs/guide.md"}
        check_docs.check_links(files)
        for target in ("docs/missing.md", "docs/guide.md#missing", "../outside"):
            Path("README.md").write_text(f"[bad]({target})\n", encoding="utf-8")
            with self.assertRaises(SystemExit):
                check_docs.check_links(files)

    def test_examples_are_not_links(self):
        Path("README.md").write_bytes(b"[folder](docs)\n\n```md\n[demo](missing.md)\n```\n")
        check_docs.check_links({"README.md", "docs/guide.md"})

    def test_scope(self):
        subprocess.run(["git", "init", "-q"], check=True)
        subprocess.run(["git", "config", "core.autocrlf", "false"], check=True)
        subprocess.run(["git", "add", "."], check=True)
        base = subprocess.check_output(["git", "write-tree"], text=True).strip()
        self.assertEqual(check_docs.check_mode(base, set()), "code")
        Path("README.md").write_bytes(b"Update\n")
        self.assertEqual(check_docs.check_mode(base, set(), "pull_request"), "docs")
        self.assertEqual(check_docs.check_mode(base, {"docs/new.md"}, "push"), "docs")
        self.assertEqual(check_docs.check_mode(base, {"new.rs"}), "code")
        self.assertEqual(check_docs.check_mode(base, {"assets/world/layout.json"}), "code")
        self.assertEqual(check_docs.check_mode("", set()), "code")
        self.assertEqual(check_docs.check_mode("missing", set()), "code")
        self.assertEqual(check_docs.check_mode(base, set(), "workflow_dispatch"), "package")
        self.assertEqual(check_docs.check_mode(base, set(), "push", "tag"), "package")
        subprocess.run(["git", "mv", "main.rs", "docs/code.md"], check=True)
        self.assertEqual(check_docs.check_mode(base, set()), "code")
