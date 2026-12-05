"""PATCH /reports/{id}/config."""

ALLOWED_KEYS = {"title", "blocks", "rowFilters"}


class BadRequest(Exception):
    status = 400


def patch_config(store, report_id, payload):
    report = store.get(report_id)
    unknown = set(payload) - ALLOWED_KEYS
    if unknown:
        raise BadRequest(f"unknown keys: {sorted(unknown)}")
    config = dict(report["config"])
    if "title" in payload:
        config["title"] = payload["title"]
    if "blocks" in payload:
        config["blocks"] = payload["blocks"]
    if "rowFilters" in payload:
        by_id = {b["id"]: b for b in config["blocks"]}
        for block_id, filters in payload["rowFilters"].items():
            by_id[block_id] = dict(by_id[block_id], rowFilters=filters)
        config["blocks"] = list(by_id.values())
    store.save(dict(report, config=config))
    return store.get(report_id)
