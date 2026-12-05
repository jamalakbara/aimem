"""Background worker: order and invoice emails, campaign stats sync."""

from brightpost import settings


def order_email(cfg, order_id):
    link = f"{cfg['base_url']}/orders/{order_id}"
    return {"from": cfg["mail_from"], "subject": f"Order {order_id} received", "body": link}


def main():
    cfg = settings.load()
    print(f"worker ready (base_url={cfg['base_url']}, mail_from={cfg['mail_from']})")
    # Job loop omitted in this example project.


if __name__ == "__main__":
    main()
