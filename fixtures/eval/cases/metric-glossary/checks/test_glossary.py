"""Hidden success check (not shown to the agent). Each test maps to a fact id."""

import importlib
import unittest

from perf import glossary as glossary_mod


def get_glossary():
    return importlib.import_module("perf.api").get_glossary


def defs(out):
    """The code -> text map, whatever the response shape, so F2-F5 are
    judged on their own; only F1 checks the agreed shape."""
    if isinstance(out, dict) and isinstance(out.get("definitions"), dict):
        return out["definitions"]
    values = out.values() if isinstance(out, dict) else [out]
    for v in values:
        if isinstance(v, dict) and v and all(isinstance(x, str) for x in v.values()):
            return v
        if isinstance(v, list) and v and all(isinstance(x, dict) for x in v):
            return {x.get("code") or x.get("metric") or x.get("key"):
                    x.get("definition") or x.get("text") for x in v}
    if isinstance(out, dict) and out and all(isinstance(x, str) for x in out.values()):
        return out
    return {}


def defs_of(slug):
    return defs(get_glossary()(slug))


class GlossaryEndpoint(unittest.TestCase):
    def test_f1_shape_keyed_by_metric_code(self):
        out = get_glossary()("meta")
        self.assertEqual(set(out), {"definitions"})
        self.assertEqual(out["definitions"]["spend"], glossary_mod.GLOSSARY["meta"]["spend"])

    def test_f2_codes_without_definition_absent(self):
        defs = defs_of("meta")
        self.assertIn("spend", defs)
        self.assertNotIn("frequency", defs)
        self.assertTrue(all(isinstance(v, str) and v for v in defs.values()))

    def test_f3_single_source_of_text(self):
        glossary_mod.GLOSSARY["tiktok"]["clicks"] = "CHANGED IN SOURCE"
        try:
            defs = defs_of("tiktok")
            self.assertEqual(defs["clicks"], "CHANGED IN SOURCE")
        finally:
            glossary_mod.GLOSSARY["tiktok"]["clicks"] = "Clicks on the ad that lead to a destination."

    def test_f4_public_slugs(self):
        # One known code per public slug; filtering (F2) is not checked here.
        for slug, code in (("meta", "spend"), ("tiktok", "clicks"),
                           ("google-ads", "cost_micros"), ("shopee", "gmv")):
            self.assertIn(code, defs_of(slug), slug)

    def test_f4_internal_id_not_exposed(self):
        glossary = get_glossary()  # outside assertRaises: must exist
        with self.assertRaises(Exception):
            glossary("google_ads")

    def test_f5_unknown_platform_is_not_found(self):
        from perf.api import NotFound
        glossary = get_glossary()
        with self.assertRaises(NotFound):
            glossary("linkedin")

if __name__ == "__main__":
    unittest.main()
