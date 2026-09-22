class Rejected(Exception):
    pass


def expire(hold, current_tick):
    if hold["status"] != "open" or current_tick < hold["expires_at"]:
        raise Rejected("The hold cannot expire in this state or before its deadline")
    return {**hold, "status": "expired"}


def create(current, identity, expires_at):
    if current is not None:
        raise Rejected("A hold already exists")
    return {"id": identity, "expires_at": expires_at, "status": "open"}


def available(record, current_tick):
    if record is None:
        return {"create"}
    if record["status"] == "open" and current_tick >= record["expires_at"]:
        return {"expire"}
    return set()
