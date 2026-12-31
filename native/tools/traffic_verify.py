#!/usr/bin/env python3
"""Independent aggregate and shuttle seat/time checks for S4 native diagnostic."""
import json, sys
from pathlib import Path

def verify(path):
    d=json.loads(Path(path).read_text(encoding='utf8'))
    assert d['version'].startswith('s4/') and d['population']==20875
    assert d['replay_exact'] and d['snapshot_save_reopen'] and d['csv_save_reopen'] and d['no_overwrite'] and d['snapshot_bytes']>0 and d['csv_bytes']>0
    assert d['source_fingerprint'] and d['demand_fingerprint'] and d['snapshot_fingerprint']
    expected=d['baseline']['original_legs'];assert expected>0
    assert 0<d['distinct_travelers']<=min(expected,d['population'])
    states=('completed','queued','in_path','unreachable','cancelled')
    for name in ('baseline','a','b'):
        b=d[name];t=b['totals']; assert b['original_legs']==expected and b['report_fingerprint']
        assert b['link_count']>0 and b['timeline_rows']>0 and b['link_times_rows']>0
        assert b['road_legs']==t['attempted_people']
        assert len(b['by_mode'])==4
        for m in [t,*b['by_mode']]:
            for q in ('people','units'):
                assert m['attempted_'+q]==sum(m[x+'_'+q] for x in states),(name,m)
                assert all(m[x+'_'+q]>=0 for x in states),name
        for q in ('people','units'):
            for s in ('attempted',*states):
                assert t[s+'_'+q]==sum(x[s+'_'+q] for x in b['by_mode']),(name,s,q)
        for m in (b['by_mode'][0],b['by_mode'][2]):assert m['attempted_people']==m['attempted_units']
        c=b['by_mode'][1];assert c['attempted_units']<=c['attempted_people']
        assert b['by_mode'][3]['attempted_people']==0
        tr=b.get('shuttle');shifted=0
        if tr is not None:
            selected=tr['selected_leg_indices'];shifted=len(selected)
            assert shifted==len(set(selected))==tr['attempted']
            assert tr['attempted']==tr['completed']+tr['in_progress']+tr['unserved']
            assert tr['boarded']==tr['completed']+tr['in_progress']
            assert tr['unserved']==sum(tr[k] for k in ('no_route','no_departure','over_wait','no_seat'))
            assert len(tr['passengers'])==shifted
            by_id={x['id']:x for x in tr['departures']};assert len(by_id)==len(tr['departures'])
            loads={i:[0]*len(r['segment_load']) for i,r in by_id.items()}
            for p in tr['passengers']:
                if p['state'] in ('Completed','InProgress'):
                    trip=by_id[p['departure']];a=trip['stop_ids'].index(p['origin_stop']);z=trip['stop_ids'].index(p['destination_stop']);assert a<z
                    assert p['board_min']==trip['depart_min'][a] and p['board_min']>=p['ready_min']
                    assert p['wait_min']==p['board_min']-p['ready_min']<=tr['config']['max_wait_min']
                    assert p['end_min']==trip['arrive_min'][z]+p['egress_min']
                    for k in range(a,z):loads[p['departure']][k]+=1
                else:assert p['departure'] is None
            for i,r in by_id.items():
                assert loads[i]==r['segment_load'] and max(r['segment_load'],default=0)<=r['seats']
        assert 0<=b['road_distinct_travelers']<=min(b['road_legs'],d['distinct_travelers'])
        assert 0<=b['shuttle_distinct_travelers']<=min(shifted,d['distinct_travelers'])
        assert b['road_legs']+shifted==expected,(name,b['road_legs'],shifted,expected)
    assert d['b']['shuttle'] is not None,'test must exercise explicit hypothetical shuttle'
    print(f"S4 diagnostic PASS {d['population']} population, {expected} physical person legs; exact conservation/replay/snapshot; solve_ms={d['solve_ms']}")
if __name__=='__main__':verify(sys.argv[1])
