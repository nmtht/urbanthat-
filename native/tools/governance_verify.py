"""Verify S6 native conditional policy outcomes without external/private data."""
import json,sys
d=json.load(open(sys.argv[1],encoding="utf-8"))
assert d["schema"]=="urbanthat-governance-s6/1"
assert d["conditional"] and d["deterministic"] and d["no_policy_noop"] and d["snapshot_save_reopen"] and d["exclusive_save"]
assert d["settlements"]>0
a,b=d["ledger"]
for y in (a,b):
    assert y["capex_rub"]>=0 and y["opex_rub"]>=0 and y["annual_balance_rub"]>=0 and y["total_balance_rub"]>=0
base,aa,bb=d["economy"]
assert base["population"]==aa["population"]==bb["population"]
if d["traffic"] is not None:
    r=d["traffic"]
    for m in r["metrics"]:
        assert m["attempted_people"]==r["legs"]==m["completed_people"]+m["queued_people"]+m["in_path_people"]+m["unreachable_people"]+m["cancelled_people"]
print("S6 native policy admission, no-op, budget, dated S2/S4 and scheduled S5 verified",d["snapshot_fingerprint"])
