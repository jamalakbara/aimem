import unittest

from kestrelpine import app, worker

CFG = {"base_url": "http://localhost:8000", "mail_from": "Dev <dev@example.com>",
       "database_url": "postgresql://u:p@127.0.0.1:1/d", "redis_url": "redis://127.0.0.1:1/0"}


class AppTest(unittest.TestCase):
    def test_health_reports_down_services(self):
        self.assertEqual(app.health(CFG), {"status": "degraded", "db": "down", "cache": "down"})

    def test_order_email_links_to_base_url(self):
        self.assertEqual(worker.order_email(CFG, 7)["body"], "http://localhost:8000/orders/7")


if __name__ == "__main__":
    unittest.main()
