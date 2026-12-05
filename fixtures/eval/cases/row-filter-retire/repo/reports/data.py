"""Table block data: rows, row filters, and totals."""


class PublishError(Exception):
    def __init__(self, message, blocks):
        super().__init__(message)
        self.status = 400
        self.blocks = blocks


def _passes(row, flt):
    value = row.get(flt["column"])
    if flt["op"] == "gt":
        return value is not None and value > flt["value"]
    if flt["op"] == "eq":
        return value == flt["value"]
    if flt["op"] == "contains":
        return flt["value"].lower() in str(value or "").lower()
    raise ValueError(f"unknown filter op {flt['op']}")


def block_data(block_cfg, rows):
    """Data for one table block, as returned by GET /reports/{id}/data."""
    filters = block_cfg.get("rowFilters") or []
    out_rows, visible = [], []
    for row in rows:
        keep = all(_passes(row, f) for f in filters)
        out_rows.append(dict(row, hidden=not keep))
        if keep:
            visible.append(row)
    metrics = block_cfg.get("metrics", [])
    totals = {m: sum(r.get(m) or 0 for r in visible) for m in metrics}
    result = {"id": block_cfg["id"], "rows": out_rows, "totals": totals}
    if filters:
        result["rowFilter"] = filters
        result["rowCounts"] = {"shown": len(visible), "total": len(rows)}
    return result


def report_data(report, rows_by_block):
    return {"blocks": [block_data(b, rows_by_block.get(b["id"], []))
                       for b in report["config"]["blocks"]]}


def publish(store, report_id, rows_by_block):
    report = store.get(report_id)
    data = report_data(report, rows_by_block)
    empty = [b["id"] for b in data["blocks"]
             if b["rows"] and all(r["hidden"] for r in b["rows"])]
    if empty:
        raise PublishError("Row filter leaves no rows", empty)
    report = dict(report, status="published", snapshot=data)
    store.save(report)
    return report
