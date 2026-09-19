"""Independent exact-decimal implementation of the example contracts."""
import json
import sys
from decimal import Decimal, localcontext


def decode(value):
    if isinstance(value, dict):
        if set(value) == {"$decimal"}:
            return Decimal(value["$decimal"])
        return {k: decode(v) for k, v in value.items()}
    if isinstance(value, list):
        return [decode(x) for x in value]
    return value


def encode(value):
    if isinstance(value, Decimal):
        return {"$decimal": format(value, "f")}
    if isinstance(value, dict):
        return {k: encode(v) for k, v in value.items()}
    if isinstance(value, list):
        return [encode(x) for x in value]
    return value


def execute(request):
    inputs = decode(request["inputs"])
    if request["operation"] == "sum":
        values = inputs["values"]
        if not values:
            return Decimal(0)
        with localcontext() as context:
            context.prec = max(1, max(v.adjusted() for v in values) - min(v.as_tuple().exponent for v in values) + len(str(len(values))) + 3)
            return sum(values, Decimal(0))
    if request["operation"] == "finalize":
        return {**inputs["invoice"], "status": "finalized"}
    if request["operation"] == "cancel":
        return {**inputs["invoice"], "status": "cancelled"}
    raise ValueError("Unknown operation")


if __name__ == "__main__":
    try:
        request = json.load(sys.stdin)
        if request.get("protocol") != "intent-json/1":
            raise ValueError("Unsupported protocol")
        print(json.dumps({"ok": True, "value": encode(execute(request))}))
    except Exception as error:
        print(json.dumps({"ok": False, "error": str(error)}))
