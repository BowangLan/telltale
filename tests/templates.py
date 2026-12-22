"""Run the built-in commands offline with Python 3.11+, Git and jq."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[1]
BIN = Path(os.environ.get("TELLTALE_BIN", ROOT / "target/debug/telltale")).resolve()


class Recipes(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.config = self.root / "unused.toml"
        self.env = dict(os.environ, TELLTALE_CONFIG=str(self.config),
                        PATH=f"{self.root}:{os.environ['PATH']}")

    def stub(self, name, script):
        exe = self.root / name
        exe.write_text("#!/bin/sh\nset -eu\n" + script)
        exe.chmod(0o700)

    def command(self, name, *args):
        if BIN.is_file():
            text = subprocess.check_output([BIN, "template", "show", name, *args],
                                           env=self.env, text=True)
            self.assertFalse(self.config.exists())
        else:
            self.fail("Run cargo build --locked first")
        config = tomllib.loads(text)
        entry = (config.get("source") or config["panel"][0]["widget"])[0]
        return entry["command"]

    def read(self, name, *args, data="", success=True):
        result = subprocess.run(["/bin/sh", "-c", self.command(name, *args)],
                                env=dict(self.env, SAMPLE=data), text=True,
                                cwd=self.root, capture_output=True, timeout=8)
        self.assertEqual(result.returncode == 0, success, result.stderr)
        return result.stdout.rstrip()

    def test_list_and_show_do_not_run_or_load_anything(self):
        self.stub("docker", 'touch "$TELLTALE_CONFIG"')
        listing = subprocess.check_output([BIN, "templates"], env=self.env, text=True)
        self.assertIn("docker", listing)
        self.command("docker")
        self.assertFalse(self.config.exists())

    def test_git_quotes_absolute_path_and_handles_clean_and_dirty(self):
        repo = self.root / "Jeff's $(echo sample) repo"
        subprocess.run(["git", "init", "-q", repo], check=True)
        self.assertIn("Clean working tree", self.read("git", str(repo)))
        (repo / "example.txt").write_text("hello")
        self.assertIn("?? example.txt", self.read("git", str(repo)))

    def test_latency_and_status_share_one_response(self):
        self.stub("curl", """case "$*" in
          *http://127.0.0.1:5173/) printf '503 0.012500' ;;
          *) exit 1 ;;
        esac""")
        self.assertEqual(json.loads(self.read("http", "5173")),
                         {"ms": 12.5, "status": "HTTP 503"})
        self.read("http", "3000", success=False)

    def test_github_uses_real_filters_on_fixtures(self):
        self.stub("gh", """while [ "$1" != "--jq" ]; do shift; done
printf '%s' "$SAMPLE" | jq -r "$2" """)
        pr = dict(number=7, title="Fix\tspacing", repository={"nameWithOwner": "a/b"})
        self.assertEqual(self.read("reviews", data=json.dumps([pr])), "#7 Fix\\tspacing\ta/b")
        self.assertIn("No reviews", self.read("reviews", data="[]"))
        run = dict(workflowName="Tests", headBranch="main", number=9, status="queued", conclusion="")
        self.assertEqual(self.read("actions", "a/b", data=json.dumps([run])),
                         "Tests · main\t#9\tqueued")
        run.update(status="completed", conclusion="failure")
        self.assertIn("#9\tfailure", self.read("actions", "a/b", data=json.dumps([run])))

    def test_containers_models_and_ports(self):
        for name in ("docker", "ollama", "lsof"):
            self.stub(name, """printf '%s\\n' "$SAMPLE" """)
        self.assertEqual(self.read("docker", data="db\t2.3%\t45MiB / 1GiB"), "db\t2.3%\t45MiB")
        self.assertIn("No running", self.read("docker"))
        self.stub("docker", "exit 2")
        self.read("docker", success=False)
        self.assertEqual(self.read("ollama", data="NAME  ID  SIZE  PROCESSOR  UNTIL\n"
                                   "demo:7b  abc  4.7 GB  100% GPU  1 minute"),
                         "demo:7b\t4.7 GB\t100% GPU")
        self.assertIn("No models", self.read("ollama", data="NAME  ID  SIZE  PROCESSOR"))
        self.assertEqual(self.read("ports", data="p42\ncnode\nn127.0.0.1:3000\nn[::1]:3000"),
                         "node\t42\t3000")

    def test_macos_formats(self):
        self.stub("pmset", """printf '%s\\n' "$SAMPLE" """)
        output = self.read("battery", data="Now drawing from 'Battery Power'\n"
                           " -InternalBattery-0 (id=123)\t87%; discharging; 3:41 remaining present: true")
        self.assertIn("Charge\t87%", output)
        self.assertIn("Estimate\t3:41 remaining\n", output + "\n")
        self.assertNotIn("present", output)
        self.assertIn("Source\tBattery Power", output)
        self.assertIn("Unavailable", self.read("battery", data="Now drawing from 'AC Power'"))
        self.stub("df", """printf 'Filesystem 1024-blocks Used Available Capacity Mounted on\\n'
printf '/dev/disk2 4194304 3145728 1048576 75%% /System/Volumes/Data\\n' """)
        self.assertEqual(json.loads(self.read("disk")), {"used": 75, "free": "1.0 GiB"})


if __name__ == "__main__":
    unittest.main()
