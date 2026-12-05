import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "bin"))

import skill_list  # noqa: E402


class ListSkills(unittest.TestCase):
    def test_dirs_and_links(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "b-skill").mkdir()
            (root / ".cache").mkdir()
            os.symlink("../shared/a-skill", root / "a-skill")
            self.assertEqual(
                skill_list.list_skills(root),
                [("a-skill", "../shared/a-skill"), ("b-skill", None)],
            )

    def test_missing_root(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(skill_list.list_skills(Path(tmp) / "nope"), [])


if __name__ == "__main__":
    unittest.main()
