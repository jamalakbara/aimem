"""Background worker: order and invoice emails, campaign stats sync."""

import json
import smtplib
from email.message import EmailMessage
from urllib.parse import urlsplit

from kestrelpine import settings

QUEUE = "jobs:email"


def order_email(cfg, order_id):
    link = f"{cfg['base_url']}/orders/{order_id}"
    return {"from": cfg["mail_from"], "subject": f"Order {order_id} received", "body": link}


def send(cfg, to, mail):
    msg = EmailMessage()
    msg["From"], msg["To"], msg["Subject"] = mail["from"], to, mail["subject"]
    msg.set_content(mail["body"])
    smtp = urlsplit(cfg["smtp_url"])
    with smtplib.SMTP(smtp.hostname, smtp.port or 25, timeout=10) as s:
        s.send_message(msg)


def main():
    import redis  # imported here so the tests do not need it

    cfg = settings.load()
    queue = redis.Redis.from_url(cfg["redis_url"])
    print(f"worker ready (base_url={cfg['base_url']}, mail_from={cfg['mail_from']})", flush=True)
    while True:
        item = queue.blpop([QUEUE], timeout=5)
        if item is None:
            continue
        job = json.loads(item[1])
        if job.get("kind") == "order_email":
            send(cfg, job["to"], order_email(cfg, job["order_id"]))


if __name__ == "__main__":
    main()
