"""Real native stdio client; Wiki access is explicit local snapshot and read-only."""
import json,subprocess,sys,pathlib
bin,source=sys.argv[1:];p=pathlib.Path(source);before=p.read_bytes()
proc=subprocess.Popen([bin,'--mcp-simulation',str(p.resolve())],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,encoding='utf-8')
i=0
def send(message):
    proc.stdin.write(json.dumps(message)+'\n');proc.stdin.flush()
def req(method,params=None):
    global i;i+=1;send({'jsonrpc':'2.0','id':i,'method':method,'params':params or {}});r=json.loads(proc.stdout.readline());assert r['id']==i,r;return r
def call(name,args=None,fail=False):
    r=req('tools/call',{'name':name,'arguments':args or {}})['result'];assert r['isError']==fail,r;return r.get('structuredContent',{})
try:
    req('initialize',{'protocolVersion':'2025-11-25','capabilities':{},'clientInfo':{'name':'wiki-qc','version':'1'}});send({'jsonrpc':'2.0','method':'notifications/initialized'});tools=req('tools/list')['result']['tools'];assert len(tools)==14
    summary=call('wiki_summary');assert summary['configured'] and summary['summary']['notes']==2 and summary['summary']['metrics']==2
    hits=call('wiki_search',{'kind':'metric','query':'population','object_id':'102','status':'Assumption','limit':50});assert hits['total']==2 and hits['items'][0]['value']!=hits['items'][1]['value']
    result=call('wiki_search',{'kind':'note','object_id':'102','limit':1});assert result['total']==2 and len(result['items'])==1
    record=call('wiki_inspect',{'id':result['items'][0]['id']});assert record['entry']['object_ids']==['102'] and record['entry']['related_notes']==['5002'] and record['entry']['sources'][0]['reference']=='fixture:alder-dune'
    linked=call('project_object',{'id':'102','date':20320101});assert linked['name']=='QA Brook'
    call('wiki_search',{'object_id':'999999'},True);call('wiki_search',{'limit':51},True);call('wiki_inspect',{'id':'../../etc/passwd'},True);call('wiki_summary',{'path':'/etc/passwd'},True)
    assert p.read_bytes()==before
    print(json.dumps({'wiki_summary':summary,'conflicts_retained':True,'object_search':True,'related_and_provenance':True,'linked_native_object':True,'strict_scope':True,'source_unchanged':True},sort_keys=True))
finally:
    proc.stdin.close();proc.wait(timeout=20)
