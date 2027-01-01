"""Cross-platform native S5 acceptance; no personal data or model in the repo."""
import json, sys
d=json.load(open(sys.argv[1],encoding="utf-8"))
assert d["schema"]=="urbanthat-economy-s5/1"
assert d["places"]==59 and d["population"]==20875
assert d["deterministic"] and d["snapshot_save_reopen"] and d["exclusive_save"] and d["conditional"]
rs=[d["baseline"],d["a"],d["b"],*d["sensitivity"]]
assert all(x[0]==rs[0][0] for x in rs)
for r in rs:
    assert len(r)==11
    for a,b in zip(r,r[1:]):
        assert b["year"]==a["year"]+1
        assert b["population"]+b["deaths"]+b["out"]==a["population"]+b["births"]+b["in"]
        assert b["housing"]-b["vacant"]+b["unhoused"]==b["households"]
        assert sum(b["matched"])+b["unemployed"]==b["labor"]
        assert all(0<=m<=j for m,j in zip(b["matched"],b["jobs"]))
        assert b["total_income_rub"]>=b["local_consumption_rub"]>=0
assert rs[1][-1]["housing"]>rs[0][-1]["housing"]
assert sum(rs[2][-1]["jobs"])>sum(rs[0][-1]["jobs"])
assert rs[3][-1]["population"]<=rs[4][-1]["population"]
print("S5 native stock/flow, A/B, sensitivity, persistence verified",d["snapshot_fingerprint"])
