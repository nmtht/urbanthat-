import json,sys
j=json.load(open(sys.argv[1],encoding="utf-8"));r=j["report"]
assert j["deterministic"] and j["export_roundtrip"] and j["exclusive_save"]
assert r["schema"]=="urbanthat-validation-s7/1" and r["conditional"] and r["holdout_count"]==0
assert r["initialization"]["origin_population"]==20875 and r["initialization"]["population_deviation"]==0
assert len(r["evidence"]["register"])>=20 and all(g["value"] is None for g in r["evidence"]["gaps"])
assert len(r["access"]["cases"])==5 and len(r["economy"]["cases"])==3
for case in r["access"]["cases"]:
 for row in case["base_a_b"]:
  m=row["metrics"];assert m["demand"]==m["served"]+m["unreachable"]+m["capacity_unserved"],m
assert r["access"]["cases"][0]["delta_vs_reference"]==[{"served":0,"within30":0,"unreachable":0}]*3
if r["traffic"]:
 for case in r["traffic"]["cases"]:
  m=case["totals"];assert m["attempted_people"]==r["traffic"]["legs"]==sum(m[k] for k in ("completed_people","queued_people","in_path_people","unreachable_people","cancelled_people"))
assert r["report_fingerprint"]
print("S7 evidence, initialization, bounded sensitivity, conservation and deterministic export PASS",r["report_fingerprint"])
