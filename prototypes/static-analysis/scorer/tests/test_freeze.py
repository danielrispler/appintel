"""Release-gate fixtures: every refusal, and an E2 release that leaves the E1 candidates sealed."""
import json
import os
import shutil
import sys
import tempfile
import unittest

BASE = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path[:0] = [os.path.join(BASE, "kit")]
import freeze  # noqa: E402


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


class Gate(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.root, self.gt = os.path.join(self.tmp, "sa"), os.path.join(self.tmp, "gt")
        for d in ("arms/e2", "methods/e2", "arms/e1", "methods/e1", "scorer", "kit"):
            write(os.path.join(self.root, d, "x.py"), "# %s\n" % d)
        for f in ("config/e2.json", "config/e1.json", "labelling/allocation.json", "corpus.json"):
            write(os.path.join(self.root, f), "{}\n")
        write(os.path.join(self.gt, "flows_held_out.jsonl"), "{}\n")
        write(os.path.join(self.gt, "candidates_held_out.jsonl"), '{"candidate_id": "E1-H-001"}\n')
        self.tags = {}
        self.fetched = []
        man = freeze.gt_manifest_text(self.gt)
        write(os.path.join(self.root, "ground-truth.manifest"), man)
        self.tags[("sa-gt-freeze", "ground-truth.manifest")] = man
        for exp in ("e1", "e2"):
            self.freeze_exp(exp)

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def freeze_exp(self, exp, r2=True):
        digest, per = freeze.code_tree_hash(self.root, exp)
        rec = json.dumps({"exp": exp, "tree_sha256": digest, "files": per}, sort_keys=True)
        write(os.path.join(self.root, "freeze", "%s-freeze.json" % exp), rec)
        self.tags[("sa-%s-freeze" % exp, "freeze/%s-freeze.json" % exp)] = rec
        if r2:
            write(os.path.join(self.root, "freeze", "%s-r2.json" % exp),
                  json.dumps({"exp": exp, "verdict": "pass", "reviewer": "codex", "tree_sha256": digest}))

    def release(self, exp, e2_edges=None, fixtures=lambda: True):
        return freeze.release(exp, self.root, self.gt, os.path.join(self.tmp, "heldout"), os.path.join(self.tmp, "in-" + exp),
                              e2_edges, tag_reader=lambda t, p: self.tags.get((t, p)), fixtures=fixtures,
                              fetch=lambda split, dest: self.fetched.append(split))

    def refused(self, exp="e2", **kw):
        with self.assertRaises(freeze.Refused) as cx:
            self.release(exp, **kw)
        self.assertEqual(self.fetched, [])  # nothing is fetched or copied on refusal
        return str(cx.exception)

    def test_e2_release_leaves_e1_candidates_sealed(self):
        rec = self.release("e2")
        self.assertEqual((rec["exp"], rec["inputs"], rec["e2_edges_sha256"]), ("e2", {}, None))
        self.assertFalse(os.path.exists(os.path.join(self.tmp, "in-e2", "candidates_held_out.jsonl")))
        with open(os.path.join(self.root, "freeze", "release-log.jsonl"), encoding="utf-8") as f:
            self.assertEqual(json.loads(f.readline())["exp"], "e2")

    def test_e1_release_needs_the_e2_edges_pinned_after_e2(self):
        self.assertIn("--e2-edges", self.refused("e1"))
        edges = os.path.join(self.tmp, "x_edges.jsonl")
        write(edges, '{"edge": 1}\n')
        self.assertIn("pinned", self.refused("e1", e2_edges=edges))  # a file that merely exists fails
        with self.assertRaises(freeze.Refused):  # pinning before any E2 release is refused
            freeze.pin_e2_edges(self.root, edges)
        self.release("e2")
        self.fetched.clear()
        freeze.pin_e2_edges(self.root, edges)
        other = os.path.join(self.tmp, "other_edges.jsonl")
        write(other, '{"edge": 2}\n')
        self.assertIn("pinned", self.refused("e1", e2_edges=other))  # a different file fails
        rec = self.release("e1", e2_edges=edges)
        self.assertEqual(list(rec["inputs"]), ["candidates_held_out.jsonl"])
        self.assertEqual(rec["e2_edges_sha256"], freeze.pinned_e2_edges(self.root))

    def test_missing_arms_dir(self):
        shutil.rmtree(os.path.join(self.root, "methods", "e2"))
        self.assertIn("methods/e2", self.refused())

    def test_record_not_tagged(self):
        del self.tags[("sa-e2-freeze", "freeze/e2-freeze.json")]
        self.assertIn("tag", self.refused())

    def test_code_changed_after_freeze(self):
        write(os.path.join(self.root, "arms", "e2", "x.py"), "# edited\n")
        self.assertIn("changed", self.refused())

    def test_no_r2_signoff(self):
        os.remove(os.path.join(self.root, "freeze", "e2-r2.json"))
        self.assertIn("R2", self.refused())

    def test_fixtures_fail(self):
        self.assertIn("fixtures", self.refused(fixtures=lambda: False))

    def test_ground_truth_changed(self):
        write(os.path.join(self.gt, "flows_held_out.jsonl"), '{"edited": true}\n')
        self.assertIn("ground truth", self.refused())


if __name__ == "__main__":
    unittest.main()
