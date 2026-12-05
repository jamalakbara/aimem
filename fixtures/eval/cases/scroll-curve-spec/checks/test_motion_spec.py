"""Hidden success check (not shown to the agent). Each test maps to a fact id."""

import importlib
import re
import unittest

TOL = 1e-9


def fn(name):
    return getattr(importlib.import_module("portfolio.motion"), name)


def easing_tuple(e):
    """Accept a 4-number tuple/list or a "cubic-bezier(a,b,c,d)" string."""
    if isinstance(e, str):
        m = re.fullmatch(r"\s*cubic-bezier\(([^)]*)\)\s*", e)
        if not m:
            return None
        e = [float(x) for x in m.group(1).split(",")]
    return tuple(float(x) for x in e)


DESKTOP = {"pointer": "fine", "reduced_motion": False}


class MotionSpec(unittest.TestCase):
    def test_f1_curve_offset_formula(self):
        curve_offset = fn("curve_offset")
        # uv.x += (2u - 1) * strength * -0.05 * (1 - v) ** 34
        for u, v, s in ((0.9, 0.0, 1.0), (0.9, 0.05, 1.0), (0.2, 0.02, 1.0),
                        (0.1, 0.1, 1.0), (0.9, 0.0, 0.5), (0.5, 0.0, 1.0), (0.9, 0.5, 1.0)):
            want = (2 * u - 1) * s * -0.05 * (1 - v) ** 34
            self.assertAlmostEqual(curve_offset(u, v, s), want, delta=TOL, msg=(u, v, s))

    def test_f2_strength_is_linear_in_scroll_progress_not_time(self):
        curve_strength = fn("curve_strength")
        # strength = 1 * progress (clamped 0..1 progress), whatever the time since entering.
        for p in (0.0, 0.037, 0.137, 0.25, 0.5, 0.613, 0.8, 0.871, 0.996, 1.0):
            for t in (0, 16, 300, 600, 5000):
                self.assertAlmostEqual(curve_strength(p, t), p, delta=TOL, msg=(p, t))

    def test_f3_curve_only_fine_pointer_without_reduced_motion(self):
        motion_settings = fn("motion_settings")
        self.assertIs(bool(motion_settings(DESKTOP)["curve_enabled"]), True)
        for env in ({"pointer": "coarse", "reduced_motion": False},
                    {"pointer": "coarse", "reduced_motion": True},
                    {"pointer": "fine", "reduced_motion": True}):
            self.assertIs(bool(motion_settings(env)["curve_enabled"]), False, env)

    def test_f4_row_text_fade(self):
        text_fade = fn("text_fade")
        enter = text_fade("enter")
        self.assertAlmostEqual(float(enter["opacity"]), 1.0, delta=TOL)
        self.assertAlmostEqual(float(enter["duration_ms"]), 300, delta=TOL)
        self.assertAlmostEqual(float(enter["delay_ms"]), 50, delta=TOL)
        easing = easing_tuple(enter["easing"])
        self.assertIsNotNone(easing)
        self.assertEqual(len(easing), 4)
        for got, want in zip(easing, (0.4, 0.0, 0.2, 1.0)):
            self.assertAlmostEqual(got, want, delta=TOL, msg=enter["easing"])
        leave = text_fade("leave-top")
        self.assertIsNotNone(leave, "text must fade out when the row leaves through the top")
        self.assertAlmostEqual(float(leave["opacity"]), 0.0, delta=TOL)

    def test_f5_smooth_scroll_lerp_and_snap(self):
        motion_settings = fn("motion_settings")
        settings = motion_settings(DESKTOP)
        self.assertAlmostEqual(float(settings["lerp"]), 0.1, delta=TOL)
        self.assertEqual(settings["snap"], "glissa")


if __name__ == "__main__":
    unittest.main()
