#!/usr/bin/env python3
"""Independent aggregate and shuttle seat/time checks for S4 native diagnostic."""
import json, sys
from pathlib import Path

def verify(path):
    d=json.loads(Path(path).read_text(encoding='utf8'))
    assert d['version'] in ('s4/1','s4/2') and d['population']>0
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
        if d['version']=='s4/2':
            r=b['replay']
            assert r['version']=='s4/2' and 0 < r['recorded_units'] <= min(10000,r['total_units']) <= t['attempted_units']
            assert r['recorded_units']+r['omitted_units']==r['total_units']
            assert r['span_limit']==500000 and r['recorded_units']<=r['span_count']<=r['span_limit']
            assert 0 < r['query_active']==r['query_unique_ids']<=r['recorded_units']
            assert 0<=r['query_queued']<=r['query_active'] and 0<=r['query_off_network']<=r['query_active']
            pts=r['sample_positions'];assert 0<len(pts)<=12 and len(set(x['id'] for x in pts))==len(pts)
            for x in pts:
                assert x['edge_id']>0 and 0<=x['progress_permille']<=1000
                assert x['mode'] in ('Walk','Car','Cycle') and isinstance(x['x_mm'],int) and isinstance(x['y_mm'],int)
                if x['queued'] and x['state']=='Link':assert x['progress_permille']==1000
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
            if d['version']=='s4/2':
                routes=tr['routes']; assert b['replay']['shuttle_routes']==len(routes)
                for r in by_id.values():
                    route=routes[r['route_index']];assert route['stop_ids']==r['stop_ids']
                    prior=0
                    for span in route['spans']:
                        j=span['segment'];assert 0<=j<len(r['segment_load']) and span['edge_id']>0
                        assert prior<=span['start_ms']<span['end_ms']
                        assert (r['depart_min'][j]-r['depart_min'][0])*60000<=span['start_ms']
                        assert span['end_ms']<=(r['arrive_min'][j+1]-r['depart_min'][0])*60000
                        prior=span['end_ms']
        assert 0<=b['road_distinct_travelers']<=min(b['road_legs'],d['distinct_travelers'])
        assert 0<=b['shuttle_distinct_travelers']<=min(shifted,d['distinct_travelers'])
        assert b['road_legs']+shifted==expected,(name,b['road_legs'],shifted,expected)
    if d.get('fixture'): assert d['b']['shuttle'] is not None,'fixture must exercise explicit hypothetical shuttle'
    print(f"S4 diagnostic PASS {d['population']} population, {expected} physical person legs; exact conservation/replay/snapshot; solve_ms={d['solve_ms']}")
if __name__=='__main__':verify(sys.argv[1])
