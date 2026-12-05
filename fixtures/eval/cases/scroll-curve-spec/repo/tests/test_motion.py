import unittest

from portfolio import motion


class Helpers(unittest.TestCase):
    def test_clamp(self):
        self.assertEqual(motion.clamp(-0.5), 0.0)
        self.assertEqual(motion.clamp(0.25), 0.25)
        self.assertEqual(motion.clamp(3.0, 0.0, 2.0), 2.0)

    def test_mix(self):
        self.assertEqual(motion.mix(10.0, 20.0, 0.0), 10.0)
        self.assertEqual(motion.mix(10.0, 20.0, 0.5), 15.0)
        self.assertEqual(motion.mix(10.0, 20.0, 1.0), 20.0)
