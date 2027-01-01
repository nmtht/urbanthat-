"""Verify S6 native conditional policy outcomes without external/private data."""
import json,sys
d=json.load(open(sys.argv[1],encoding="utf-8"))
assert d["schema"]=="urbanthat-governance-s6/1"
assert d["conditional"] and d["deterministic"] and d["no_policy_noop"] and d["snapshot_save_reopen"] and d["exclusive_save"]
assert d["settlements"]==59 and d["policies"]==6
a,b=d["ledger"]
assert a["effect"]["housing_units"]==2 and b["effect"]["jobs"][2]==10
assert any(isinstance(p["status"],dict) and "Conflict" in p["status"] for p in a["decisions"])
assert any(p["status"]=="Budget" for p in b["decisions"])
for y in (a,b):
    assert y["capex_rub"]+y["opex_rub"]+y["annual_balance_rub"]==30_000_000
    assert y["capex_rub"]+y["opex_rub"]+y["total_balance_rub"]==100_000_000
base,aa,bb=d["economy"]
assert base["population"]==aa["population"]==bb["population"]
assert aa["housing"]-base["housing"]==2 and bb["jobs"][2]-base["jobs"][2]==10
assert d["active"][0]["services"] and d["active"][1]["roads"]
if d["traffic"] is not None:
    r=d["traffic"];assert r["metrics"][0]==r["metrics"][1]
    for m in r["metrics"]:
        assert m["attempted_people"]==r["legs"]==m["completed_people"]+m["queued_people"]+m["in_path_people"]+m["unreachable_people"]+m["cancelled_people"]
print("S6 native policy admission, no-op, budget, dated S2/S4 and scheduled S5 verified",d["snapshot_fingerprint"])
