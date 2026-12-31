use std::collections::BTreeSet;
use urbanthat_sim::*;
fn p() -> Provenance {
    Provenance {
        source: "synthetic fixture".into(),
        vintage: "2025".into(),
        basis: "test assumption".into(),
        conditional: true,
    }
}
fn node(x: i64, layer: i32) -> Node {
    Node {
        x_mm: x,
        y_mm: 0,
        layer,
    }
}
fn e(id: u64, from: usize, to: usize, corridor: u64, car: bool) -> Edge {
    Edge {
        id,
        from,
        to,
        corridor,
        length_mm: 1_000_000,
        cost_ms: [Some(900_000), car.then_some(72_000), None, None],
    }
}
fn place(id: u64, x: i64) -> Place {
    Place {
        id,
        label: format!("P{id}"),
        x_mm: x,
        y_mm: 0,
        provenance: p(),
    }
}
fn fixture() -> Baseline {
    Baseline {
        graph: Graph {
            nodes: vec![
                node(0, 0),
                node(1_000_000, 0),
                node(2_000_000, 0),
                node(9_000_000, 0),
                node(1_000_000, 1),
            ],
            edges: vec![
                e(1, 0, 1, 1, true),
                e(2, 1, 0, 1, true),
                e(3, 1, 2, 2, true),
                e(4, 2, 1, 2, true),
                e(5, 0, 3, 3, false),
            ],
            motor_turn_bans: BTreeSet::new(),
        },
        origins: vec![
            Origin {
                place: place(11, 0),
                residents: [30, 30, 40],
            },
            Origin {
                place: place(12, 9_000_000),
                residents: [10, 10, 10],
            },
        ],
        services: vec![Service {
            place: place(21, 2_000_000),
            annual_slots: 50,
            capacity_basis: p(),
        }],
        assumptions: Assumptions {
            as_of: "2025-01-01".into(),
            price_year: 2025,
            horizon_days: 365,
            demand_per_1000: 1000,
            max_connector_m: 30,
            max_trip_minutes: 60,
            budget_rub: 1000,
            authority: "joint hypothetical".into(),
            population_basis: p(),
            budget_basis: p(),
        },
    }
}
#[test]
fn routes_one_way_turns_bridge_grade_and_modes() {
    let mut b = fixture();
    let g = &b.graph;
    assert_eq!(
        route_ms(g, 0, 1, Mode::Car, &BTreeSet::new()).unwrap(),
        Some(72_000)
    );
    assert_eq!(
        route_ms(g, 0, 2, Mode::Car, &BTreeSet::new()).unwrap(),
        Some(144_000)
    );
    assert_eq!(
        route_ms(g, 0, 2, Mode::Car, &BTreeSet::from([2])).unwrap(),
        None
    );
    assert_eq!(
        route_ms(g, 0, 3, Mode::Car, &BTreeSet::new()).unwrap(),
        None
    );
    assert_eq!(
        route_ms(g, 0, 4, Mode::Walk, &BTreeSet::new()).unwrap(),
        None
    );
    assert_eq!(
        route_ms(g, 3, 0, Mode::Walk, &BTreeSet::new()).unwrap(),
        None
    );
    b.graph.motor_turn_bans.insert((1, 3));
    assert_eq!(
        route_ms(&b.graph, 0, 2, Mode::Car, &BTreeSet::new()).unwrap(),
        None
    );
    assert_eq!(
        route_ms(&b.graph, 0, 2, Mode::Walk, &BTreeSet::new()).unwrap(),
        Some(1_800_000)
    );
}
fn event(id: u64, change: Change) -> Event {
    Event {
        id,
        label: "fixture policy".into(),
        effective_day: 0,
        lead_days: 30,
        capex_rub: 500,
        annual_opex_rub: 200,
        authority: "joint hypothetical".into(),
        provenance: p(),
        change,
    }
}
#[test]
fn scenario_determinism_conservation_budget_and_capacity() {
    let base = fixture();
    let mut engine = Engine::new(base.clone()).unwrap();
    let mut a = engine.branch("A");
    a.events.push(event(
        1,
        Change::AddService(Service {
            place: place(22, 0),
            annual_slots: 80,
            capacity_basis: p(),
        }),
    ));
    let mut b = engine.branch("B");
    b.events.push(event(
        2,
        Change::AddShuttle(Shuttle {
            origin: 11,
            service: 21,
            annual_seats: 50,
            wait_minutes: 5,
            accessible: true,
        }),
    ));
    let r = engine.compare(&a, &b).unwrap();
    assert_eq!(r, engine.compare(&a, &b).unwrap());
    assert_eq!(
        r,
        Engine::new(base.clone()).unwrap().compare(&a, &b).unwrap()
    );
    assert_eq!(engine.baseline(), &base);
    for x in r.baseline.iter().chain(&r.a).chain(&r.b) {
        assert_eq!(x.metrics.demand, 130);
        assert_eq!(
            x.metrics.demand,
            x.metrics.served + x.metrics.unreachable + x.metrics.capacity_unserved
        );
        assert!(x.metrics.served <= x.service_slots);
        assert_eq!(x.capex_rub + x.opex_rub + x.balance_rub, 1000);
        assert!(
            x.metrics.within_15 <= x.metrics.within_30
                && x.metrics.within_30 <= x.metrics.within_60
        );
        assert_eq!(
            x.metrics.demand,
            x.groups.iter().map(|g| g.demand).sum::<u64>()
        );
    }
    assert!(r.a[0].metrics.served > r.baseline[0].metrics.served);
    assert_eq!(r.a[0].capex_rub, r.b[0].capex_rub);
    assert_eq!(r.a[0].opex_rub, r.b[0].opex_rub);
    assert!(engine.cache_hits() > 0);
    let mut bad = a.clone();
    bad.events[0].annual_opex_rub = 1000;
    assert!(engine.run(&bad, SENSITIVITIES[0]).is_err());
    bad = a.clone();
    bad.baseline_fingerprint = "other".into();
    assert!(engine.run(&bad, SENSITIVITIES[0]).is_err());
}
#[test]
fn delayed_service_and_undo() {
    let mut e = Engine::new(fixture()).unwrap();
    let baseline = e.branch("x");
    let mut a = baseline.clone();
    let mut ev = event(
        1,
        Change::AddService(Service {
            place: place(22, 0),
            annual_slots: 100,
            capacity_basis: p(),
        }),
    );
    ev.lead_days = 500;
    a.events.push(ev);
    let before = e.run(&baseline, SENSITIVITIES[0]).unwrap();
    let after = e.run(&a, SENSITIVITIES[0]).unwrap();
    assert_eq!(before.metrics, after.metrics);
    assert_eq!(after.deferred_events, vec![1]);
    assert_eq!(after.opex_rub, 0);
    a.events.pop();
    assert_eq!(before, e.run(&a, SENSITIVITIES[0]).unwrap());
}
#[test]
fn closure_recomputes_only_changed_network_and_matches_fresh_run() {
    let base = fixture();
    let mut engine = Engine::new(base.clone()).unwrap();
    let original = engine.branch("baseline");
    let before = engine.run(&original, SENSITIVITIES[0]).unwrap();
    let mut branch = original.clone();
    let mut ev = event(7, Change::CloseCorridor(2));
    ev.capex_rub = 0;
    ev.annual_opex_rub = 0;
    ev.lead_days = 0;
    branch.events.push(ev);
    let closed = engine.run(&branch, SENSITIVITIES[0]).unwrap();
    assert_eq!(
        closed,
        Engine::new(base)
            .unwrap()
            .run(&branch, SENSITIVITIES[0])
            .unwrap()
    );
    assert!(closed.metrics.unreachable > before.metrics.unreachable);
    assert_eq!(engine.run(&original, SENSITIVITIES[0]).unwrap(), before);
}
#[test]
fn shuttle_requires_round_trip_and_capacity_is_not_double_counted() {
    let mut baseline = fixture();
    baseline.graph.edges.retain(|e| e.id != 4); // no return path from the hub
    let mut engine = Engine::new(baseline).unwrap();
    let mut branch = engine.branch("shuttle");
    let mut shuttle = event(
        9,
        Change::AddShuttle(Shuttle {
            origin: 11,
            service: 21,
            annual_seats: 50,
            wait_minutes: 0,
            accessible: true,
        }),
    );
    shuttle.capex_rub = 0;
    shuttle.annual_opex_rub = 0;
    shuttle.lead_days = 0;
    branch.events.push(shuttle);
    let r = engine.run(&branch, SENSITIVITIES[0]).unwrap();
    assert_eq!(r.allocated_shuttle_seats, 0);
    assert_eq!(r.shuttles.len(), 1);
    assert!(r.shuttles[0].outbound_ms.is_some());
    assert!(r.shuttles[0].return_ms.is_none());
    assert!(!r.shuttles[0].feasible);
    assert!(r.metrics.unreachable > 0);
}
