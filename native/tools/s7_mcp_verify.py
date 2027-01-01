"""Actual local stdio MCP integration (public fixture or explicitly provided private source)."""
import json,queue,subprocess,sys,threading,time
from pathlib import Path
binary=sys.argv[1];source=sys.argv[2] if len(sys.argv)>2 else "--public-fixture"
before=Path(source).read_bytes() if source!="--public-fixture" else None
proc=subprocess.Popen([binary,"--mcp-simulation",source],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,encoding="utf-8")
lines=queue.Queue()
def reader():
 for line in proc.stdout:lines.put(line)
threading.Thread(target=reader,daemon=True).start()
next_id=0
def send(msg):
 proc.stdin.write(json.dumps(msg,ensure_ascii=True)+"\n");proc.stdin.flush()
def req(method,params=None):
 global next_id
 next_id+=1;msg={"jsonrpc":"2.0","id":next_id,"method":method}
 if params is not None:msg["params"]=params
 send(msg);r=json.loads(lines.get(timeout=120));assert r["id"]==next_id,r;return r
def call(name,args=None,fail=False):
 r=req("tools/call",{"name":name,"arguments":args or {}});assert "result" in r,r
 result=r["result"];assert result["isError"]==fail,result
 return result.get("structuredContent",json.loads(result["content"][0]["text"]) if not fail else result["content"][0]["text"])
def status(j,expected="ready"):
 end=time.monotonic()+600
 while time.monotonic()<end:
  r=call("scenario_status",{"job_id":j})
  if r["status"] not in ("running","cancelling"):
   assert r["status"]==expected,r;return r
  time.sleep(.2)
 raise RuntimeError("job timeout")
try:
 assert req("tools/list")["error"]["code"]==-32601
 init=req("initialize",{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"actual-python-client","version":"1"}})
 assert init["result"]["protocolVersion"]=="2025-11-25"
 send({"jsonrpc":"2.0","method":"notifications/initialized"})
 tools=req("tools/list")["result"]["tools"];assert len(tools)==14
 assert all(t["inputSchema"]["additionalProperties"]==False for t in tools)
 summary=call("project_summary");assert summary["configured"] and summary["total"]>0
 page=call("project_objects",{"limit":1});oid=page["items"][0]["id"]
 obj=call("project_object",{"id":oid,"date":20270701,"limit":2})
 assert obj["id"]==oid and len(obj["phase_state"])==3 and len(obj["vertices"])<=2
 call("project_object",{"id":"../../etc/passwd","date":20270701},True)
 call("project_summary",{"path":"../../etc/passwd"},True)
 call("project_objects",{"limit":51},True)
 assert req("tools/call",{"name":"shell","arguments":{}})["error"]["code"]==-32602
 w=call("wiki_summary");assert "configured" in w
 assert call("wiki_search",{"query":"zz-nonexistent-wiki"})["total"]==0
 call("wiki_search",{"limit":51},True)
 call("wiki_inspect",{"id":"../../etc/passwd"},True)
 ev=call("validation_register");assert isinstance(ev,dict)
 temp=call("scenario_templates");settings=temp["sensitivity"];assert settings["traffic"]==False
 call("scenario_run",{"kind":"sensitivity","settings":dict(settings,travel_low=0)},True)
 j=call("scenario_run",{"kind":"sensitivity","settings":dict(settings,traffic=True)})["job_id"]
 cancel=call("scenario_cancel",{"job_id":j});assert cancel["status"] in ("cancelling","cancelled"),cancel
 status(j,"cancelled");call("scenario_export",{"job_id":j},True)
 j=call("scenario_run",{"kind":"sensitivity","settings":settings})["job_id"];status(j)
 r=call("scenario_export",{"job_id":j});assert r["schema"]=="urbanthat-validation-s7/1" and r["holdout_count"]==0
 assert r["initialization"]["origin_population"]==r["initialization"]["population"] and r["initialization"]["population_deviation"]==0
 assert len(r["access"]["cases"])==5 and len(r["economy"]["cases"])==3
 j2=call("scenario_run",{"kind":"sensitivity","settings":dict(settings,travel_high=150,migration_high=150)})["job_id"];status(j2)
 r2=call("scenario_export",{"job_id":j2});assert r2["source_fingerprint"]==r["source_fingerprint"] and r2["report_fingerprint"]!=r["report_fingerprint"]
 comp=call("scenario_compare",{"left":j,"right":j2});assert len(comp["access"])==5 and comp["access"][0]["within30_delta_base_a_b"]==[0,0,0]
 pol=temp["governance"];j3=call("scenario_run",{"kind":"governance","policy_book":pol["book"],"date":pol["date"]})["job_id"];status(j3)
 gr=call("scenario_export",{"job_id":j3});assert len(gr["access"])==3 and len(gr["ledger"]["branches"])==2
 call("scenario_run",{"kind":"sensitivity"},True)
 modern={"io.modelcontextprotocol/protocolVersion":"2026-07-28"}
 discover=req("server/discover",{"_meta":modern,"clientCapabilities":{}})
 assert discover["result"]["supportedVersions"][0]=="2026-07-28"
 modern_list=req("tools/list",{"_meta":modern});assert len(modern_list["result"]["tools"])==14 and modern_list["result"]["resultType"]=="complete"
 assert req("tools/list",{"_meta":{"io.modelcontextprotocol/protocolVersion":"1900-01-01"}})["error"]["code"]==-32022
 assert call("project_summary")==summary
 if before is not None:assert Path(source).read_bytes()==before
 print(json.dumps({"protocol_versions":["2025-11-25","2026-07-28"],"tools":len(tools),"source_unchanged":True,"fixture":summary["fixture"],"native_objects":summary["total"],"source_records":summary["source_records"],"cancel":True,"strict_schema":True,"scope_rejection":True,"four_job_cap":True,"source_fingerprint":r["source_fingerprint"],"reference":r["report_fingerprint"],"variant":r2["report_fingerprint"],"governance":gr["report_fingerprint"],"compare":comp},ensure_ascii=True,sort_keys=True))
finally:
 if proc.stdin:proc.stdin.close()
 try:proc.wait(timeout=20)
 except subprocess.TimeoutExpired:proc.kill();proc.wait()
 stderr=proc.stderr.read()
 if stderr:print(stderr,file=sys.stderr)
