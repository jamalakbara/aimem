import base64
import unittest

from kestrelpine import settings

PEM = b"-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIExample\n-----END PRIVATE KEY-----\n"
BASE = {"DATABASE_URL": "postgresql://u:p@h:5432/d", "REDIS_URL": "redis://c:6379/0"}


class KeyTest(unittest.TestCase):
    def test_keys_from_b64(self):
        env = dict(BASE)
        for name in settings.KEYS:
            env[f"{name}_B64"] = base64.b64encode(PEM).decode()
        cfg = settings.load(env)
        self.assertEqual(cfg["keys"]["ACCESS_TOKEN_KEY"], PEM)

    def test_missing_key(self):
        with self.assertRaises(settings.SettingsError):
            settings.load(dict(BASE))


if __name__ == "__main__":
    unittest.main()
