#!/usr/bin/env python3
"""Independent aggregate contract check of native S3 diagnostic output."""
import json
import sys
from pathlib import Path


def check(path):
    d = json.loads(Path(path).read_text(encoding='utf-8'))
    assert d['version'].startswith('s3/'), d['version']
    assert d['population'] == 20875 and d['origins'] == 59
    assert d['conservation'] and d['replay_exact'] and d['common_population']
    assert d['snapshot_save_reopen'] and 0 < d['snapshot_bytes'] <= 256*1024*1024
    pop = d['baseline']['population_fingerprint']
    assert pop and d['snapshot_fingerprint'] and d['source_fingerprint']
    for name in ('baseline', 'a', 'b', 'weekend'):
        r = d[name]; t = r['totals']; n = d['population']
        assert r['population_fingerprint'] == pop, name
        assert t['residents'] == n and t['households'] == d['households'], name
        assert sum(r['age_counts']) == n and sum(r['role_counts']) == n, name
        assert sum(r['household_sizes']) == t['households'], name
        assert sum((i+1)*count for i,count in enumerate(r['household_sizes'])) == n, name
        assert t['requested'] == t['assigned'] + t['unserved'], name
        assert t['unserved'] == sum(t[k] for k in ('no_destination','no_route','capacity','time_budget')), name
        assert t['trips'] + t['colocated_legs'] == 2*t['assigned'], name
        assert r['attempted_legs'] == 2*t['requested'], name
        assert r['completed_legs'] == t['trips'] + t['colocated_legs'], name
        assert r['cancelled_legs'] == 2*t['unserved'] and r['queued_or_in_path'] == 0, name
        assert r['attempted_legs'] == r['completed_legs'] + r['cancelled_legs'] + r['queued_or_in_path'], name
        assert 0 <= r['households_supervision_unresolved'] <= t['households'], name
        assert t['trips'] == sum(r['by_mode']) == sum(r['departures_by_hour']) == sum(r['travel_histogram']) == r['od_trips'], name
        assert len(r['departures_by_hour']) == 24 and r['by_mode'][3] == 0, name
        assert r['activities'] >= n and r['destinations'] > 0, name
        for field in ('by_group','by_age','by_role','by_purpose'):
            assert sum(x['requested'] for x in r[field]) == t['requested'], (name,field)
            assert sum(x['assigned'] for x in r[field]) == t['assigned'], (name,field)
            assert sum(x['unserved'] for x in r[field]) == t['unserved'], (name,field)
    for name in ('a','b'):
        assert d[name]['totals']['requested'] == d['baseline']['totals']['requested'], name
    assert d['weekend']['by_purpose'][1]['requested'] == d['weekend']['by_purpose'][2]['requested'] == 0
    assert d['baseline']['by_purpose'][1]['requested'] > 0 and d['baseline']['by_purpose'][2]['requested'] > 0
    print(f"S3 diagnostic PASS population={d['population']} households={d['households']} replay exact; "
          f"base physical trips={d['baseline']['totals']['trips']}, weekend={d['weekend']['totals']['trips']}; "
          f"solve_ms={d['solve_ms']}")

if __name__ == '__main__':
    check(sys.argv[1])
