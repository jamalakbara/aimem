import unittest

from kestrelpine import settings

BASE = {
    "APP_ENV": "staging",
    "DATABASE_URL": "postgres://u:p@db.example.com:5432/kestrelpine",
    "SESSION_TTL_MINUTES": "60",
    "FEATURES_DEFAULT": "on",
}


class SettingsTest(unittest.TestCase):
    def test_loads(self):
        s = settings.load(BASE)
        self.assertEqual(s["session_ttl_minutes"], 60)
        self.assertTrue(s["features"]["NEW_CHECKOUT_ENABLED"])

    def test_database_url_required(self):
        env = dict(BASE)
        del env["DATABASE_URL"]
        with self.assertRaises(settings.SettingsError):
            settings.load(env)

    def test_bad_integer(self):
        with self.assertRaises(settings.SettingsError):
            settings.load(dict(BASE, SESSION_TTL_MINUTES="soon"))


if __name__ == "__main__":
    unittest.main()
